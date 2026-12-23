//! Direct object access for the AI DLLs: `GetOBJ` and the `OBJ_*` orders.

use acr_script::runtime::Result;

use super::{Api, ApiFn, Call, Caller, Status};
use crate::guest;

pub const FUNCTIONS: &[ApiFn] = &[
    ApiFn { name: "GetOBJ", original: 0x56f07f, status: Status::Done, handler: get_obj },
    ApiFn { name: "OBJ_SendTo", original: 0x56f0a1, status: Status::Done, handler: obj_send_to },
    ApiFn { name: "OBJ_AttackObj", original: 0x56f13f, status: Status::Done, handler: obj_attack_obj },
    ApiFn { name: "OBJ_AttackPoint", original: 0x56f3a2, status: Status::Done, handler: obj_attack_point },
    ApiFn { name: "OBJ_LeaveMine", original: 0x56f1d6, status: Status::Done, handler: obj_leave_mine },
    ApiFn { name: "GetTargetObject", original: 0x56f4b7, status: Status::Done, handler: get_target_object },
    ApiFn { name: "GetOrderType", original: 0x56f3f5, status: Status::Done, handler: get_order_type },
];

/// `bool OBJ_LeaveMine(word index, word type)` (0x56f1d6): false for 0xFFFF, an empty slot
/// or a building whose current order (OB+0x101) is already a `LeaveMine` (link 0x5f522e);
/// otherwise `LeaveMine(type)` (0x5f518b, [`acr_sim::economy::leave_mine`]) and true.
fn obj_leave_mine(api: &mut Api, c: &mut Call) -> Result<u32> {
    let idx = c.u16(0)?;
    if idx == 0xFFFF {
        return Ok(0);
    }
    let Some(b) = api.object(idx).map(|u| u.id.0 as usize) else { return Ok(0) };
    if matches!(api.world.units[b].orders.last(), Some(acr_sim::world::Order::LeaveMine { .. })) {
        return Ok(0);
    }
    acr_sim::economy::leave_mine(api.world, b, acr_sim::TypeId(c.u16(1)?));
    Ok(1)
}

/// `OrderType` of a unit's current order (`Order1+5`): 12 send-to, 3 attack, 0xF2 enter,
/// 0x59 build, 0xEE gather, 0x8E panic, 0x51 patrol.
pub fn order_type(u: &acr_sim::Unit) -> u32 {
    use acr_sim::world::Order;
    match u.orders.last() {
        None => 0,
        Some(Order::SendTo { .. } | Order::SmartSendTo { .. } | Order::WaterSendTo { .. }) => 12,
        Some(Order::GoToTransport { .. }) => 0xF3,
        Some(Order::LeaveTransport { .. } | Order::LeaveMine { .. } | Order::Turn { .. }) => 0,
        Some(Order::Fishing) => 221,
        Some(Order::Attack { .. }) => 3,
        Some(Order::AttackPoint { .. }) => 0x4C,
        Some(Order::Enter { .. }) => 0xF2,
        Some(Order::Build { .. }) => 0x59,
        Some(Order::Gather { .. }) => 0xEE,
        Some(Order::Panic { .. }) => 0x8E,
        Some(Order::Patrol { .. }) => 0x51,
        Some(Order::ClearUnlimited) => 0,
    }
}

/// `OneObject* GetOBJ(int index)`: the guest mirror of the object, NULL for a slot that was
/// never used. Dead units stay visible (with `Sdoxlo` set) like dying units in the original, and
/// so do removed ones, as a dead object of another serial: the original gives a free slot to
/// the next object created (FB 0x51bee0), and the AIs count on it (see [`guest::write_mirror`]).
fn get_obj(api: &mut Api, c: &mut Call) -> Result<u32> {
    let i = c.i32(0)?;
    if !(0..0xFFFF).contains(&i) {
        return Ok(0);
    }
    let Some(id) = api.world.units.get(i as usize).map(|u| u.id) else { return Ok(0) };
    // Handed out before: what the AI wrote into the object since then counts.
    if matches!(api.caller, Caller::Ai(_)) && !api.st.mirrors.insert(i as u16) {
        guest::read_back(c.raw.mem, api.world, i as u16)?;
    }
    guest::write_mirror(c.raw.mem, api.st, api.world, id)
}

/// The living unit behind a `word index` argument.
fn unit_arg(api: &Api, c: &Call, i: u32) -> Result<Option<(acr_sim::world::EntityId, u8)>> {
    let idx = c.u16(i)?;
    Ok(api.object(idx).filter(|u| u.living()).map(|u| (u.id, u.owner)))
}

/// `void OBJ_SendTo(word index, int x, int y, byte prio, byte ordType)` (0x56f0a1, pixels):
/// `NewMonsterSendTo(x << 4, y << 4, prio, ordType)` (0x517045) on the object at `index`
/// (not 0xFFFF), at once: [`acr_sim::motion::send_to_typed`].
fn obj_send_to(api: &mut Api, c: &mut Call) -> Result<u32> {
    if let Some((id, _)) = unit_arg(api, c, 0)? {
        let pos = acr_sim::Pos::from_pixels(c.i32(1)?, c.i32(2)?);
        let (prio, ord) = (c.u8(3)?, c.u8(4)?);
        acr_sim::motion::send_to_typed(&mut api.world.units[id.0 as usize], pos, prio, ord);
    }
    Ok(0)
}

/// `void OBJ_AttackObj(word index, word target, byte prio, word nTimes)`.
fn obj_attack_obj(api: &mut Api, c: &mut Call) -> Result<u32> {
    let Some((id, owner)) = unit_arg(api, c, 0)? else { return Ok(0) };
    let Some(target) = api.object(c.u16(1)?).filter(|u| u.living()).map(|u| u.id) else { return Ok(0) };
    let _ = owner;
    let p = acr_sim::combat::Placement::Replace;
    acr_sim::combat::attack_obj_times(api.world, id.0 as usize, target.0 as usize, c.u8(2)?, p, c.u16(3)?);
    Ok(1)
}

/// `void OBJ_AttackPoint(word index, int x, int y, byte prio, byte ordType, word nTimes)`.
fn obj_attack_point(api: &mut Api, c: &mut Call) -> Result<u32> {
    let Some((id, _)) = unit_arg(api, c, 0)? else { return Ok(0) };
    let (x, y, prio, typ, times) = (c.i32(1)?, c.i32(2)?, c.u8(3)?, c.u8(4)?, c.u16(5)?);
    let p = acr_sim::combat::Placement::from_type(typ);
    acr_sim::artillery::attack_point(api.world, id.0 as usize, x, y, prio, p, times);
    Ok(1)
}

/// `void GetTargetObject(word index, word* outIndex, word* outSerial)`: the attack target
/// (`EnemyID`/`EnemySN`), 0xFFFF when not attacking or the target is dying.
fn get_target_object(api: &mut Api, c: &mut Call) -> Result<u32> {
    let target = api.object(c.u16(0)?).and_then(|u| u.target());
    match target.and_then(|t| api.object(t.0 as u16)) {
        Some(t) if t.living() => {
            let (id, serial) = (t.id.0 as u16, api.st.serial(t.id));
            c.out_u16(1, id)?;
            c.out_u16(2, serial)?;
        }
        Some(t) => {
            let serial = api.st.serial(t.id);
            c.out_u16(1, 0xFFFF)?;
            c.out_u16(2, serial)?;
        }
        None => c.out_u16(1, 0xFFFF)?,
    }
    Ok(0)
}

/// `int GetOrderType(OneObject*)`: the current order's type (12 = move).
fn get_order_type(api: &mut Api, c: &mut Call) -> Result<u32> {
    let Some(i) = guest::object_index(c, c.u32(0)?)? else { return Ok(0) };
    Ok(api.object(i).map_or(0, order_type))
}

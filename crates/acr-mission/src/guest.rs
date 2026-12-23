//! Engine objects mirrored into a script's address space.
//!
//! AI DLLs call `GetOBJ(i)` and read the returned `OneObject` directly (F_aiobj field table:
//! all 17 AI DLLs read and write the same 20 fields, no pointer chains) and keep no pointer
//! beyond the call (checked in their memory after the calls). ACR keeps one 0x100-byte mirror
//! per unit index at [`MIRROR_BASE`] + 0x100 · index in the calling DLL's memory, writes it
//! whenever the unit is handed out, and copies what the AI changed back into the world before
//! each refresh and after the call. A copy of the fields as they were handed out (at
//! [`SHADOW`], which no DLL reads) tells what it changed.
//!
//! Field offsets (AC 1.46 `OneObject`, evidence in `docs/script-runtime.md`):
//!
//! | off | type | field |
//! |---|---|---|
//! | +0x14 | u16 | `Index` |
//! | +0x1f | u16 | `NIndex` (unit type) |
//! | +0x25 | bits | bit0 Ready, bit1 NoSearchVictim (written), bit4 StandGround |
//! | +0x26 | bits | bit1 InFire |
//! | +0x27 | bits | bit4 NewBuilding |
//! | +0x28 | u8 | `Hidden` |
//! | +0x29 | bits | bit1 UnlimitedMotion (cleared) |
//! | +0x2a | bits | bit5 AutoKill (written) |
//! | +0x58 | u16 | `Sdoxlo` (0 = alive) |
//! | +0x5c | u8 | `NewState` |
//! | +0x71 | u16 | `Serial` |
//! | +0x78 / +0x7a | u16 | `Life` / `MaxLife` |
//! | +0x84 / +0x88 | i32 | `DstX` / `DstY`: a transport's landing point (0 = never docked, −1 = not docked) |
//! | +0x95 | u8 | `NNUM` (owner) |
//! | +0x9a | u8 | `NMask` |
//! | +0x9c / +0x9d | u8 | `RType` / `RAmount` |
//! | +0xb0 / +0xb4 | i32 | `RealX` / `RealY` (1/16 px) |
//! | +0xe8 | u8 | `GroundState` |
//! | +0xea | u8 | `RealDir` |
//! | +0xf0 | u16 | `NInside` |

use acr_script::memory::Memory;
use acr_script::runtime::Result;
use acr_sim::fixed::Pos;
use acr_sim::ship::Dock;
use acr_sim::world::EntityId;

use crate::api::Call;
use crate::state::ScriptState;

/// Start of the mirror area (between the `VirtualAlloc` range and the thunks).
pub const MIRROR_BASE: u32 = 0x7000_0000;
/// Bytes per mirrored object.
pub const MIRROR_SIZE: u32 = 0x100;
/// Number of unit indices that fit (`Group[]` has 0xFFFF entries in the original).
pub const MIRROR_SLOTS: u32 = 0xFFFF;

/// The fields the AIs write: NoSearchVictim, UnlimitedMotion, AutoKill, `NewState`, `Life`,
/// `MaxLife`, `RType`, `RAmount`, `GroundState`.
const WRITTEN: [usize; 11] = [0x25, 0x29, 0x2a, 0x5c, 0x78, 0x79, 0x7a, 0x7b, 0x9c, 0x9d, 0xe8];
/// Where the mirror keeps a copy of the [`WRITTEN`] bytes as they were handed out.
const SHADOW: usize = 0xc0;

/// Guest address of the mirror of unit `index`.
pub fn mirror_addr(index: u16) -> u32 {
    MIRROR_BASE + u32::from(index) * MIRROR_SIZE
}

/// The unit index of an engine object pointer the DLL hands back (`AddOneUnitToGroup`,
/// `GetOrderType`): the `Index` field of the mirror.
pub fn object_index(c: &Call, ptr: u32) -> Result<Option<u16>> {
    if !(MIRROR_BASE..MIRROR_BASE + MIRROR_SLOTS * MIRROR_SIZE).contains(&ptr) || !c.raw.mem.is_mapped(ptr) {
        return Ok(None);
    }
    Ok(Some(c.raw.mem.read_u16(ptr + 0x14)?))
}

/// Writes the mirror of a unit into guest memory.
///
/// A removed unit is shown with another serial, as if its slot held a new object already. The
/// AIs' building slots start zeroed (index 0, serial 0), and one is free only while `GetOBJ`
/// finds an object of another serial there (May.dll 0x10003ab9..0x10003b42): with nothing at
/// index 0 they never took a new building site again once unit 0 had died.
pub fn write_mirror(mem: &mut Memory, st: &ScriptState, world: &acr_sim::World, id: EntityId) -> Result<u32> {
    let Some(u) = world.units.get(id.0 as usize) else { return Ok(0) };
    let a = mirror_addr(id.0 as u16);
    if !mem.is_range_mapped(a, MIRROR_SIZE) {
        mem.map(a & !0xFFFF, 0x1_0000);
    }
    let mut b = [0u8; MIRROR_SIZE as usize];
    let put16 = |b: &mut [u8], o: usize, v: u16| b[o..o + 2].copy_from_slice(&v.to_le_bytes());
    let put32 = |b: &mut [u8], o: usize, v: i32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
    put16(&mut b, 0x14, id.0 as u16);
    put16(&mut b, 0x1f, u.kind.0);
    // Ready (bit 0): finished; buildings under construction are not.
    let ready = !u.building || u.stage >= world.max_stage(u);
    b[0x25] = u8::from(ready) | u8::from(u.no_search_victim) << 1 | u8::from(u.stand_ground) << 4;
    b[0x26] = u8::from(u.burning) << 1;
    b[0x27] = if u.building { 0x10 } else { 0 };
    // Units inside a building are hidden and have Sdoxlo = 1.
    let hidden = u.inside_of.is_some();
    b[0x28] = u8::from(hidden);
    b[0x29] = if u.unlimited { 2 } else { 0 };
    b[0x2a] = u8::from(u.auto_kill) << 5;
    put16(&mut b, 0x58, if !u.living() { u.death.max(1) } else { u16::from(hidden) });
    b[0x5c] = u.stance;
    put16(&mut b, 0x71, st.serial(id) ^ if u.alive { 0 } else { 0x8000 });
    put16(&mut b, 0x78, u.life.clamp(0, 0xFFFF) as u16);
    put16(&mut b, 0x7a, u.max_life.clamp(0, 0xFFFF) as u16);
    // The AIs send their army to a transport that is docked (`DstX > 0`) within reach.
    let dst = match u.dock {
        Dock::At(p) => p,
        Dock::Unset if world.catalog.get(u.kind).transport => Pos::new(0, 0),
        _ => Pos::new(-1, -1),
    };
    put32(&mut b, 0x84, dst.x);
    put32(&mut b, 0x88, dst.y);
    b[0x95] = u.owner;
    b[0x9a] = st.unit_nmask(id, u.owner);
    b[0x9c] = u.carry_type.unwrap_or(0xFF);
    b[0x9d] = u.carried.clamp(0, 255) as u8;
    put16(&mut b, 0xf0, u.inside.len() as u16);
    put32(&mut b, 0xb0, u.pos.x);
    put32(&mut b, 0xb4, u.pos.y);
    b[0xe8] = u.ground_state;
    b[0xea] = u.dir;
    for (k, &o) in WRITTEN.iter().enumerate() {
        b[SHADOW + k] = b[o];
    }
    mem.write_bytes(a, &b)?;
    Ok(a)
}

/// Copies what the AI wrote since [`write_mirror`] into the world: `Life` and `MaxLife` (its
/// transports get 65000), the stance (`NewState`, `GroundState`), the carried load
/// (`RType`/`RAmount`, dropped by the AI before it sends peasants to fight),
/// `UnlimitedMotion`, `NoSearchVictim` (shooters that fall back) and `AutoKill` (its buildings,
/// from difficulty 1 on).
pub fn read_back(mem: &Memory, world: &mut acr_sim::World, index: u16) -> Result<()> {
    let mut b = [0u8; MIRROR_SIZE as usize];
    mem.read_bytes(mirror_addr(index), &mut b)?;
    let changed = |o: usize| WRITTEN.iter().position(|&w| w == o).is_some_and(|k| b[o] != b[SHADOW + k]);
    if !WRITTEN.iter().any(|&o| changed(o)) {
        return Ok(());
    }
    let get16 = |o: usize| i32::from(u16::from_le_bytes([b[o], b[o + 1]]));
    let Some(u) = world.units.get_mut(usize::from(index)).filter(|u| u.living()) else { return Ok(()) };
    if changed(0x78) || changed(0x79) {
        u.life = get16(0x78);
    }
    if changed(0x7a) || changed(0x7b) {
        u.max_life = get16(0x7a);
    }
    if changed(0x5c) {
        u.stance = b[0x5c];
    }
    if changed(0xe8) {
        u.ground_state = b[0xe8];
    }
    if (changed(0x9c) || changed(0x9d)) && b[0x9c] == 0xFF && b[0x9d] == 0 {
        u.carry_type = None;
        u.carried = 0;
    }
    if changed(0x29) && b[0x29] & 2 == 0 {
        u.unlimited = false;
    }
    if changed(0x25) {
        u.no_search_victim = b[0x25] & 2 != 0;
    }
    if changed(0x2a) {
        u.auto_kill = b[0x2a] & 0x20 != 0;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acr_formats::defs::UnitDef;
    use acr_sim::World;
    use acr_sim::catalog::{Catalog, ObjectType};
    use acr_sim::formation::Formations;
    use acr_sim::map::MapGrid;

    use super::*;
    use crate::state::ScriptSetup;
    use crate::texts::MissionTexts;

    fn setup() -> (Memory, ScriptState, World, EntityId) {
        let mut c = Catalog::new();
        let def =
            "NAME Shp\r\nUSERLC 0 G SHADOW 0 0\r\n#STAND 9 1 0 0\r\nTRANSPORT\r\nMEDIA WATER\r\nLIFE 500\r\n[END]\r\n";
        let ship = c.add(ObjectType::from_def("Shp(EN)", &UnitDef::parse(def.as_bytes())));
        let mut w = World::new(Arc::new(MapGrid::open(1)), Arc::new(c), Arc::new(Formations::default()));
        let id = w.spawn(ship, 1, Pos::from_pixels(2000, 2000), 0);
        (Memory::new(), ScriptState::new(ScriptSetup::default(), MissionTexts::default()), w, id)
    }

    /// The AIs keep a building slot as long as `GetOBJ` finds its object: a removed unit must be
    /// a dead object of another serial, not the zeros an unused slot starts with.
    #[test]
    fn a_removed_unit_frees_the_slot_that_names_it() {
        let (mut mem, st, mut w, id) = setup();
        let a = write_mirror(&mut mem, &st, &w, id).unwrap();
        let serial = mem.read_u16(a + 0x71).unwrap();
        assert_ne!(serial, 0, "a zeroed slot names no unit");
        assert_eq!((serial, mem.read_u16(a + 0x58).unwrap()), (st.serial(id), 0));
        w.units[id.0 as usize].alive = false;
        assert_eq!(write_mirror(&mut mem, &st, &w, id).unwrap(), a);
        let now = mem.read_u16(a + 0x71).unwrap();
        assert!(now != serial && now != 0, "serial {now}");
        assert_ne!(mem.read_u16(a + 0x58).unwrap(), 0, "dead (`Sdoxlo`)");
        assert_eq!(write_mirror(&mut mem, &st, &w, EntityId(1)).unwrap(), 0, "never used: NULL");
    }

    /// Only what the AI changed goes back; everything else keeps what the simulation did since.
    #[test]
    fn only_the_fields_an_ai_changed_are_copied_back() {
        let (mut mem, st, mut w, id) = setup();
        let i = id.0 as usize;
        let a = write_mirror(&mut mem, &st, &w, id).unwrap();
        mem.write_u8(a + 0x2a, 0x20).unwrap();
        w.units[i].life = 123;
        read_back(&mem, &mut w, id.0 as u16).unwrap();
        assert!(w.units[i].auto_kill);
        assert_eq!(w.units[i].life, 123, "the AI did not write `Life`");
        // Its transports get 65000 life.
        let a = write_mirror(&mut mem, &st, &w, id).unwrap();
        mem.write_bytes(a + 0x78, &65000u16.to_le_bytes()).unwrap();
        read_back(&mem, &mut w, id.0 as u16).unwrap();
        assert_eq!(w.units[i].life, 65000);
        assert!(w.units[i].auto_kill);
    }

    /// `DstX`: 0 for a ferry that never docked, −1 at sea, the landing point when docked.
    #[test]
    fn a_ferry_shows_where_it_is_docked() {
        let (mut mem, st, mut w, id) = setup();
        let mut dst = |w: &World| {
            let a = write_mirror(&mut mem, &st, w, id).unwrap();
            (mem.read_u32(a + 0x84).unwrap() as i32, mem.read_u32(a + 0x88).unwrap() as i32)
        };
        assert_eq!(dst(&w), (0, 0));
        w.units[id.0 as usize].dock = Dock::Away;
        assert_eq!(dst(&w), (-1, -1));
        w.units[id.0 as usize].dock = Dock::At(Pos::from_pixels(100, 200));
        assert_eq!(dst(&w), (1600, 3200));
    }
}

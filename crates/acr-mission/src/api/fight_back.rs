//! The functions Fight Back added to `dmcr.exe`. Its missions import them next to the 1.46
//! ones; the addresses are those of its `dmcr.exe` 1.50, all others in this module's
//! neighbours are of 1.46.

use acr_script::runtime::Result;
use acr_sim::combat::Placement;

use super::{Api, ApiFn, Call, Status};
use crate::events::MissionEvent;
use crate::state::Member;

const fn done(name: &'static str, original: u32, handler: super::Handler) -> ApiFn {
    ApiFn { name, original, status: Status::Done, handler }
}

pub const FUNCTIONS: &[ApiFn] = &[
    done("?ChangeDipDialog@@YAXPAD@Z", 0x5c9400, change_dip_dialog),
    done("GetTotalAmount2", 0x561b00, get_total_amount2),
    done("RefreshScreen", 0x566bfb, refresh_screen),
    done("RepairBuildingsBySel", 0x569b74, repair_buildings_by_sel),
    done("SelAutoKill", 0x565364, sel_auto_kill),
    done("SelectUnits1", 0x562dc7, select_units1),
    done("SetAIProperty", 0x5693ee, set_ai_property),
    done("SetScenarioVisionMode", 0x573813, set_scenario_vision_mode),
];

/// `void SelAutoKill(byte nation)`: the selected objects are destroyed instead of captured from
/// now on. No mission or AI of the game imports it.
fn sel_auto_kill(api: &mut Api, c: &mut Call) -> Result<u32> {
    let n = usize::from(api.assign(c.u8(0)?));
    if n >= 8 {
        api.st.error("SelAutoKill(Nat) : Invalid parameters");
        return Ok(0);
    }
    for m in &api.st.selection[n] {
        if let Some(u) = api.world.units.get_mut(usize::from(m.id)).filter(|u| u.alive) {
            u.auto_kill = true;
        }
    }
    Ok(0)
}

/// `void SelectUnits1(byte nation, GAMEOBJ* units, bool add)`: like `SelectUnits`, but only
/// the living members the given nation owns, and none twice.
fn select_units1(api: &mut Api, c: &mut Call) -> Result<u32> {
    let n = usize::from(api.assign(c.u8(0)?));
    let Some(g) = api.group_arg(c, 1, "SelectUnits(Nation,Units,Add)")? else { return Ok(0) };
    if n >= 8 {
        api.st.error("SelectUnits(Nation,Units,Add) : Invalid parameter <Nation>");
        return Ok(0);
    }
    if !c.bool(2)? {
        api.st.selection[n].clear();
    }
    let mut add: Vec<Member> = Vec::new();
    for &m in &api.st.groups[g].members {
        let Some(u) = api.member(m).filter(|u| usize::from(u.owner) == n) else { continue };
        let known = |s: &[Member]| s.iter().any(|k| u32::from(k.id) == u.id.0);
        if !known(&api.st.selection[n]) && !known(&add) {
            add.push(m);
        }
    }
    api.st.selection[n].extend(add);
    Ok(0)
}

/// `int GetTotalAmount2(GAMEOBJ* units, GAMEOBJ* type, byte nation)`: the group's living
/// members (also inside buildings) of one type and nation.
fn get_total_amount2(api: &mut Api, c: &mut Call) -> Result<u32> {
    const WHAT: &str = "GetTotalAmount(Units,UnitType,Nation)";
    let n = api.assign(c.u8(2)?);
    let Some(t) = api.type_arg(c, 1, WHAT)? else { return Ok(0) };
    let Some(g) = api.group_arg(c, 0, WHAT)? else { return Ok(0) };
    let members = &api.st.groups[g].members;
    Ok(members.iter().filter_map(|&m| api.member_h(m)).filter(|u| u.owner == n && u.kind == t).count() as u32)
}

/// `void SetAIProperty(byte nation, int property, bool on)`: switches of the computer player
/// (`City+0xeb56`), properties 0x1001..=0x1007, all on at the start.
fn set_ai_property(api: &mut Api, c: &mut Call) -> Result<u32> {
    let (n, property, on) = (usize::from(c.u8(0)?), c.i32(1)? - 0x1001, c.bool(2)?);
    if let (Some(city), 0..=6) = (api.world.desant.cities.get_mut(n), property) {
        city.properties = city.properties & !(1 << property) | u8::from(on) << property;
    }
    Ok(0)
}

/// `void SetScenarioVisionMode(bool shared)`: the player also sees what his allies see
/// (0x517440; a mission without it shows only what his own objects see).
fn set_scenario_vision_mode(api: &mut Api, c: &mut Call) -> Result<u32> {
    api.st.allied_vision = c.bool(0)?;
    Ok(0)
}

/// `void RefreshScreen()`: redraws the screen at once. ACR draws every frame.
fn refresh_screen(_: &mut Api, _: &mut Call) -> Result<u32> {
    Ok(0)
}

/// `void RepairBuildingsBySel(byte nation, GAMEOBJ* buildings)`: the nation's selected units
/// repair the group's buildings one after the other (0x4e0ccb).
fn repair_buildings_by_sel(api: &mut Api, c: &mut Call) -> Result<u32> {
    let n = c.u8(0)?;
    if n > 7 {
        return Ok(0);
    }
    let Some(g) = api.group_arg(c, 1, "RepairBuildingsBySel(Nation,Units)")? else { return Ok(0) };
    let buildings: Vec<usize> =
        api.members_h(g).into_iter().map(|id| id.0 as usize).filter(|&b| api.world.units[b].building).collect();
    let workers = api.selected(n);
    for (k, &b) in buildings.iter().enumerate() {
        for i in workers.iter().map(|id| id.0 as usize) {
            let builds = matches!(api.world.units[i].orders.last(), Some(acr_sim::world::Order::Build { .. }));
            let place = match (k, builds) {
                (0, _) => Placement::Replace,
                (_, true) => Placement::Append,
                (_, false) => Placement::Front,
            };
            acr_sim::construction::build_obj_ex(api.world, i, b, acr_sim::motion::PLAYER_PRIO, place);
        }
    }
    Ok(0)
}

/// `void ChangeDipDialog(char* command)`: shows a browser command in the diplomacy panel like
/// `ActivateDipDialog`, without pausing the original's game (ACR's panel never does).
fn change_dip_dialog(api: &mut Api, c: &mut Call) -> Result<u32> {
    let command = c.bytes(0)?;
    api.events.push(MissionEvent::Diplomacy { command });
    Ok(0)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acr_formats::defs::UnitDef;
    use acr_script::heap::Heap;
    use acr_script::memory::Memory;
    use acr_script::runtime::HostCall;
    use acr_script::x86::Cpu;
    use acr_sim::catalog::{Catalog, ObjectType};
    use acr_sim::formation::Formations;
    use acr_sim::map::MapGrid;
    use acr_sim::world::Order;
    use acr_sim::{Pos, World};

    use super::super::call::magic;
    use super::super::{Api, Call, Caller, function};
    use crate::state::{Group, Member, ScriptSetup, ScriptState};
    use crate::texts::MissionTexts;

    const STACK: u32 = 0x1_8000;
    /// Handles in guest memory: group 0, unit types 0 and 1.
    const GROUP: u32 = 0x1_c000;
    const TYPES: [u32; 2] = [0x1_c008, 0x1_c010];

    /// Two workers of nation 0, one of nation 1 and two damaged houses of nation 0; group 0
    /// holds `members` of them.
    fn game(members: &[usize]) -> (World, ScriptState) {
        let def = |name: &str, extra: &str| {
            UnitDef::parse(
                format!(
                    "NAME {name}\r\nUSERLC 0 G SHADOW 0 0\r\n#STAND 9 1 0 0\r\n@MOTION_L 9 0 0 9\r\n\
                     @MOTION_R 9 0 10 19\r\n#WORK 9 1 0 0\r\nLIFE 100\r\nGEOMETRY 1 10 40\r\n{extra}[END]\r\n"
                )
                .as_bytes(),
            )
        };
        let mut c = Catalog::new();
        let worker = c.add(ObjectType::from_def("Pea(EN)", &def("Pea", "")));
        let house = c.add(ObjectType::from_def("House(EN)", &def("House", "BUILDING\r\nBUILDPOINTS 2 -4 0 4 0\r\n")));
        let mut world = World::new(Arc::new(MapGrid::open(1)), Arc::new(c), Arc::new(Formations::default()));
        for (kind, owner, x) in
            [(worker, 0, 1000), (worker, 0, 1040), (worker, 1, 1080), (house, 0, 1400), (house, 0, 1800)]
        {
            world.spawn(kind, owner, Pos::from_pixels(x, 1000), 0);
        }
        for b in &mut world.units[3..5] {
            (b.max_life, b.life) = (100, 50);
        }
        let mut st = ScriptState::new(ScriptSetup::default(), MissionTexts::default());
        let members = members.iter().map(|&i| member(&world, &st, i)).collect();
        st.groups.push(Group { members, ..Group::default() });
        (world, st)
    }

    fn member(world: &World, st: &ScriptState, i: usize) -> Member {
        let id = world.units[i].id;
        Member { id: id.0 as u16, serial: st.serial(id) }
    }

    fn call(name: &str, args: &[u32], world: &mut World, st: &mut ScriptState) -> u32 {
        let mut mem = Memory::new();
        mem.map(0x1_0000, 0x1_0000);
        for (at, index, kind) in
            [(GROUP, 0, magic::GROUP), (TYPES[0], 0, magic::UNIT_TYPE), (TYPES[1], 1, magic::UNIT_TYPE)]
        {
            mem.write_u16(at, index).expect("index");
            mem.write_u32(at + 4, kind).expect("magic");
        }
        for (i, &a) in args.iter().enumerate() {
            mem.write_u32(STACK + 4 + 4 * i as u32, a).expect("stack");
        }
        let mut cpu = Cpu::new();
        cpu.regs[usize::from(acr_script::x86::decode::reg::ESP)] = STACK;
        let mut heap = Heap::new(0x2_0000, 0x3_0000);
        let mut raw = HostCall { dll: "test", name, cpu: &mut cpu, mem: &mut mem, heap: &mut heap, memo: &mut 0 };
        let (mut commands, mut events) = (Vec::new(), Vec::new());
        let mut api =
            Api { st, world, commands: &mut commands, events: &mut events, caller: Caller::Mission, vm: 0, dip: None };
        (function(name).expect("known").handler)(&mut api, &mut Call { raw: &mut raw }).expect("call")
    }

    fn selection(st: &ScriptState, n: usize) -> Vec<u16> {
        st.selection[n].iter().map(|m| m.id).collect()
    }

    #[test]
    fn select_units1_takes_the_nations_members_once() {
        let (mut w, mut st) = game(&[2, 0, 1]);
        call("SelectUnits1", &[0, GROUP, 0], &mut w, &mut st);
        assert_eq!(selection(&st, 0), [0, 1], "nation 1's worker stays out");
        call("SelectUnits1", &[0, GROUP, 1], &mut w, &mut st);
        assert_eq!(selection(&st, 0), [0, 1], "added again: nobody twice");
        call("SelectUnits1", &[1, GROUP, 0], &mut w, &mut st);
        assert_eq!((selection(&st, 0), selection(&st, 1)), (vec![0, 1], vec![2]));
    }

    #[test]
    fn get_total_amount2_counts_type_and_nation() {
        let (mut w, mut st) = game(&[0, 1, 2, 3]);
        let mut count = |t: usize, n: u32| call("GetTotalAmount2", &[GROUP, TYPES[t], n], &mut w, &mut st);
        assert_eq!([count(0, 0), count(0, 1), count(1, 0), count(1, 1)], [2, 1, 1, 0]);
    }

    #[test]
    fn repair_buildings_by_sel_queues_the_buildings() {
        let (mut w, mut st) = game(&[3, 4]);
        st.selection[0] = vec![member(&w, &st, 0)];
        call("RepairBuildingsBySel", &[0, GROUP], &mut w, &mut st);
        let targets: Vec<u32> = w.units[0]
            .orders
            .iter()
            .rev()
            .filter_map(|o| if let Order::Build { target, .. } = o { Some(target.0) } else { None })
            .collect();
        assert_eq!(targets, [3, 4], "the first building now, the second one after it");
        assert!(w.units[1].orders.is_empty(), "not selected");
    }

    #[test]
    fn sel_auto_kill_marks_the_selection() {
        let (mut w, mut st) = game(&[3, 4]);
        st.selection[0] = vec![member(&w, &st, 3)];
        call("SelAutoKill", &[0], &mut w, &mut st);
        assert_eq!([w.units[3].auto_kill, w.units[4].auto_kill], [true, false]);
    }

    #[test]
    fn switches_are_remembered() {
        let (mut w, mut st) = game(&[]);
        call("SetAIProperty", &[2, 0x1002, 0], &mut w, &mut st);
        assert_eq!(w.desant.cities[2].properties, 0b1111_1101);
        call("SetAIProperty", &[2, 0x1002, 1], &mut w, &mut st);
        call("SetAIProperty", &[2, 0x1008, 0], &mut w, &mut st);
        assert_eq!(w.desant.cities[2].properties, 0xFF, "0x1008 is no property");
        call("SetScenarioVisionMode", &[1], &mut w, &mut st);
        assert!(st.allied_vision);
    }
}

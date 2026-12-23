//! Ships on a synthetic map with a lake west of x = 2000 px: a ship sails, a ferry docks at
//! the shore, a soldier boards it, the ferry crosses and lets him off.

use std::sync::Arc;

use acr_formats::defs::UnitDef;
use acr_formats::defs::nres::weapon_kinds;
use acr_sim::catalog::{Catalog, ObjectType};
use acr_sim::formation::Formations;
use acr_sim::map::MapGrid;
use acr_sim::ship::Dock;
use acr_sim::{Command, Pos, World};

const FERRY: &str = "NAME Par\r\nUSERLC 0 G SHADOW 0 0\r\n#STAND 65 1 0 0\r\n#MOTION_L 65 1 0 0\r\nLIFE 1000\r\n\
    GEOMETRY 1 100 16\r\nMEDIA WATER\r\nMOTIONSTYLE SHEEPS\r\nTRANSPORT 250\r\nMATHERIAL 1 WOOD\r\n[END]\r\n";
const SOLDIER: &str = "NAME Sol\r\nUSERLC 0 G SHADOW 0 0\r\n#STAND 9 1 0 0\r\n@MOTION_L 9 0 0 9\r\n\
    @MOTION_R 9 0 10 19\r\nLIFE 100\r\nGEOMETRY 1 10 40\r\nMATHERIAL 1 BODY\r\n[END]\r\n";

/// Water west of `shore` px (land locked there), land east of it.
fn lake(shore: i32) -> MapGrid {
    let mut g = MapGrid::open(1);
    let side = g.land.width;
    let c = shore >> 4;
    g.water.clr_rect(1, 1, c - 1, side - 2);
    g.land.set_rect(0, 0, c, side);
    g
}

#[test]
fn a_ship_accelerates_and_sails_to_its_target() {
    let mut c = Catalog::new();
    let par = c.add(ObjectType::from_def("Par(EN)", &UnitDef::parse(FERRY.as_bytes())));
    let mut w = World::new(Arc::new(lake(2000)), Arc::new(c), Arc::new(Formations::default()));
    let s = w.spawn(par, 0, Pos::from_pixels(500, 2000), 0);
    w.step(&[Command::Move { player: 0, units: vec![s], x: 1500, y: 2000 }]);
    let mut speeds = Vec::new();
    for _ in 0..700 {
        w.step(&[]);
        speeds.push(w.units[s.0 as usize].speed);
    }
    // +6 per tick (counting the tick of the order) up to 2·step = 32 (1/16 px per tick),
    // overshooting once.
    assert_eq!(&speeds[..6], &[12, 18, 24, 30, 36, 32]);
    let (x, _) = w.units[s.0 as usize].pos.pixels();
    assert!((x - 1500).abs() < 40, "arrived: x {x}");
}

#[test]
fn a_ferry_docks_takes_a_soldier_across_and_lets_him_off() {
    let mut c = Catalog::new();
    let par = c.add(ObjectType::from_def("Par(EN)", &UnitDef::parse(FERRY.as_bytes())));
    let sol = c.add(ObjectType::from_def("Sol(EN)", &UnitDef::parse(SOLDIER.as_bytes())));
    let mut w = World::new(Arc::new(lake(2000)), Arc::new(c), Arc::new(Formations::default()));
    let f = w.spawn(par, 0, Pos::from_pixels(1200, 2000), 0);
    let s = w.spawn(sol, 0, Pos::from_pixels(2400, 2000), 128);
    // A move onto the land: the ferry docks at the shore.
    w.step(&[Command::Move { player: 0, units: vec![f], x: 2150, y: 2000 }]);
    for _ in 0..1200 {
        w.step(&[]);
        if matches!(w.units[f.0 as usize].dock, Dock::At(_)) {
            break;
        }
    }
    let Dock::At(p) = w.units[f.0 as usize].dock else { panic!("not docked: {:?}", w.units[f.0 as usize].orders) };
    assert!(p.pixels().0 > 2000, "the landing point is on land: {:?}", p.pixels());
    w.step(&[Command::Board { player: 0, units: vec![s], transport: f }]);
    for _ in 0..800 {
        w.step(&[]);
        if w.units[s.0 as usize].inside_of.is_some() {
            break;
        }
    }
    assert_eq!(w.units[s.0 as usize].inside_of, Some(f), "aboard");
    // Along the shore and unload.
    w.step(&[Command::Move { player: 0, units: vec![f], x: 2150, y: 3200 }]);
    for _ in 0..2000 {
        w.step(&[]);
        if matches!(w.units[f.0 as usize].dock, Dock::At(_)) && w.units[f.0 as usize].orders.is_empty() {
            break;
        }
    }
    assert!(matches!(w.units[f.0 as usize].dock, Dock::At(_)), "docked again");
    w.step(&[Command::Unload { player: 0, transport: f }]);
    for _ in 0..600 {
        w.step(&[]);
    }
    let u = &w.units[s.0 as usize];
    assert!(u.inside_of.is_none() && !u.unlimited, "off and on foot: {:?}", u.orders);
    let (x, y) = u.pos.pixels();
    assert!(x > 2000 && y > 2800, "on the far shore: ({x}, {y})");
}

/// `GoToTransportLink` (0x54dbb0) compares with `<` as the engine does (`Norma < STOPDISTANCE`
/// to the landing point, `< STOPDISTANCE + 512` to the transport): a soldier standing exactly
/// 16 px from the landing point walks to its cell first and still boards.
#[test]
fn a_soldier_exactly_stop_distance_from_the_landing_point_boards() {
    let mut c = Catalog::new();
    let par = c.add(ObjectType::from_def("Par(EN)", &UnitDef::parse(FERRY.as_bytes())));
    let sol = c.add(ObjectType::from_def("Sol(EN)", &UnitDef::parse(SOLDIER.as_bytes())));
    let mut w = World::new(Arc::new(lake(2000)), Arc::new(c), Arc::new(Formations::default()));
    let f = w.spawn(par, 0, Pos::from_pixels(1200, 2000), 0);
    w.step(&[Command::Move { player: 0, units: vec![f], x: 2150, y: 2000 }]);
    for _ in 0..1200 {
        w.step(&[]);
        if matches!(w.units[f.0 as usize].dock, Dock::At(_)) {
            break;
        }
    }
    let Dock::At(p) = w.units[f.0 as usize].dock else { panic!("not docked") };
    let s = w.spawn(sol, 0, Pos::new(p.x + 256, p.y), 128);
    let stop = w.catalog.get(w.units[s.0 as usize].kind).stop_distance;
    assert_eq!(stop, 256);
    w.step(&[Command::Board { player: 0, units: vec![s], transport: f }]);
    for _ in 0..400 {
        w.step(&[]);
        if w.units[s.0 as usize].inside_of.is_some() {
            break;
        }
    }
    assert_eq!(w.units[s.0 as usize].inside_of, Some(f), "aboard: {:?}", w.units[s.0 as usize].orders);
}

const FISHER: &str = "NAME Fis\r\nUSERLC 0 G SHADOW 0 0\r\n#STAND 65 1 0 0\r\n#MOTION_L 65 1 0 0\r\nLIFE 100\r\n\
    GEOMETRY 1 100 16\r\nMEDIA WATER\r\nMOTIONSTYLE SHEEPS\r\nUSAGE FISHER\r\nFISHING 20 100\r\nMATHERIAL 1 WOOD\r\n[END]\r\n";

/// `FishingLink` (0x54eb3f): a fishing boat with a ship (of any nation) within the rings of
/// `GetShipDanger` leaves its fishing for the spot 256 px away with the least danger, away
/// from the ship; with only fishing boats around it fishes on.
#[test]
fn a_fishing_boat_flees_from_a_ship() {
    use acr_sim::world::Order;
    let mut c = Catalog::new();
    let fis = c.add(ObjectType::from_def("Fis(EN)", &UnitDef::parse(FISHER.as_bytes())));
    let par = c.add(ObjectType::from_def("Par(EN)", &UnitDef::parse(FERRY.as_bytes())));
    let mut w = World::new(Arc::new(lake(2000)), Arc::new(c), Arc::new(Formations::default()));
    let b = w.spawn(fis, 0, Pos::from_pixels(1000, 2000), 0);
    let other = w.spawn(fis, 1, Pos::from_pixels(1150, 2000), 0);
    for _ in 0..60 {
        w.step(&[]);
    }
    assert_eq!(w.units[b.0 as usize].orders.last(), Some(&Order::Fishing), "fishes beside another fishing boat");
    assert_eq!(acr_sim::ship::ship_danger(&w, 1000, 2000, 5), 0);
    w.units[other.0 as usize].life = 0;
    w.spawn(par, 1, Pos::from_pixels(1150, 2000), 0);
    w.step(&[]);
    w.step(&[]);
    let u = &w.units[b.0 as usize];
    assert!(acr_sim::ship::ship_danger(&w, 1000, 2000, 5) > 0);
    assert!(!u.orders.contains(&Order::Fishing), "{:?}", u.orders);
    assert!(matches!(u.orders.last(), Some(Order::SendTo { .. })), "{:?}", u.orders);
    // 256 px west (and south) of where it fished, away from the ship.
    let d = u.dest.expect("sails off").pixels();
    assert!(1150 - d.0 >= 256 + 120, "flees west: {d:?}");
}

const CANOE: &str = "NAME Kan\r\nUSERLC 0 G SHADOW 0 0\r\nMEDIA WATER\r\nMOTIONSTYLE NEWSHEEPS\r\n#STAND 65 1 1 0\r\n\
    #PSTAND 9 1 2 0\r\n@MOTION_L 9 0 0 31\r\n@MOTION_R 9 0 0 31\r\n@ATTACK 9 0 0 59\r\n@PATTACK 9 0 0 10\r\n\
    @UATTACK 9 0 10 0\r\nSETACTIVEPOINT2 #ATTACK 31 103 123 84 123 66 119 54 112 50 105 50 90 62 82 76 77 95 72 \
    103 123 84 123 66 119 54 112 50 105 50 90 62 82 76 77 95 72\r\nGEOMETRY 1 35 40\r\nDAMAGE 0 199\r\nLIFE 1500\r\n\
    MATHERIAL 1 BODY\r\nWEAPON 0 ARROW\r\nWEAPONKIND 0 STRELA\r\nATTACK_ANGLES 0 -255 255\r\n\
    ATTACK_RADIUS 0 100 850\r\nDET_RADIUS 0 0 7000\r\nADD_ATTACK_RADIUS 0 32\r\nATTACK_PAUSE 0 10\r\n\
    SEARCH_ENEMY_RADIUS 850\r\nZPOINTS 1 1\r\nCANKILL 2 BODY WOOD\r\nSTANDGROUND\r\n[END]\r\n";

/// Canoes and boats (`NEWSHEEPS`) sail into range and shoot (0x521e25, 0x5259c0, 0x525c50):
/// they keep their course until then and strike with the stance of the attack, not that of the
/// body.
#[test]
fn a_canoe_sails_into_range_and_shoots() {
    let mut c = Catalog::new();
    let par = c.add(ObjectType::from_def("Par(EN)", &UnitDef::parse(FERRY.as_bytes())));
    let kan = c.add(ObjectType::from_def("Kan(EN)", &UnitDef::parse(CANOE.as_bytes())));
    c.set_weapon_kinds(&weapon_kinds(b"[WEAPONS]\r\nSTRELA 12 18 HRB\r\n[UNITKINDS]\r\n"));
    let mut w = World::new(Arc::new(lake(2600)), Arc::new(c), Arc::new(Formations::default()));
    let k = w.spawn(kan, 0, Pos::from_pixels(400, 2000), 64);
    let f = w.spawn(par, 1, Pos::from_pixels(2200, 2000), 0);
    w.step(&[Command::Attack { player: 0, units: vec![k], target: f }]);
    let shot = |w: &World| w.units[k.0 as usize].max_delay != 0;
    for _ in 0..600 {
        w.step(&[]);
        if shot(&w) {
            break;
        }
    }
    let (kan, ferry) = (&w.units[k.0 as usize], &w.units[f.0 as usize]);
    assert!(shot(&w), "no shot from {:?}, orders {:?}", kan.pos.pixels(), kan.orders);
    let d = ferry.pos.pixels().0 - kan.pos.pixels().0;
    assert!((100..=950).contains(&d), "from its range: {d} px");
}

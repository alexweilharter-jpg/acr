//! The computer players' warships and what they know about a sea map without areas (ACR's
//! random maps): `docs/simulation.md`, "Fleets of the computer players".

use std::sync::Arc;

use acr_formats::defs::UnitDef;
use acr_formats::defs::nres::weapon_kinds;
use acr_formats::m3d::Grid;
use acr_sim::catalog::{Catalog, ObjectType, TypeId};
use acr_sim::formation::{BOrder, Formations};
use acr_sim::map::MapGrid;
use acr_sim::world::{EntityId, World};
use acr_sim::{Pos, fleet};

const SHIP: &str = "NAME Shp\r\nUSERLC 0 G SHADOW 0 0\r\nMEDIA WATER\r\nMOTIONSTYLE NEWSHEEPS\r\n#STAND 65 1 1 0\r\n\
    #PSTAND 9 1 2 0\r\n@MOTION_L 9 0 0 31\r\n@MOTION_R 9 0 0 31\r\n@ATTACK 9 0 0 59\r\n@PATTACK 9 0 0 10\r\n\
    @UATTACK 9 0 10 0\r\nSETACTIVEPOINT2 #ATTACK 31 103 123 84 123 66 119 54 112 50 105 50 90 62 82 76 77 95 72 \
    103 123 84 123 66 119 54 112 50 105 50 90 62 82 76 77 95 72\r\nGEOMETRY 1 35 40\r\nDAMAGE 0 199\r\nLIFE 1500\r\n\
    MATHERIAL 1 BODY\r\nWEAPON 0 STRELA\r\nWEAPONKIND 0 STRELA\r\nATTACK_ANGLES 0 -255 255\r\n\
    ATTACK_RADIUS 0 100 850\r\nDET_RADIUS 0 0 7000\r\nADD_ATTACK_RADIUS 0 32\r\nATTACK_PAUSE 0 10\r\n\
    SEARCH_ENEMY_RADIUS 850\r\nZPOINTS 1 1\r\nCANKILL 2 BODY WOOD\r\nUSAGE FREGAT\r\n[END]\r\n";
const PORT: &str = "NAME Por\r\nBUILDING\r\nLIFE 5000\r\nLOCATION 0 0 64 64\r\nBUILDSTAGES 10\r\nPORT #POINT 14 40\r\nUSAGE PORT\r\n\
    LOCKPOINTS 4 0 0 1 0 0 1 1 1\r\n3DBARS 1 0 0 100 100 90\r\nMATHERIAL 1 BUILDING\r\n[END]\r\n";

/// Land west of 2000 px and east of 6000 px, water between; the map brings no areas. Nation 1
/// is a computer player.
fn setup() -> (World, TypeId, TypeId) {
    let mut g = MapGrid::open(1);
    let side = g.land.width;
    let (a, b) = (2000 >> 4, 6000 >> 4);
    g.water.clr_rect(a, 1, b - a, side - 2);
    g.land.set_rect(a, 0, b - a, side);
    // Depth per 32 px, over 128 is water.
    let n = side as usize / 2 + 1;
    let depth = |x: usize| if (2000 / 32..6000 / 32).contains(&x) { 200 } else { 0 };
    g.water_depth = Some(Grid { width: n, height: n, cells: (0..n * n).map(|i| depth(i % n)).collect() });
    let mut c = Catalog::new();
    let ship = c.add(ObjectType::from_def("Shp(EN)", &UnitDef::parse(SHIP.as_bytes())));
    let port = c.add(ObjectType::from_def("Por(EN)", &UnitDef::parse(PORT.as_bytes())));
    c.set_weapon_kinds(&weapon_kinds(b"[WEAPONS]\r\nSTRELA 12 18 HRB\r\n[UNITKINDS]\r\n"));
    let mut w = World::new(Arc::new(g), Arc::new(c), Arc::new(Formations::default()));
    w.ai[1] = true;
    let (land, water) = w.add_missing_areas();
    assert!(land.is_some() && water.is_some());
    (w, ship, port)
}

/// The sizes of the living fleets of nation 1.
fn fleets(w: &World) -> Vec<usize> {
    let fleet =
        |b: &&acr_sim::formation::Brigade| b.alive && b.owner == 1 && matches!(b.orders.last(), Some(BOrder::Fleet(_)));
    w.brigades.iter().filter(fleet).map(|b| b.members.len()).collect()
}

fn at(w: &World, id: EntityId) -> (i32, i32) {
    w.units[id.0 as usize].pos.pixels()
}

#[test]
fn a_map_without_areas_gets_its_islands_too() {
    let (mut w, _, port) = setup();
    assert_eq!(w.desant.n_islands, 2, "west and east");
    assert!(w.desant.places.iter().any(|p| p.island.is_some()), "places to land");
    // A second call changes nothing.
    assert_eq!(w.add_missing_areas(), (None, None));
    w.spawn(port, 0, Pos::from_pixels(1500, 3000), 0);
    w.spawn(port, 1, Pos::from_pixels(6500, 3000), 0);
    for _ in 0..1100 {
        w.step(&[]);
    }
    let island = |k: usize| w.desant.cities[k].my_island;
    assert!(island(0) != 0xFF && island(1) != 0xFF && island(0) != island(1), "{} {}", island(0), island(1));
}

#[test]
fn warships_near_each_other_form_one_fleet_and_cruise() {
    let (mut w, ship, port) = setup();
    assert!(fleet::is_warship(w.catalog.get(ship)) && !fleet::is_warship(w.catalog.get(port)));
    let a = w.spawn(ship, 1, Pos::from_pixels(3500, 3000), 64);
    let b = w.spawn(ship, 1, Pos::from_pixels(3900, 3000), 64);
    // Another nation's ship is none of its business, a player's own ships get no fleet.
    w.spawn(ship, 0, Pos::from_pixels(2300, 7000), 64);
    assert_eq!(fleets(&w), [1, 1], "each ship starts as a fleet of its own");
    let start = at(&w, a);
    for _ in 0..200 {
        w.step(&[]);
    }
    assert_eq!(fleets(&w), [2]);
    for _ in 0..1500 {
        w.step(&[]);
    }
    let (p, q) = (at(&w, a), at(&w, b));
    assert!((p.0 - start.0).abs() + (p.1 - start.1).abs() > 300, "under way: {p:?}");
    assert!((p.0 - q.0).abs() + (p.1 - q.1).abs() < 1500, "together: {p:?} {q:?}");
}

#[test]
fn a_fleet_finds_and_fights_enemy_ships() {
    let (mut w, ship, _) = setup();
    let own: Vec<EntityId> = (0..3).map(|i| w.spawn(ship, 1, Pos::from_pixels(3000 + 400 * i, 1500), 64)).collect();
    let enemy = w.spawn(ship, 0, Pos::from_pixels(4000, 5500), 64);
    // The enemy does not shoot first.
    w.units[enemy.0 as usize].no_search_victim = true;
    let shot = |w: &World| own.iter().any(|id| w.units[id.0 as usize].max_delay != 0);
    for _ in 0..6000 {
        w.step(&[]);
        if shot(&w) {
            return;
        }
    }
    panic!("no shot; the ships are at {:?}", own.iter().map(|&id| at(&w, id)).collect::<Vec<_>>());
}

#[test]
fn the_port_farthest_from_the_enemy_builds_the_fishing_boats() {
    let (mut w, _, port) = setup();
    w.spawn(port, 0, Pos::from_pixels(1500, 3000), 0);
    let near = w.spawn(port, 1, Pos::from_pixels(6300, 7000), 0);
    let far = w.spawn(port, 1, Pos::from_pixels(12000, 7000), 0);
    // The nations' islands are looked up every 1024 ticks, the ports after that.
    for _ in 0..2100 {
        w.step(&[]);
    }
    assert_eq!(w.desant.cities[1].fishing_port, Some(far), "not {near:?}");
    assert_eq!(acr_sim::desant::ports(&w, 1).count(), 2);
}

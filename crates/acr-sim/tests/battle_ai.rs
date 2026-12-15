//! ACR's battle AI (`battle_ai.rs`): idle soldiers of a computer player take on enemies near
//! them, every unit is looked at once in 8 ticks, and nations without the flag are left alone.

use std::sync::Arc;

use acr_formats::defs::UnitDef;
use acr_sim::catalog::{Catalog, ObjectType};
use acr_sim::formation::Formations;
use acr_sim::map::MapGrid;
use acr_sim::world::Order;
use acr_sim::{Pos, World};

const PIKEMAN: &str = "NAME Pik\r\nUSERLC 0 G SHADOW 0 0\r\n#STAND 9 1 0 0\r\n@MOTION_L 9 0 0 9\r\n\
    @MOTION_R 9 0 10 19\r\n@PATTACK 9 0 0 35\r\n@UATTACK 9 0 35 0\r\n@ATTACK 9 0 0 20\r\n\
    @DEATH 9 0 0 39\r\n#DEATHLIE1 9 1 0 39\r\nLIFE 100\r\nGEOMETRY 1 10 40\r\nDAMAGE 0 10\r\n\
    ATTACK_RADIUS 0 40 100\r\nATTACK_PAUSE 0 1\r\nDET_RADIUS 0 0 7000\r\nMATHERIAL 1 BODY\r\nCANKILL 1 BODY\r\n\
    WEAPONKIND 0 PIKA\r\nUNITRADIUS 8\r\n[END]\r\n";

fn world() -> (World, acr_sim::TypeId) {
    let mut c = Catalog::new();
    let pik = c.add(ObjectType::from_def("Pik(EN)", &UnitDef::parse(PIKEMAN.as_bytes())));
    let w = World::new(Arc::new(MapGrid::open(1)), Arc::new(c), Arc::new(Formations::default()));
    (w, pik)
}

fn attacks(w: &World, id: acr_sim::world::EntityId) -> bool {
    matches!(w.units[id.0 as usize].orders.last(), Some(Order::Attack { .. }))
}

#[test]
fn idle_soldiers_of_a_computer_player_engage() {
    let (mut w, pik) = world();
    w.battle_ai = 1 << 1;
    // Several of the AI's soldiers, so that every eighth-of-the-units phase has one.
    let ai: Vec<_> = (0..8).map(|k| w.spawn(pik, 1, Pos::from_pixels(2000 + 20 * k, 2000), 0)).collect();
    let enemy = w.spawn(pik, 0, Pos::from_pixels(2500, 2000), 0);
    for _ in 0..8 {
        w.step(&[]);
    }
    assert!(ai.iter().all(|&id| attacks(&w, id)), "all eight took the enemy on within 8 ticks");
    let _ = enemy;
}

#[test]
fn nations_without_the_flag_are_left_alone() {
    let (mut w, pik) = world();
    w.battle_ai = 0;
    let ai = w.spawn(pik, 1, Pos::from_pixels(2000, 2000), 0);
    w.spawn(pik, 0, Pos::from_pixels(2500, 2000), 0);
    for _ in 0..8 {
        w.step(&[]);
    }
    assert!(!attacks(&w, ai));
}

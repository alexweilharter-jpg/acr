//! The standard end of a game without a mission script (`acr_sim::victory`).

use std::sync::Arc;

use acr_formats::defs::UnitDef;
use acr_sim::catalog::{Catalog, ObjectType, TypeId};
use acr_sim::formation::Formations;
use acr_sim::map::MapGrid;
use acr_sim::victory::{REMNANT, Rule, verdict};
use acr_sim::{EntityId, Pos, World};

struct Kinds {
    soldier: TypeId,
    peasant: TypeId,
    centre: TypeId,
    ship: TypeId,
}

fn world() -> (World, Kinds) {
    let mut c = Catalog::new();
    let mut add = |name: &str, text: &str| {
        let text = format!("NAME {name}\r\nLIFE 10\r\nGEOMETRY 1 10 40\r\n{text}[END]\r\n");
        c.add(ObjectType::from_def(&format!("{name}(EN)"), &UnitDef::parse(text.as_bytes())))
    };
    let kinds = Kinds {
        soldier: add("Soldier", ""),
        peasant: add("Peasant", "USAGE PEASANT\r\n"),
        centre: add("Centre", "BUILDING\r\nUSAGE CENTER\r\n"),
        ship: add("Ship", "MOTIONSTYLE SHEEPS\r\n"),
    };
    (World::new(Arc::new(MapGrid::open(1)), Arc::new(c), Arc::new(Formations::default())), kinds)
}

fn put(w: &mut World, kind: TypeId, owner: u8, n: usize) -> Vec<EntityId> {
    let row = w.units.len() as i32;
    (0..n as i32).map(|i| w.spawn(kind, owner, Pos::from_pixels(500 + 64 * i, 500 + 64 * row), 0)).collect()
}

#[test]
fn a_side_is_gone_with_its_last_peasant_and_fewer_than_ten_soldiers() {
    let (mut w, k) = world();
    put(&mut w, k.soldier, 0, 20);
    let peasant = put(&mut w, k.peasant, 1, 1);
    let soldiers = put(&mut w, k.soldier, 1, REMNANT);
    assert_eq!(verdict(&w, 0, Rule::Land), None);
    w.remove(peasant[0]);
    assert_eq!(verdict(&w, 0, Rule::Land), None, "ten soldiers fight on");
    w.remove(soldiers[0]);
    assert_eq!(verdict(&w, 0, Rule::Land), Some(true), "nine without a peasant are beaten");
    assert_eq!(verdict(&w, 1, Rule::Land), Some(false), "and have lost");
}

#[test]
fn a_town_centre_keeps_a_few_soldiers_in_the_game_but_not_none() {
    let (mut w, k) = world();
    put(&mut w, k.soldier, 0, 20);
    put(&mut w, k.centre, 1, 1);
    let last = put(&mut w, k.soldier, 1, 1);
    assert_eq!(verdict(&w, 0, Rule::Land), None);
    w.remove(last[0]);
    assert_eq!(verdict(&w, 0, Rule::Land), Some(true), "buildings alone do not count");
}

#[test]
fn ships_and_animals_do_not_count() {
    let (mut w, k) = world();
    put(&mut w, k.peasant, 0, 1);
    let ships = put(&mut w, k.ship, 1, 12);
    put(&mut w, k.soldier, 7, 30);
    assert_eq!(verdict(&w, 0, Rule::Land), Some(true));
    // The sea battle map has only ships: the last one counts.
    ships[1..].iter().for_each(|&s| w.remove(s));
    assert_eq!(verdict(&w, 0, Rule::Sea), None);
    w.remove(ships[0]);
    assert_eq!(verdict(&w, 0, Rule::Sea), Some(true));
}

#[test]
fn allies_are_no_enemies_and_do_not_replace_the_player() {
    let (mut w, k) = world();
    let own = put(&mut w, k.peasant, 0, 1);
    put(&mut w, k.soldier, 1, 20);
    let enemy = put(&mut w, k.peasant, 2, 1);
    w.set_alliances([0b011, 0b011, 0b100, 8, 16, 32, 64, 128]);
    assert_eq!(verdict(&w, 0, Rule::Land), None);
    w.remove(enemy[0]);
    assert_eq!(verdict(&w, 0, Rule::Land), Some(true), "the ally's soldiers are not in the way");
    put(&mut w, k.peasant, 2, 1);
    w.remove(own[0]);
    assert_eq!(verdict(&w, 0, Rule::Land), Some(false), "the ally alone does not save him");
    assert_eq!(verdict(&w, 1, Rule::Land), None);
}

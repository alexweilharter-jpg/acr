//! ACR's spread of a gathering group over the nearby trees (`gather::find_spread`).

use std::sync::Arc;

use acr_formats::defs::UnitDef;
use acr_sim::catalog::{Catalog, ObjectType};
use acr_sim::formation::Formations;
use acr_sim::gather::{Source, Sources};
use acr_sim::map::MapGrid;
use acr_sim::{Command, Pos, World};

const PEASANT: &str = "NAME Kri\r\nUSERLC 0 G SHADOW 0 0\r\n#STAND 9 1 0 0\r\n@MOTION_L 9 0 0 9\r\n@MOTION_R 9 0 10 19\r\n\
    LIFE 50\r\nGEOMETRY 1 10 40\r\nPEASANT\r\nTAKERESSTAGES WOOD 0 1 1\r\nPORTION 1 WOOD 100\r\n[END]\r\n";

#[test]
fn a_group_sent_to_a_tree_spreads_over_the_trees_around() {
    let mut c = Catalog::new();
    let kri = c.add(ObjectType::from_def("Kri(EN)", &UnitDef::parse(PEASANT.as_bytes())));
    let mut w = World::new(Arc::new(MapGrid::open(1)), Arc::new(c), Arc::new(Formations::default()));
    let trees: Vec<Source> =
        (0..6).map(|i| Source { x: 2000 + 80 * i, y: 2000, kind: 0, per_work: 4, radius: 30 }).collect();
    w.sources = Arc::new(Sources::new(trees, w.map.land.width * 16));
    let units: Vec<_> = (0..10).map(|i| w.spawn(kri, 0, Pos::from_pixels(1500 + 30 * i, 1500), 0)).collect();
    w.step(&[]);
    w.step(&[Command::Gather { player: 0, units: units.clone(), x: 2000, y: 2000 }]);
    let mut per_tree = std::collections::HashMap::new();
    for &id in &units {
        let u = w.unit(id).unwrap();
        if let Some(acr_sim::world::Order::Gather { source: Some(k), .. }) = u.orders.last() {
            *per_tree.entry(*k).or_insert(0) += 1;
        }
    }
    assert_eq!(per_tree.values().sum::<i32>(), 10, "{per_tree:?}");
    assert!(per_tree.values().all(|&n| n <= 2), "{per_tree:?}");
    assert_eq!(per_tree.len(), 5);
}

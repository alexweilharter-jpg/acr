//! `SmartSendTo`: near targets are walked to directly, far ones over the pathfinding areas:
//! `docs/simulation.md`, "Pathfinding".

use std::sync::Arc;

use acr_formats::defs::UnitDef;
use acr_formats::m3d::Grid;
use acr_sim::catalog::{Catalog, ObjectType};
use acr_sim::formation::Formations;
use acr_sim::map::{AreaGraph, MapGrid};
use acr_sim::world::{Order, World};
use acr_sim::{Command, Pos};

const NONE: u16 = 0xFFFF;

/// `n` areas side by side, each `width` area cells wide, over 40 rows; column 0 has no area.
fn strip(n: usize, width: usize) -> AreaGraph {
    let (w, h) = (1 + n * width, 40);
    let area = |x: usize| if x == 0 { NONE } else { ((x - 1) / width) as u16 };
    let step = |from: usize, to: usize| match from.cmp(&to) {
        std::cmp::Ordering::Less => from + 1,
        std::cmp::Ordering::Equal => from,
        std::cmp::Ordering::Greater => from - 1,
    } as u16;
    let pairs = || (0..n).flat_map(move |f| (0..n).map(move |t| (f, t)));
    AreaGraph {
        count: n,
        centers: (0..n).map(|a| ((1 + a * width + width / 2) as i32, 20)).collect(),
        next: pairs().map(|(f, t)| step(f, t)).collect(),
        dist: pairs().map(|(f, t)| (f.abs_diff(t) * width) as u16).collect(),
        cells: Grid { width: w, height: h, cells: (0..w * h).map(|i| area(i % w)).collect() },
        links: (0..n)
            .map(|a| {
                [a.checked_sub(1), Some(a + 1).filter(|&b| b < n)].into_iter().flatten().map(|b| b as u16).collect()
            })
            .collect(),
    }
}

#[test]
fn the_distance_goes_over_the_first_areas_from_both_ends() {
    let g = strip(5, 10);
    // Within an area and between neighbours: straight.
    assert_eq!(g.top_dist((2, 5), (8, 5)), 6);
    assert_eq!(g.top_dist((2, 5), (18, 5)), 16);
    // Areas 0 and 2: both ends by the centre of area 1 at (16, 20).
    let ends = |x1: i32, x2: i32| acr_sim::trig::norma(x1 - 16, 0) + acr_sim::trig::norma(x2 - 16, 0);
    assert_eq!(g.top_dist((5, 20), (25, 20)), ends(5, 25));
    // Areas 0 and 4: to the centres of 1 and 3, 20 cells apart.
    assert_eq!(g.top_dist((5, 20), (45, 20)), 11 + 20 + 9);
    // A cell without an area counts as its neighbour; without one there is no way.
    assert_eq!(g.top_dist((0, 5), (8, 5)), 8);
    assert_eq!(g.top_dist((-5, 5), (8, 5)), 0xFFFF);
    // The original looks for the second cell's neighbours around the first cell.
    assert_eq!(g.top_dist((45, 20), (0, 20)), 45);
}

#[test]
fn a_near_target_is_walked_to_directly() {
    let mut c = Catalog::new();
    let def = "NAME Man\r\nUSERLC 0 G SHADOW 0 0\r\n#STAND 9 1 0 0\r\n@MOTION_L 9 0 0 9\r\n@MOTION_R 9 0 10 19\r\n\
        LIFE 300\r\nGEOMETRY 1 10 40\r\nMATHERIAL 1 BODY\r\n[END]\r\n";
    let man = c.add(ObjectType::from_def("Man(EN)", &UnitDef::parse(def.as_bytes())));
    let mut map = MapGrid::open(1);
    // Cells without an area in between, or the clear straight line would do without a route.
    let mut areas = strip(10, 8);
    for y in 15..26 {
        areas.cells.cells[y * areas.cells.width + 25] = NONE;
    }
    map.land_areas = Some(areas);
    let mut w = World::new(Arc::new(map), Arc::new(c), Arc::new(Formations::default()));
    let id = w.spawn(man, 0, Pos::from_pixels(320, 1280), 0);
    let send = |w: &mut World, x: i32| {
        w.step(&[Command::Move { player: 0, units: vec![id], x, y: 1280 }]);
        w.units[id.0 as usize].orders.clone()
    };
    // 34 cells away, though several areas lie in between; one cell more is routed.
    let near = send(&mut w, 320 + 34 * 64);
    let routed = |o: &[Order]| o.iter().any(|o| matches!(o, Order::SmartSendTo { .. }));
    assert!(matches!(near.last(), Some(Order::SendTo { .. })) && !routed(&near), "{near:?}");
    let far = send(&mut w, 320 + 40 * 64);
    assert!(routed(&far), "{far:?}");
    for _ in 0..1500 {
        w.step(&[]);
    }
    let x = w.units[id.0 as usize].pos.pixels().0;
    assert!((x - (320 + 40 * 64)).abs() < 64, "arrived at {x}");
}

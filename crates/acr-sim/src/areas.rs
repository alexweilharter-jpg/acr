//! Pathfinding areas for maps that come without `TOP1`/`TOPW` (ACR's generated random maps).
//!
//! The original saves its random maps with the area tables it computed when it wrote them;
//! ACR's generator does not, and without areas the computer players find no building site
//! (`aiplace::search` needs `land_areas`), so they never grow past their town centre. This
//! builds tables of the same shape as the shipped ones: 64 px cells, areas of about 13 × 13
//! cells (the saved Fight Back random maps have 42..490 cells, median 165..206), links between
//! touching areas with the centre distance as length, and all-pairs next-hop and distance
//! matrices (shortest paths over the links). The algorithm is ACR's own, not the original's.
//!
//! The block side matters to the AI's tower search (`SearchTowerPlace`, Fight Back 0x44118a):
//! it skips the city's own area (distance 0xFFFF) and accepts an area only if its distance is
//! less than 14 beyond the farthest one it accepted so far. The original's areas are irregular,
//! with links of 11..41 (about a third under 14); blocks of 14 gave open land nothing but links
//! of 14, so the computer players never found a place for a blockhouse or tower and kept trying.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use acr_formats::m3d::{Area, Areas, Grid};

use crate::map::LockMap;

/// Side of the blocks an area is cut from, in 64 px cells (links of 13 in open land, under
/// the tower search's 14).
const BLOCK: i32 = 13;
/// Lock cells (16 px) per area cell side.
const SUB: i32 = 4;
/// Most areas the u16 tables can index (0xFFFE and 0xFFFF are "none").
const MAX_AREAS: usize = 0xFFF0;

/// Builds the area tables of a lock map: a 64 px cell belongs to an area when at least half
/// of its 16 lock cells are free. `None` when no cell is passable. The tables go both to the
/// map (`MapGrid::land_areas`) and to the scripts (`ScriptState::topo`), like a map's `TOP1`.
pub fn build(lock: &LockMap, lock_side: i32) -> Option<Areas> {
    let side = lock_side / SUB;
    if side <= 0 {
        return None;
    }
    let (w, h) = (side as usize, side as usize);
    let free = |cx: i32, cy: i32| {
        let mut n = 0;
        for dy in 0..SUB {
            for dx in 0..SUB {
                if !lock.check_pt(cx * SUB + dx, cy * SUB + dy) {
                    n += 1;
                }
            }
        }
        n * 2 >= SUB * SUB
    };
    let passable: Vec<bool> = (0..h * w).map(|i| free((i % w) as i32, (i / w) as i32)).collect();
    let mut cells = vec![0xFFFFu16; w * h];
    let mut members: Vec<Vec<(i32, i32)>> = Vec::new();
    // Areas: the connected pieces of passable cells inside each block.
    for by in (0..side).step_by(BLOCK as usize) {
        for bx in (0..side).step_by(BLOCK as usize) {
            let (x1, y1) = ((bx + BLOCK).min(side), (by + BLOCK).min(side));
            for sy in by..y1 {
                for sx in bx..x1 {
                    let o = sy as usize * w + sx as usize;
                    if !passable[o] || cells[o] != 0xFFFF || members.len() >= MAX_AREAS {
                        continue;
                    }
                    let id = members.len() as u16;
                    let mut list = Vec::new();
                    let mut queue = VecDeque::from([(sx, sy)]);
                    cells[o] = id;
                    while let Some((x, y)) = queue.pop_front() {
                        list.push((x, y));
                        for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                            if nx < bx || ny < by || nx >= x1 || ny >= y1 {
                                continue;
                            }
                            let n = ny as usize * w + nx as usize;
                            if passable[n] && cells[n] == 0xFFFF {
                                cells[n] = id;
                                queue.push_back((nx, ny));
                            }
                        }
                    }
                    members.push(list);
                }
            }
        }
    }
    let count = members.len();
    if count == 0 {
        return None;
    }
    // Centre: the member cell nearest the area's mean, so it lies inside the area.
    let centers: Vec<(i32, i32)> = members
        .iter()
        .map(|list| {
            let n = list.len() as i64;
            let (sx, sy) = list.iter().fold((0i64, 0i64), |(a, b), &(x, y)| (a + i64::from(x), b + i64::from(y)));
            let (mx, my) = (sx / n, sy / n);
            *list
                .iter()
                .min_by_key(|&&(x, y)| (i64::from(x) - mx).pow(2) + (i64::from(y) - my).pow(2))
                .expect("non-empty")
        })
        .collect();
    // Links between areas whose cells touch (4-neighbourhood), centre distance as length.
    let mut links: Vec<Vec<(u16, u16)>> = vec![Vec::new(); count];
    let add = |a: u16, b: u16, links: &mut Vec<Vec<(u16, u16)>>| {
        if a == b || links[usize::from(a)].iter().any(|&(x, _)| x == b) {
            return;
        }
        let (ca, cb) = (centers[usize::from(a)], centers[usize::from(b)]);
        let d = f64::from((ca.0 - cb.0).pow(2) + (ca.1 - cb.1).pow(2)).sqrt().ceil().max(1.0) as u16;
        links[usize::from(a)].push((b, d));
        links[usize::from(b)].push((a, d));
    };
    for y in 0..h {
        for x in 0..w {
            let a = cells[y * w + x];
            if a == 0xFFFF {
                continue;
            }
            if x + 1 < w && cells[y * w + x + 1] != 0xFFFF {
                add(a, cells[y * w + x + 1], &mut links);
            }
            if y + 1 < h && cells[(y + 1) * w + x] != 0xFFFF {
                add(a, cells[(y + 1) * w + x], &mut links);
            }
        }
    }
    for l in &mut links {
        l.sort_by_key(|&(a, d)| (d, a));
    }
    // All pairs: Dijkstra from every area; `next` is the first hop of the shortest path.
    let mut next = vec![0xFFFFu16; count * count];
    let mut dist = vec![0xFFFFu16; count * count];
    let mut best = vec![u32::MAX; count];
    let mut first = vec![0xFFFFu16; count];
    for s in 0..count {
        best.fill(u32::MAX);
        first.fill(0xFFFF);
        best[s] = 0;
        let mut heap = BinaryHeap::from([Reverse((0u32, s as u16))]);
        while let Some(Reverse((d, a))) = heap.pop() {
            let a = usize::from(a);
            if d > best[a] {
                continue;
            }
            for &(b, l) in &links[a] {
                let (b, nd) = (usize::from(b), d + u32::from(l));
                if nd < best[b] {
                    best[b] = nd;
                    first[b] = if a == s { b as u16 } else { first[a] };
                    heap.push(Reverse((nd, b as u16)));
                }
            }
        }
        for t in 0..count {
            // Like the shipped tables: the area itself and unreachable ones are 0xFFFF.
            if t != s && best[t] != u32::MAX {
                dist[s * count + t] = best[t].min(0xFFFE) as u16;
                next[s * count + t] = first[t];
            }
        }
    }
    let areas = centers
        .iter()
        .zip(links)
        .map(|(&(x, y), links)| {
            // The record as the loader reads it: centre at 0 and 2, extra count at 7 (none),
            // link count at 13; the rest stays zero (stale pointers in the shipped maps).
            let mut record = vec![0u8; 85];
            record[0..2].copy_from_slice(&(x as u16).to_le_bytes());
            record[2..4].copy_from_slice(&(y as u16).to_le_bytes());
            record[13..15].copy_from_slice(&(links.len() as u16).to_le_bytes());
            Area { x: x as u16, y: y as u16, record, extra: Vec::new(), links }
        })
        .collect();
    Some(Areas { areas, next_hop: next, distance: dist, cells: Grid { width: w, height: h, cells } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_shores_are_separate_and_a_field_is_connected() {
        // 64 × 64 lock cells = 16 × 16 area cells; a wall of water down the middle.
        let mut lock = LockMap::new(64, 64);
        lock.set_rect(28, 0, 8, 64);
        let g = crate::map::AreaGraph::from_areas(&build(&lock, 64).unwrap());
        let left = g.area_at(1, 1);
        let right = g.area_at(14, 1);
        assert!(left < 0xFFFE && right < 0xFFFE && left != right);
        assert_eq!(g.next_hop(left, right), 0xFFFF, "no way across the water");
        let below = g.area_at(1, 15);
        assert_eq!(g.area_at(8, 1), 0xFFFF, "the water has no area");
        if below != left {
            assert_ne!(g.next_hop(left, below), 0xFFFF);
        }
        // Every link is symmetric and the distance to a neighbour is its link.
        for a in 0..g.count {
            for &b in &g.links[a] {
                assert!(g.links[usize::from(b)].contains(&(a as u16)));
                assert!(g.dist[a * g.count + usize::from(b)] < 0xFFFF);
            }
        }
    }

    #[test]
    fn blocks_cut_a_large_field_into_areas_with_routes() {
        let lock = LockMap::new(256, 256); // 64 × 64 area cells, all free
        let g = crate::map::AreaGraph::from_areas(&build(&lock, 256).unwrap());
        assert_eq!(g.count, 25, "5 × 5 blocks of 13 cells");
        let (a, b) = (g.area_at(0, 0), g.area_at(63, 63));
        let hop = g.next_hop(a, b);
        assert!(g.links[usize::from(a)].contains(&hop));
        assert!(g.dist[usize::from(a) * g.count + usize::from(b)] >= 80);
    }

    #[test]
    fn open_land_has_links_the_tower_search_accepts() {
        // SearchTowerPlace takes an area only if its distance is under 14 beyond the last one.
        let lock = LockMap::new(256, 256);
        let areas = build(&lock, 256).unwrap();
        let interior: Vec<&Area> = areas.areas.iter().filter(|a| a.links.len() == 4).collect();
        assert!(!interior.is_empty());
        for a in interior {
            assert!(a.links.iter().all(|&(_, d)| d < 14), "links {:?}", a.links);
        }
    }
}

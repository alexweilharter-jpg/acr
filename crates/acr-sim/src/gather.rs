//! Peasant gathering from map sprites (`TakeResource` 0x4d2e10, `TakeResLink` 0x4d2fb0):
//! work at a source (trees: 4 wood per cycle of the work animation) until the load reaches
//! `PORTION`, carry it to the nearest `RESOURCEBASE` building, deliver, and go back. See
//! `docs/simulation.md`.

use acr_formats::m3d::SpriteGroup;

use crate::economy::{FOOD, STONE, WOOD, base_cell};
use crate::fixed::Pos;
use crate::motion::{set_anim, try_to_stand};
use crate::path::{Mover, create_path};
use crate::trig::{get_dir, norma};
use crate::world::{AnimKind, FRM_DEC, Order, World};

/// A resource source on the map: a tree, field or carcass (`[SOURCES]` sprites).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Source {
    /// World pixels.
    pub x: i32,
    pub y: i32,
    /// Source type (`ResType`: 0 wood, 3 field food, 8 meat, ...).
    pub kind: u8,
    /// Amount per work cycle (`ResPerWork`).
    pub per_work: i32,
    /// Work radius in px.
    pub radius: i32,
}

/// Sources sorted into 128 px cells.
#[derive(Debug, Clone, Default)]
pub struct Sources {
    pub list: Vec<Source>,
    side: i32,
    cells: Vec<Vec<u32>>,
}

impl Sources {
    pub fn new(list: Vec<Source>, map_side_px: i32) -> Self {
        let side = (map_side_px >> 7).max(1);
        let mut cells = vec![Vec::new(); (side * side) as usize];
        for (i, s) in list.iter().enumerate() {
            let (cx, cy) = ((s.x >> 7).clamp(0, side - 1), (s.y >> 7).clamp(0, side - 1));
            cells[(cy * side + cx) as usize].push(i as u32);
        }
        Self { list, side, cells }
    }

    /// Adds a source (the editor's tree), keeping the cell index.
    pub fn push(&mut self, s: Source) {
        let (cx, cy) = ((s.x >> 7).clamp(0, self.side - 1), (s.y >> 7).clamp(0, self.side - 1));
        self.cells[(cy * self.side + cx) as usize].push(self.list.len() as u32);
        self.list.push(s);
    }

    fn cell(&self, cx: i32, cy: i32) -> &[u32] {
        if cx < 0 || cy < 0 || cx >= self.side || cy >= self.side {
            return &[];
        }
        &self.cells[(cy * self.side + cx) as usize]
    }

    /// The nearest source to `(x, y)` in the 3 × 3 cells of 128 px around: `(distance, type)`.
    pub fn nearest(&self, x: i32, y: i32) -> Option<(i32, u8)> {
        let mut best: Option<(i32, u8)> = None;
        for cy in (y >> 7) - 1..=(y >> 7) + 1 {
            for cx in (x >> 7) - 1..=(x >> 7) + 1 {
                for &k in self.cell(cx, cy) {
                    let s = &self.list[k as usize];
                    let d = norma(s.x - x, s.y - y);
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((d, s.kind));
                    }
                }
            }
        }
        best
    }

    /// `DetermineResource` over these sources only.
    pub fn determine(&self, x: i32, y: i32) -> Option<u8> {
        self.nearest(x, y).filter(|b| b.0 < 64).map(|b| b.1)
    }

    /// The nearest source of `kind` in ring `r` of 128 px cells around `(x, y)`.
    pub fn find_in_ring(&self, x: i32, y: i32, kind: u8, r: i32) -> Option<(i32, usize)> {
        let (cx, cy) = (x >> 7, y >> 7);
        let mut best: Option<(i32, usize)> = None;
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs() != r && dy.abs() != r {
                    continue;
                }
                for &k in self.cell(cx + dx, cy + dy) {
                    let s = &self.list[k as usize];
                    if s.kind == kind {
                        let d = norma(s.x - x, s.y - y);
                        if best.is_none_or(|b| d < b.0) {
                            best = Some((d, k as usize));
                        }
                    }
                }
            }
        }
        best
    }
}

/// Source ids of gathering orders: the static map sources (trees) are numbered from 0,
/// the fields and carcasses of [`World::sprites`] from `SPRITES`.
pub const SPRITES: usize = 1 << 24;

/// The current data of a source, if it still supplies something.
pub fn source(w: &World, id: usize) -> Option<Source> {
    if id < SPRITES {
        return w.sources.list.get(id).copied();
    }
    let s = w.sprites.get(id - SPRITES).filter(|s| !s.removed)?;
    let oc = w.sprite_char(s)?;
    Some(Source { x: s.x, y: s.y, kind: oc.res_type?, per_work: oc.per_work, radius: oc.radius })
}

/// `FindResourceObject` (0x4d2200, simplified): the source of type `kind` nearest to `(x,
/// y)` in the first ring of 128 px cells (up to 12) that has one, among the map's sources
/// and the fields and carcasses. A failed search draws one random number (0x4d262f).
pub fn find(w: &mut World, x: i32, y: i32, kind: u8) -> Option<usize> {
    if x <= 0 || y <= 0 {
        return None;
    }
    for r in 0..12i32 {
        // Of equal distance the map's sources come first, then the lower number.
        let mut best = w.sources.find_in_ring(x, y, kind, r);
        sprites_in_ring(w, x, y, kind, r, |d, k| {
            if best.is_none_or(|b| d < b.0 || d == b.0 && b.1 >= SPRITES && k < b.1) {
                best = Some((d, k));
            }
        });
        if let Some((_, k)) = best {
            return Some(k);
        }
    }
    w.random.rando();
    None
}

/// Calls `f` with the distance and source number of the fields and carcasses that supply `kind`
/// in ring `r` of 128 px cells around `(x, y)`, in no particular order.
fn sprites_in_ring(w: &World, x: i32, y: i32, kind: u8, r: i32, mut f: impl FnMut(i32, usize)) {
    w.sprite_cells.in_ring(&w.sprites, x, y, r, |k, _, _| {
        let s = &w.sprites[k];
        if !s.removed && w.sprite_char(s).and_then(|c| c.res_type) == Some(kind) {
            f(norma(s.x - x, s.y - y), SPRITES + k);
        }
    });
}

/// ACR (not in the original): how many peasants share one source before others look for
/// the next one. The original sends a whole group to the one source nearest the click, where
/// most of them stand around it; ACR spreads them over the nearby sources.
const TREE_WORKERS: usize = 2;
const FIELD_WORKERS: usize = 4;
/// Rings of 128 px cells searched for a free source; beyond them the nearest one is taken.
const SPREAD_RINGS: i32 = 6;

/// The peasants whose gathering order names source `k`, other than unit `except`.
fn workers(w: &World, except: usize) -> std::collections::HashMap<usize, usize> {
    let mut load = std::collections::HashMap::new();
    for (j, u) in w.units.iter().enumerate() {
        if j == except || !u.living() {
            continue;
        }
        if let Some(Order::Gather { source: Some(k), .. }) = u.orders.last() {
            *load.entry(*k).or_insert(0) += 1;
        }
    }
    load
}

/// [`find`], but skipping sources that already have their share of peasants
/// ([`TREE_WORKERS`], [`FIELD_WORKERS`] on fields): the nearest free source of `kind` to `(x,
/// y)` within [`SPREAD_RINGS`] rings, else the nearest one as the original.
pub fn find_spread(w: &mut World, x: i32, y: i32, kind: u8, except: usize) -> Option<usize> {
    if x > 0 && y > 0 {
        // Counted once a source is found: a search in vain (60 at a time for a hunter whose prey
        // left no carcass yet, `combat::hunt`) needs none.
        let mut load = None;
        let (cx, cy) = (x >> 7, y >> 7);
        for r in 0..SPREAD_RINGS {
            let mut ring: Vec<(i32, usize)> = Vec::new();
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    for &k in w.sources.cell(cx + dx, cy + dy) {
                        let s = &w.sources.list[k as usize];
                        if s.kind == kind {
                            ring.push((norma(s.x - x, s.y - y), k as usize));
                        }
                    }
                }
            }
            sprites_in_ring(w, x, y, kind, r, |d, k| ring.push((d, k)));
            ring.sort_unstable();
            for (_, k) in ring {
                let cap = if k >= SPRITES { FIELD_WORKERS } else { TREE_WORKERS };
                let load = load.get_or_insert_with(|| workers(w, except));
                if load.get(&k).copied().unwrap_or(0) < cap {
                    return Some(k);
                }
            }
        }
    }
    find(w, x, y, kind)
}

/// `DetermineResource` (0x4d3ef0): the type of the nearest source within 64 px of `(x, y)`,
/// fields and carcasses included.
pub fn determine(w: &World, x: i32, y: i32) -> Option<u8> {
    let mut best = w.sources.nearest(x, y);
    // The fields and carcasses in the 3 × 3 cells, through the cell index. The original
    // scans them in list order and keeps the first of equal distance, so ties go to the
    // lower index; a sprite still has to be nearer than the map source.
    let mut sprite: Option<(i32, usize, u8)> = None;
    w.sprite_cells.any_near(&w.sprites, x, y, 1, |k, _, _| {
        let s = &w.sprites[k];
        if !s.removed
            && let Some(kind) = w.sprite_char(s).and_then(|c| c.res_type)
        {
            let d = norma(s.x - x, s.y - y);
            if sprite.is_none_or(|b| d < b.0 || (d == b.0 && k < b.1)) {
                sprite = Some((d, k, kind));
            }
        }
        false
    });
    if let Some((d, _, kind)) = sprite
        && best.is_none_or(|b| d < b.0)
    {
        best = Some((d, kind));
    }
    best.filter(|b| b.0 < 64).map(|b| b.1)
}

/// [`take_resource_ord`] replacing the orders, or queueing after them with `append`.
pub fn take_resource(w: &mut World, i: usize, x: i32, y: i32, kind: u8, prio: u8, append: bool) -> bool {
    take_resource_ord(w, i, x, y, kind, prio, if append { 2 } else { 0 })
}

/// `TakeResource` (0x4d2e10): sends a peasant to gather sources of type `kind`, starting
/// with the one nearest to world pixel `(x, y)` (`FindResourceObject` searches from the
/// clicked point, not from the peasant). `ord` is the engine's order type: 0 replaces the
/// orders, 1 pushes in front (and keeps the order even if nothing is found yet: hunters
/// waiting for a carcass), 2 queues after the current ones (units leaving a building towards
/// a rally point). False if the unit cannot gather it or (except type 1) nothing is found.
pub fn take_resource_ord(w: &mut World, i: usize, x: i32, y: i32, kind: u8, prio: u8, ord: u8) -> bool {
    let u = &w.units[i];
    let t = w.catalog.get(u.kind);
    let Some(entry) = t.economy.take_res.get(usize::from(kind)).copied().flatten() else { return false };
    if !u.active() || u.unlimited || prio < u.prio && !u.orders.is_empty() || entry.work == 0 {
        return false;
    }
    let found = find_spread(w, x, y, kind, i);
    if found.is_none() && ord != 1 {
        return false;
    }
    let at = found.and_then(|k| source(w, k)).map_or((x, y), |s| (s.x, s.y));
    let u = &mut w.units[i];
    if u.carry_type != Some(kind) {
        u.carried = 0;
        u.carry_type = None;
    }
    let order = Order::Gather { kind, source: found, at, prio: prio & 0x7F };
    match ord {
        2 => u.orders.insert(0, order),
        1 => {
            u.orders.push(order);
            u.prio = prio & 0x7F;
        }
        _ => {
            u.orders.clear();
            u.orders.push(order);
            u.prio = prio;
            u.path.delay = 0;
        }
    }
    true
}

/// `TakeResLink` (0x4d2fb0), once per tick, acting only at the end of an animation cycle.
pub fn gather_link(w: &mut World, i: usize, kind: u8, source_id: Option<usize>, at: (i32, i32), prio: u8) {
    if w.units[i].frame < w.units[i].anim_frames - FRM_DEC {
        return;
    }
    w.random.rando();
    w.units[i].prio = prio;
    let catalog = w.catalog.clone();
    let t = catalog.get(w.units[i].kind);
    let Some(entry) = t.economy.take_res.get(usize::from(kind)).copied().flatten() else {
        w.units[i].pop_order();
        return;
    };
    let dst = entry.credited;
    if dst < 8 && w.units[i].carried >= t.economy.portion[dst] && !carry_home(w, i, kind, dst) {
        return;
    }
    // Gather: the source, or a new one if it is gone or has changed.
    let (ux, uy) = w.units[i].pos.pixels();
    let current = source_id.filter(|&k| source(w, k).is_some_and(|s| s.kind == kind));
    let src = match current {
        Some(k) => k,
        None => match find_spread(w, at.0, at.1, kind, i) {
            Some(k) => {
                let s = source(w, k).expect("found");
                if let Some(Order::Gather { source, at, .. }) = w.units[i].orders.last_mut() {
                    *source = Some(k);
                    *at = (s.x, s.y);
                }
                k
            }
            None => {
                w.units[i].pop_order();
                return;
            }
        },
    };
    let s = source(w, src).expect("valid");
    let d = norma(ux - s.x, uy - s.y);
    if d < s.radius {
        let u = &mut w.units[i];
        u.dest = None;
        u.vel = (0, 0);
        let dir = get_dir(s.x - ux, s.y - uy);
        let dd = dir.wrapping_sub(u.dir) as i8;
        if i32::from(dd).abs() >= 16 {
            u.dir = if dd > 0 { u.dir.wrapping_add(16) } else { u.dir.wrapping_sub(16) };
            return;
        }
        u.dir = dir;
        u.frame = 0;
        if u.local_stance != entry.work {
            u.stance = entry.work;
            try_to_stand(u, t, &mut w.random, false);
            return;
        }
        u.in_motion = false;
        u.carry_type = Some(kind);
        // Fields last `FoodEff / 100` times as long (EFFECT_FOOD upgrades).
        let got = if src >= SPRITES {
            let field = w.sprites[src - SPRITES].group == SpriteGroup::Complex;
            let amount =
                if dst == FOOD && field { w.players[usize::from(w.units[i].owner)].food_eff / 100 * 10 } else { 100 };
            crate::sprite::perform_work(w, src - SPRITES, amount)
        } else {
            s.per_work
        };
        let u = &mut w.units[i];
        u.carried = (u.carried + got) & 0xFF;
        set_anim(u, t, AnimKind::Attack(entry.work - 1));
        return;
    }
    let u = &mut w.units[i];
    let cell = (s.x >> 4, s.y >> 4);
    let mover = Mover::of(u, t);
    if let Some((x, y)) = create_path(&w.map.land, mover, &mut u.path, &mut w.random, cell.0, cell.1, t.stop_distance) {
        u.dest = Some(Pos::new(x, y));
    }
}

/// Walks a loaded peasant to the nearest base and delivers there; true once delivered.
fn carry_home(w: &mut World, i: usize, kind: u8, dst: usize) -> bool {
    let catalog = w.catalog.clone();
    let u = &w.units[i];
    let base = w
        .units
        .iter()
        .filter(|b| {
            let bt = catalog.get(b.kind);
            b.living()
                && b.building
                && b.owner == u.owner
                && b.stage >= w.max_stage(b)
                && bt.economy.resource_base & (1 << kind) != 0
        })
        .min_by_key(|b| norma(b.pos.x - u.pos.x, b.pos.y - u.pos.y));
    let Some(base) = base else {
        w.units[i].pop_order();
        return false;
    };
    let bt = catalog.get(base.kind);
    let (bx, by) = base_cell(bt, base.pos);
    let (target, reach) = if let Some(&(x, y)) = bt.economy.born_points.last() {
        ((bx + x, by + y), 5)
    } else if !bt.economy.concentrator.is_empty() {
        let c = bt
            .economy
            .concentrator
            .iter()
            .map(|&(x, y)| (bx + x, by + y))
            .min_by_key(|&(x, y)| norma(x - u.cell.0, y - u.cell.1))
            .expect("not empty");
        (c, 6)
    } else {
        ((base.pos.x >> 8, base.pos.y >> 8), 6)
    };
    if norma(target.0 - u.cell.0, target.1 - u.cell.1) < reach {
        // GETRES (0x4d3170): the base credits `ResEff` % of the load.
        let mut r = u.carried * w.adv(base.owner, base.kind).res_eff / 100;
        let owner = usize::from(u.owner);
        // The city's gathering statistics (0x4d31de) count this before the nation factors.
        if let Some(s) = [WOOD, STONE, FOOD].iter().position(|&x| x == dst) {
            w.players[owner].gathered[s] += r;
        }
        let p = &w.players[owner];
        match dst {
            WOOD => r = r * p.wood_eff / 100,
            STONE => r = r * p.stone_eff / 100,
            FOOD => r = r * (p.food_eff % 100) / 10,
            _ => {}
        }
        w.players[owner].resources[dst] = w.players[owner].resources[dst].saturating_add(r);
        let u = &mut w.units[i];
        u.carried = 0;
        u.carry_type = None;
        (u.stance, u.ground_state) = (0, 0);
        return true;
    }
    let t = catalog.get(w.units[i].kind);
    // Loaded, the gatherer walks in its carry stance (`TAKERESSTAGES` b, 0x50af66, 0x4d34fd).
    let carry = t.economy.take_res.get(usize::from(kind)).copied().flatten().map_or(0, |e| e.carry);
    let u = &mut w.units[i];
    (u.stance, u.ground_state) = (carry, carry);
    let mover = Mover::of(u, t);
    if let Some((x, y)) =
        create_path(&w.map.land, mover, &mut u.path, &mut w.random, target.0, target.1, t.stop_distance)
    {
        u.dest = Some(Pos::new(x, y));
    }
    false
}

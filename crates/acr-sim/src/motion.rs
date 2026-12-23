//! Unit motion as the engine does it for land units (`MOTIONSTYLE` default,
//! `FASTROTATE&MOVE`, `MotionHandler1` at 0x50e823), with the order links that steer it.
//!
//! A unit only decides at the end of a walking cycle: it aims at its steering point, turns
//! in place by `ROTATE` (16) per tick if it is more than that off, otherwise looks one
//! whole cycle ahead (`#MOTION_L` frames × step), reserves the 16 px cell it will reach in
//! the occupancy grid and walks there for the cycle. Blocked units stand, try detours of
//! ±16/±32/±48, then re-plan (map obstacle) and push or swap with idle friends.

use crate::catalog::ObjectType;
use crate::fixed::Pos;
use crate::map::{AREA_CELL, AreaGraph, LockMap};
use crate::path::{Mover, create_full_path, create_path, create_pre_path, dist_to, find_best_position};
use crate::rng::SyncRandom;
use crate::trig::{get_dir, norma};
use crate::world::{AnimKind, FRM_DEC, Order, SPEED_SH, Unit, World};

/// Priority of player move orders (`SelSendTo` passes 0x10 to 0x4db0d3).
pub const PLAYER_PRIO: u8 = 0x10;

fn mover(u: &Unit, t: &ObjectType) -> Mover {
    Mover::of(u, t)
}

fn layer<'a>(w: &'a crate::map::MapGrid, t: &ObjectType) -> &'a LockMap {
    match t.medium {
        crate::catalog::Medium::Land => &w.land,
        crate::catalog::Medium::Water => &w.water,
    }
}

/// The pathfinding areas of a type's medium (`TOP1` or `TOPW`).
fn areas_of<'a>(map: &'a crate::map::MapGrid, t: &ObjectType) -> Option<&'a AreaGraph> {
    match t.medium {
        crate::catalog::Medium::Land => map.land_areas.as_ref(),
        crate::catalog::Medium::Water => map.water_areas.as_ref(),
    }
}

/// The areas `SmartSendTo` looks at.
#[derive(Clone, Copy, Default)]
pub struct Routes<'a> {
    /// Those of the unit's element (land or water): its way.
    own: Option<&'a AreaGraph>,
    /// The land areas: they measure how far the target is, for ships too ([`SHORT_WAY`]).
    land: Option<&'a AreaGraph>,
}

impl<'a> Routes<'a> {
    /// The areas for a unit of type `t`.
    pub fn of(map: &'a crate::map::MapGrid, t: &ObjectType) -> Self {
        Self { own: areas_of(map, t), land: map.land_areas.as_ref() }
    }
}

/// Targets nearer than this (64 px cells, `GetTopDist`) are walked to directly instead of over
/// the area centres (0x5320be in Fight Back 1.50; 1.46 routes every move).
const SHORT_WAY: i32 = 0x23;

/// Frames of an animation slot, if the type has it.
pub(crate) fn anim_frames(t: &ObjectType, kind: AnimKind) -> Option<i32> {
    t.anims.of(kind).map(|a| i32::from(a.frames))
}

/// Switches to an animation slot (1 frame if the type lacks it); the frame is not reset.
pub(crate) fn set_anim(u: &mut Unit, t: &ObjectType, kind: AnimKind) {
    u.anim = kind;
    u.anim_frames = anim_frames(t, kind).unwrap_or(1).max(1);
}

/// The first of `kinds` the type has, or `#STAND`.
fn first_anim(t: &ObjectType, kinds: &[AnimKind]) -> AnimKind {
    kinds.iter().copied().find(|&k| anim_frames(t, k).is_some()).unwrap_or(AnimKind::Stand)
}

/// `NewMonsterSendTo` (0x517470 / 0x517045): sets the steering point at once and gives the
/// unit a `SendTo` order for the lock cell of `pos`. `replace` drops the order stack
/// (player orders); otherwise the order is pushed on top (legs of a routed move).
pub fn send_to(u: &mut Unit, pos: Pos, prio: u8, replace: bool) {
    let cell = Unit::cell_of(pos, u.lx);
    if replace {
        u.orders.clear();
    }
    let prio = prio & 0x7f;
    if prio == 0 {
        u.in_patrol = true;
    }
    u.orders.push(Order::SendTo { cell, prio });
    u.dest = Some(pos);
    u.prio = prio;
    u.path.delay = 0;
    u.stand_time = 0;
}

/// `NewMonsterSendTo` (0x517045) with `CreateOrder`'s order type `ord` (0x525752, `ORD_*`;
/// bit 7 is masked off), as `OBJ_SendTo` (0x56f0a1) gives it. Refused for buildings, below
/// the unit's current priority (`PrioryLevel` OB+0xef, compared with the full byte) and for
/// units walking with `UnlimitedMotion` (`CreateOrder` fails). The order keeps `prio & 0x7f`;
/// for every order type the steering point (`DestX/DestY`, 0x51725a), the priority
/// (0x51727d) and `StandTime` (0x517294) are set; priority 0 marks `InPatrol` (0x5172b7).
pub fn send_to_typed(u: &mut Unit, pos: Pos, prio: u8, ord: u8) -> bool {
    if u.building || (u.prio > prio && !u.orders.is_empty()) || u.unlimited {
        return false;
    }
    let cell = Unit::cell_of(pos, u.lx);
    let prio = prio & 0x7f;
    crate::combat::Placement::from_type(ord & 0x7f).push(&mut u.orders, Order::SendTo { cell, prio });
    u.dest = Some(pos);
    u.prio = prio;
    u.path.delay = 0;
    u.stand_time = 0;
    if prio == 0 {
        u.in_patrol = true;
    }
    true
}

/// `SmartSendTo` (0x52bc95): a move routed over the pathfinding areas to `(x, y)` plus the
/// unit's group offset `(dx, dy)` (world pixels).
pub fn smart_send_to(u: &mut Unit, routes: Routes, x: i32, y: i32, dx: i32, dy: i32, prio: u8) {
    smart_send_to_ex(u, routes, x, y, dx, dy, prio, ORD_REPLACE, false);
}

/// Order types of `CreateOrder` (0x525752): replace all orders, put the new one in front
/// (it runs first), or append it (it runs after the others).
pub const ORD_REPLACE: u8 = 0;
pub const ORD_FRONT: u8 = 1;
pub const ORD_APPEND: u8 = 2;

/// `SmartSendTo` with the order placement `ord` (`ORD_*`; other values replace, like
/// `CreateOrder`). As in Fight Back (0x532030), a target nearby is walked to directly.
#[allow(clippy::too_many_arguments)]
pub fn smart_send_to_ex(
    u: &mut Unit,
    Routes { own: areas, land }: Routes,
    mut x: i32,
    mut y: i32,
    mut dx: i32,
    mut dy: i32,
    prio: u8,
    ord: u8,
    stance_walk: bool,
) {
    // Priority 0 (attack-move, patrol) walks in stance 1 where the type can (0x52bf0b).
    let ground_state = u8::from(prio & 0x7f == 0 && stance_walk);
    let (ux, uy) = u.pos.pixels();
    if land.is_some_and(|g| g.count > 0 && g.top_dist((x >> 6, y >> 6), (ux >> 6, uy >> 6)) < SHORT_WAY) {
        if send_to_typed(u, Pos::from_pixels(x + dx, y + dy), prio, ord) {
            walk_in(u, ground_state);
        }
        return;
    }
    while norma(dx, dy) > 128 {
        let n = norma(dx, dy);
        let (ndx, ndy) = (dx * 120 / n, dy * 90 / n);
        x += dx - ndx;
        y += dy - ndy;
        (dx, dy) = (ndx, ndy);
    }
    x = x.max(64);
    y = y.max(64);
    // `CreateOrder` (0x525752; FB 0x52bb5a) gives no order to a unit on its way out of a
    // building or over water: with its route gone it would never become solid again.
    if prio < u.prio && !u.orders.is_empty() || u.unlimited {
        return;
    }
    let Some(g) = areas.filter(|g| g.count > 0) else {
        // Maps without TOP1 (editor autosaves): walk directly.
        if ord == ORD_APPEND && !u.orders.is_empty() {
            let cell = Unit::cell_of(Pos::from_pixels(x + dx, y + dy), u.lx);
            u.orders.insert(0, Order::SendTo { cell, prio: prio & 0x7f });
        } else {
            send_to(u, Pos::from_pixels(x + dx, y + dy), prio, ord != ORD_FRONT);
        }
        return;
    };
    if top_zone_of_target(g, &mut x, &mut y).is_none() {
        return;
    }
    if ord != ORD_FRONT && ord != ORD_APPEND {
        u.orders.clear();
    }
    // The order keeps `prio & 0x7f`; priority 0 marks `InPatrol` (0x52bef4).
    let prio = prio & 0x7f;
    if prio == 0 {
        u.in_patrol = true;
    }
    walk_in(u, ground_state);
    let order = Order::SmartSendTo { x, y, dx, dy, prio, area: None };
    if ord == ORD_APPEND {
        // Appended behind the current orders; the unit's priority (OB+0xef) is only set
        // for order types 0 and 1 (0x52beb6).
        u.orders.insert(0, order);
    } else {
        u.orders.push(order);
        u.prio = prio;
    }
}

/// The stance a move is made in, at once unless the unit is attacking.
fn walk_in(u: &mut Unit, ground_state: u8) {
    u.ground_state = ground_state;
    if u.target().is_none() {
        u.stance = ground_state;
    }
}

/// Spiral search over 64 px cells for the nearest cell with an area (`TopZoneOfTarget`,
/// 0x52b69c; the engine uses 10 precomputed rings, approximated by square rings).
fn nearest_area(g: &AreaGraph, cx: i32, cy: i32) -> Option<(u16, i32, i32)> {
    for r in 0..10i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let a = g.area_at(cx + dx, cy + dy);
                if a < 0xFFFE {
                    return Some((a, cx + dx, cy + dy));
                }
            }
        }
    }
    None
}

fn top_zone_of_target(g: &AreaGraph, x: &mut i32, y: &mut i32) -> Option<u16> {
    let (cx, cy) = (*x >> 6, *y >> 6);
    let a = g.area_at(cx, cy);
    if a < 0xFFFE {
        return Some(a);
    }
    let (a, ax, ay) = nearest_area(g, cx, cy)?;
    *x = AREA_CELL * ax + 32;
    *y = AREA_CELL * ay + 32;
    Some(a)
}

/// `TopLineClear` (0x52c3ff): whether the straight line stays inside areas (64 px cells).
fn top_line_clear(g: &AreaGraph, x0: i32, y0: i32, x1: i32, y1: i32) -> bool {
    let (ddx, ddy) = ((x1 - x0) << 8, (y1 - y0) << 8);
    let n = (norma(ddx, ddy) >> 14) + 1;
    let (sx, sy) = (ddx / n, ddy / n);
    let (mut px, mut py) = (x0 << 8, y0 << 8);
    for _ in 0..n {
        px += sx;
        py += sy;
        let (cx, cy) = (px >> 14, py >> 14);
        if cx <= 0 || cy <= 0 || g.area_at(cx, cy) >= 0xFFFE {
            return false;
        }
    }
    true
}

/// Applies the group offset to a routing point (`ApplyOffset`, 0x52b0cd, simplified): the
/// offset point if its 4 × 4 cell box is free and inside an area, else points closer to
/// the unshifted one.
fn apply_offset(g: &AreaGraph, m: &LockMap, x: i32, y: i32, dx: i32, dy: i32, water: bool) -> (i32, i32) {
    // Land units test a 4 × 4 box, ships a 14 × 14 one (0x52b0cd).
    let (h, s) = if water { (7, 14) } else { (2, 4) };
    let n = norma(dx, dy) / 32 + 1;
    for k in (0..=n).rev() {
        let (px, py) = (x + dx * k / n, y + dy * k / n);
        if g.area_at(px >> 6, py >> 6) < 0xFFFE && !m.check_bar((px >> 4) - h, (py >> 4) - h, s, s) {
            return (px, py);
        }
    }
    (x, y)
}

/// What the motion handler asks the caller to do with access to other units.
enum Signal {
    /// Clear the way into this cell (`RemoveFools`).
    Push((i32, i32)),
    /// An enemy stands in the way: attack it (`CheckMotionThroughEnemyAbility`).
    Engage(usize),
}

/// Runs one unit for one tick: its order link, then the motion handler.
pub fn process_unit(world: &mut World, i: usize) {
    crate::ship::check_park(world, i);
    match world.units[i].orders.last().cloned() {
        Some(Order::Attack { target, prio, .. }) => {
            if world.catalog.get(world.units[i].kind).guns.is_some() {
                crate::ship::water_attack_link(world, i, target, prio);
            } else {
                crate::combat::attack_link(world, i, target, prio);
            }
        }
        Some(Order::AttackPoint { x, y, prio, times }) => {
            crate::combat::attack_link_aim(world, i, crate::combat::Aim::Point(Pos::from_pixels(x, y), times), prio)
        }
        Some(Order::Build { target, point, prio }) => crate::construction::build_link(world, i, target, point, prio),
        Some(Order::Gather { kind, source, at, prio }) => crate::gather::gather_link(world, i, kind, source, at, prio),
        Some(Order::Panic { .. }) => crate::morale::panic_link(world, i),
        Some(Order::Patrol { .. }) => patrol_link(world, i),
        Some(Order::WaterSendTo { cell, prio, turning }) => {
            crate::ship::water_send_to_link(world, i, cell, prio, turning)
        }
        Some(Order::GoToTransport { transport, land, prio }) => {
            crate::ship::go_to_transport_link(world, i, transport, land, prio);
            if world.units[i].inside_of.is_some() {
                return;
            }
        }
        Some(Order::LeaveTransport { kind, delay }) => crate::ship::leave_transport_link(world, i, kind, delay),
        Some(Order::Fishing) => crate::ship::fishing_link(world, i),
        Some(Order::Turn { dir }) => {
            let step = catalog_rotate(world, i);
            turn_link(&mut world.units[i], step, dir);
        }
        Some(Order::Enter { building, prio }) => {
            crate::economy::enter_link(world, i, building, prio);
            if world.units[i].inside_of.is_some() {
                return;
            }
        }
        _ => {}
    }
    let catalog = world.catalog.clone();
    if catalog.get(world.units[i].kind).motion_style == crate::catalog::MotionStyle::ComplexRotate {
        // Cannons: their own motion handler (0x50f7cb); the order links set the target.
        if let Some(Order::SendTo { cell, prio }) = world.units[i].orders.last().cloned() {
            let map = world.map.clone();
            let World { units, occupancy, random, .. } = &mut *world;
            let u = &mut units[i];
            let t = catalog.get(u.kind);
            send_to_link(u, t, layer(&map, t), random, occupancy, cell, prio);
        } else if let Some(Order::SmartSendTo { x, y, dx, dy, prio, area }) = world.units[i].orders.last().cloned() {
            let map = world.map.clone();
            let u = &mut world.units[i];
            let t = catalog.get(u.kind);
            smart_send_to_link(u, map.land_areas.as_ref(), layer(&map, t), x, y, dx, dy, prio, area);
        } else if let Some(Order::ClearUnlimited) = world.units[i].orders.last() {
            // The order links run before every motion style's handler.
            let map = world.map.clone();
            let World { units, occupancy, .. } = &mut *world;
            clear_unlimited_link(&mut units[i], &map.land, occupancy);
        } else if world.units[i].orders.is_empty() {
            world.units[i].prio = 0;
        }
        crate::artillery::complex_rotate(world, i);
        return;
    }
    let map = world.map.clone();
    let world_adv = world.adv(world.units[i].owner, world.units[i].kind);
    let ship = crate::ship::is_ship(catalog.get(world.units[i].kind));
    let World { units, occupancy, random, buckets, piles, .. } = world;
    let u = &mut units[i];
    let t = catalog.get(u.kind);
    let lay = layer(&map, t);
    // Corpse piles (#222, optional rule): walkers on land path around the blocked piles,
    // unless they already stand on one (then the plain land map lets them out).
    let lay = match piles.lock() {
        Some(p)
            if t.medium == crate::catalog::Medium::Land
                && !(p.check_bar(u.cell.0, u.cell.1, u.lx, u.lx) && !lay.check_bar(u.cell.0, u.cell.1, u.lx, u.lx)) =>
        {
            p
        }
        _ => lay,
    };
    let areas =
        if t.medium == crate::catalog::Medium::Water { map.water_areas.as_ref() } else { map.land_areas.as_ref() };
    match u.orders.last().cloned() {
        Some(Order::SendTo { cell, prio }) => send_to_link(u, t, lay, random, occupancy, cell, prio),
        Some(Order::SmartSendTo { x, y, dx, dy, prio, area }) => {
            smart_send_to_link(u, areas, lay, x, y, dx, dy, prio, area);
        }
        Some(Order::Attack { .. })
        | Some(Order::WaterSendTo { .. })
        | Some(Order::GoToTransport { .. })
        | Some(Order::LeaveTransport { .. })
        | Some(Order::LeaveMine { .. })
        | Some(Order::Fishing)
        | Some(Order::Turn { .. })
        | Some(Order::AttackPoint { .. })
        | Some(Order::Panic { .. })
        | Some(Order::Patrol { .. })
        | Some(Order::Enter { .. })
        | Some(Order::Build { .. })
        | Some(Order::Gather { .. }) => {}
        Some(Order::ClearUnlimited) => clear_unlimited_link(u, &map.land, occupancy),
        None => u.prio = 0,
    }
    if ship {
        crate::ship::motion(world, i);
        return;
    }
    let rate = if u.stance == 0 { 16 } else { adv_rate(&catalog, u, &world_adv) };
    // Leg wounds (#225, optional rule) slow the walk.
    let rate = u.body.walk_rate(rate);
    // So do dense corpse piles (#222, optional rule).
    let rate = piles.walk_rate(u.pos, rate);
    match motion_handler(u, t, lay, occupancy, random, buckets, rate) {
        Some(Signal::Push(cell)) => remove_fools(world, i, cell),
        Some(Signal::Engage(j)) => {
            crate::combat::attack_obj(world, i, j, 0x8F);
        }
        None => {}
    }
}

/// `ClearUnlimitedLink` (0x527dec): waits a moment if nothing follows; a unit on a locked
/// cell (off a ship) first walks to the nearest free spot on land.
fn clear_unlimited_link(u: &mut Unit, land: &LockMap, occupancy: &mut LockMap) {
    if u.stand_time < 5 && u.orders.len() == 1 {
        // The finished leg left no destination (`DestX = -1`): with one he would circle
        // around it and never have stood long enough.
        u.dest = None;
    } else if land.check_bar(u.cell.0 - 1, u.cell.1 - 1, 3, 3)
        && let Some((x, y)) = crate::ship::find_near_empty(land, u.cell.0, u.cell.1)
    {
        u.unlimited = false;
        send_to(u, Pos::new(x << 8, y << 8), 0x90, false);
        u.unlimited = true;
    } else {
        u.pop_order();
        crate::economy::settle(u, occupancy);
        u.prio = 0;
    }
}

/// The walking rate of the unit's stance (`Rate[NewState − 1]`, 16 = normal).
fn adv_rate(_c: &crate::catalog::Catalog, u: &Unit, adv: &crate::catalog::Adv) -> i32 {
    adv.rate.get(usize::from(u.stance) - 1).copied().unwrap_or(16)
}

/// `NewMonsterSendToLink` (0x5172c6).
fn send_to_link(
    u: &mut Unit,
    t: &ObjectType,
    m: &LockMap,
    rnd: &mut SyncRandom,
    occupancy: &mut LockMap,
    cell: (i32, i32),
    prio: u8,
) {
    if u.path.delay != 0 && u.stand_time > 64 {
        u.pop_order();
        crate::economy::settle(u, occupancy);
        return;
    }
    u.prio = prio;
    let mut c = cell;
    if u.unlimited {
        // CreatePath with UnlimitedMotion: straight to the cell centre. The walk through
        // locks ends with the `ClearUnlimited` order queued after the last such leg.
        if dist_to(mover(u, t), c.0, c.1) <= t.stop_distance >> 8 {
            if u.frame >= u.anim_frames - FRM_DEC {
                try_to_stand(u, t, rnd, false);
                u.pop_order();
            }
        } else {
            u.dest = Some(Pos::new(crate::path::cell_center(c.0, u.lx), crate::path::cell_center(c.1, u.lx)));
        }
        return;
    }
    if m.check_bar(c.0 - 1, c.1 - 1, u.lx + 2, u.lx + 2)
        && find_best_position(m, mover(u, t), &mut c, 80)
        && let Some(Order::SendTo { cell, .. }) = u.orders.last_mut()
    {
        *cell = c;
    }
    if dist_to(mover(u, t), c.0, c.1) <= t.stop_distance >> 8 {
        if u.frame >= u.anim_frames - FRM_DEC {
            try_to_stand(u, t, rnd, false);
            u.pop_order();
        }
    } else if let Some((x, y)) = create_path(m, mover(u, t), &mut u.path, rnd, c.0, c.1, t.stop_distance) {
        u.dest = Some(Pos::new(x, y));
    }
}

/// `SmartSendToLink` (0x52b84a): routes over the areas' next-hop table, pushing `SendTo`
/// legs to area centres (skipping up to three areas in straight sight).
#[allow(clippy::too_many_arguments)]
fn smart_send_to_link(
    u: &mut Unit,
    areas: Option<&AreaGraph>,
    m: &LockMap,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    prio: u8,
    area: Option<u16>,
) {
    let (ux, uy) = u.pos.pixels();
    let Some(g) = areas else {
        u.pop_order();
        send_to(u, Pos::from_pixels(x + dx, y + dy), prio, false);
        return;
    };
    if top_line_clear(g, ux, uy, x + dx, y + dy) {
        u.pop_order();
        send_to(u, Pos::from_pixels(x + dx, y + dy), prio, false);
        return;
    }
    let cur = match area.or_else(|| nearest_area(g, ux >> 6, uy >> 6).map(|a| a.0)) {
        Some(a) => a,
        None => {
            u.pop_order();
            return;
        }
    };
    let (mut tx, mut ty) = (x, y);
    let Some(dst) = top_zone_of_target(g, &mut tx, &mut ty) else {
        u.pop_order();
        return;
    };
    let mut nxt = g.next_hop(cur, dst);
    if nxt == dst || dst == cur {
        u.pop_order();
        let (px, py) = apply_offset(g, m, tx, ty, dx, dy, u.lx > 1);
        send_to(u, Pos::from_pixels(px, py), prio, false);
        return;
    }
    if nxt == 0xFFFF {
        u.pop_order();
        return;
    }
    let center = |a: u16| {
        let (cx, cy) = g.centers[usize::from(a)];
        (AREA_CELL * cx + 32, AREA_CELL * cy + 32)
    };
    for _ in 0..3 {
        let n2 = g.next_hop(nxt, dst);
        if n2 == 0xFFFF {
            break;
        }
        let (cx, cy) = center(n2);
        if top_line_clear(g, ux, uy, cx + dx, cy + dy) {
            nxt = n2;
        } else {
            break;
        }
    }
    let (wx, wy) = center(nxt);
    let (wx, wy) = apply_offset(g, m, wx, wy, dx, dy, u.lx > 1);
    if let Some(Order::SmartSendTo { x, y, area, .. }) = u.orders.last_mut() {
        (*x, *y, *area) = (tx, ty, Some(nxt));
    }
    send_to(u, Pos::from_pixels(wx, wy), prio, false);
}

/// `MotionHandler1` (0x50e823).
fn motion_handler(
    u: &mut Unit,
    t: &ObjectType,
    m: &LockMap,
    occupancy: &mut LockMap,
    rnd: &mut SyncRandom,
    buckets: &crate::world::Buckets,
    rate: i32,
) -> Option<Signal> {
    if u.orders.is_empty() {
        u.dest = None;
    }
    u.path.delay = (i32::from(u.path.delay) - FRM_DEC).max(0) as u8;
    if u.frame < u.anim_frames - FRM_DEC {
        // In-cycle step.
        if u.in_motion {
            u.pos.x += u.vel.0 << SPEED_SH;
            u.pos.y += u.vel.1 << SPEED_SH;
        }
        u.frame += FRM_DEC;
        return None;
    }
    let Some(dest) = u.dest else {
        try_to_stand(u, t, rnd, true);
        u.move_stage = 0;
        return None;
    };
    let best = get_dir(dest.x - u.pos.x, dest.y - u.pos.y);
    let ddir = best.wrapping_sub(u.dir) as i8;
    let mrot = t.rotate;
    if i32::from(ddir).abs() > mrot {
        // Stop and turn in place; the animation keeps its last frame.
        let r = mrot as u8;
        u.dir = if ddir > 0 { u.dir.wrapping_add(r) } else { u.dir.wrapping_sub(r) };
        return None;
    }
    let mr = mrot as u8;
    let mut need_push = false;
    let (d, next_stage) = match u.move_stage {
        0 => (best, 1),
        1 => (best.wrapping_add(mr), 2),
        2 => (best.wrapping_sub(mr), 3),
        3 => (best.wrapping_add(2 * mr), 4),
        4 => (best.wrapping_sub(2 * mr), 5),
        5 => (best.wrapping_add(3 * mr), 6),
        6 => (best.wrapping_sub(3 * mr), 255),
        _ => {
            need_push = true;
            (best, 255)
        }
    };
    u.move_stage = next_stage;
    let nst = t.motion_frames() >> SPEED_SH;
    let (dx0, dy0) =
        (nst * (((t.step_dx(d) << SPEED_SH) * rate) >> 4), nst * (((t.step_dy(d) << SPEED_SH) * rate) >> 4));
    let lx = u.lx;
    let end = Pos::new(u.pos.x + dx0, u.pos.y + dy0);
    let (xf, yf) = Unit::cell_of(end, lx);
    if u.unlimited {
        // UnlimitedMotion: no checks, no reservations.
        u.vel = (0, 0);
        try_to_move(u, t, m, rnd, d, rate);
        u.dir = d;
        if u.vel != (0, 0) {
            u.cell = (xf, yf);
        }
        u.move_stage = 0;
        return None;
    }
    occupancy.clr_bar(u.cell.0, u.cell.1, lx);
    let mut on_the_way = false;
    let mut blocked = occupancy.check_bar(xf, yf, lx, lx);
    if !blocked {
        on_the_way = m.check_bar(xf, yf, lx, lx);
        blocked = on_the_way;
    }
    if blocked {
        if on_the_way && need_push {
            if let Some(&(px, py)) = u.path.points.last() {
                let r = create_pre_path(m, mover(u, t), &mut u.path, rnd, px, py);
                if r.searched {
                    u.path.delay = (32 + (rnd.rando() & 7)) as u8;
                }
            } else {
                let c = Unit::cell_of(dest, lx);
                create_full_path(m, mover(u, t), &mut u.path, rnd, c.0, c.1);
            }
            u.move_stage = 0;
        }
        try_to_stand(u, t, rnd, false);
        occupancy.set_bar(u.cell.0, u.cell.1, lx);
        return need_push.then_some(Signal::Push((xf, yf)));
    }
    if let Some(j) = buckets.enemy_near(u, end) {
        try_to_stand(u, t, rnd, false);
        occupancy.set_bar(u.cell.0, u.cell.1, lx);
        return Some(Signal::Engage(j));
    }
    u.vel = (0, 0);
    try_to_move(u, t, m, rnd, d, rate);
    u.dir = d;
    if u.vel != (0, 0) {
        u.cell = (xf, yf);
    }
    occupancy.set_bar(u.cell.0, u.cell.1, lx);
    u.move_stage = 0;
    None
}

/// One step towards direction `d` outside the motion handler (0x50e4b2): `back` walks away
/// from `d` while still facing it. A step into a taken or blocked cell stands instead.
pub(crate) fn step(world: &mut World, i: usize, d: u8, back: bool) {
    let catalog = world.catalog.clone();
    let World { units, occupancy, map, random, .. } = world;
    let u = &mut units[i];
    let t = catalog.get(u.kind);
    if u.unlimited {
        return;
    }
    let md = if back { d.wrapping_add(128) } else { d };
    let lx = u.lx;
    let nst = t.motion_frames() >> SPEED_SH;
    let end = Pos::new(u.pos.x + nst * (t.step_dx(md) << SPEED_SH), u.pos.y + nst * (t.step_dy(md) << SPEED_SH));
    let (xf, yf) = Unit::cell_of(end, lx);
    occupancy.clr_bar(u.cell.0, u.cell.1, lx);
    if occupancy.check_bar(xf, yf, lx, lx) || map.land.check_bar(xf, yf, lx, lx) {
        try_to_stand(u, t, random, false);
        occupancy.set_bar(u.cell.0, u.cell.1, lx);
        return;
    }
    u.vel = (0, 0);
    try_to_move(u, t, &map.land, random, md, 16);
    if u.vel != (0, 0) {
        u.cell = (xf, yf);
    }
    u.dir = d;
    occupancy.set_bar(u.cell.0, u.cell.1, lx);
}

/// One step towards direction `d` onto a man on the ground (hit-locations rule, not in the
/// original: `docs/melee.md`, Finishing blows): like [`step`], but the victim's cell does not
/// block, the attacker steps over him; the terrain still does.
pub(crate) fn step_over(world: &mut World, i: usize, d: u8) {
    let catalog = world.catalog.clone();
    let World { units, occupancy, map, random, .. } = world;
    let u = &mut units[i];
    let t = catalog.get(u.kind);
    let lx = u.lx;
    occupancy.clr_bar(u.cell.0, u.cell.1, lx);
    u.vel = (0, 0);
    try_to_move(u, t, &map.land, random, d, 16);
    if u.vel != (0, 0) {
        u.cell = Unit::cell_of(u.pos, lx);
    }
    u.dir = d;
    occupancy.set_bar(u.cell.0, u.cell.1, lx);
}

/// The length (1/16 px) of one walking step of `t` towards `d` at the normal rate, as
/// [`try_to_move`] takes it (its look-ahead): a man stepping towards a point is as near as
/// he gets once he is within half of it.
pub(crate) fn stride(t: &ObjectType, d: u8) -> i32 {
    let nf = t.motion_frames() >> SPEED_SH;
    crate::trig::norma(nf * (t.step_dx(d) << SPEED_SH), nf * (t.step_dy(d) << SPEED_SH))
}

/// `TryToMove` (0x50b021), walking forwards. In stance `s ≠ 0` the unit plays
/// `#MOTION_L{s−1}`/`#MOTION_R{s−1}` and its step is scaled by `RATE[s−1]/16` (0x50b13c);
/// the look-ahead still counts the frames of `#MOTION_L`.
fn try_to_move(u: &mut Unit, t: &ObjectType, m: &LockMap, rnd: &mut SyncRandom, d: u8, rate: i32) {
    rnd.rando();
    if u.local_stance != u.stance {
        try_to_stand(u, t, rnd, false);
        return;
    }
    let nf = t.motion_frames() >> SPEED_SH;
    let (odx, ody) = (((t.step_dx(d) << SPEED_SH) * rate) >> 4, ((t.step_dy(d) << SPEED_SH) * rate) >> 4);
    let end = Pos::new(u.pos.x + nf * odx, u.pos.y + nf * ody);
    let (cx, cy) = Unit::cell_of(end, u.lx);
    if !u.unlimited && m.check_bar(cx, cy, u.lx, u.lx) {
        return; // CheckTerra (0x50a60d) failed
    }
    let kind = if u.stance == 0 {
        match (u.left_leg, t.motion_l.is_some(), t.motion_r.is_some()) {
            (true, true, _) | (false, true, false) => AnimKind::MotionL,
            (_, _, true) => AnimKind::MotionR,
            _ => AnimKind::Stand,
        }
    } else {
        let s = u.stance - 1;
        let (l, r) = (anim_frames(t, AnimKind::MotionLs(s)).is_some(), anim_frames(t, AnimKind::MotionRs(s)).is_some());
        match (u.left_leg, l, r) {
            (true, true, _) | (false, true, false) => AnimKind::MotionLs(s),
            (_, _, true) => AnimKind::MotionRs(s),
            // No walk of this stance: the normal walk (at the stance's rate).
            _ => match (u.left_leg, t.motion_l.is_some(), t.motion_r.is_some()) {
                (true, true, _) | (false, true, false) => AnimKind::MotionL,
                (_, _, true) => AnimKind::MotionR,
                _ => AnimKind::Stand,
            },
        }
    };
    u.dir = d;
    set_anim(u, t, kind);
    u.left_leg = !u.left_leg;
    u.vel = (odx >> SPEED_SH, ody >> SPEED_SH);
    u.pos.x += odx;
    u.pos.y += ody;
    u.in_motion = true;
    u.frame = FRM_DEC - 1;
    u.stand_time = 0;
}

/// `TryToStand` (0x50a8c5): stops, changes stance through the transition animations
/// (`#PATTACKi` up, `#UATTACKi` down, `#TRANSX3`/`#TRANS3X` around the reload stance 4),
/// shows `#PSTANDi` in a stance, and may start an idle animation (`rest`) in stance 0.
pub(crate) fn try_to_stand(u: &mut Unit, t: &ObjectType, rnd: &mut SyncRandom, rest: bool) {
    rnd.rando();
    u.stand_time = u.stand_time.wrapping_add(1);
    u.in_motion = false;
    if u.stance != u.local_stance {
        let (ns, ls) = (u.stance, u.local_stance);
        let bit = |s: u8| s > 0 && t.trans_x & (1 << (s - 1)) != 0;
        let (kind, reached) = if ls == 0 {
            (first_anim(t, &[AnimKind::PAttack(ns - 1), AnimKind::PStand(ns - 1)]), ns)
        } else if ns == 4 && bit(ls) && anim_frames(t, AnimKind::TransX3).is_some() {
            (AnimKind::TransX3, 4)
        } else if ls == 4 && ns != 0 && bit(ns) && anim_frames(t, AnimKind::Trans3X).is_some() {
            (AnimKind::Trans3X, ns)
        } else {
            (first_anim(t, &[AnimKind::UAttack(ls - 1)]), 0)
        };
        u.local_stance = reached;
        set_anim(u, t, kind);
        u.frame = 0;
        return;
    }
    if u.stance != 0 {
        let kind = first_anim(t, &[AnimKind::PStand(u.stance - 1)]);
        set_anim(u, t, kind);
        u.frame = 0;
        return;
    }
    if u.frame < u.anim_frames - FRM_DEC {
        return; // at stance 0 only a finished animation is replaced (0x50ae4e)
    }
    let mut kind = AnimKind::Stand;
    if rest && rnd.rando() < 512 {
        kind = if rnd.rando() < 16384 && t.rest.is_some() {
            AnimKind::Rest
        } else if t.rest1.is_some() {
            AnimKind::Rest1
        } else {
            AnimKind::Stand
        };
    }
    set_anim(u, t, kind);
    u.frame = 0;
}

/// `RemoveFools` (1.46 0x50e2f3; Fight Back 1.50 0x514b0a with the cell test 0x514518): every
/// friend (`nmask`) in the 3 × 3 block of 128 px buckets around the wanted cell that overlaps
/// it and is not dying is cleared out of the way. Whatever order it has does not matter:
/// - one that has stood more than 20 ticks with the mover's size swaps places with the mover
///   once its animation has finished (until then the mover waits);
/// - any other is set at once onto the nearest free cell (rings of up to 8 cells, the
///   original's `Rarr` tables approximated by square rings): no walk, it is shoved aside.
///
/// Enemies are left to `CheckMotionThroughEnemyAbility`.
fn remove_fools(world: &mut World, mover_idx: usize, cell: (i32, i32)) {
    let (mask, lx, me) = (world.units[mover_idx].nmask, world.units[mover_idx].lx, world.units[mover_idx].id);
    let (bx, by) = (cell.0 >> 3, cell.1 >> 3);
    let mut found = Vec::new();
    for y in by - 1..=by + 1 {
        for x in bx - 1..=bx + 1 {
            for &j in world.buckets.get(x, y) {
                let j = j as usize;
                let o = &world.units[j];
                if o.alive
                    && !o.building
                    && o.id != me
                    && o.death == 0
                    && !o.in_motion
                    && o.nmask & mask != 0
                    && o.inside_of.is_none()
                    && (2 * o.cell.0 + o.lx - (2 * cell.0 + lx)).abs() < o.lx + lx
                    && (2 * o.cell.1 + o.lx - (2 * cell.1 + lx)).abs() < o.lx + lx
                {
                    found.push(j);
                }
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    let map = world.map.clone();
    let t = world.catalog.clone();
    for j in found {
        if world.units[j].stand_time > 20 && world.units[j].lx == lx {
            if world.units[j].frame >= world.units[j].anim_frames - FRM_DEC {
                let (a, b) = (mover_idx.min(j), mover_idx.max(j));
                let (lo, hi) = world.units.split_at_mut(b);
                let (p, q) = (&mut lo[a], &mut hi[0]);
                std::mem::swap(&mut p.pos, &mut q.pos);
                std::mem::swap(&mut p.cell, &mut q.cell);
                std::mem::swap(&mut p.dir, &mut q.dir);
                // ACR: the original leaves the mover's old cell taken when the other one
                // walks freely (it reserves nothing), and nobody ever frees it.
                let o = &world.units[j];
                if o.unlimited {
                    world.occupancy.clr_bar(o.cell.0, o.cell.1, lx);
                    let m = &world.units[mover_idx];
                    world.occupancy.set_bar(m.cell.0, m.cell.1, lx);
                }
            }
            return;
        }
        let m = layer(&map, t.get(world.units[j].kind));
        let (cx, cy) = world.units[j].cell;
        let ol = world.units[j].lx;
        world.occupancy.clr_bar(cx, cy, ol);
        'rings: for r in 1..=8i32 {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let (x, y) = (cx + dx, cy + dy);
                    // Not back into the mover's way.
                    if (2 * x + ol - (2 * cell.0 + lx)).abs() < ol + lx
                        && (2 * y + ol - (2 * cell.1 + lx)).abs() < ol + lx
                    {
                        continue;
                    }
                    if !m.check_bar(x, y, ol, ol) && !world.occupancy.check_bar(x, y, ol, ol) {
                        let u = &mut world.units[j];
                        u.cell = (x, y);
                        u.pos = Pos::new(crate::path::cell_center(x, ol), crate::path::cell_center(y, ol));
                        break 'rings;
                    }
                }
            }
        }
        // One that walks freely reserves nothing (0x514a0b, 0x514a5d): its cell would stay
        // taken after it has walked on.
        if !world.units[j].unlimited {
            let (cx, cy) = world.units[j].cell;
            world.occupancy.set_bar(cx, cy, ol);
        }
    }
}

/// Integer square root, as `(int)sqrt(n)` for the sizes involved.
fn isqrt(n: i32) -> i32 {
    let mut r = 0;
    while (r + 1) * (r + 1) <= n {
        r += 1;
    }
    r
}

/// The options of a group move (`GroupSend` 0x4ac776 and the globals its callers set).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupMove {
    /// The facing at the end (`0x66aeb8` < 0x100); `None` faces the direction of travel.
    pub dir: Option<u8>,
    /// The order priority (bit 7 kept by the brigade orders, `& 0x7f` by the units).
    pub prio: u8,
    /// The order type of the free units (`ORD_*`; 3..7 send no free unit).
    pub ord: u8,
    /// `0x11eaf5c` (`SelSendTo` type bit 4): brigades take `dir` itself instead of turning
    /// by the group's turn.
    pub abs_dir: bool,
    /// The target offset along / across the direction of travel (pixels, `SGP_MoveToPoint`).
    pub offset: (i32, i32),
}

impl GroupMove {
    /// A plain move with priority `prio`, facing `dir` if given.
    pub fn new(dir: Option<u8>, prio: u8) -> Self {
        Self { dir, prio, ord: ORD_REPLACE, abs_dir: false, offset: (0, 0) }
    }
}

/// Group move (`GroupSend` 0x4ac776 with the planner `Place` 0x4ab607 and `Send` 0x4ac182):
/// brigade members move with their brigade, free units get slots of a grid `W` wide (across
/// the movement direction) and `D` deep centred on the target, matched to units by sorting
/// on the two axes so paths do not cross; every unit then routes on its own.
pub fn group_send(world: &mut World, ids: &[usize], x: i32, y: i32, dir: Option<u8>, prio: u8) {
    group_send_ex(world, ids, x, y, GroupMove::new(dir, prio));
}

/// [`group_send`] with all options of `GroupSend` (0x4ac776).
pub fn group_send_ex(world: &mut World, ids: &[usize], x: i32, y: i32, mv: GroupMove) {
    let prio = mv.prio;
    let mut brigades: Vec<u16> = ids.iter().filter_map(|&i| world.units[i].brigade).collect();
    brigades.sort_unstable();
    brigades.dedup();
    // At most 32 brigades take part (0x4ac997: `cmp [ebp-8], 0x20; jge`): the members of
    // the others are not free units either, so they stay where they are. The group-move
    // rule sends them all.
    if !world.rules.group_move {
        brigades.truncate(32);
    }
    let free: Vec<usize> = ids.iter().copied().filter(|&i| world.units[i].brigade.is_none()).collect();
    let (mut x16, mut y16) = (x << 4, y << 4);
    // The brigades' mean facing (0x4aca49..0x4acacf: the sum of their direction vectors / 4).
    let (mut bx, mut by) = (0i32, 0i32);
    for &b in &brigades {
        let d = world.brigades[usize::from(b)].dir;
        bx += crate::trig::cos(d) >> 2;
        by += crate::trig::sin(d) >> 2;
    }
    let mean_dir = get_dir(bx, by);
    // The direction of travel (0x4acbb9..0x4accad): the given facing, or from the centre of
    // all units to the target, snapped to the brigades' facing within 16.
    let (mut vx, mut vy) = (16, 16);
    let mut dir = mv.dir;
    if let Some(d) = mv.dir {
        (vx, vy) = (crate::trig::cos(d) << 4, crate::trig::sin(d) << 4);
    } else if !ids.is_empty() {
        let n = ids.len() as i64;
        let gx = (ids.iter().map(|&i| i64::from(world.units[i].pos.x)).sum::<i64>() / n) as i32;
        let gy = (ids.iter().map(|&i| i64::from(world.units[i].pos.y)).sum::<i64>() / n) as i32;
        (vx, vy) = (gx - x16, gy - y16);
        let d = get_dir(-vx, -vy);
        dir = Some(if (i32::from(d as i8) - i32::from(mean_dir as i8)).abs() < 16 { mean_dir } else { d });
    }
    // The offset along and across that direction (0x4accbd).
    let (ox, oy) = mv.offset;
    if ox != 0 || oy != 0 {
        let n = (f64::from(vx) * f64::from(vx) + f64::from(vy) * f64::from(vy)).sqrt() as i32;
        if n != 0 {
            let (ux, uy) = ((vx << 8) / n, (vy << 8) / n);
            x16 += ((ox * ux) >> 4) - ((oy * uy) >> 4);
            y16 += ((oy * ux) >> 4) + ((ox * uy) >> 4);
        }
    }
    let turn = dir.map_or(0, |d| d.wrapping_sub(mean_dir));
    // Group-move rule: several formations get their own places (`group_places`), and the
    // loose units stand behind them instead of on the same point.
    let mut free_target = (x16, y16);
    if world.rules.group_move && brigades.len() > 1 {
        let d = dir.unwrap_or(mean_dir);
        let (places, back) = group_places(world, &brigades, x16 >> 4, y16 >> 4, d);
        for (b, px, py) in places {
            world.brigades[usize::from(b)].att_enm = prio & 0x7f == 0;
            crate::formation::send(world, usize::from(b), px << 4, py << 4, Some(d));
            crate::formation::cancel_stand_ground(world, usize::from(b), false);
        }
        if !free.is_empty() {
            // The front of the loose units' grid one gap behind the last formation.
            let (fx, fy) = (crate::trig::cos(d), crate::trig::sin(d));
            let grid = place(world, &free, x16, y16, vx, vy);
            let front = grid.iter().map(|&(_, (sx, sy))| ((sx - x16) * fx + (sy - y16) * fy) >> 8).max().unwrap_or(0);
            let shift = front + ((back + GROUP_ROW_GAP) << 4);
            free_target = (x16 - ((shift * fx) >> 8), y16 - ((shift * fy) >> 8));
        }
    } else if !brigades.is_empty() {
        let centers: Vec<(i32, i32)> = brigades
            .iter()
            .map(|&b| crate::formation::center(world, usize::from(b)).map_or((x, y), |c| (c.0 >> 4, c.1 >> 4)))
            .collect();
        let n = centers.len() as i32;
        let gx = centers.iter().map(|c| c.0).sum::<i32>() / n;
        let gy = centers.iter().map(|c| c.1).sum::<i32>() / n;
        let (tc, ts) = (crate::trig::cos(turn), crate::trig::sin(turn));
        for (&b, c) in brigades.iter().zip(&centers) {
            // Each brigade keeps its place relative to the group, turned with it (0x4ace11);
            // places over 1000 px away are cut to 256 px.
            let (mut dx, mut dy) = (c.0 - gx, c.1 - gy);
            let nd = norma(dx, dy);
            if nd > 1000 {
                (dx, dy) = ((dx << 8) / nd, (dy << 8) / nd);
            }
            let bx = (x16 >> 4) + ((dx * tc - dy * ts) >> 8);
            let by = (y16 >> 4) + ((dx * ts + dy * tc) >> 8);
            let bdir = if mv.abs_dir {
                dir.unwrap_or(0)
            } else {
                world.brigades[usize::from(b)].dir.wrapping_sub(mean_dir).wrapping_add(dir.unwrap_or(0))
            };
            // An attack-move (priority & 0x7f == 0) lets a formation fight on the way (AttEnm).
            world.brigades[usize::from(b)].att_enm = prio & 0x7f == 0;
            crate::formation::send(world, usize::from(b), bx << 4, by << 4, Some(bdir));
            // Every brigade sent stops standing ground, with its normal bonuses (0x4ad0b5).
            crate::formation::cancel_stand_ground(world, usize::from(b), false);
        }
    }
    if free.is_empty() {
        return;
    }
    let (x16, y16) = free_target;
    let slots = place(world, &free, x16, y16, vx, vy);
    let map = world.map.clone();
    for (i, (sx, sy)) in slots {
        // Planner.Send (0x4ac20d) ends stand ground of every free unit it sends.
        world.units[i].stand_ground = false;
        let sw = stance_walker(world, i);
        let areas = Routes::of(&map, world.catalog.get(world.units[i].kind));
        let (dx, dy) = ((sx - x16) >> 4, (sy - y16) >> 4);
        let (tx, ty) = (x16 >> 4, y16 >> 4);
        let Some(d) = dir else {
            smart_send_to_ex(&mut world.units[i], areas, tx, ty, dx, dy, prio, mv.ord, sw);
            continue;
        };
        // With a facing, the unit turns to it after the move (0x4ac249): type 0 and 2
        // append the turn behind the move, type 1 puts it in front before the move goes in
        // front of it; other types send nothing.
        match mv.ord {
            ORD_REPLACE | ORD_APPEND => {
                smart_send_to_ex(&mut world.units[i], areas, tx, ty, dx, dy, prio, mv.ord, sw);
                turn_to(world, i, d);
            }
            ORD_FRONT => {
                turn_to_front(world, i, d);
                smart_send_to_ex(&mut world.units[i], areas, tx, ty, dx, dy, prio, ORD_FRONT, sw);
            }
            _ => {}
        }
    }
}

/// Group-move rule: the gap between formations one behind the other (px, about 3 m).
const GROUP_ROW_GAP: i32 = 96;
/// Group-move rule: the gap between formations side by side (px).
const GROUP_SIDE_GAP: i32 = 32;
/// Group-move rule: lines stand this many deep (fewer lines: one row each).
const GROUP_LINE_ROWS: usize = 3;
/// Group-move rule: rows of lines wider than this (px) make the block deeper instead.
const GROUP_MAX_FRONT: i32 = 2400;

/// Group-move rule (not in the original, which keeps each formation's place relative to
/// the group, 0x4ace11): places for several formations sent to `(x, y)` (px) facing `dir`.
/// Lines (wider than deep) stand three deep, one behind the other with a gap, as many
/// side by side as needed (deeper once a row would be wider than `GROUP_MAX_FRONT`);
/// columns and squares stand side by side behind them. The formations most to the front
/// take the front row and, within a row, keep their order across the way, so their paths
/// do not cross. The block is centred on the target.
/// Returns `(brigade, x, y)` in px and how far the block reaches behind the target (px).
fn group_places(world: &World, brigades: &[u16], x: i32, y: i32, dir: u8) -> (Vec<(u16, i32, i32)>, i32) {
    let (fx, fy) = (crate::trig::cos(dir), crate::trig::sin(dir));
    // Across the way, to the right of the facing.
    let (ax, ay) = (-fy, fx);
    struct F {
        b: u16,
        w: i32,
        d: i32,
        along: i64,
        across: i64,
    }
    let mut lines = Vec::new();
    let mut columns = Vec::new();
    for &b in brigades {
        let br = &world.brigades[usize::from(b)];
        let (w, d) = world.formations.shapes.get(br.shape).map_or((32, 32), crate::formation::Shape::extent);
        let (cx, cy) = crate::formation::center(world, usize::from(b)).map_or((x, y), |c| (c.0 >> 4, c.1 >> 4));
        let along = i64::from(cx) * i64::from(fx) + i64::from(cy) * i64::from(fy);
        let across = i64::from(cx) * i64::from(ax) + i64::from(cy) * i64::from(ay);
        let f = F { b, w, d, along, across };
        if w > d { lines.push(f) } else { columns.push(f) }
    }
    // Rows from the front: `(members, depth)`.
    let mut rows: Vec<Vec<F>> = Vec::new();
    if !lines.is_empty() {
        // Three deep, or deeper when the rows would grow wider than `GROUP_MAX_FRONT`.
        let n = lines.len();
        let widest = lines.iter().map(|f| f.w).max().unwrap_or(1);
        let fit = usize::try_from(GROUP_MAX_FRONT / (widest + GROUP_SIDE_GAP)).unwrap_or(0).max(1);
        let depth = n.min(GROUP_LINE_ROWS).max(n.div_ceil(fit));
        let per_row = n.div_ceil(depth);
        lines.sort_by_key(|f| (std::cmp::Reverse(f.along), f.b));
        let mut it = lines.into_iter();
        for _ in 0..depth {
            let row: Vec<F> = it.by_ref().take(per_row).collect();
            if !row.is_empty() {
                rows.push(row);
            }
        }
    }
    if !columns.is_empty() {
        rows.push(columns);
    }
    let row_depth: Vec<i32> = rows.iter().map(|r| r.iter().map(|f| f.d).max().unwrap_or(0)).collect();
    let total = row_depth.iter().sum::<i32>() + GROUP_ROW_GAP * (rows.len() as i32 - 1);
    let mut out = Vec::with_capacity(brigades.len());
    // Distance of the current row's front edge ahead of the target.
    let mut front = total / 2;
    for (mut row, rd) in rows.into_iter().zip(row_depth) {
        row.sort_by_key(|f| (f.across, f.b));
        let width = row.iter().map(|f| f.w).sum::<i32>() + GROUP_SIDE_GAP * (row.len() as i32 - 1);
        let mut left = -width / 2;
        let along = front - rd / 2;
        for f in row {
            let across = left + f.w / 2;
            left += f.w + GROUP_SIDE_GAP;
            out.push((f.b, x + ((along * fx + across * ax) >> 8), y + ((along * fy + across * ay) >> 8)));
        }
        front -= rd + GROUP_ROW_GAP;
    }
    (out, total - total / 2)
}

/// 0x41bfdb with order type 1: a turn to `dir` put in front of the orders.
fn turn_to_front(world: &mut World, i: usize, dir: u8) {
    let u = &world.units[i];
    let t = world.catalog.get(u.kind);
    if t.transport || t.motion_style == crate::catalog::MotionStyle::NewShips || t.building || u.unlimited {
        return;
    }
    world.units[i].orders.push(Order::Turn { dir });
}

/// 0x41bfdb with order type 2: a turn to `dir` appended to the orders (not for transports,
/// `NEWSHEEPS` ships or buildings).
pub fn turn_to(world: &mut World, i: usize, dir: u8) {
    let u = &world.units[i];
    let t = world.catalog.get(u.kind);
    if t.transport || t.motion_style == crate::catalog::MotionStyle::NewShips || t.building || u.unlimited {
        return;
    }
    world.units[i].orders.insert(0, Order::Turn { dir });
}

fn catalog_rotate(world: &World, i: usize) -> i32 {
    world.catalog.get(world.units[i].kind).rotate
}

/// The turn link (0x41bd0d, units without `COMPLEXROTATE`): within `ROTATE` of the target
/// direction the unit faces it and the order ends, otherwise it turns by `ROTATE`.
fn turn_link(u: &mut Unit, step: i32, dir: u8) {
    // The finished move left no destination (`DestX = -1`).
    u.dest = None;
    let dd = u.dir.wrapping_sub(dir) as i8;
    if i32::from(dd).abs() <= step {
        u.dir = dir;
        u.pop_order();
    } else if dd > 0 {
        u.dir = u.dir.wrapping_sub(step as u8);
    } else {
        u.dir = u.dir.wrapping_add(step as u8);
    }
}

/// `Patrol` (planner 0x4ac45d, order 0x4ea2c0): each free unit patrols between where it
/// stands and its place in a group move to `(x, y)`; it keeps its stand-ground state.
pub fn patrol(world: &mut World, ids: &[usize], x: i32, y: i32) {
    let free: Vec<usize> = ids.iter().copied().filter(|&i| world.units[i].brigade.is_none()).collect();
    if free.is_empty() {
        return;
    }
    let n = free.len() as i64;
    let (x16, y16) = (x << 4, y << 4);
    let gx = (free.iter().map(|&i| i64::from(world.units[i].pos.x)).sum::<i64>() / n) as i32;
    let gy = (free.iter().map(|&i| i64::from(world.units[i].pos.y)).sum::<i64>() / n) as i32;
    for (i, (sx, sy)) in place(world, &free, x16, y16, gx - x16, gy - y16) {
        let u = &mut world.units[i];
        if u.unlimited {
            continue;
        }
        u.orders.clear();
        u.path.clear();
        u.orders.push(Order::Patrol { a: u.pos.pixels(), b: (sx >> 4, sy >> 4), back: true });
        u.prio = 0;
    }
}

/// `PatrolLink` (0x4ea3f0): the next leg, a priority-0 move put in front of the patrol.
fn patrol_link(world: &mut World, i: usize) {
    let map = world.map.clone();
    let areas = Routes::of(&map, world.catalog.get(world.units[i].kind));
    let sw = stance_walker(world, i);
    let u = &mut world.units[i];
    let Some(Order::Patrol { a, b, back }) = u.orders.last_mut() else { return };
    let (tx, ty) = if *back { *a } else { *b };
    *back = !*back;
    u.prio = 0;
    smart_send_to_ex(u, areas, tx, ty, 0, 0, 0, ORD_FRONT, sw);
}

/// Whether a unit walks in stance 1 on attack-moves: it has `#MOTION_L0` and no `FASTUNIT`.
fn stance_walker(world: &World, i: usize) -> bool {
    let t = world.catalog.get(world.units[i].kind);
    !t.fast_unit && anim_frames(t, AnimKind::MotionLs(0)).is_some()
}

/// The planner `Place` (0x4ab607): returns `(unit index, slot position in 1/16 px)`.
fn place(world: &World, ids: &[usize], x: i32, y: i32, vx: i32, vy: i32) -> Vec<(usize, (i32, i32))> {
    let (mut vx, vy) = (vx >> 4, vy >> 4);
    if vx == 0 && vy == 0 {
        vx = 1;
    }
    let mut units: Vec<usize> = ids.iter().copied().filter(|&i| world.units[i].living()).collect();
    let n = units.len() as i32;
    if n == 0 {
        return Vec::new();
    }
    let s = isqrt(n);
    let (mut w, mut d) = (2 * s, s >> 1);
    if n < 4 {
        (d, w) = (1, n);
    }
    for _ in 0..2 {
        if d * w < n {
            if d * w + d >= n {
                w += 1;
            } else if d * w + w >= n {
                d += 1;
            } else {
                w += 1;
                d += 1;
            }
        }
    }
    let (px, py) = (vy, -vx);
    let key = |i: usize, a: i32, b: i32| {
        let p = world.units[i].pos;
        i64::from(p.x >> 5) * i64::from(a >> 4) + i64::from(p.y >> 5) * i64::from(b >> 4)
    };
    units.sort_by_key(|&i| key(i, px, py));
    for chunk in units.chunks_mut(d.max(1) as usize) {
        chunk.sort_by_key(|&i| key(i, -py, px));
    }
    let catalog = &world.catalog;
    let first = world.units[units[0]].kind;
    let mixed = units.iter().any(|&i| world.units[i].kind != first);
    let mut r2 = units.iter().map(|&i| catalog.get(world.units[i].kind).radius2 << 4).max().unwrap_or(0);
    if mixed {
        r2 = r2.min(256);
    }
    let sp = 4 * r2;
    let nn = norma(px, py).max(1);
    let (sx, sy) = (px * sp / nn, py * sp / nn);
    // Rows one behind the other along the way: as far apart as across, except under the
    // body-spacing rule, where a horse (2.4 m = 72 px long) needs more than the original
    // 4 x GEOMETRY radius (60 px for every rider) nose to tail: 76 px (2.53 m).
    let along = if world.rules.body_spacing
        && units.iter().any(|&i| crate::spacing::is_rider(catalog.get(world.units[i].kind)))
    {
        sp.max(crate::spacing::RIDER_ROW)
    } else {
        sp
    };
    let (tx, ty) = (px * along / nn, py * along / nn);
    let cx0 = ((w - 1) * sx - (d - 1) * ty) >> 1;
    let cy0 = ((d - 1) * tx + (w - 1) * sy) >> 1;
    let mut out = Vec::with_capacity(units.len());
    let mut k = 0;
    for i in 0..w {
        for j in 0..d {
            if let Some(&u) = units.get(k) {
                out.push((u, (x + i * sx - j * ty - cx0, y + j * tx + i * sy - cy0)));
                k += 1;
            }
        }
    }
    out
}

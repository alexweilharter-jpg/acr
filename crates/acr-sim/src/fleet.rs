//! The computer players' warships (Brigade.cpp; the addresses are those of Fight Back's
//! `dmcr.exe` 1.50). Every ship of a computer player that is neither a transport nor a fishing
//! boat gets a brigade with the fleet order (`RegisterNewUnit` 0x42e55e, link 0x42341e). Fleets
//! that meet join, go for enemy ships and enemy coasts they are strong enough for, and cruise
//! otherwise. `docs/simulation.md`, "Fleets of the computer players", has the rules.
//!
//! What a nation knows of its enemies ([`Watch`]) is refreshed every 256 ticks, and only while
//! it has a fleet.
//!
//! ACR differs from the original where that is wrong: the coasts are looked up by water area
//! (0x42b466 mixes them up with the land areas), buildings are attacked only if they are an
//! enemy's (the original shells those of nation 0, 0x4217e7, and galleys attack any mine,
//! 0x420bdf), and an enemy nobody of the fleet can attack does not hold it.

use serde::{Deserialize, Serialize};

use crate::catalog::{Medium, ObjectType, usage};
use crate::combat::{Placement, attack_obj_times};
use crate::fixed::Pos;
use crate::formation::BOrder;
use crate::map::AreaGraph;
use crate::trig::norma;
use crate::world::{EntityId, Order, Unit, World};

/// `SetAIProperty` bit 1: new ships join the fleet (0x42e9b3).
const PROPERTY_FLEET: u8 = 1 << 1;
/// Priority of a fleet's orders to its ships.
const PRIO: u8 = 0x90;
/// Enemy ships a nation keeps in mind (0x42bccd).
const MAX_SHIPS: usize = 0x80;
/// Ships closer to a cluster than this belong to it (1/16 px, 0x42c1ac), and how many clusters.
const CLUSTER_GAP: i32 = 0x3e80;
const MAX_CLUSTERS: usize = 0x40;
/// Distance between the ships of a fleet under way (px, 0x4227f4).
const SPACING: i32 = 384;
/// A ship this close to its place has arrived (1/16 px, 0x421eac).
const ARRIVED: i32 = 0x960;
/// Ticks the others get after the first ship arrived (0x421f49).
const STRAGGLERS: u64 = 350;
/// Animals.
const NATURE: u8 = 7;

/// An enemy ship as last seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Ship {
    pos: Pos,
    force: i32,
}

/// Enemy ships close together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Cluster {
    min: (i32, i32),
    max: (i32, i32),
    sum: (i64, i64),
    ships: i64,
    /// The water area of their centre.
    area: u16,
}

/// What a computer player knows of its enemies at sea (0x6dffa4 per nation).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watch {
    /// The force of all enemy ships (+0x21ae).
    force: i32,
    /// The force of the enemy ships in and next to each water area (+0x21b2).
    danger: Vec<i32>,
    clusters: Vec<Cluster>,
    /// The water areas off enemy towers and crowds (+0xb1a).
    coast: Vec<u16>,
}

/// The fleet order of a brigade.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fleet {
    /// Galleys sail apart from the other ships (Brigade+0x1f).
    pub galleys: bool,
    /// The water area the fleet is in or on its way to (+0x11, Brigade+0x24).
    pub area: u16,
    /// The leg under way (0x421dbb).
    pub leg: Option<Leg>,
    /// The ship the fleet fights (Brigade+0x47).
    pub target: Option<EntityId>,
}

/// One leg of a fleet's way, from water area to water area.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Leg {
    /// The place of each ship (1/16 px).
    pub places: Vec<(EntityId, Pos)>,
    /// When the first ship arrived.
    pub since: Option<u64>,
}

/// The force of a ship (0x42bb87); a transport with more than 10 units aboard counts too
/// (0x42bd50).
fn force(w: &World, u: &Unit) -> i32 {
    let t = w.catalog.get(u.kind);
    match t.role.usage {
        _ if t.transport => {
            if u.inside.len() > 10 {
                10
            } else {
                0
            }
        }
        usage::LINKOR => 12,
        usage::FREGAT | usage::GALERA | usage::SHEBEKA => 5,
        usage::IAXTA => 2,
        _ => 0,
    }
}

/// Whether a type is a ship that fights, by its `USAGE`.
pub fn is_warship(t: &ObjectType) -> bool {
    matches!(t.role.usage, usage::LINKOR | usage::FREGAT | usage::GALERA | usage::IAXTA | usage::SHEBEKA)
}

fn is_enemy(u: &Unit, nation: u8) -> bool {
    u.owner != NATURE && u.nmask >> (nation & 7) & 1 == 0
}

fn area_of(areas: &AreaGraph, p: Pos) -> Option<u16> {
    Some(areas.area_at(p.x >> 10, p.y >> 10)).filter(|&a| usize::from(a) < areas.count)
}

fn distance(a: Pos, b: Pos) -> i32 {
    norma(a.x - b.x, a.y - b.y)
}

/// The brigades of `owner` with a fleet order.
fn fleets(w: &World, owner: u8) -> impl Iterator<Item = (usize, &Fleet)> {
    w.brigades.iter().enumerate().filter(move |(_, b)| b.alive && b.owner == owner).filter_map(|(i, b)| {
        match b.orders.last() {
            Some(BOrder::Fleet(f)) => Some((i, f.as_ref())),
            _ => None,
        }
    })
}

fn fleet(w: &mut World, b: usize) -> &mut Fleet {
    match w.brigades[b].orders.last_mut() {
        Some(BOrder::Fleet(f)) => f,
        _ => unreachable!("not a fleet"),
    }
}

/// The ships of a fleet that still sail for its nation, by index.
fn members(w: &World, b: usize) -> Vec<usize> {
    let br = &w.brigades[b];
    let ship = |id: EntityId| w.units.get(id.0 as usize).filter(|u| u.id == id && u.living() && u.owner == br.owner);
    br.members.iter().filter_map(|m| ship((*m)?)).map(|u| u.id.0 as usize).collect()
}

/// `RegisterNewUnit` for ships (0x42e99a): a warship of a computer player gets its own fleet.
pub fn register(w: &mut World, i: usize) {
    let u = &w.units[i];
    let t = w.catalog.get(u.kind);
    let n = usize::from(u.owner & 7);
    if !w.ai[n] || u.building || t.medium != Medium::Water || t.transport || t.role.usage == usage::FISHER {
        return;
    }
    if w.desant.cities[n].properties & PROPERTY_FLEET == 0 {
        return;
    }
    let Some(area) = w.map.water_areas.as_ref().and_then(|g| area_of(g, u.pos)) else { return };
    let order = Fleet { galleys: t.role.usage == usage::GALERA, area, leg: None, target: None };
    let (owner, id) = (u.owner, u.id);
    crate::formation::command_brigade(w, owner, vec![Some(id)], BOrder::Fleet(Box::new(order)));
}

/// Every tick: ships without a brigade join in (`EnumUnits` 0x42f16a: those the map started
/// with, or that changed hands), and one nation's watch is refreshed.
pub fn tick(w: &mut World) {
    let nation = (w.tick.0 & 7) as u8;
    if w.ai[usize::from(nation)] {
        let catalog = w.catalog.clone();
        let ship =
            |u: &Unit| u.owner == nation && !u.building && catalog.get(u.kind).medium == Medium::Water && u.living();
        let known = |id: EntityId| w.brigades.iter().any(|b| b.alive && b.members.contains(&Some(id)));
        let new: Vec<usize> = w.units.iter().filter(|u| ship(u) && !known(u.id)).map(|u| u.id.0 as usize).collect();
        for i in new {
            crate::desant::register_new_unit(w, i);
        }
    }
    let nation = (w.tick.0 >> 5 & 7) as u8;
    let part = w.tick.0 & 31;
    if (part == 9 || part == 15) && fleets(w, nation).next().is_some() {
        let Some(areas) = w.map.clone().water_areas.clone() else { return };
        let mut watch = std::mem::take(&mut w.fleets[usize::from(nation)]);
        if part == 9 {
            watch.coast = coasts(w, &areas, nation);
        } else {
            watch_ships(w, &areas, nation, &mut watch);
        }
        w.fleets[usize::from(nation)] = watch;
    }
}

/// The enemy ships, their clusters and the danger of the water areas (0x42bc16, 0x42c000).
fn watch_ships(w: &World, areas: &AreaGraph, nation: u8, watch: &mut Watch) {
    let ships: Vec<Ship> = w
        .living()
        .filter(|u| !u.building && is_enemy(u, nation) && w.catalog.get(u.kind).medium == Medium::Water)
        .map(|u| Ship { pos: u.pos, force: force(w, u) })
        .filter(|s| s.force != 0)
        .take(MAX_SHIPS)
        .collect();
    watch.force = ships.iter().map(|s| s.force).sum();
    watch.danger = vec![0; areas.count];
    watch.clusters.clear();
    for s in &ships {
        if let Some(a) = area_of(areas, s.pos).map(usize::from) {
            watch.danger[a] += s.force;
            for &l in &areas.links[a] {
                watch.danger[usize::from(l)] += s.force;
            }
        }
        let (x, y) = (s.pos.x, s.pos.y);
        let gap = |c: &Cluster| norma(x - x.clamp(c.min.0, c.max.0), y - y.clamp(c.min.1, c.max.1));
        if let Some(c) = watch.clusters.iter_mut().find(|c| gap(c) < CLUSTER_GAP) {
            c.min = (c.min.0.min(x), c.min.1.min(y));
            c.max = (c.max.0.max(x), c.max.1.max(y));
            c.sum = (c.sum.0 + i64::from(x), c.sum.1 + i64::from(y));
            c.ships += 1;
        } else if watch.clusters.len() < MAX_CLUSTERS {
            let sum = (i64::from(x), i64::from(y));
            watch.clusters.push(Cluster { min: (x, y), max: (x, y), sum, ships: 1, area: 0xFFFF });
        }
    }
    for c in &mut watch.clusters {
        let centre = Pos::new((c.sum.0 / c.ships) as i32, (c.sum.1 / c.ships) as i32);
        c.area = area_of(areas, centre).unwrap_or(0xFFFF);
    }
}

/// The water areas off enemy coasts (0x42b466): in cells of 256 px, more than 8 enemies on land
/// (a gun counts as 8) or a tower draw the fleets from up to 4 cells away.
fn coasts(w: &World, areas: &AreaGraph, nation: u8) -> Vec<u16> {
    const CELL: i32 = 12;
    const REACH: i32 = 4;
    let side = 30i32 << w.map.shift;
    let mut crowd = vec![0i32; (side * side) as usize];
    let at = |x: i32, y: i32| ((0..side).contains(&x) && (0..side).contains(&y)).then_some((y * side + x) as usize);
    for u in w.living().filter(|u| is_enemy(u, nation)) {
        let t = w.catalog.get(u.kind);
        let weight = match (u.building, t.medium) {
            (true, _) if t.role.usage == usage::TOWER => 9,
            (false, Medium::Land) if t.role.artillery => 8,
            (false, Medium::Land) => 1,
            _ => continue,
        };
        if let Some(c) = at(u.pos.x >> CELL, u.pos.y >> CELL) {
            crowd[c] += weight;
        }
    }
    let near = |x: i32, y: i32| {
        (-REACH..=REACH).any(|dy| (-REACH..=REACH).any(|dx| at(x + dx, y + dy).is_some_and(|c| crowd[c] > 8)))
    };
    (0..areas.count).filter(|&a| near(areas.centers[a].0 >> 2, areas.centers[a].1 >> 2)).map(|a| a as u16).collect()
}

/// The most dangerous area on the way (0x42bf6d), at most 30.
fn way_danger(areas: &AreaGraph, watch: &Watch, mut from: u16, to: u16) -> i32 {
    let mut worst = 0;
    while from != to {
        from = areas.next_hop(from, to);
        if usize::from(from) >= areas.count {
            break;
        }
        worst = worst.max(watch.danger.get(usize::from(from)).copied().unwrap_or(0));
    }
    worst.min(30)
}

/// The length of the way between two water areas (64 px cells), `None` without one.
fn way(areas: &AreaGraph, from: u16, to: u16) -> Option<i32> {
    if from == to {
        return Some(0);
    }
    let d = areas.dist.get(usize::from(from) * areas.count + usize::from(to)).copied()?;
    Some(i32::from(d)).filter(|&d| d < 10_000)
}

/// Whether fleet `b` is the nearest one to `area` (0x423047; of the same kind: 0x42312e,
/// 0x42331f).
fn is_nearest(w: &World, areas: &AreaGraph, b: usize, area: u16, same_kind: bool) -> bool {
    let br = &w.brigades[b];
    let Some(BOrder::Fleet(own)) = br.orders.last() else { return false };
    fleets(w, br.owner)
        .filter(|(_, f)| !same_kind || f.galleys == own.galleys)
        .filter_map(|(i, f)| Some((way(areas, area, f.area)?, i)))
        .min()
        .is_some_and(|(_, i)| i == b)
}

/// The fleet order, once per city tick (0x42341e).
pub fn link(w: &mut World, b: usize) {
    if w.peace.active() {
        return;
    }
    let ships = members(w, b);
    if ships.is_empty() {
        disband(w, b);
        return;
    }
    w.brigades[b].members = ships.iter().map(|&i| Some(w.units[i].id)).collect();
    if attack(w, b, &ships) {
        return;
    }
    if fleet(w, b).leg.is_some() {
        sail_on(w, b);
        return;
    }
    let Some(areas) = w.map.clone().water_areas.clone() else { return };
    let (owner, own) = (w.brigades[b].owner, fleet(w, b).clone());
    let max = if own.galleys {
        100
    } else {
        match w.fleets[usize::from(owner)].force {
            ..=15 => 3,
            16..=25 => 6,
            26..=40 => 12,
            _ => 100,
        }
    };
    if ships.len() > max {
        split(w, b, max);
        return;
    }
    let near = fleets(w, owner).find(|&(o, f)| {
        o != b
            && f.galleys == own.galleys
            && w.brigades[o].members.len() + ships.len() <= max
            && way(&areas, f.area, own.area).is_some_and(|d| d < 0x18)
    });
    if let Some((o, _)) = near {
        // The smaller fleet joins the larger one.
        let (from, to) = if ships.len() >= w.brigades[o].members.len() { (o, b) } else { (b, o) };
        let moved = std::mem::take(&mut w.brigades[from].members);
        w.brigades[to].members.extend(moved);
        disband(w, from);
        return;
    }
    let strength: i32 = ships.iter().map(|&i| force(w, &w.units[i])).sum();
    let goal = match goal(w, &areas, b, &ships, strength, max) {
        Some(a) => a,
        None if galley_attack(w, &ships) => return,
        None => match cruise(w, &areas, b, strength) {
            Some(a) => a,
            None => return,
        },
    };
    let hop = areas.next_hop(own.area, goal);
    if goal == own.area || usize::from(hop) >= areas.count {
        return;
    }
    let (x, y) = areas.centers[usize::from(hop)];
    let leg = set_sail(w, &ships, Pos::new(x << 10, y << 10));
    let f = fleet(w, b);
    f.area = hop;
    f.leg = Some(leg);
}

fn disband(w: &mut World, b: usize) {
    let br = &mut w.brigades[b];
    br.members.clear();
    br.orders.clear();
    br.alive = false;
}

/// Ships beyond the size a fleet needs against the enemies' force form a new one (0x423550).
fn split(w: &mut World, b: usize, max: usize) {
    let rest = w.brigades[b].members.split_off(max);
    let (owner, own) = (w.brigades[b].owner, fleet(w, b).clone());
    let area =
        rest[0].and_then(|id| area_of(w.map.water_areas.as_ref()?, w.units[id.0 as usize].pos)).unwrap_or(own.area);
    let order = Fleet { galleys: own.galleys, area, leg: None, target: None };
    crate::formation::command_brigade(w, owner, rest, BOrder::Fleet(Box::new(order)));
}

/// Where the fleet goes: to the enemy ships it is strong enough for (0x42398c), else to a fleet
/// at least as large to join (0x42383f).
fn goal(w: &World, areas: &AreaGraph, b: usize, ships: &[usize], strength: i32, max: usize) -> Option<u16> {
    let br = &w.brigades[b];
    let Some(BOrder::Fleet(own)) = br.orders.last() else { return None };
    let watch = &w.fleets[usize::from(br.owner)];
    let mut best: Option<(i32, u16)> = None;
    for c in watch.clusters.iter().filter(|c| c.area != 0xFFFF) {
        let Some(d) = way(areas, own.area, c.area).filter(|&d| best.is_none_or(|(b, _)| d < b)) else { continue };
        let danger = way_danger(areas, watch, own.area, c.area);
        let danger = danger - danger / 2;
        if strength < danger && d >= 0x14 {
            continue;
        }
        // One fleet is enough for a small group.
        if danger > 8 || is_nearest(w, areas, b, c.area, false) {
            best = Some((d, c.area));
        }
    }
    if best.is_none() {
        best = fleets(w, br.owner)
            .filter(|&(o, f)| {
                let others = w.brigades[o].members.len();
                o != b && f.galleys == own.galleys && others >= ships.len() && others + ships.len() <= max
            })
            .filter_map(|(_, f)| Some((way(areas, own.area, f.area)?, f.area)))
            .filter(|&(_, a)| {
                let danger = way_danger(areas, watch, own.area, a);
                strength >= danger - danger / 4
            })
            .min_by_key(|&(d, _)| d);
    }
    best.map(|(_, a)| a)
}

/// Without a goal: big ships go to the nearest enemy coast (0x423be6), and any fleet tries three
/// areas at random and takes one it is the nearest to (0x423da0).
fn cruise(w: &mut World, areas: &AreaGraph, b: usize, strength: i32) -> Option<u16> {
    let (owner, own) = (w.brigades[b].owner, fleet(w, b).clone());
    if !own.galleys {
        let watch = &w.fleets[usize::from(owner)];
        let mut best: Option<(i32, u16)> = None;
        for &a in &watch.coast {
            let Some(d) = way(areas, own.area, a).filter(|&d| best.is_none_or(|(b, _)| d < b)) else { continue };
            let danger = way_danger(areas, watch, own.area, a);
            if strength >= danger - danger / 4 && (danger > 10 || is_nearest(w, areas, b, a, true)) {
                best = Some((d, a));
            }
        }
        if best.is_some() {
            return best.map(|(_, a)| a);
        }
    }
    (0..3).find_map(|_| {
        let a = ((w.random.rando() as usize * areas.count) >> 15) as u16;
        is_nearest(w, areas, b, a, true).then_some(a)
    })
}

/// The smallest and the largest distance a ship shoots at (px).
fn range(w: &World, u: &Unit) -> (i32, i32) {
    let adv = w.adv(u.owner, u.kind);
    let usable = || adv.attacks.iter().filter(|a| a.usable());
    (usable().map(|a| a.radius.0).min().unwrap_or(0), usable().map(|a| a.radius.1).max().unwrap_or(0))
}

/// `true` if somebody of the fleet fights: the nearest enemy ship within reach (0x421926), or a
/// building for the ships that bombard (`AISHIP B`), 10 shots at a time.
fn attack(w: &mut World, b: usize, ships: &[usize]) -> bool {
    let nation = w.brigades[b].owner;
    let n = ships.len() as i64;
    let sum = |f: fn(&Pos) -> i32| ships.iter().map(|&i| i64::from(f(&w.units[i].pos))).sum::<i64>();
    let centre = Pos::new((sum(|p| p.x) / n) as i32, (sum(|p| p.y) / n) as i32);
    let reach =
        ships.iter().map(|&i| distance(w.units[i].pos, centre) + (range(w, &w.units[i]).1 << 4)).max().unwrap_or(0);
    let near = |u: &Unit| distance(u.pos, centre) < reach;
    let old = fleet(w, b).target.and_then(|id| w.unit(id)).filter(|u| u.living() && is_enemy(u, nation) && near(u));
    let target = old.map(|u| u.id).or_else(|| {
        w.living()
            .filter(|u| !u.building && is_enemy(u, nation) && force(w, u) != 0 && near(u))
            .min_by_key(|u| distance(u.pos, centre))
            .map(|u| u.id)
    });
    fleet(w, b).target = target;
    if let Some(target) = target {
        let mut fights = false;
        for &i in ships {
            if w.units[i].target() == Some(target) {
                fights = true;
                continue;
            }
            if w.units[i].target().is_some() {
                w.units[i].pop_order();
            }
            fights |= attack_obj_times(w, i, target.0 as usize, PRIO, Placement::Front, 0);
        }
        if fights {
            return true;
        }
        fleet(w, b).target = None;
    } else {
        // Nobody left: attacks without an end stop.
        for &i in ships {
            if matches!(w.units[i].orders.last(), Some(Order::Attack { times: 0, .. })) {
                w.units[i].pop_order();
            }
        }
    }
    bombard(w, nation, ships, centre, reach)
}

/// Ships that bombard (0x4215fe) shell the nearest enemy tower within reach, now and then any
/// building.
fn bombard(w: &mut World, nation: u8, ships: &[usize], centre: Pos, reach: i32) -> bool {
    let catalog = w.catalog.clone();
    let gun = |w: &World, i: usize| catalog.get(w.units[i].kind).role.bombard;
    if !ships.iter().any(|&i| gun(w, i).is_some()) {
        return false;
    }
    let nearest = |w: &World, tower: bool| {
        w.living()
            .filter(|u| u.building && is_enemy(u, nation) && distance(u.pos, centre) < reach)
            .filter(|u| !tower || catalog.get(u.kind).role.usage == usage::TOWER)
            .min_by_key(|u| distance(u.pos, centre))
            .map(|u| u.id.0 as usize)
    };
    // Ships that still have shots left go on.
    let shelling = |u: &Unit| matches!(u.orders.last(), Some(Order::Attack { times, .. }) if *times != 0);
    let target = nearest(w, true).or_else(|| (w.random.rando() < 0x2000).then(|| nearest(w, false)).flatten());
    let Some(target) = target else { return ships.iter().any(|&i| shelling(&w.units[i])) };
    let mut fights = false;
    for &i in ships {
        let Some((_, far)) = gun(w, i) else { continue };
        if shelling(&w.units[i]) {
            fights = true;
            continue;
        }
        let d = distance(w.units[i].pos, w.units[target].pos) >> 4;
        if d > range(w, &w.units[i]).0 + 64 && d < far - 64 {
            fights |= attack_obj_times(w, i, target, PRIO, Placement::Replace, 10);
        }
    }
    fights
}

/// Galleys attack the nearest enemy mine within their range, four and more also towers
/// (0x420bdf).
fn galley_attack(w: &mut World, ships: &[usize]) -> bool {
    let catalog = w.catalog.clone();
    let galleys: Vec<usize> =
        ships.iter().copied().filter(|&i| catalog.get(w.units[i].kind).role.usage == usage::GALERA).collect();
    let Some(&first) = galleys.first() else { return false };
    let nation = w.units[first].owner;
    let reach = (range(w, &w.units[first]).1 - 64) << 4;
    let target = w
        .living()
        .filter(|u| u.building && is_enemy(u, nation))
        .filter(|u| {
            let kind = catalog.get(u.kind).role.usage;
            kind == usage::MINE || (kind == usage::TOWER && ships.len() >= 4)
        })
        .filter_map(|u| Some((galleys.iter().map(|&i| distance(w.units[i].pos, u.pos)).min()?, u.id)))
        .filter(|&(d, _)| d < reach)
        .min();
    let Some((_, id)) = target else { return false };
    let mut fights = false;
    for &i in &galleys {
        fights |= w.units[i].target() == Some(id) || attack_obj_times(w, i, id.0 as usize, PRIO, Placement::Replace, 0);
    }
    fights
}

/// Columns and rows of a fleet of `n` ships (0x688c45).
fn grid(n: usize) -> (i32, i32) {
    match n {
        0..=5 => (n as i32, 1),
        6 => (3, 2),
        7..=8 => (4, 2),
        9..=10 => (5, 2),
        11..=12 => (6, 2),
        13..=15 => (5, 3),
        16..=18 => (6, 3),
        19..=21 => (7, 3),
        22..=24 => (8, 3),
        25..=28 => (7, 4),
        29..=32 => (8, 4),
        33..=36 => (9, 4),
        37..=40 => (10, 4),
        41..=45 => (9, 5),
        46..=50 => (10, 5),
        _ => (11, 5),
    }
}

/// Sends the ships to `to` side by side in ranks (0x42268e): places on land are left out, and
/// only places connected with the middle of the formation count; a larger formation is tried
/// when they are not enough. Without one every ship sails to the point itself.
fn set_sail(w: &mut World, ships: &[usize], to: Pos) -> Leg {
    let n = ships.len() as i64;
    let sum = |f: fn(&Pos) -> i32| ships.iter().map(|&i| i64::from(f(&w.units[i].pos))).sum::<i64>();
    let (dx, dy) = (to.x - (sum(|p| p.x) / n) as i32, to.y - (sum(|p| p.y) / n) as i32);
    let len = (norma(dx, dy) >> 4).max(1);
    let (fx, fy) = (dx * SPACING / len, dy * SPACING / len);
    let places = formation(w, ships.len(), to, (fx, fy)).unwrap_or_else(|| vec![vec![to; ships.len()]]);
    // Across the way first, then from the front rank back, so that no way crosses another.
    let mut order: Vec<usize> = ships.to_vec();
    let along = |w: &World, i: usize, (x, y): (i32, i32)| {
        let p = w.units[i].pos;
        i64::from(p.x) * i64::from(x) + i64::from(p.y) * i64::from(y)
    };
    order.sort_by_key(|&i| along(w, i, (-fy, fx)));
    let mut leg = Leg { places: Vec::with_capacity(ships.len()), since: None };
    let mut rest = order.as_mut_slice();
    for column in places {
        let (file, others) = rest.split_at_mut(column.len().min(rest.len()));
        file.sort_by_key(|&i| -along(w, i, (fx, fy)));
        for (&i, &place) in file.iter().zip(&column) {
            leg.places.push((w.units[i].id, place));
            send(w, i, place, PRIO);
        }
        rest = others;
    }
    leg
}

/// The places of `n` ships around `to`, by column, each from the front to the back; `None` if
/// the water has no room for them.
fn formation(w: &World, n: usize, to: Pos, (fx, fy): (i32, i32)) -> Option<Vec<Vec<Pos>>> {
    let mut size = n;
    while size <= 55 {
        let (cols, rows) = grid(size);
        let place = |c: i32, r: i32| {
            Pos::new(
                to.x - (-fy * cols - fx * rows) / 2 - fy * c - fx * r,
                to.y - (fx * cols - fy * rows) / 2 + fx * c - fy * r,
            )
        };
        let free = |c: i32, r: i32| {
            let p = place(c, r);
            !w.map.water.check_bar((p.x >> 8) - 8, (p.y >> 8) - 8, 16, 16)
        };
        // From the middle outwards.
        let mut taken = vec![(cols / 2, rows / 2)];
        if free(cols / 2, rows / 2) {
            let mut k = 0;
            while k < taken.len() && taken.len() < n {
                let (c, r) = taken[k];
                for (c, r) in [(c + 1, r), (c - 1, r), (c, r + 1), (c, r - 1)] {
                    let inside = (0..cols).contains(&c) && (0..rows).contains(&r);
                    if inside && taken.len() < n && !taken.contains(&(c, r)) && free(c, r) {
                        taken.push((c, r));
                    }
                }
                k += 1;
            }
            if taken.len() == n {
                taken.sort_unstable();
                return Some(
                    (0..cols).map(|c| taken.iter().filter(|p| p.0 == c).map(|&(c, r)| place(c, r)).collect()).collect(),
                );
            }
        }
        size = (cols * rows) as usize + 1;
    }
    None
}

fn send(w: &mut World, i: usize, to: Pos, prio: u8) {
    let map = w.map.clone();
    let (x, y) = to.pixels();
    let routes = crate::motion::Routes::of(&map, w.catalog.get(w.units[i].kind));
    crate::motion::smart_send_to(&mut w.units[i], routes, x, y, 0, 0, prio);
}

/// A leg ends when all ships are in place, or some time after the first one is (0x421dbb).
fn sail_on(w: &mut World, b: usize) {
    let now = w.tick.0;
    let Some(leg) = fleet(w, b).leg.clone() else { return };
    let (mut afloat, mut arrived) = (0, 0);
    for &(id, place) in &leg.places {
        let i = id.0 as usize;
        if !w.units[i].living() {
            continue;
        }
        afloat += 1;
        if distance(w.units[i].pos, place) < ARRIVED {
            arrived += 1;
        } else if w.units[i].orders.is_empty() {
            send(w, i, place, 0x22);
        }
    }
    let f = fleet(w, b);
    if arrived == afloat || leg.since.is_some_and(|t| now - t > STRAGGLERS) {
        f.leg = None;
    } else if arrived != 0 {
        f.leg = Some(Leg { since: leg.since.or(Some(now)), ..leg });
    }
}

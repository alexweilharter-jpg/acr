//! ACR's battle AI for computer players (not in the original): the original AI DLLs plan the
//! economy and send armies, but free soldiers then fight like the player's: archers and
//! musketeers stand in melee while reloading, and soldiers watch a neighbour being cut down
//! without helping. Every 8 ticks, for the nations in [`World::battle_ai`]:
//!
//! - **Keep range**: a free shooter (an attack with a weapon reaching [`MIN_SHOT`] px or
//!   more) with an enemy melee soldier inside its minimum shooting range, or within
//!   [`THREAT`] px while it reloads, steps back [`STEP_BACK`] px if the ground there is free,
//!   and shoots again from there.
//! - **Help each other**: an idle free soldier attacks the nearest enemy within [`HELP`] px
//!   that is attacking one of its side's units, else the nearest enemy soldier within
//!   [`ENGAGE`] px. Shooters are left to the engine's own target search.
//!
//! Formations keep their own orders. Deterministic: no random numbers.

use crate::catalog::usage;
use crate::trig::norma;
use crate::world::{Order, World};

/// Px within which an enemy melee soldier makes a reloading shooter step back.
const THREAT: i32 = 140;
/// How far a shooter steps back, px.
const STEP_BACK: i32 = 220;
/// Px within which an idle soldier helps a unit of its side under attack.
const HELP: i32 = 600;
/// Px within which an idle soldier attacks the nearest enemy soldier on its own.
const ENGAGE: i32 = 700;
/// Priority of the battle AI's orders (like a hunt's walk, below the player's 0x7f).
const PRIO: u8 = 0x10;

/// The shooting range of a type, `(min, max)` px over its attack indices that fire a weapon
/// at least [`MIN_SHOT`] px far; `None` for melee soldiers.
fn shot_range(t: &crate::catalog::ObjectType) -> Option<(i32, i32)> {
    t.attacks
        .iter()
        .filter(|a| a.weapon.is_some() && a.radius.1 >= MIN_SHOT && a.damage > 0)
        .map(|a| a.radius)
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// Shorter shots (throwing axes and the like) do not count as shooting.
const MIN_SHOT: i32 = 300;

fn soldier(w: &World, i: usize) -> bool {
    let u = &w.units[i];
    let t = w.catalog.get(u.kind);
    u.active()
        && !u.building
        && t.mobile()
        && !t.peasant
        && !t.role.animal
        && !t.transport
        && t.role.usage != usage::PEASANT
        && !t.attacks.is_empty()
        && t.attacks.iter().any(|a| a.damage > 0)
}

enum Act {
    StepBack(usize, i32, i32),
    Help(usize, usize),
}

pub fn tick(w: &mut World) {
    if w.battle_ai == 0 || w.tick.0 & 7 != 3 {
        return;
    }
    let mut acts = Vec::new();
    for i in 0..w.units.len() {
        let u = &w.units[i];
        if u.owner >= 8 || w.battle_ai & (1 << u.owner) == 0 || u.brigade.is_some() || !soldier(w, i) {
            continue;
        }
        let t = w.catalog.get(u.kind);
        let (px, py) = u.pos.pixels();
        // Too close to shoot (inside the minimum range), or reloading with a melee enemy at
        // hand: step back.
        if let Some((min, _)) = shot_range(t) {
            let reach = if u.delay > 0 { min.max(THREAT) } else { min };
            if let Some(j) =
                nearest(w, i, reach, |w, j| soldier(w, j) && shot_range(w.catalog.get(w.units[j].kind)).is_none())
            {
                let (ex, ey) = w.units[j].pos.pixels();
                let d = norma(px - ex, py - ey).max(1);
                let (tx, ty) = (px + (px - ex) * STEP_BACK / d, py + (py - ey) * STEP_BACK / d);
                if !w.map.land.check_bar((tx >> 4) - 1, (ty >> 4) - 1, 3, 3) {
                    acts.push(Act::StepBack(i, tx, ty));
                }
                continue;
            }
        }
        // Shooters pick their own targets (`SearchVictim` reaches far enough); re-ordering
        // them would restart their long shooting animations.
        if u.orders.is_empty() {
            let mine = u.nmask;
            if let Some(j) = nearest(w, i, HELP, |w, j| {
                let e = &w.units[j];
                matches!(e.orders.last(), Some(Order::Attack { target, .. })
                    if w.units.get(target.0 as usize).is_some_and(|v| v.living() && v.nmask & mine != 0))
            }) {
                acts.push(Act::Help(i, j));
            } else if let Some(j) = nearest(w, i, ENGAGE, soldier) {
                // Nobody to help: an idle soldier takes on the nearest enemy soldier.
                acts.push(Act::Help(i, j));
            }
        }
    }
    for a in acts {
        match a {
            Act::StepBack(i, x, y) => {
                let u = &mut w.units[i];
                crate::motion::send_to(u, crate::fixed::Pos::from_pixels(x, y), PRIO, true);
            }
            Act::Help(i, j) => {
                crate::combat::attack_obj(w, i, j, PRIO);
            }
        }
    }
}

/// The nearest living enemy of unit `i` within `r` px that passes `test`, searched in the
/// 128 px buckets around it.
fn nearest(w: &World, i: usize, r: i32, test: impl Fn(&World, usize) -> bool) -> Option<usize> {
    let u = &w.units[i];
    let (px, py) = u.pos.pixels();
    let (cx, cy) = (px >> 7, py >> 7);
    let n = r / 128 + 1;
    let mut best: Option<(i32, usize)> = None;
    for dy in -n..=n {
        for dx in -n..=n {
            for &j in w.buckets.get(cx + dx, cy + dy) {
                let j = j as usize;
                let e = &w.units[j];
                if j == i || !e.active() || !u.hostile(e) {
                    continue;
                }
                let (ex, ey) = e.pos.pixels();
                let d = norma(px - ex, py - ey);
                if d < r && best.is_none_or(|b| d < b.0 || (d == b.0 && j < b.1)) && test(w, j) {
                    best = Some((d, j));
                }
            }
        }
    }
    best.map(|b| b.1)
}

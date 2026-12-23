//! Movement between the simulation's ticks (`smooth_motion`, render only). The game runs ten
//! ticks a second, so a sprite drawn where the simulation has it jumps ten times a second
//! however fast the screen is. Units are drawn on the way from where they were before the last
//! tick to where they are, rounds in flight on the way ahead along their velocity (as the 3D
//! rounds, `missile_view.rs`). The simulation, the orders and the savegames never see it.

use acr_sim::projectile::Projectile;
use acr_sim::world::Unit;
use acr_sim::{Pos, World};

/// A step longer than this (1/16 px, 64 px) is no walk: the unit was put elsewhere.
const LONGEST_STEP: i32 = 64 << 4;

#[derive(Debug, Default)]
pub struct Smooth {
    /// `smooth_motion` is on.
    pub on: bool,
    /// Every unit's position before the last tick, and that tick.
    before: Vec<Pos>,
    tick: u64,
    /// How far the shown moment is from the last tick to the next, `0.0..=1.0`.
    share: f32,
    /// The scripts hold the game: everything has arrived.
    held: bool,
}

impl Smooth {
    /// Call before each `World::step`.
    pub fn before_step(&mut self, world: &World) {
        self.held = false;
        if self.on {
            self.before.clear();
            self.before.extend(world.units.iter().map(|u| u.pos));
            self.tick = world.tick.0;
        }
    }

    /// Call once per frame after the ticks: the clock's progress to the next tick, and whether
    /// ticks were due that the scripts did not let run (a message, the end of the game).
    pub fn frame(&mut self, progress: f32, held: bool) {
        self.held |= held;
        self.share = if self.held { 1.0 } else { progress.clamp(0.0, 1.0) };
    }

    /// Where `u` is drawn (1/16 px).
    pub fn unit(&self, world: &World, u: &Unit) -> (i32, i32) {
        let at = (u.pos.x, u.pos.y);
        if !self.on || u.building || self.tick + 1 != world.tick.0 {
            return at;
        }
        let Some(before) = self.before.get(u.id.0 as usize) else { return at };
        let (dx, dy) = (at.0 - before.x, at.1 - before.y);
        if (dx, dy) == (0, 0) || dx.abs().max(dy.abs()) > LONGEST_STEP {
            return at;
        }
        let left = 1.0 - self.share;
        (at.0 - (dx as f32 * left) as i32, at.1 - (dy as f32 * left) as i32)
    }

    /// Where the round or effect `p` is drawn (world pixels and height).
    pub fn round(&self, p: &Projectile) -> (i32, i32, i32) {
        let (mut x, mut y, mut z) = p.pos;
        if self.on {
            let s = self.share;
            let ahead = |v: i32| (v as f32 * s) as i32;
            (x, y) = (x.saturating_add(ahead(p.vel.0)), y.saturating_add(ahead(p.vel.1)));
            z = z.saturating_add(ahead(p.vel.2)).saturating_add((0.5 * p.az as f32 * s * s) as i32);
        }
        (x >> 14, y >> 14, z >> 14)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acr_sim::catalog::{Catalog, ObjectType};
    use std::sync::Arc;

    /// A world with one unit at (1000, 1000) px, ten ticks old.
    fn world() -> World {
        let mut catalog = Catalog::new();
        let def = acr_formats::defs::UnitDef::parse(b"NAME U\n[END]\n");
        let kind = catalog.add(ObjectType::from_def("U(EN)", &def));
        let mut w = World::new(
            Arc::new(acr_sim::map::MapGrid::open(1)),
            Arc::new(catalog),
            Arc::new(acr_sim::formation::Formations::default()),
        );
        w.spawn(kind, 0, Pos::from_pixels(1000, 1000), 0);
        w.tick.0 = 10;
        w
    }

    /// Moves the unit by `(dx, dy)` px in a tick.
    fn step(s: &mut Smooth, w: &mut World, dx: i32, dy: i32) {
        s.before_step(w);
        w.units[0].pos.x += dx << 4;
        w.units[0].pos.y += dy << 4;
        w.tick.0 += 1;
    }

    #[test]
    fn a_walking_unit_is_drawn_on_its_way() {
        let mut w = world();
        let mut s = Smooth { on: true, ..Default::default() };
        step(&mut s, &mut w, 8, -4);
        let at = |s: &Smooth, w: &World| {
            let (x, y) = s.unit(w, &w.units[0]);
            (x >> 4, y >> 4)
        };
        s.frame(0.0, false);
        assert_eq!(at(&s, &w), (1000, 1000), "the tick just ran: where it was before");
        s.frame(0.5, false);
        assert_eq!(at(&s, &w), (1004, 998));
        s.frame(1.0, false);
        assert_eq!(at(&s, &w), (1008, 996));
        // Off: where the simulation has it.
        s.on = false;
        s.frame(0.0, false);
        assert_eq!(at(&s, &w), (1008, 996));
    }

    #[test]
    fn a_held_game_shows_everything_arrived_until_it_goes_on() {
        let mut w = world();
        let mut s = Smooth { on: true, ..Default::default() };
        step(&mut s, &mut w, 8, 0);
        // A message stops the scripts while the clock keeps running.
        for progress in [0.3, 0.9, 0.1] {
            s.frame(progress, true);
            assert_eq!(s.unit(&w, &w.units[0]).0 >> 4, 1008);
        }
        step(&mut s, &mut w, 8, 0);
        s.frame(0.5, false);
        assert_eq!(s.unit(&w, &w.units[0]).0 >> 4, 1012);
    }

    #[test]
    fn units_put_elsewhere_and_loaded_worlds_do_not_slide() {
        let mut w = world();
        let mut s = Smooth { on: true, ..Default::default() };
        step(&mut s, &mut w, 900, 0);
        s.frame(0.0, false);
        assert_eq!(s.unit(&w, &w.units[0]).0 >> 4, 1900);
        // Another moment of the game than the one after the kept positions.
        step(&mut s, &mut w, 8, 0);
        w.tick.0 = 500;
        s.frame(0.0, false);
        assert_eq!(s.unit(&w, &w.units[0]).0 >> 4, 1908);
    }
}

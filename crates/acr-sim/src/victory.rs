//! The standard end of a game without a mission script, such as a random map (0x4ef650 counts,
//! 0x4be0d5 and 0x4be176 decide; Fight Back 1.50, `docs/simulation.md`, "Victory and defeat").
//!
//! Every 16 ticks the engine counts the local player's land units and those of his enemies.
//! Buildings, walls and ships do not count, and neither do the animals (nation 7). A side with
//! neither a peasant nor a town centre left counts as gone once it has fewer than
//! [`REMNANT`] units.
//!
//! ACR's sea battle map has nothing but ships, so there they are what counts ([`Rule::Sea`]).

use crate::catalog::usage;
use crate::command::PlayerId;
use crate::ship::is_ship;
use crate::world::World;

/// The game looks at the end only in ticks divisible by this (0x4ef735).
pub const PERIOD: u64 = 16;
/// A side without peasants and town centres needs at least this many units (0x4ef91a, 0x4ef939).
pub const REMNANT: usize = 10;
/// The animals' nation, which counts for nobody (0x4ef7b2).
const ANIMALS: PlayerId = 7;

/// The alliance masks ([`World::nation_mask`]) of the nations' teams (0x5b9d33): nations of the
/// same team are allied, those without a team (0) and the animals with nobody.
pub fn team_alliances(teams: &[u8; 8]) -> [u8; 8] {
    let animals = usize::from(ANIMALS);
    std::array::from_fn(|n| {
        let ally = |m: usize| m == n || (teams[n] != 0 && teams[m] == teams[n] && m != animals && n != animals);
        (0..8).filter(|&m| ally(m)).fold(0, |mask, m| mask | 1 << m)
    })
}

/// What a side needs to stay in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// The original's: land units, and with fewer than [`REMNANT`] a peasant or a town centre.
    Land,
    /// The sea battle map: a ship, or anything else that moves.
    Sea,
}

/// What is left of one side.
#[derive(Default)]
struct Side {
    units: usize,
    /// It has a peasant or a town centre.
    settled: bool,
}

impl Side {
    fn gone(&self, rule: Rule) -> bool {
        self.units == 0 || (rule == Rule::Land && !self.settled && self.units < REMNANT)
    }
}

/// How the game stands for `player`: `Some(false)` when nothing is left of him, `Some(true)`
/// when nothing is left of all his enemies together, `None` while it goes on. His allies
/// count for neither side: he has lost when they fight on without him.
pub fn verdict(world: &World, player: PlayerId, rule: Rule) -> Option<bool> {
    let (mut own, mut enemies) = (Side::default(), Side::default());
    // Units inside buildings are alive and count.
    for u in world.living().filter(|u| u.owner != ANIMALS) {
        let side = if u.owner == player {
            &mut own
        } else if u.nmask >> (player & 7) & 1 == 0 {
            &mut enemies
        } else {
            continue;
        };
        let t = world.catalog.get(u.kind);
        side.settled |= matches!(t.role.usage, usage::PEASANT | usage::CENTER);
        side.units += usize::from(!t.building && (rule == Rule::Sea || !is_ship(t)));
    }
    if own.gone(rule) {
        Some(false)
    } else if enemies.gone(rule) {
        Some(true)
    } else {
        None
    }
}

//! The state of a running game in a savegame: the world ([`acr_sim::saved`]), the scripts
//! ([`acr_mission::saved`]) and what the mission link shows.
//!
//! With it a game loads at once and is exactly the saved one, also in a newer build whose
//! rules changed since: replaying the commands ([`crate::savegame::FastForward`]) gives a
//! different game then. The commands stay in the savegame for the games without a state and
//! for a state this build cannot read.
//!
//! Format: [`FORMAT`] | zlib of the MessagePack form with field names, so fields may be added
//! (`#[serde(default)]`) and dropped. zlib's checksum guards against a damaged file.

use std::borrow::Cow;
use std::io::{BufWriter, Read};

use acr_mission::saved::SavedScripts;
use acr_sim::World;
use acr_sim::saved::SavedWorld;
use serde::{Deserialize, Serialize};

use crate::ingame::Stats;
use crate::mission::{MissionLink, SavedMission};

/// To be raised when a field's meaning changes; states of other formats are not read.
const FORMAT: u8 = 1;
/// More than any game needs; a damaged or forged file cannot fill the memory.
const MAX_SIZE: u64 = 1 << 30;

#[derive(Serialize, Deserialize)]
struct State<'a> {
    world: SavedWorld<'a>,
    scripts: Option<SavedScripts<'a>>,
    mission: SavedMission<'a>,
    /// Score and losses of the game info.
    stats: Cow<'a, Stats>,
}

/// The state of a game; `None` while a mission window is open, whose script call has to be
/// replayed.
pub fn encode(world: &World, mission: &MissionLink, stats: &Stats) -> Option<Vec<u8>> {
    if mission.window_open() {
        return None;
    }
    let scripts = match mission.scripts() {
        Some(scripts) => Some(scripts.save()?),
        None => None,
    };
    let stats = Cow::Borrowed(stats);
    let state = State { world: SavedWorld::new(world), scripts, mission: mission.save(), stats };
    pack(&state).inspect_err(|e| log::error!("savegame: no state: {e}")).ok()
}

fn pack(state: &State) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let packed = flate2::write::ZlibEncoder::new(vec![FORMAT], flate2::Compression::fast());
    // The serializer writes a few bytes at a time.
    let mut out = BufWriter::with_capacity(1 << 16, packed);
    state.serialize(&mut rmp_serde::Serializer::new(&mut out).with_struct_map())?;
    Ok(out.into_inner().map_err(std::io::IntoInnerError::into_error)?.finish()?)
}

/// Puts a saved state on the same game just started ([`MissionLink::started`]) and returns its
/// score and losses. After an
/// error world and mission are as before.
pub fn restore(data: &[u8], world: &mut World, mission: &mut MissionLink) -> Result<Stats, String> {
    let packed = match data.split_first() {
        Some((&FORMAT, packed)) => packed,
        Some((format, _)) => return Err(format!("format {format}")),
        None => return Err("empty".into()),
    };
    let mut bytes = Vec::new();
    flate2::read::ZlibDecoder::new(packed).take(MAX_SIZE).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    let state: State = rmp_serde::from_slice(&bytes).map_err(|e| e.to_string())?;
    let restored = state.world.restore(world)?;
    mission.restore(state.scripts, state.mission)?;
    *world = restored;
    Ok(state.stats.into_owned())
}

#[cfg(test)]
mod tests {
    use acr_sim::fixed::Pos;
    use acr_sim::{Command, world::EntityId};

    use super::*;
    use crate::ui::{GameKind, GameSetup};

    fn game() -> (World, MissionLink) {
        let (mut world, kind) = crate::savegame::tests::world();
        for i in 0..12 {
            world.spawn(kind, (i % 2) as u8, Pos::from_pixels(1000 + 40 * i, 1000), 0);
        }
        let setup = GameSetup {
            kind: GameKind::Acr(crate::acr_missions::AcrMission::LakeErie1813),
            players: Vec::new(),
            local_player: 0,
            rules: Default::default(),
        };
        (world, MissionLink::new(&setup))
    }

    fn walk(world: &mut World, ticks: usize) {
        let units = vec![EntityId(0), EntityId(2), EntityId(5)];
        world.step(&[Command::Move { player: 0, units, x: 90, y: 80 }]);
        for _ in 1..ticks {
            world.step(&[]);
        }
    }

    #[test]
    fn a_restored_game_goes_on_the_same() {
        let (mut world, mut link) = game();
        walk(&mut world, 50);
        world.map = {
            let mut map = (*world.map).clone();
            map.land.set_pt(90, 81);
            map.into()
        };
        link.ended = Some(true);
        let mut stats = Stats::default();
        stats.score = [7; 8];
        let state = encode(&world, &link, &stats).unwrap();

        let (mut again, mut link2) = game();
        let restored = restore(&state, &mut again, &mut link2).unwrap();
        assert_eq!((restored.score, link2.ended), ([7; 8], Some(true)));
        assert!(encode(&again, &link2, &restored).unwrap() == state);
        for _ in 0..200 {
            assert_eq!(world.state_hash(), again.state_hash());
            world.step(&[]);
            again.step(&[]);
        }
        assert!(again.map.land.check_pt(90, 81));
    }

    /// A state that cannot be used changes nothing, so the game can be replayed.
    #[test]
    fn a_bad_state_is_refused() {
        let (mut world, link) = game();
        walk(&mut world, 50);
        let state = encode(&world, &link, &Stats::default()).unwrap();
        let mut damaged = state.clone();
        damaged[state.len() / 2] ^= 4;
        let mut newer = state.clone();
        newer[0] += 1;

        let (mut fresh, mut link) = game();
        let hash = fresh.state_hash();
        for bad in [&[][..], &state[..state.len() - 9], &damaged, &newer] {
            assert!(restore(bad, &mut fresh, &mut link).is_err());
        }
        // Another catalog.
        let catalog = std::mem::take(&mut fresh.catalog);
        assert!(restore(&state, &mut fresh, &mut link).is_err());
        fresh.catalog = catalog;
        assert_eq!(fresh.state_hash(), hash);
    }
}

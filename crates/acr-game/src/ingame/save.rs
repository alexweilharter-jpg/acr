//! Saving the running game and loading a saved one (#78, [`crate::savegame`]).
//!
//! While a game runs, the player's commands and closed mission dialogs go into a
//! [`Log`]. A loaded game starts like a new one; once the world and the scripts are there
//! it fast-forwards to the saved tick, a time budget per frame, without drawing or sound.
//! Then the state hash is compared, view and selection come back and the log continues
//! from the saved one, so the game can be saved again.

use acr_sim::World;
use web_time::{Duration, Instant};

use super::editor::{self, Editor};
use super::{EditorInput, InGame};
use crate::mission::MissionLink;
use crate::saved_state;
use crate::savegame::{DipInput, FastForward, Log, Progress, SaveGame, SaveTime, Script};

/// Fast-forward time per frame: the window stays responsive while a long game loads.
const BUDGET: Duration = Duration::from_millis(100);
/// How long a warning stays over the map.
const WARNING_SECONDS: f64 = 12.0;

#[derive(Default)]
pub(super) struct SaveState {
    pub(super) log: Log,
    resume: Option<Resume>,
    /// A message over the map (the state differed after loading) and its remaining time.
    warning: Option<(Vec<u8>, f64)>,
}

struct Resume {
    save: Box<SaveGame>,
    ff: FastForward,
    /// The state came from the savegame, not from the replay.
    restored: bool,
    started: Option<Instant>,
}

impl Script for MissionLink {
    fn before_step(&mut self, world: &mut World) -> Option<Vec<acr_sim::Command>> {
        MissionLink::before_step(self, world)
    }

    fn dialog_open(&self) -> bool {
        self.window_open()
    }

    fn close_dialog(&mut self, answer: u32) {
        self.answer_window(answer);
    }

    fn ended(&self) -> bool {
        self.ended.is_some()
    }

    fn diplomacy(&mut self, world: &mut World, input: &DipInput) {
        match input {
            DipInput::Request(request) => {
                self.dip_request(world, request);
            }
            DipInput::Building(index) => self.dip_check_building(world, *index),
        }
    }
}

/// Replays an editor game: the mission link, and the editor's own per-tick effects (its
/// alliances, cannons that load at once) and inputs.
struct EditorReplay<'a> {
    mission: &'a mut MissionLink,
    editor: &'a mut Editor,
    map: &'a mut acr_formats::M3dMap,
}

impl Script for EditorReplay<'_> {
    fn before_step(&mut self, world: &mut World) -> Option<Vec<acr_sim::Command>> {
        self.mission.set_alliances(self.editor.masks());
        let mut orders = MissionLink::before_step(self.mission, world)?;
        orders.extend(self.editor.before_step(world));
        Some(orders)
    }

    fn dialog_open(&self) -> bool {
        self.mission.window_open()
    }

    fn close_dialog(&mut self, answer: u32) {
        self.mission.answer_window(answer);
    }

    fn ended(&self) -> bool {
        self.mission.ended.is_some()
    }

    fn diplomacy(&mut self, world: &mut World, input: &DipInput) {
        Script::diplomacy(self.mission, world, input);
    }

    fn editor(&mut self, world: &mut World, input: &EditorInput) {
        editor::input::apply(world, self.map, self.editor, input);
        // The camera is the saved one.
        self.editor.camera_to = None;
    }
}

impl InGame {
    /// The game of a savegame: starts like a new game, then fast-forwards to the saved tick.
    pub fn from_save(save: Box<SaveGame>) -> Self {
        let mut game = Self::new(Box::new(save.setup.clone()));
        let ff = FastForward::new(save.tick);
        game.save.resume = Some(Resume { save, ff, restored: false, started: None });
        game
    }

    /// The running game as a savegame; `None` until it runs (or while it is still loading).
    pub fn snapshot(&self, name: &[u8], time: SaveTime) -> Option<SaveGame> {
        let world = self.world.as_ref()?;
        if self.save.resume.is_some() {
            return None;
        }
        Some(SaveGame {
            name: name.to_vec(),
            time,
            setup: (*self.setup).clone(),
            tick: world.tick.0,
            hash: world.state_hash(),
            log: self.save.log.clone(),
            camera: [self.camera.x.round() as i32, self.camera.y.round() as i32],
            selected: self.selected.clone(),
            groups: self.interface.groups.clone(),
            state: self.state(world),
        })
    }

    /// The game's state for a savegame. The editor's games are replayed: the editor and the
    /// map it changed are not in the state. Neither is it saved in the browser, whose few
    /// megabytes of storage it would soon fill.
    fn state(&self, world: &World) -> Option<Vec<u8>> {
        let replayed = matches!(self.setup.kind, crate::ui::GameKind::Blank(_)) || cfg!(target_arch = "wasm32");
        if replayed { None } else { saved_state::encode(world, &self.mission, &self.stats) }
    }

    /// The game for the autosave on suspend: like [`InGame::snapshot`], but not for a
    /// finished game.
    pub fn autosave_snapshot(&self, name: &[u8], time: SaveTime) -> Option<SaveGame> {
        if self.mission.ended.is_some() {
            return None;
        }
        self.snapshot(name, time)
    }

    /// Fraction of a loaded game replayed so far, while it is replayed.
    pub fn loading_progress(&self) -> Option<f32> {
        let r = self.save.resume.as_ref()?;
        let tick = self.world.as_ref().map_or(0, |w| w.tick.0);
        Some(if r.ff.target == 0 { 1.0 } else { (tick as f32 / r.ff.target as f32).min(1.0) })
    }

    pub(super) fn loading_save(&self) -> bool {
        self.save.resume.is_some()
    }

    /// Replays a loaded game for one frame's budget; false when no game is being loaded.
    pub(super) fn fast_forward(&mut self, seconds: f32) -> bool {
        if let Some((_, left)) = &mut self.save.warning {
            *left -= f64::from(seconds);
            if *left <= 0.0 {
                self.save.warning = None;
            }
        }
        let Some(r) = &mut self.save.resume else { return false };
        let Some(world) = &mut self.world else { return true };
        let started = *r.started.get_or_insert_with(Instant::now);
        if r.save.state.is_some() {
            if !self.mission.started() {
                return true;
            }
            let state = r.save.state.take().expect("checked");
            match saved_state::restore(&state, world, &mut self.mission) {
                Ok(stats) => {
                    self.stats = stats;
                    r.ff = FastForward::arrived(r.save.tick, &r.save.log);
                    r.restored = true;
                }
                Err(e) => log::warn!("savegame: replaying the game, as its state does not fit: {e}"),
            }
        }
        let deadline = Instant::now() + BUDGET;
        let more = || Instant::now() < deadline;
        let progress = match (&mut self.editor, &mut self.map) {
            (Some(editor), Some(map)) => {
                let mut script = EditorReplay { mission: &mut self.mission, editor, map };
                r.ff.run(&r.save.log, world, &mut script, more)
            }
            _ => r.ff.run(&r.save.log, world, &mut self.mission, more),
        };
        self.requests.borrow_mut().extend(self.mission.take_requests());
        if progress != Progress::Done {
            return true;
        }
        let r = self.save.resume.take().expect("resuming");
        let save = r.save;
        let (tick, hash) = (world.tick.0, world.state_hash());
        let how = if r.restored { "restored" } else { "replayed" };
        log::info!("savegame: {how} {tick} ticks in {:.1} s", started.elapsed().as_secs_f32());
        if tick != save.tick || hash != save.hash || r.ff.mismatch {
            log::warn!(
                "savegame: the game differs from the saved one (tick {tick}/{}, hash {hash:016x}/{:016x})",
                save.tick,
                save.hash
            );
            // A restored state is the saved one even if this build counts the hash differently.
            if !r.restored {
                self.save.warning =
                    Some((b"Der geladene Spielstand weicht vom gespeicherten ab.".to_vec(), WARNING_SECONDS));
            }
        }
        let alive = |ids: &[acr_sim::world::EntityId]| -> Vec<_> {
            ids.iter().copied().filter(|&id| world.unit(id).is_some_and(|u| u.alive)).collect()
        };
        self.selected = alive(&save.selected);
        for (group, ids) in self.interface.groups.iter_mut().zip(&save.groups) {
            *group = alive(ids);
        }
        self.camera.x = save.camera[0] as f32;
        self.camera.y = save.camera[1] as f32;
        self.centred = true;
        let _ = self.mission.take_camera();
        // Pages DipServer opened on the way are history: the panel starts closed.
        let _ = self.mission.take_diplomacy();
        // The replay put objects on the map and shaped its ground behind the view's back.
        if self.editor.is_some()
            && save.log.editor.iter().any(|(_, i)| matches!(i, EditorInput::Nature { .. } | EditorInput::Ground(_)))
        {
            self.rebuild_after_edits();
        }
        self.save.log = save.log;
        true
    }

    /// The save dialog could not write its file: said over the map, or the player would count on
    /// a savegame that is not there.
    pub fn save_failed(&mut self) {
        self.save.warning =
            Some((b"Der Spielstand konnte nicht gespeichert werden (siehe acr.log).".to_vec(), WARNING_SECONDS));
    }

    /// The warning over the map (1024 × 768 canvas).
    pub(super) fn save_overlay(&self, out: &mut Vec<crate::ui::draw::Draw>) {
        if let Some((text, _)) = &self.save.warning {
            out.push(crate::ui::draw::Draw::text(crate::ui::fonts::FontId("fon16y5"), text, 40, 100));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acr_formats::{M3dMap, Vfs};
    use acr_sim::Command;
    use acr_sim::assets::SimAssets;

    use super::*;
    use crate::ingame::panels::Stats;
    use crate::ui::{Difficulty, GameKind, GameSetup, MissionSetup};

    /// Answers the link's file requests from the game folder until it asks for no more.
    fn feed(vfs: &mut Vfs, link: &mut MissionLink, mut queue: Vec<String>) {
        while let Some(p) = queue.pop() {
            let data = vfs.read(&p).map_err(|e| e.to_string());
            queue.extend(link.on_loaded(&p, &data).1);
        }
    }

    /// The map of a mission or random map.
    fn map(vfs: &mut Vfs, setup: &GameSetup) -> M3dMap {
        match &setup.kind {
            GameKind::Mission(m) => M3dMap::parse(&vfs.read(&m.map).unwrap()).unwrap(),
            GameKind::RandomMap(m) => {
                let settings = crate::random_map::settings(m, setup);
                acr_mapgen::generate(&settings, &mut |p: &str| vfs.read(p).ok()).unwrap().map
            }
            _ => unreachable!(),
        }
    }

    /// World and mission link of a game, scripts loaded, as the game starts them.
    fn start(vfs: &mut Vfs, setup: &GameSetup) -> (World, MissionLink) {
        let paths: Vec<String> = vfs.list().map(|(p, _)| p.to_owned()).collect();
        let mut assets = SimAssets::default();
        let mut queue = assets.start(&paths);
        while let Some(p) = queue.pop() {
            let data = vfs.read(&p).ok();
            queue.extend(assets.add_file(&p, data.as_deref()));
        }
        let mut data = assets.build();
        if setup.rules.mortars {
            acr_sim::mortar::append_types(&mut data.catalog);
        }
        let mut map = map(vfs, setup);
        let (mut world, _) = World::from_map(&map, &data.shapes, Arc::new(data.catalog), Arc::new(data.formations));
        world.rules = setup.rules;
        if matches!(setup.kind, GameKind::RandomMap(_)) {
            world.battle_ai = 0b110;
            (map.land_areas, map.water_areas) = Arc::make_mut(&mut world.map).add_missing_areas();
        }
        let mut link = MissionLink::new(setup);
        let first = link.start(&paths);
        feed(vfs, &mut link, first);
        for _ in 0..4 {
            let more = link.update(&map, &mut world, 0.0);
            feed(vfs, &mut link, more);
        }
        (world, link)
    }

    fn mission(map: &str) -> GameSetup {
        GameSetup {
            kind: GameKind::Mission(MissionSetup {
                id: String::new(),
                name: Vec::new(),
                map: map.into(),
                script: String::new(),
                texts: String::new(),
                difficulty: Difficulty::Normal,
                campaign: None,
            }),
            players: Vec::new(),
            local_player: 0,
            rules: Default::default(),
        }
    }

    /// Plays the first Columbus mission for a while with orders and dialog answers, saves,
    /// loads the save into a fresh game and compares the state. Needs `ACR_GAME_DIR`;
    /// `ACR_SAVE_TICKS` sets the length (1500 ticks by default).
    #[test]
    #[ignore = "needs the original game files (ACR_GAME_DIR)"]
    fn mission_save_loads_to_the_same_state() {
        let dir = std::env::var_os("ACR_GAME_DIR").expect("ACR_GAME_DIR");
        let mut vfs = Vfs::open_game_dir(std::path::Path::new(&dir)).unwrap();
        let setup = mission("Missions\\COLUMB\\Columb1\\columb1.m3d");
        let (mut world, mut link) = start(&mut vfs, &setup);
        let mut log = Log::default();
        let mut dialogs = 0;
        let ticks: u64 = std::env::var("ACR_SAVE_TICKS").ok().and_then(|t| t.parse().ok()).unwrap_or(1500);
        let t0 = Instant::now();
        while world.tick.0 < ticks {
            let Some(orders) = link.before_step(&mut world) else {
                assert!(link.window_open(), "the game stands still at tick {}", world.tick.0);
                let answer = dialogs % 2;
                dialogs += 1;
                log.dialog(world.tick.0, answer);
                link.answer_window(answer);
                continue;
            };
            let tick = world.tick.0;
            let own: Vec<_> =
                world.units.iter().filter(|u| u.alive && u.owner == 0 && !u.building).map(|u| u.id).collect();
            let mine = match tick {
                200 | 700 | 3000 | 9000 if !own.is_empty() => {
                    let u = world.unit(own[0]).unwrap();
                    let (x, y) = ((u.pos.x >> 4) + 300, (u.pos.y >> 4) - 200);
                    vec![Command::Move { player: 0, units: own.clone(), x, y }]
                }
                1100 if own.len() > 1 => vec![Command::Stop { player: 0, units: own[1..].to_vec() }],
                _ => Vec::new(),
            };
            log.command(tick, &mine);
            let mut commands = mine;
            commands.extend(orders);
            world.step(&commands);
        }
        assert!(dialogs > 0, "the mission showed no dialog");
        let save = SaveGame {
            name: b"test".to_vec(),
            time: SaveTime::default(),
            setup: setup.clone(),
            tick: world.tick.0,
            hash: world.state_hash(),
            log,
            camera: [0, 0],
            selected: Vec::new(),
            groups: Vec::new(),
            state: None,
        };
        let save = SaveGame::decode(&save.encode()).unwrap();
        let (mut again, mut link) = start(&mut vfs, &save.setup);
        let played = t0.elapsed();
        let t0 = Instant::now();
        let mut ff = FastForward::new(save.tick);
        assert_eq!(ff.run(&save.log, &mut again, &mut link, || true), Progress::Done);
        eprintln!("{ticks} ticks: played in {played:?}, replayed in {:?}", t0.elapsed());
        assert!(!ff.mismatch);
        assert_eq!(again.tick.0, save.tick);
        assert_eq!(again.state_hash(), save.hash);
    }

    /// One tick without orders of the player; mission windows are answered with 1.
    fn tick(world: &mut World, link: &mut MissionLink) {
        let orders = loop {
            match link.before_step(world) {
                Some(orders) => break orders,
                None => {
                    assert!(link.window_open(), "the game stands still at tick {}", world.tick.0);
                    link.answer_window(1);
                }
            }
        };
        world.step(&orders);
    }

    /// Two computer players on a random map, normal resources.
    fn random_map() -> GameSetup {
        let player = |color, nation, control| crate::ui::setup::PlayerSetup {
            name: Vec::new(),
            nation,
            color,
            team: color,
            control,
        };
        let computer = |d| crate::ui::setup::Control::Computer(d);
        GameSetup {
            kind: GameKind::RandomMap(crate::ui::setup::RandomMapSetup {
                seed: 0x3281,
                start_units: 0,
                ..Default::default()
            }),
            players: vec![
                player(0, 0, crate::ui::setup::Control::Human),
                player(1, 1, computer(Difficulty::Normal)),
                player(2, 2, computer(Difficulty::Impossible)),
            ],
            local_player: 0,
            rules: Default::default(),
        }
    }

    /// A game restored from its state goes on exactly like the one that was saved: world and
    /// scripts are compared after every tick. Needs `ACR_GAME_DIR`; `ACR_SAVE_MAPS`: missions
    /// to play instead of a random map (separated by `;`), `ACR_SAVE_TICKS`: when to save, and
    /// for how long to compare.
    #[test]
    #[ignore = "needs the original game files (ACR_GAME_DIR)"]
    fn a_restored_state_goes_on_like_the_saved_game() {
        let dir = std::env::var_os("ACR_GAME_DIR").expect("ACR_GAME_DIR");
        let mut vfs = Vfs::open_game_dir(std::path::Path::new(&dir)).unwrap();
        let ticks: u64 = std::env::var("ACR_SAVE_TICKS").ok().and_then(|t| t.parse().ok()).unwrap_or(1000);
        let setups = match std::env::var("ACR_SAVE_MAPS") {
            Ok(maps) => maps.split(';').map(mission).collect(),
            Err(_) => vec![random_map()],
        };
        for setup in setups {
            let name = if let GameKind::Mission(m) = &setup.kind { m.map.clone() } else { "random map".into() };
            let (mut world, mut link) = start(&mut vfs, &setup);
            while world.tick.0 < ticks || link.window_open() || link.scripts().is_some_and(|s| s.save().is_none()) {
                tick(&mut world, &mut link);
            }
            let mut stats = Stats::default();
            stats.update(&world, |_| 1);
            let t = Instant::now();
            let state = saved_state::encode(&world, &link, &stats).expect("a state");
            let encoded = t.elapsed();
            let (mut again, mut link2) = start(&mut vfs, &setup);
            let t = Instant::now();
            let stats2 = saved_state::restore(&state, &mut again, &mut link2).unwrap();
            eprintln!(
                "{name}: tick {}, {} units, {} KB, encoded in {encoded:?}, restored in {:?}",
                world.tick.0,
                world.units.len(),
                state.len() / 1024,
                t.elapsed()
            );
            assert!(saved_state::encode(&again, &link2, &stats2).unwrap() == state, "{name}: saved again");
            for _ in 0..ticks {
                let at = world.tick.0;
                let same = |w: &World, l: &MissionLink| {
                    (w.tick.0, w.state_hash(), l.scripts().map(acr_mission::Scripts::instructions), l.ended)
                };
                assert_eq!(same(&world, &link), same(&again, &link2), "{name}: tick {at}");
                tick(&mut world, &mut link);
                tick(&mut again, &mut link2);
            }
        }
    }
}

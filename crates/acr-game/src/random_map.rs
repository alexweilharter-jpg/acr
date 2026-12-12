//! Generating a random map in the game (#74): the menu's choices become
//! [`acr_mapgen::Settings`]; the generator's files arrive asynchronously, so it is run
//! until it no longer asks for a file it has not seen (a few rounds: lists, then pieces).

use std::collections::{HashMap, HashSet};

use acr_formats::{M3dMap, normalize_path};
use acr_mapgen::Settings;

use crate::ui::GameSetup;
use crate::ui::setup::{MapSize, RandomMapSetup};

/// `TEXT\NATIONS.TXT` order (the menu's nation list) to `AI\AI.DAT` order (the
/// generator's nation digits): MAY SPAIN ENGLAND FRANCE USA INCAS ACTEC PUEBLO DELAVAR
/// HURONI IROKEZ SIU -> SPAIN MAY USA DELAVAR ENGLAND IROKEZ INCAS HURONI FRANCE ACTEC
/// PUEBLO SIU.
const AI_NATION: [u8; 12] = [1, 0, 4, 8, 2, 6, 9, 10, 3, 7, 5, 11];

/// Game options of the map name: start units of `Data\Start2.dat`, 20 minutes peace
/// (digits as in the original's saved random maps).
const OPTIONS: u32 = 5_002_012;

/// The playable nations of `TEXT\NATIONS.TXT` (the lines before `#NEUTRAL`): nation id
/// without the `#` and the menu name.
pub fn menu_nations(nations_txt: &[u8]) -> Vec<(String, Vec<u8>)> {
    nations_txt
        .split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l).trim_ascii())
        .take_while(|l| !l.starts_with(b"#NEUTRAL"))
        .filter_map(|l| {
            let space = l.iter().position(|&b| b == b' ')?;
            let id = String::from_utf8_lossy(&l[..space]).trim_start_matches('#').to_ascii_uppercase();
            Some((id, l[space + 1..].trim_ascii().to_vec()))
        })
        .collect()
}

/// For each nation of `TEXT\NATIONS.TXT`, its row in `AI\AI.DAT` (whose first word is the
/// same nation id), so nations added to both files (Fight Back, `acr_formats::nation_recipe`)
/// reach the generator. `None` if `AI.DAT` has no such row.
pub fn ai_nations(nations_txt: &[u8], ai_dat: &[u8]) -> Vec<Option<u8>> {
    let rows = acr_mapgen::parse_ai_nations(ai_dat);
    menu_nations(nations_txt)
        .iter()
        .map(|(id, _)| rows.iter().position(|(r, _)| r.eq_ignore_ascii_case(id)).and_then(|i| u8::try_from(i).ok()))
        .collect()
}

pub fn settings(map: &RandomMapSetup, setup: &GameSetup) -> Settings {
    let mut nations = [None; 8];
    for p in &setup.players {
        if let Some(slot) = nations.get_mut(usize::from(p.color)) {
            // Nations without a matching `AI.DAT` row keep the original's fixed order.
            *slot = map.ai_nations.get(p.nation).copied().flatten().or_else(|| AI_NATION.get(p.nation).copied());
        }
    }
    let byte = |v: usize| v.min(15) as u8;
    Settings {
        seed: map.seed,
        size: match map.size {
            MapSize::Normal => 1,
            MapSize::Large => 2,
            MapSize::Huge => 3,
        },
        landscape: byte(map.landscape),
        shape: byte(setup.players.len().clamp(2, 7) - 2),
        relief: byte(map.ground),
        resources: byte(map.resources),
        minerals: byte(map.minerals),
        climate: byte(map.climate),
        nations,
        options: OPTIONS,
    }
}

pub struct RandomMapGen {
    settings: Settings,
    /// Files by normalized path; `None` for files that do not exist.
    files: HashMap<String, Option<Vec<u8>>>,
    pending: HashSet<String>,
}

impl RandomMapGen {
    pub fn new(settings: Settings) -> Self {
        Self { settings, files: HashMap::new(), pending: HashSet::new() }
    }

    /// Takes a delivered file if the generator asked for it; returns true then.
    pub fn on_loaded(&mut self, path: &str, result: &Result<Vec<u8>, String>) -> bool {
        let key = normalize_path(path);
        if !self.pending.remove(&key) {
            return false;
        }
        self.files.insert(key, result.as_ref().ok().cloned());
        true
    }

    /// True while requested files are outstanding.
    pub fn waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Runs the generator: `Ok(Some(map))` when done, `Ok(None)` with new requests in
    /// `requests` while files are missing.
    pub fn try_generate(&mut self, requests: &mut Vec<String>) -> Result<Option<M3dMap>, String> {
        let mut missing = Vec::new();
        let files = &self.files;
        let mut source = |path: &str| {
            let key = normalize_path(path);
            match files.get(&key) {
                Some(f) => f.clone(),
                None => {
                    missing.push(path.to_owned());
                    None
                }
            }
        };
        let result = acr_mapgen::generate(&self.settings, &mut source);
        if missing.is_empty() {
            return result.map(|g| Some(g.map)).map_err(|e| e.to_string());
        }
        for path in missing {
            if self.pending.insert(normalize_path(&path)) {
                requests.push(path);
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the request/deliver loop against the real game data
    /// (`ACR_GAME_DIR=... cargo test -p acr-game -- --ignored`).
    #[test]
    #[ignore]
    fn collects_files_and_generates() {
        let dir = std::env::var("ACR_GAME_DIR").expect("ACR_GAME_DIR");
        let mut vfs = acr_formats::Vfs::open_game_dir(std::path::Path::new(&dir)).unwrap();
        let s = Settings::from_name("RN1 21A6 323454 01148139 4002013").unwrap();
        let mut g = RandomMapGen::new(s.clone());
        let mut rounds = 0;
        let map = loop {
            let mut requests = Vec::new();
            if let Some(map) = g.try_generate(&mut requests).unwrap() {
                break map;
            }
            for r in requests {
                let data = vfs.read(&r).map_err(|e| e.to_string());
                assert!(g.on_loaded(&r, &data));
            }
            rounds += 1;
            assert!(rounds < 10);
        };
        let direct = acr_mapgen::generate(&s, &mut |p: &str| vfs.read(p).ok()).unwrap().map;
        assert_eq!(map.heights, direct.heights);
        assert_eq!(map.sprites, direct.sprites);
        assert_eq!(map.units, direct.units);
    }

    #[test]
    fn menu_choices_become_settings() {
        use crate::ui::setup::{Control, GameKind, PlayerSetup};
        let map = RandomMapSetup { seed: 0x21A6, size: MapSize::Large, landscape: 4, climate: 3, ..Default::default() };
        let player = |nation, color| PlayerSetup { name: Vec::new(), nation, color, team: 0, control: Control::Human };
        let setup = GameSetup {
            kind: GameKind::RandomMap(map.clone()),
            players: vec![player(3, 0), player(1, 2)],
            local_player: 0,
            rules: Default::default(),
        };
        let s = settings(&map, &setup);
        assert_eq!((s.size, s.shape, s.landscape, s.climate), (2, 0, 4, 3));
        assert_eq!(s.nations[..3], [Some(8), None, Some(0)]);
    }

    #[test]
    fn nations_are_matched_by_id() {
        use crate::ui::setup::GameKind;
        let txt = b"#MAY Maya\r\n#SPAIN Spanien\r\n#SWEDEN Schweden\r\n#NEUTRAL Neutral\r\n#X y\r\n";
        let dat = b"3\r\nSPAIN 1 SpnKre(SP)\r\nMAY 1 MayKre(MA)\r\nSWEDEN 1 EngKre(SW)\r\n";
        assert_eq!(menu_nations(txt)[2], ("SWEDEN".to_owned(), b"Schweden".to_vec()));
        let rows = ai_nations(txt, dat);
        assert_eq!(rows, [Some(1), Some(0), Some(2)]);
        let mut map = RandomMapSetup { ai_nations: rows, ..Default::default() };
        let player = |nation, color| PlayerSetup { name: Vec::new(), nation, color, team: 0, control: Control::Human };
        use crate::ui::setup::{Control, PlayerSetup};
        let setup = GameSetup {
            kind: GameKind::RandomMap(map.clone()),
            players: vec![player(2, 0), player(0, 1)],
            local_player: 0,
            rules: Default::default(),
        };
        assert_eq!(settings(&map, &setup).nations[..2], [Some(2), Some(1)]);
        // Unmatched ids fall back to the original's order.
        map.ai_nations = vec![None; 3];
        assert_eq!(settings(&map, &setup).nations[..2], [Some(4), Some(1)]);
    }
}

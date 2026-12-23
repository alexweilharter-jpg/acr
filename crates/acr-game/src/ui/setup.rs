//! What the menus hand to the game when the player starts one.

/// Difficulty of computer opponents, in the order of the menus' combo boxes
/// (`@RMID_EASY` .. `@RMID_IMPOSIBLE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hard,
    VeryHard,
    Impossible,
}

impl Difficulty {
    pub const ALL: [Difficulty; 5] =
        [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard, Difficulty::VeryHard, Difficulty::Impossible];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL[i.min(4)]
    }
}

/// A mission from `Missions\Missions.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionSetup {
    /// Identifier such as `#SINGLE1` or `#columb1@`.
    pub id: String,
    /// Display name (CP1252).
    pub name: Vec<u8>,
    /// Map file (`.m3d`).
    pub map: String,
    /// Mission script (`Mission.dll`), run by the x86 interpreter.
    pub script: String,
    /// Mission text file with briefing and in-game messages.
    pub texts: String,
    pub difficulty: Difficulty,
    /// Campaign index and mission index within it, for campaign missions.
    pub campaign: Option<(usize, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapSize {
    #[default]
    Normal,
    Large,
    Huge,
}

/// Settings of the random map generator, as indices into the menu's choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RandomMapSetup {
    pub seed: u32,
    /// `INTF_CROOM_O0` Landschaftstyp: map style from `Terrain\Res.dat`.
    pub landscape: usize,
    /// `INTF_CROOM_O1` Bodentyp.
    pub ground: usize,
    /// `INTF_CROOM_O2` Ressourcen: starting resources.
    pub resources: usize,
    /// `INTF_CROOM_O3` Mineralien: mine density.
    pub minerals: usize,
    pub size: MapSize,
    /// `INTF_CROOM_O5` Klimazone: 0 nordisch, 1 gemäßigt, 2 tropisch, 3 trocken.
    pub climate: usize,
    /// The `AI\AI.DAT` row of each nation of `TEXT\NATIONS.TXT`, matched by nation id
    /// ([`crate::random_map::ai_nations`]); empty for the original's fixed order.
    pub ai_nations: Vec<Option<u8>>,
    /// `GMTP_TP1` Startoptionen: 0 the default 18 peasants, else `Data\Start<n>.dat` (1 army,
    /// 2 big army, 3 extensive army, 4 army of peasants); digit 0 of the map name's options.
    pub start_units: usize,
    /// `GMTP_TP2` Kriegsnebel: index 1 reveals the whole map for the local player.
    pub no_fog: bool,
    /// `GMTP_TP4` Friedenszeit: index into `acr_mapgen::PEACE_TIMES` (digit 3).
    pub peace: usize,
}

impl Default for RandomMapSetup {
    /// ACR's fixed choices before the menu passed them on: big army, 20 minutes peace.
    fn default() -> Self {
        Self {
            seed: 0,
            landscape: 0,
            ground: 0,
            resources: 0,
            minerals: 0,
            size: MapSize::default(),
            climate: 0,
            ai_nations: Vec::new(),
            start_units: 2,
            no_fog: false,
            peace: 2,
        }
    }
}

/// The blank test field of the driver (`docs/testing.md`, "The blank field"): a map built in
/// code like the editor's new map, see [`crate::blank_map`]. Lengths in world pixels.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BlankSetup {
    pub size: MapSize,
    pub ground: Ground,
    /// A ramp along x: `(tenths of a degree, x0, x1)`, flat west of `x0`, rising to `x1`.
    pub slope: Option<(i32, i32, i32)>,
    /// A round hill: `(x, y, radius, height)`.
    pub hill: Option<(i32, i32, i32, i32)>,
    /// Water: `(x, y, width, height)`.
    pub water: Option<(i32, i32, i32, i32)>,
    /// Rough ground: every vertex raised by 0 to twice this many height units at
    /// random (a fixed hash of the vertex), for testing feet and bodies on bumps. Not saved.
    pub rough: i32,
    /// Round patches of other ground textures `(x, y, radius, texture)`, painted in order
    /// (for the detailed ground's transitions, docs/ground.md). Not saved.
    pub patches: Vec<(i32, i32, i32, u8)>,
    /// The test editor's field (main menu "Editor"): the placing panel is shown and
    /// fighting starts switched off ([`crate::ingame`], `editor`).
    pub editor: bool,
}

/// The one ground texture of a blank field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ground {
    #[default]
    Grass,
    Dirt,
    Snow,
    /// Pure white, no texture, light or water: a backdrop for checking animations.
    White,
    /// Pure greenscreen green (0, 255, 0), like `White`.
    Greenscreen,
    /// Open water everywhere, for ship fights (#408); see [`crate::blank_map`].
    Sea,
}

/// Who controls a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Human,
    Computer(Difficulty),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSetup {
    pub name: Vec<u8>,
    /// Index into the nations of `NATIONS.TXT`.
    pub nation: usize,
    /// Player colour 0..8.
    pub color: u8,
    /// Team 1.., or 0 for none.
    pub team: u8,
    pub control: Control,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameKind {
    Mission(MissionSetup),
    RandomMap(RandomMapSetup),
    /// The driver's blank test field: no objects, no start units, no AI, no fog.
    Blank(BlankSetup),
    /// One of ACR's own missions (`crate::acr_missions`), listed after the original's.
    Acr(crate::acr_missions::AcrMission),
}

/// A game to start: produced by "start" in the menus, consumed by the in-game screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameSetup {
    pub kind: GameKind,
    /// Players of a random map; missions define their own players.
    pub players: Vec<PlayerSetup>,
    /// Index into `players` of the player at this computer.
    pub local_player: usize,
    /// Optional rules that are not in the original game (all off by default), such as hit
    /// locations (#225). Saved with the game.
    pub rules: acr_sim::Rules,
}

/// The nation of the animals, no player's ally.
const NEUTRAL: u8 = 7;

impl GameSetup {
    /// The nation (owner number in the world) player `i` plays: on random maps and blank fields
    /// the one of his colour, in missions the `i`-th.
    pub fn nation_of(&self, i: usize) -> u8 {
        let by_color = matches!(self.kind, GameKind::RandomMap(_) | GameKind::Blank(_));
        self.players.get(i).filter(|_| by_color).map_or(i as u8, |p| p.color)
    }

    /// The nation of the player at this computer.
    pub fn local_nation(&self) -> u8 {
        self.nation_of(self.local_player)
    }

    /// The alliance masks the teams of a random map give (Fight Back 1.50, 0x5b9d33): players
    /// of the same team are allied, those without a team (0) and the animals with nobody.
    pub fn team_alliances(&self) -> [u8; 8] {
        let mut masks = std::array::from_fn(|n| 1 << n);
        for (i, p) in self.players.iter().enumerate().filter(|(_, p)| p.team != 0) {
            for (j, _) in self.players.iter().enumerate().filter(|(_, q)| q.team == p.team) {
                let (a, b) = (self.nation_of(i) & 7, self.nation_of(j) & 7);
                if a != NEUTRAL && b != NEUTRAL {
                    masks[usize::from(a)] |= 1 << b;
                }
            }
        }
        masks
    }

    /// Whether the local player has an enemy among the players of a random map.
    pub fn has_enemy(&self) -> bool {
        let own = self.team_alliances()[usize::from(self.local_nation() & 7)];
        (0..self.players.len()).any(|i| own >> (self.nation_of(i) & 7) & 1 == 0)
    }
}

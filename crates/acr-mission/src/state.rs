//! Engine-side script state: what `dmcr.exe` keeps for the scripts (`ScenaryInterface
//! SCENINF` at 0x28b7748 and the registries around it), shared by the mission and all AI DLLs.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use acr_formats::M3dMap;
use acr_formats::m3d::Areas;
use acr_formats::string_table::Texts;
use acr_sim::world::EntityId;
use acr_sim::{Command, TypeId, World};

use crate::texts::MissionTexts;

/// Number of triggers reachable by `Trigg`/`SetTrigg` (u16[512] at 0x28b78bf; the index is
/// a byte, so the bounds check against 0x1ff never fires).
pub const TRIGGERS: usize = 256;
/// Number of script timers (6-byte records at 0x28b77ff).
pub const TIMERS: usize = 32;
/// Light spots (`LSpot[64]` at 0x28b7cbf).
pub const LIGHT_SPOTS: usize = 64;
/// Ticks between two `ProcessScenary` calls: the simulation step 0x4a61e7 runs the script
/// (0x55a1d2) only when `tmtmt & 7 == 7`; the other seven ticks run the AI cities.
pub const SCRIPT_PERIOD: u64 = 8;
/// Timer and central-text decrement per script call: `8 << SpeedSh` with `SpeedSh` = 1
/// (0x55a1ff), i.e. the same units as `GetGlobalTime` (+2 per tick).
pub const TIMER_STEP: i32 = 8 << acr_sim::world::SPEED_SH;

/// A script timer (`GTimer`, 0x28b77ff + 6·n).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Timer {
    /// Remaining time, in `GetGlobalTime` units.
    pub left: i32,
    /// `Used` (+4): set by `RunTimer` and when the timer runs out.
    pub used: bool,
    /// `First` (+5): set when the timer runs out, cleared by `TimerDoneFirst`/`RunTimer`.
    pub first: bool,
}

impl Timer {
    /// Update after `ProcessScenary` (0x55a246..0x55a295).
    pub fn tick(&mut self) {
        if self.left != 0 {
            self.left -= TIMER_STEP;
            if self.left <= 0 {
                self.left = 0;
                self.first = true;
                self.used = true;
            }
        }
    }

    /// `TimerDone` (0x5635f6).
    pub fn done(&self) -> bool {
        self.left == 0 && self.used
    }
}

/// A named zone of the map (`ActiveZone`, 0x11 bytes at 0x28b83e8; from `ZON1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zone {
    /// Centre and radius in world pixels.
    pub x: i32,
    pub y: i32,
    pub r: i32,
    pub name: String,
    /// `RegisterVisibleZone` sets `Dir = 'u'`: drawn on the minimap.
    pub visible: bool,
}

/// A named unit group of the map (`ActiveGroup`, 0x31 bytes at 0x28b83dc; from `ZON1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapGroup {
    pub name: String,
    pub members: Vec<Member>,
}

/// A group member: unit index and the serial it had when it joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Member {
    pub id: u16,
    pub serial: u16,
}

/// Empty member slot (`IDS[i] == 0xFFFF`).
pub const NO_UNIT: u16 = 0xFFFF;

/// A scripted per-group process (`SGP_*`, node of the list at group+0x16). Only the head
/// runs, once per script call.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GroupOrder {
    /// `SGP_ComeIntoBuilding` (`'IBLD'`, handler 0x577945): keep sending members into a building.
    ComeIntoBuilding { building: u16, serial: u16 },
    /// `SGP_MoveToPoint` / `SGP_MakeOneStepTo` (`'MOVE'`, handler 0x57840f): ends after 768
    /// ticks, when nobody moves any more, or 128 ticks after the first arrival.
    Move { t0: i64, half: Option<i64>, flags: i32 },
    /// `SGP_RepairBuilding` (`'REPB'`, handler 0x576fa5): repair until whole or gone.
    Repair { building: u16, serial: u16 },
    /// `SGP_TakeResources` (`'TRES'`, handler 0x5773e1): keep gathering `res` near the
    /// nation's accepting buildings (refreshed every 64 ticks).
    TakeResources { nation: u8, res: u8, last: u64, bases: Vec<(i32, i32)> },
    /// `SGP_AttackByArchers` (`'ACRA'`, handler 0x578ff6): every call all members attack the
    /// best target of `FindArcherTarget` around the point the group stood at when it was
    /// given (pixels) in top area `zone`; never ends by itself. Its purpose reads `'ARCP'`
    /// after a call without a target (`missed`).
    ArcherAttack { nation: u8, x: i32, y: i32, zone: u16, missed: bool },
}

/// A script unit group (`UnitsGroup`, 0x22 bytes at 0x28b7760).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Group {
    pub members: Vec<Member>,
    /// `+0x11` StartNMask: given to units produced into the group.
    pub start_nmask: u8,
    /// `+0x16`: scripted processes, head first.
    pub orders: Vec<GroupOrder>,
}

/// A unit a script ordered (`ProduceUnit`): when it is born it joins `group`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Production {
    pub building: EntityId,
    pub kind: TypeId,
    /// Destination group.
    pub group: usize,
    /// Unused (kept for the record layout of older snapshots).
    pub ready: u64,
}

/// A light spot (`SetLightSpot`): reveals the fog around a point for the local player.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LightSpot {
    pub x: i32,
    pub y: i32,
    pub kind: i32,
}

/// Settings the scripts can query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptSetup {
    /// Difficulty per nation (`CITY[n].Difficulty`): 0 easy, 1 normal, 2 hard, 3 very hard,
    /// 4 impossible. Missions give the menu's choice to nations 0..=6; random maps give
    /// each computer player's own (0x5b4a60 passes the player's combo value less one to
    /// `StartAI`, which stores it at 0x565b28).
    pub difficulty: [u8; 8],
    /// The human player's nation (`GetMyNation`).
    pub local_player: u8,
}

impl Default for ScriptSetup {
    fn default() -> Self {
        Self { difficulty: [1, 1, 1, 1, 1, 1, 1, 0], local_player: 0 }
    }
}

/// Per-unit data the scripts need that the simulation does not keep.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UnitExtra {
    /// Alliance mask override (`OneObject+0x9a`); `None` = the nation's mask.
    pub nmask: Option<u8>,
    /// Serial bit 0 flips when the unit changes owner by capture.
    pub serial_flip: bool,
    /// `OneObject+0x23` bit1: already put into an enemy buildings collector
    /// (`SetEnemyBuildingsCollector` 0x577e71).
    pub collected: bool,
}

/// Calls per API function, by position in [`crate::api::functions`].
#[derive(Debug, Clone, Default)]
pub struct CallCounts(Vec<u64>);

impl CallCounts {
    pub(crate) fn count(&mut self, i: usize) {
        if i >= self.0.len() {
            self.0.resize(i + 1, 0);
        }
        self.0[i] += 1;
    }

    /// All calls so far.
    pub fn total(&self) -> u64 {
        self.0.iter().sum()
    }

    /// `(name, calls)` of the functions called at least once, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, u64)> + '_ {
        crate::api::functions().zip(&self.0).filter(|(_, n)| **n > 0).map(|(f, n)| (f.name, *n))
    }
}

/// The engine-side state of the script API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptState {
    pub setup: ScriptSetup,
    #[serde(skip)]
    pub texts: MissionTexts,
    /// Raw trigger words as stored: `!value`, so a zeroed array reads as all ones and every
    /// trigger is 0xFF at mission start (the scripts rely on it).
    #[serde(with = "acr_sim::saved::array")]
    pub triggers: [u16; TRIGGERS],
    #[serde(with = "acr_sim::saved::array")]
    pub timers: [Timer; TIMERS],
    #[serde(with = "acr_sim::saved::array")]
    pub light_spots: [LightSpot; LIGHT_SPOTS],
    /// The local player's fog of war while the scripts run (the host puts it here for each
    /// tick, see `Scripts::set_fog`); `None` reads as everything visible, like fog off.
    pub fog: Option<acr_sim::fog::Fog>,
    /// `SetScenarioVisionMode`: the player also sees what his allies see.
    pub allied_vision: bool,
    /// `TextDisable[52]`: hidden `{A}`..`{z}` sections of `#BRIEFING`.
    #[serde(with = "acr_sim::saved::array")]
    pub text_disable: [bool; 52],
    /// `Victory`, `LooseGame` flags; once set the game stops.
    pub victory: bool,
    pub defeat: bool,
    /// Central text and its remaining time (`CTextTime`, -16 per script call).
    pub central_text: Option<(Vec<u8>, i32)>,
    pub zones: Vec<Zone>,
    pub map_groups: Vec<MapGroup>,
    /// `ZGRP`: zone groups, each the zones with one name.
    pub zone_groups: Vec<Vec<usize>>,
    /// `UGRP`: script unit groups.
    pub groups: Vec<Group>,
    /// Registered variables `(machine, address, size)`: saved with the game.
    pub vars: Vec<(u8, u32, u32)>,
    /// Upgrade names in registration order (until the simulation has upgrades).
    pub upgrades: Vec<String>,
    /// `AssignTBL[8]` (0x6714f0): nation remap applied to many `byte Nation` arguments.
    pub assign: [u8; 8],
    /// Alliance masks of the nations (`Nation+0x11ed1`), bit k = nation k is a friend.
    pub nmask: [u8; 8],
    /// `CITY[n].Difficulty`.
    pub difficulty: [u8; 8],
    /// The AI landing's groups per nation (`CITY+0xf4e`, `+0xf50`): start and destination
    /// group (see [`ScriptState::sync_desant`]).
    pub desant: [(Option<usize>, Option<usize>); 8],
    /// Player names set by `SetPlayerName`.
    pub player_names: [Option<Vec<u8>>; 8],
    /// Nations whose AI was switched on by `StartAI`: `(nation, DLL path)`.
    pub ai_started: Vec<(u8, String)>,
    pub extra: BTreeMap<u32, UnitExtra>,
    /// Per-nation selection (`Selm`/`SerN`/`NSL`).
    pub selection: [Vec<Member>; 8],
    /// `SCENINF+0x54`: API errors (bad handles, unknown names).
    pub errors: u32,
    pub error_log: Vec<String>,
    /// Calls per API function (for coverage reports).
    #[serde(skip)]
    pub calls: CallCounts,
    /// Calls to functions that have no entry at all.
    #[serde(skip)]
    pub unknown_calls: BTreeMap<String, u64>,
    /// Orders given while loading (DllMain, InitAI), delivered with the first tick.
    pub pending_commands: Vec<Command>,
    /// The game's interface texts (`GetTextByID`; `Comment.txt`, `Text/*.txt`, ...).
    #[serde(skip)]
    pub strings: Texts,
    /// Answers to questions for the script call being (re)run, in order.
    pub answers: VecDeque<u32>,
    /// Questions answered in the current call (to know which answer is next).
    pub answers_used: usize,
    /// AI parameters given by `StartAI`: land type per nation (`GetLandType`).
    pub land_type: [u8; 8],
    /// The map's `TOP1` areas ("top zones").
    #[serde(skip)]
    pub topo: Option<Areas>,
    /// Script productions waiting for their unit to be born.
    pub production: Vec<Production>,
    /// Units already looked at for productions.
    pub seen_units: usize,
    /// The AI cities (projects of the computer players).
    pub cities: [crate::aicity::City; 8],
    /// The units the running AI call has looked up (`GetOBJ`): it may write into them.
    #[serde(skip)]
    pub mirrors: BTreeSet<u16>,
    /// How many objects of each type the running AI's nation has, and how many of them are
    /// finished; counted at the first question (`GetUnits`) of each call.
    #[serde(skip)]
    pub(crate) amounts: Vec<(u32, u32)>,
    /// The busy loops found so far (or that a caller is none), by machine and return address.
    #[serde(skip)]
    pub(crate) zone_scans: HashMap<(u8, u32), Option<crate::api::zone_scan::Scan>>,
    /// Game files the scripts may read (`RReset`/`Gopen`; DipServer's `Dip\*`), by normalized
    /// path; files they write live here too.
    #[serde(skip)]
    pub files: BTreeMap<String, Vec<u8>>,
    /// The files of [`ScriptState::files`] the scripts created or wrote to.
    #[serde(skip)]
    pub written: BTreeSet<String>,
    /// Open file handles: path and read/write position.
    pub open_files: BTreeMap<u32, (String, usize)>,
    pub next_file: u32,
    /// `SendDipCommand` data waiting for `PerformDipCommand`.
    pub dip_commands: Vec<Vec<u8>>,
    /// Log every API call into `trace_log` (`acr mission-run --trace`).
    #[serde(skip)]
    pub trace: bool,
    #[serde(skip)]
    pub trace_log: Vec<String>,
    /// Guest copies handed out (`GetTextByID` strings, link lists), per machine and key.
    pub text_cache: BTreeMap<(u8, Vec<u8>), u32>,
}

impl ScriptState {
    pub fn new(setup: ScriptSetup, texts: MissionTexts) -> Self {
        let difficulty = setup.difficulty;
        Self {
            setup,
            texts,
            triggers: [0; TRIGGERS],
            timers: [Timer::default(); TIMERS],
            light_spots: [LightSpot::default(); LIGHT_SPOTS],
            fog: None,
            allied_vision: false,
            text_disable: [false; 52],
            victory: false,
            defeat: false,
            central_text: None,
            zones: Vec::new(),
            map_groups: Vec::new(),
            zone_groups: Vec::new(),
            groups: Vec::new(),
            vars: Vec::new(),
            upgrades: Vec::new(),
            assign: [0, 1, 2, 3, 4, 5, 6, 7],
            nmask: std::array::from_fn(|n| 1 << n),
            difficulty,
            desant: [(None, None); 8],
            player_names: Default::default(),
            ai_started: Vec::new(),
            extra: BTreeMap::new(),
            selection: Default::default(),
            errors: 0,
            error_log: Vec::new(),
            calls: CallCounts::default(),
            unknown_calls: BTreeMap::new(),
            pending_commands: Vec::new(),
            strings: Texts::default(),
            answers: VecDeque::new(),
            answers_used: 0,
            land_type: [0; 8],
            topo: None,
            production: Vec::new(),
            seen_units: 0,
            cities: Default::default(),
            mirrors: BTreeSet::new(),
            amounts: Vec::new(),
            zone_scans: HashMap::new(),
            files: BTreeMap::new(),
            written: BTreeSet::new(),
            open_files: BTreeMap::new(),
            next_file: 0x4000,
            dip_commands: Vec::new(),
            trace: false,
            trace_log: Vec::new(),
            text_cache: BTreeMap::new(),
        }
    }

    /// Takes the map's named zones and groups (`ZON1`) and its areas (`TOP1`). The loader binds
    /// every group member position to the unit standing there (0x543bef); [`World::from_map`]
    /// creates the units at their `UNI3` positions, so the unit is found by its position.
    pub fn bind_map(&mut self, map: &M3dMap, world: &World) {
        self.topo = map.land_areas.clone();
        self.seen_units = world.units.len();
        self.zones = map
            .zones
            .iter()
            .map(|z| Zone { x: z.x, y: z.y, r: z.radius, name: z.name.clone(), visible: false })
            .collect();
        let mut at: BTreeMap<(i32, i32), u32> = BTreeMap::new();
        for u in &world.units {
            at.entry((u.pos.x, u.pos.y)).or_insert(u.id.0);
        }
        self.map_groups = map
            .groups
            .iter()
            .map(|g| MapGroup {
                name: g.name.clone(),
                members: g
                    .members
                    .iter()
                    .filter_map(|p| at.get(p))
                    .map(|&id| Member { id: id as u16, serial: self.serial(EntityId(id)) })
                    .collect(),
            })
            .collect();
    }

    /// The serial number of a unit (`OneObject+0x71`). Slots are never reused in ACR, so the
    /// serial only has to change on capture (bit 0, as in 0x5f4cfe). The original draws it
    /// from a counter (0x4ef9ce), so no live object has serial 0; the AI DLLs rely on that:
    /// their building slots start zeroed (index 0, serial 0) and count as free only while
    /// object 0's serial differs (Spain.dll 0x10007071..). Hence `id + 1`.
    pub fn serial(&self, id: EntityId) -> u16 {
        let flip = self.extra.get(&id.0).is_some_and(|e| e.serial_flip);
        ((id.0 as u16).wrapping_add(1) << 1) ^ u16::from(flip)
    }

    /// The alliance mask of a unit (`OneObject+0x9a`).
    pub fn unit_nmask(&self, id: EntityId, owner: u8) -> u8 {
        self.extra.get(&id.0).and_then(|e| e.nmask).unwrap_or(self.nmask[usize::from(owner & 7)])
    }

    /// Hands the alliance masks to the simulation, which tells friend from foe by them
    /// (`NMask` of the nations and of every object).
    pub fn sync_alliances(&self, world: &mut World) {
        world.nation_mask = self.nmask;
        world.difficulty = self.difficulty;
        for u in &mut world.units {
            u.nmask = self.unit_nmask(u.id, u.owner);
        }
    }

    /// Objects the last step captured (`acr_sim::capture`): their serial's bit 0 flips, so
    /// groups no longer hold them, and they take their new nation's mask (0x5290c3). Each
    /// capture is taken once.
    pub fn note_captures(&mut self, world: &mut World) {
        for id in std::mem::take(&mut world.captured) {
            let e = self.extra.entry(id.0).or_default();
            e.serial_flip = !e.serial_flip;
            e.nmask = None;
        }
    }

    /// Exchanges the AI landing's groups with the simulation (`acr_sim::desant`): the units
    /// the last step took from a start group leave it, which is cleaned first as the engine
    /// does before taking (0x56d0cc: alive or hidden units with their serial); the units
    /// that landed join the destination group (0x56dc5f: appended unless there); then the
    /// start groups' units go to the simulation for the next step. `mission`: a mission
    /// script runs.
    pub fn sync_desant(&mut self, world: &mut World, mission: bool) {
        world.desant.mission = mission;
        for n in 0..8 {
            let (start, dest) = self.desant[n];
            let taken = std::mem::take(&mut world.desant.cities[n].taken);
            let landed = std::mem::take(&mut world.desant.cities[n].landed);
            let valid = |st: &Self, m: Member| {
                m.id != NO_UNIT
                    && world.units.get(usize::from(m.id)).is_some_and(|u| u.alive && u.living())
                    && st.serial(EntityId(u32::from(m.id))) == m.serial
            };
            if let Some(g) = start
                && !taken.is_empty()
            {
                let kept: Vec<Member> = self.groups[g]
                    .members
                    .iter()
                    .copied()
                    .filter(|&m| valid(self, m) && !taken.contains(&EntityId(u32::from(m.id))))
                    .collect();
                self.groups[g].members = kept;
            }
            if let Some(g) = dest {
                for id in landed {
                    if !self.groups[g].members.iter().any(|m| u32::from(m.id) == id.0) {
                        let serial = self.serial(id);
                        self.groups[g].members.push(Member { id: id.0 as u16, serial });
                    }
                }
            }
            world.desant.cities[n].start = start.map(|g| {
                self.groups[g].members.iter().filter(|&&m| valid(self, m)).map(|m| EntityId(u32::from(m.id))).collect()
            });
        }
    }

    /// Opens a file of [`ScriptState::files`] and returns its handle.
    pub fn open_file(&mut self, path: String) -> u32 {
        self.next_file += 1;
        self.open_files.insert(self.next_file, (path, 0));
        self.next_file
    }

    /// Creates a file of [`ScriptState::files`], or empties it.
    pub fn create_file(&mut self, path: &str) {
        self.written.insert(path.to_owned());
        self.files.insert(path.to_owned(), Vec::new());
    }

    /// Reports a script error like `IntErr` (0x55b581; silent in the original unless an
    /// `ERR.LOG` file exists) and counts it.
    pub fn error(&mut self, message: impl Into<String>) {
        self.errors += 1;
        if self.error_log.len() < 256 {
            self.error_log.push(message.into());
        }
    }

    /// Per-call bookkeeping after `ProcessScenary` (0x55a1d2): central text time and timers.
    pub fn after_script(&mut self) {
        if let Some((_, t)) = &mut self.central_text {
            *t -= TIMER_STEP;
            if *t <= 0 {
                self.central_text = None;
            }
        }
        for t in &mut self.timers {
            t.tick();
        }
    }
}

//! Runs the original mission and AI scripts (32-bit x86 DLLs) on the ACR simulation.
//!
//! `acr-script` executes the DLLs' machine code and traps their calls into the game API;
//! this crate implements that API ([`api`]) on top of `acr-sim`'s [`World`] and drives the
//! scripts the way `dmcr.exe` does:
//!
//! - **Mission start**: the DLL is loaded and `DllMain` runs (it calls the script's own
//!   `OnInit`; the engine never calls `OnInit` itself, see 0x55afdd). The mission text file
//!   (briefing, pages) is parsed into [`texts::MissionTexts`].
//! - **Ticks**: the simulation step 0x4a61e7 runs `ProcessScenary()` once every 8 ticks (when
//!   `tmtmt & 7 == 7`), followed by the timer bookkeeping and the group processes (0x55a1d2).
//!   [`Scripts::tick`] does the same before every [`World::step`]. Script effects that create
//!   or remove objects change the world at once (the scripts query the result in the same
//!   call); orders become [`Command`]s for that tick's step, so the tick's command stream
//!   holds both the players' and the scripts' orders.
//! - **Events**: pages, messages, victory and defeat are queued as [`MissionEvent`]s for the
//!   game UI ([`Scripts::take_events`]).
//! - **Questions**: the original's `AskQuestion` blocks inside the script until the player
//!   answers. ACR rolls the script call back (scripts, their state and the world are restored
//!   from a snapshot), reports the question and reruns the call once [`Scripts::answer`] has
//!   been given; meanwhile [`Scripts::waiting`] tells the game to stop stepping the world.
//!
//! Scripts are part of the deterministic simulation: the interpreter, the guest heap and the
//! API are deterministic, so every peer (or a replay) that runs the same scripts on the same
//! world gets the same results. [`Scripts`] is `Clone` for snapshots.
//!
//! Why a separate crate: `acr-script` stays a generic Win32/x86 sandbox and `acr-sim` stays
//! free of scripting; the API layer needs both and is the only place that knows the original
//! engine's script-facing structures.

pub mod aicity;
pub mod api;
pub mod diplomacy;
pub mod events;
pub mod guest;
pub mod saved;
pub mod state;
pub mod texts;
pub mod vm;
pub mod world_ops;

use acr_formats::M3dMap;
use acr_formats::string_table::Texts;
use acr_sim::{Command, World};

pub use events::MissionEvent;
pub use state::{SCRIPT_PERIOD, ScriptSetup, ScriptState};
use texts::MissionTexts;
use vm::ScriptVm;

use api::{Api, Caller};

/// An AI DLL and the nations it plays. The original loads the DLL once per process
/// (`LoadLibrary` returns the same module for every nation using it), so the nations share
/// one machine and the DLL tells them apart with `GetAINation`.
#[derive(Debug, Clone)]
struct AiScript {
    vm: ScriptVm,
    nations: Vec<u8>,
}

/// State saved before a mission call that may ask a question.
#[derive(Debug, Clone)]
struct Snapshot {
    vm: ScriptVm,
    state: Box<ScriptState>,
    world: Box<World>,
}

/// All scripts of a running game and the engine-side state they share.
#[derive(Debug, Clone)]
pub struct Scripts {
    state: ScriptState,
    mission: Option<ScriptVm>,
    /// The mission imports a question function, so its calls are snapshotted.
    asks: bool,
    ais: Vec<AiScript>,
    /// `DipServer.dll` (neutral tribes), if loaded.
    dip: Option<ScriptVm>,
    /// The tick DipServer last ran for.
    dip_tick: Option<u64>,
    events: Vec<MissionEvent>,
    errors: Vec<String>,
    /// Answers given for the pending call.
    answers: Vec<u32>,
    /// A question is open: the tick has to be rerun after the answer.
    waiting: bool,
    /// Orders given before the open question in the same tick, by the loading scripts or
    /// DipServer: they do not run again, so the rerun takes their orders from here.
    held: Vec<Command>,
    /// Entries of `ai_started` already handed out by [`Scripts::ai_requests`].
    ai_requests_seen: usize,
    /// `CenterFound` per nation: the AI city has seen a peasant.
    center_found: [bool; 8],
    /// Log script activity (for `acr mission-run --trace`).
    pub trace: bool,
    trace_lines: Vec<String>,
}

const MISSION_VM: u8 = 0;
/// Machine id of `DipServer.dll` for guest-memory caches.
pub const DIP_VM: u8 = 0xFF;

impl Scripts {
    /// The script layer of a game on `map`. `texts` is the mission text file (may be empty).
    pub fn new(map: &M3dMap, world: &World, texts: &[u8], setup: ScriptSetup) -> Self {
        let mut state = ScriptState::new(setup, MissionTexts::parse(texts));
        state.bind_map(map, world);
        Self {
            state,
            mission: None,
            asks: false,
            ais: Vec::new(),
            dip: None,
            dip_tick: None,
            events: Vec::new(),
            errors: Vec::new(),
            answers: Vec::new(),
            waiting: false,
            held: Vec::new(),
            ai_requests_seen: 0,
            center_found: [false; 8],
            trace: false,
            trace_lines: Vec::new(),
        }
    }

    /// The game's interface texts for `GetTextByID` (`Comment.txt`, `Text\*.txt`, ...).
    pub fn set_strings(&mut self, strings: Texts) {
        self.state.strings = strings;
    }

    /// Hands the local player's fog of war to the scripts for the coming ticks
    /// (`GetFogSpotVisibility`) and returns the one they had.
    pub fn set_fog(&mut self, fog: Option<acr_sim::fog::Fog>) -> Option<acr_sim::fog::Fog> {
        std::mem::replace(&mut self.state.fog, fog)
    }

    /// Sets the nations' alliance masks (`Nation+0x11ed1`) the scripts keep and hand to the
    /// simulation each tick; the test editor's "Kampf" rule uses it, as no script sets them.
    pub fn set_alliances(&mut self, masks: [u8; 8]) {
        self.state.nmask = masks;
    }

    pub fn state(&self) -> &ScriptState {
        &self.state
    }

    /// Loads the mission script and runs its `DllMain` (which runs the script's `OnInit`).
    pub fn load_mission(&mut self, world: &mut World, dll: &[u8], path: &str) -> Result<(), String> {
        let mut commands = Vec::new();
        let mut api = Api {
            st: &mut self.state,
            world,
            commands: &mut commands,
            events: &mut self.events,
            caller: Caller::Mission,
            vm: MISSION_VM,
            dip: None,
        };
        match ScriptVm::load(dll, path, &mut api) {
            Ok(vm) => {
                self.asks = vm.machine.process.thunks.iter().any(|t| t.name.starts_with("Ask"));
                self.mission = Some(vm);
                self.state.pending_commands.extend(commands);
                Ok(())
            }
            Err(e) => {
                self.fail(e.clone());
                Err(e)
            }
        }
    }

    /// Loads an AI DLL for `nation` (or reuses the machine of an already loaded DLL with the
    /// same path) and runs `InitAI` for it.
    pub fn load_ai(&mut self, world: &mut World, nation: u8, dll: &[u8], path: &str) -> Result<(), String> {
        let mut commands = Vec::new();
        let i = match self.ais.iter().position(|a| a.vm.path.eq_ignore_ascii_case(path)) {
            Some(i) => i,
            None => {
                let mut api = Api {
                    st: &mut self.state,
                    world,
                    commands: &mut commands,
                    events: &mut self.events,
                    caller: Caller::Ai(nation),
                    vm: self.ais.len() as u8 + 1,
                    dip: self.dip.as_mut(),
                };
                let vm = ScriptVm::load(dll, path, &mut api)?;
                self.ais.push(AiScript { vm, nations: Vec::new() });
                self.ais.len() - 1
            }
        };
        let mut api = Api {
            st: &mut self.state,
            world,
            commands: &mut commands,
            events: &mut self.events,
            caller: Caller::Ai(nation),
            vm: i as u8 + 1,
            dip: self.dip.as_mut(),
        };
        let ai = &mut self.ais[i];
        ai.vm.call_export(&mut api, "InitAI")?;
        ai.nations.push(nation);
        // The nation is AI-controlled (Nat+0x1a729 bit3): its search schedule changes.
        world.ai[usize::from(nation) & 7] = true;
        // `StartAI` looks at every nation's island (0x565bdf).
        for n in 0..8 {
            acr_sim::desant::check_island(world, n);
        }
        self.state.pending_commands.extend(commands);
        Ok(())
    }

    /// Sets the land type a computer nation's AI reads with `GetLandType` (`City+0x184`, the
    /// `land` argument of `StartAI`); call it before [`Scripts::load_ai`].
    pub fn set_land_type(&mut self, nation: u8, land: u8) {
        self.state.land_type[usize::from(nation & 7)] = land;
    }

    /// Whether a mission script is loaded (the engine's SCENINF+0x10, 0x28b7758).
    pub fn has_mission(&self) -> bool {
        self.mission.is_some()
    }

    /// Whether `DipServer.dll` runs.
    pub fn has_diplomacy(&self) -> bool {
        self.dip.is_some()
    }

    /// Game files the scripts may open (`RReset`, `Gopen`): DipServer reads `Dip\*`.
    pub fn add_file(&mut self, path: &str, data: Vec<u8>) {
        self.state.files.insert(acr_formats::normalize_path(path), data);
    }

    /// Loads `DipServer.dll` (the diplomacy system for neutral tribes, `$PSB` map groups) and
    /// runs `DllMain` and `InitDipForThisMap()`, as the engine does at game start (0x5b4cf5).
    pub fn load_diplomacy(&mut self, world: &mut World, dll: &[u8], path: &str) -> Result<(), String> {
        let mut commands = Vec::new();
        let mut api = Api {
            st: &mut self.state,
            world,
            commands: &mut commands,
            events: &mut self.events,
            caller: Caller::Diplomacy,
            vm: DIP_VM,
            dip: None,
        };
        let mut vm = ScriptVm::load(dll, path, &mut api)?;
        vm.call_export(&mut api, "?InitDipForThisMap@@YAXXZ")?;
        self.dip = Some(vm);
        self.state.pending_commands.extend(commands);
        Ok(())
    }

    /// `ProcessDipRelations()` (before `ProcessScenary`, 0x55a1e1) after executing the
    /// diplomacy commands sent since the last call (`PerformDipCommand`, net command 0x5d).
    fn run_diplomacy(&mut self, world: &mut World, commands: &mut Vec<Command>) {
        let Some(dip) = &mut self.dip else { return };
        if dip.failed.is_some() {
            return;
        }
        acr_sim::prof_scope!("script.diplomacy");
        let mut api = Api {
            st: &mut self.state,
            world,
            commands,
            events: &mut self.events,
            caller: Caller::Diplomacy,
            vm: DIP_VM,
            dip: None,
        };
        for data in std::mem::take(&mut api.st.dip_commands) {
            let Some(p) = dip.machine.process.heap.alloc(&mut dip.machine.mem, data.len().max(1) as u32, true) else {
                break;
            };
            if dip.machine.mem.write_bytes(p, &data).is_ok() {
                let r = dip.call_export_with(&mut api, "?PerformDipCommand@@YAXPADH@Z", &[p, data.len() as u32]);
                if let Err(e) = r {
                    self.errors.push(e);
                }
            }
            dip.machine.process.heap.free(p);
        }
        if dip.failed.is_none()
            && let Err(e) = dip.tick(&mut api)
        {
            self.errors.push(e);
        }
    }

    /// AI DLLs the mission asked for (`StartAI`) since the last call: `(nation, game path)`.
    /// The caller reads them and calls [`Scripts::load_ai`].
    pub fn ai_requests(&mut self) -> Vec<(u8, String)> {
        let new = self.state.ai_started[self.ai_requests_seen..].to_vec();
        self.ai_requests_seen = self.state.ai_started.len();
        new
    }

    /// Whether the game has ended (victory or defeat): the original stops the simulation.
    pub fn ended(&self) -> bool {
        self.state.victory || self.state.defeat
    }

    /// A question is open: do not step the world; call [`Scripts::answer`], then
    /// [`Scripts::tick`] again for the same tick.
    pub fn waiting(&self) -> bool {
        self.waiting
    }

    /// Answers the open question (OK = 1, No = 0, or the chosen line).
    pub fn answer(&mut self, answer: u32) {
        if self.waiting {
            self.answers.push(answer);
            self.waiting = false;
        }
    }

    /// Runs the scripts for the tick about to be simulated, *before* [`World::step`];
    /// returns the orders to pass to that step. Returns nothing while a question is open or
    /// after the game has ended.
    pub fn tick(&mut self, world: &mut World) -> Vec<Command> {
        self.state.note_captures(world);
        if self.waiting || self.ended() {
            return Vec::new();
        }
        let mission = self.mission.is_some();
        self.state.sync_desant(world, mission);
        let mut commands = std::mem::take(&mut self.held);
        commands.append(&mut self.state.pending_commands);
        api::run_production(&mut self.state, world);
        // The step that is about to run has `tmtmt` = tick + 1.
        let tmtmt = world.tick.0 + 1;
        let phase = (tmtmt % SCRIPT_PERIOD) as u8;
        if phase == SCRIPT_PERIOD as u8 - 1 {
            // A question reruns this tick: DipServer has already run for it.
            if self.dip_tick != Some(tmtmt) {
                self.dip_tick = Some(tmtmt);
                self.run_diplomacy(world, &mut commands);
            }
            if !self.run_mission(world, &mut commands) {
                self.held = commands;
                return Vec::new();
            }
            self.state.after_script();
            self.run_group_orders(world, &mut commands);
        }
        self.run_ai(world, &mut commands, phase);
        self.state.sync_alliances(world);
        self.state.sync_desant(world, mission);
        commands
    }

    /// `City::ProcessCreation` of the nation whose phase this is (0x4a69a5..0x4a6afe): nation
    /// k runs on ticks with `tmtmt % 8 == k` (nation 7 never: its phase is the mission's). The
    /// AI starts on the call after the nation first owns a peasant (`CenterFound`), then
    /// `ProcessAI` runs once per call (0x42fb39).
    fn run_ai(&mut self, world: &mut World, commands: &mut Vec<Command>, nation: u8) {
        let Some(i) = self.ais.iter().position(|a| a.nations.contains(&nation)) else { return };
        let k = usize::from(nation);
        if !self.center_found[k] {
            // FindCenter on the first call (0x433818); the AI runs from the next one.
            self.center_found[k] = acr_sim::aiplace::start(world, nation);
            return;
        }
        let vm_id = i as u8 + 1;
        let ai = &mut self.ais[i];
        if ai.vm.failed.is_some() {
            return;
        }
        acr_sim::prof_scope!("script.ai");
        {
            acr_sim::prof_scope!("script.ai.enum_prop");
            crate::aicity::enum_prop(&mut self.state, world, nation);
        }
        // Refresh the objects the DLL holds pointers to, run, copy the AI's writes back.
        let mirrored: Vec<u16> =
            self.state.mirrors.get(&vm_id).map(|s| s.iter().copied().collect()).unwrap_or_default();
        for &idx in &mirrored {
            let _ = guest::write_mirror(
                &mut ai.vm.machine.mem,
                &self.state,
                world,
                acr_sim::world::EntityId(u32::from(idx)),
            );
        }
        let mut api = Api {
            st: &mut self.state,
            world,
            commands,
            events: &mut self.events,
            caller: Caller::Ai(nation),
            vm: vm_id,
            dip: self.dip.as_mut(),
        };
        if let Err(e) = ai.vm.tick(&mut api) {
            self.errors.push(e);
        }
        let mirrored: Vec<u16> =
            self.state.mirrors.get(&vm_id).map(|s| s.iter().copied().collect()).unwrap_or_default();
        for idx in mirrored {
            let _ = guest::read_back(&ai.vm.machine.mem, world, idx);
        }
        acr_sim::prof_scope!("script.ai.execute");
        crate::aicity::execute(&mut self.state, world, nation);
    }

    /// The AI DLL the original would load for a computer nation (`LoadAIDLL` from game
    /// start, 0x53e9d2 / 0x5b4a60): the nation of its first peasant (unit id suffix such as
    /// `(SP)`, matched in `NATIONS.LST`) gives the key `<NATIONID>.0`, whose text in
    /// `TEXT\AI.TXT` is the DLL path (`SPAIN.0 AI\Spain.dll`).
    pub fn ai_dll_for(&self, world: &World, nation: u8, nations_lst: &[u8]) -> Option<String> {
        let peasant =
            world.units.iter().find(|u| u.living() && u.owner == nation && world.catalog.get(u.kind).peasant)?;
        let id = &world.catalog.get(peasant.kind).id;
        let suffix = &id[id.rfind('(')?..];
        let text = String::from_utf8_lossy(nations_lst);
        let nation_id = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).find_map(|w| {
            (w.len() >= 7 && w[5..7].iter().any(|s| s.eq_ignore_ascii_case(suffix))).then(|| w[0].to_owned())
        })?;
        let key = format!("{nation_id}.0");
        let path = String::from_utf8_lossy(self.state.strings.get(&key)).into_owned();
        (path != key).then_some(path)
    }

    /// Runs `ProcessScenary`; false if the call was rolled back for a question.
    fn run_mission(&mut self, world: &mut World, commands: &mut Vec<Command>) -> bool {
        let Some(vm) = &mut self.mission else { return true };
        if vm.failed.is_some() {
            return true;
        }
        acr_sim::prof_scope!("script.mission");
        let snapshot = self.asks.then(|| Snapshot {
            vm: vm.clone(),
            state: Box::new(self.state.clone()),
            world: Box::new(world.clone()),
        });
        let events_before = self.events.len();
        let commands_before = commands.len();
        self.state.answers = self.answers.iter().copied().collect();
        self.state.answers_used = 0;
        let calls_before = self.state.calls.total();
        let mut api = Api {
            st: &mut self.state,
            world,
            commands,
            events: &mut self.events,
            caller: Caller::Mission,
            vm: MISSION_VM,
            dip: None,
        };
        let result = vm.tick(&mut api);
        if self.trace {
            let after = self.state.calls.total();
            self.trace_lines.push(format!(
                "ProcessScenary: {} API calls, {} instructions",
                after - calls_before,
                vm.last_steps
            ));
        }
        match result {
            Ok(()) => {
                self.answers.clear();
                true
            }
            Err(e) if e.contains(api::game::QUESTION_PENDING) => {
                let Some(snap) = snapshot else { return true };
                // The question stays reported; everything else of the call is undone.
                let question = self.events.pop();
                self.events.truncate(events_before);
                self.events.extend(question);
                commands.truncate(commands_before);
                *vm = snap.vm;
                let calls = std::mem::take(&mut self.state.calls);
                self.state = *snap.state;
                self.state.calls = calls;
                *world = *snap.world;
                self.waiting = true;
                false
            }
            Err(e) => {
                self.errors.push(e.clone());
                self.events.push(MissionEvent::Error { title: "Mission script error".into(), text: e });
                true
            }
        }
    }

    /// Runs the head process of every group that has one (`SGP_*`, after the script).
    fn run_group_orders(&mut self, world: &mut World, commands: &mut Vec<Command>) {
        acr_sim::prof_scope!("script.group_orders");
        let mut api = Api {
            st: &mut self.state,
            world,
            commands,
            events: &mut self.events,
            caller: Caller::Mission,
            vm: MISSION_VM,
            dip: None,
        };
        api::groups::run_group_orders(&mut api);
    }

    /// The objectives text: `#BRIEFING` without the `{X}` markers and without the sections
    /// switched off by `DisableMission` (as `CreateMissText`, 0x55ad9b, writes `Miss.txt`).
    pub fn briefing(&self) -> Vec<u8> {
        let Some(b) = self.state.texts.get("BRIEFING") else { return Vec::new() };
        let mut out = Vec::new();
        let mut hidden = false;
        let body = &b.body;
        let mut i = 0;
        while i < body.len() {
            if body[i] == b'{' && i + 2 < body.len() && body[i + 2] == b'}' {
                hidden = self.state.text_disable[api::game::section(body[i + 1])];
                i += 3;
                continue;
            }
            if !hidden {
                out.push(body[i]);
            }
            i += 1;
        }
        out
    }

    /// Events raised since the last call, in order.
    pub fn take_events(&mut self) -> Vec<MissionEvent> {
        std::mem::take(&mut self.events)
    }

    /// Trace lines since the last call (`trace` must be on): every API call with its
    /// arguments and result, and a summary per `ProcessScenary`.
    pub fn take_trace(&mut self) -> Vec<String> {
        self.state.trace = self.trace;
        let mut out = std::mem::take(&mut self.state.trace_log);
        out.append(&mut self.trace_lines);
        out
    }

    /// Script failures (a failed script is not called again).
    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    /// Instructions executed by all scripts so far.
    pub fn instructions(&self) -> u64 {
        self.mission.iter().map(|m| m.machine.steps).sum::<u64>()
            + self.ais.iter().map(|a| a.vm.machine.steps).sum::<u64>()
    }

    fn fail(&mut self, e: String) {
        self.errors.push(e.clone());
        self.events.push(MissionEvent::Error { title: "Mission script error".into(), text: e });
    }
}

/// Text files of a script that a map names in its `.DLL` chunk (history battles): the
/// engine replaces the extension of the DLL path with `.txt` for the pages and reads
/// `.str` into the string table (0x5b47be..0x5b48b5). Returns `(texts, strings)`.
pub fn map_script_texts(dll: &str) -> (String, String) {
    let stem = dll.rfind('.').map_or(dll, |i| &dll[..i]);
    (format!("{stem}.txt"), format!("{stem}.str"))
}

/// A one-line description of an event for logs.
pub fn describe(e: &MissionEvent) -> String {
    let text = |t: &[u8]| {
        let s = texts::cp1252(t);
        let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
        if s.chars().count() > 100 { format!("{}…", s.chars().take(100).collect::<String>()) } else { s }
    };
    match e {
        MissionEvent::Page { id, text: t, .. } => format!("page {id}: {}", text(t)),
        MissionEvent::Question { id, text: t, .. } => format!("question {id}: {}", text(t)),
        MissionEvent::Choice { id, choices, .. } => format!("choice {id}: {} options", choices.len()),
        MissionEvent::CentralText { text: t, ticks } => format!("central text ({ticks} ticks): {}", text(t)),
        MissionEvent::Hint { text: t, ticks, .. } => format!("hint ({ticks} frames): {}", text(t)),
        MissionEvent::Victory => "VICTORY".into(),
        MissionEvent::Defeat => "DEFEAT".into(),
        MissionEvent::Briefing => "objectives changed".into(),
        MissionEvent::Camera { x, y } => format!("camera to ({x}, {y})"),
        MissionEvent::Diplomacy { command } => format!("diplomacy: {}", texts::cp1252(command)),
        MissionEvent::Error { title, text } => format!("error: {title}: {text}"),
    }
}

#[cfg(test)]
mod tests {
    use acr_script::test_dll::{BASE, CODE_RVA, TestDll, call_iat};
    use acr_sim::Command;
    use acr_sim::world::EntityId;

    use super::*;

    /// Address of the string `"Q"` in [`mission_calling`]'s DLL.
    const Q: u32 = BASE + CODE_RVA + 0x40;

    /// A mission whose `ProcessScenary` returns `import(arg)`.
    fn mission_calling(import: &'static str, arg: u32) -> Vec<u8> {
        let dll = TestDll { imports: vec![("dmcr.exe", vec![import])] };
        // 0: the entry point (`mov eax, 1; ret 12`); 0x10: `ProcessScenary`; 0x40: a string.
        let mut code = vec![0xB8, 1, 0, 0, 0, 0xC2, 12, 0];
        code.resize(0x10, 0x90);
        code.push(0x68);
        code.extend(arg.to_le_bytes());
        call_iat(&mut code, dll.iat(import));
        code.extend([0x83, 0xC4, 4, 0xC3]);
        code.resize(0x40, 0x90);
        code.extend(b"Q\0");
        dll.build(&code, &[("ProcessScenary", 0x10)])
    }

    /// A world just before a tick on which the mission script runs, with the mission loaded.
    fn start(mission: &[u8]) -> (World, Scripts) {
        let mut world = World::new(acr_sim::map::MapGrid::open(1).into(), Default::default(), Default::default());
        let texts = b"#Q Title\r\nYes or no?\r\n";
        let mut scripts = Scripts::new(&M3dMap::default(), &world, texts, ScriptSetup::default());
        scripts.load_mission(&mut world, mission, "test.dll").unwrap();
        world.tick.0 = SCRIPT_PERIOD - 2;
        (world, scripts)
    }

    /// `May.dll` asks for the group of area 0xFFFE (a building on a spot without an area),
    /// half a megabyte behind its array: not a group, but no reason to stop the AI.
    #[test]
    fn a_handle_at_an_unmapped_address_is_no_group() {
        let (mut world, mut scripts) = start(&mission_calling("CleanGroup", 0x0180_0000));
        scripts.tick(&mut world);
        assert!(scripts.errors().is_empty(), "{:?}", scripts.errors());
    }

    /// The tick a question interrupts is rerun after the answer, with the orders that were
    /// already given in it.
    #[test]
    fn orders_before_a_question_survive_it() {
        let (mut world, mut scripts) = start(&mission_calling("AskQuestion", Q));
        assert!(scripts.asks);
        let order = Command::Stop { player: 0, units: vec![EntityId(1)] };
        scripts.state.pending_commands.push(order.clone());

        assert!(scripts.tick(&mut world).is_empty());
        assert!(scripts.waiting());
        assert!(matches!(scripts.take_events()[..], [MissionEvent::Question { .. }]));
        // Nothing runs until the answer.
        assert!(scripts.tick(&mut world).is_empty());
        scripts.answer(1);
        assert_eq!(scripts.tick(&mut world), [order]);
        assert!(!scripts.waiting() && scripts.errors().is_empty(), "{:?}", scripts.errors());
        // Not a second time.
        world.tick.0 += 1;
        assert!(scripts.tick(&mut world).is_empty());
    }

    /// Scripts saved in the middle of a game go on as if it had not been interrupted: the
    /// guest's memory, the API's state and the files they wrote are back.
    #[test]
    fn saved_scripts_go_on() {
        // `ProcessScenary`: ++counter at 0x80 of the code section, then `SetTrigg(5, counter)`.
        let dll = TestDll { imports: vec![("dmcr.exe", vec!["SetTrigg"])] };
        let counter = BASE + CODE_RVA + 0x80;
        let mut code = vec![0xB8, 1, 0, 0, 0, 0xC2, 12, 0];
        code.resize(0x10, 0x90);
        code.extend([0xFF, 0x05]);
        code.extend(counter.to_le_bytes());
        code.extend([0xFF, 0x35]);
        code.extend(counter.to_le_bytes());
        code.extend([0x6A, 5]);
        call_iat(&mut code, dll.iat("SetTrigg"));
        code.extend([0x83, 0xC4, 8, 0xC3]);
        code.resize(0x84, 0);
        let mission = dll.build(&code, &[("ProcessScenary", 0x10)]);

        let run = |world: &mut World, scripts: &mut Scripts, ticks| {
            for _ in 0..ticks {
                scripts.tick(world);
                world.tick.0 += 1;
            }
            assert!(scripts.errors().is_empty(), "{:?}", scripts.errors());
            scripts.state.triggers[5]
        };
        let (mut world, mut scripts) = start(&mission);
        let early = run(&mut world, &mut scripts, 3 * SCRIPT_PERIOD);
        scripts.state.create_file("DIP/TMP.CML");
        let saved = rmp_serde::to_vec_named(&scripts.save().unwrap()).unwrap();

        let (_, mut again) = start(&mission);
        let load = |dll| again.clone().restore(rmp_serde::from_slice(&saved).unwrap(), |_| dll);
        assert!(load(None).is_err());
        assert!(load(Some(&mission[..mission.len() - 1])).is_err(), "another DLL");
        again.restore(rmp_serde::from_slice(&saved).unwrap(), |_| Some(&mission)).unwrap();
        assert_eq!(again.state.triggers[5], early);
        assert!(again.script_file("dip\\tmp.cml").is_some());
        assert_eq!(rmp_serde::to_vec_named(&again.save().unwrap()).unwrap(), saved);
        let mut world2 = world.clone();
        let late = run(&mut world, &mut scripts, 5 * SCRIPT_PERIOD);
        assert_ne!(late, early);
        assert_eq!(run(&mut world2, &mut again, 5 * SCRIPT_PERIOD), late);
        assert_eq!(again.instructions(), scripts.instructions());
    }
}

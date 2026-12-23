//! Player options edited in the options screen (0x5c9740).

/// Where the test editor's window stands (`editor_window`): the top-left corner of its box, the
/// box's size as `ingame::editor::frame::Frame` counts it, and whether it is folded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorWindow {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub folded: bool,
}

impl EditorWindow {
    /// `x,y,w,h,folded` (folded as 0 or 1); anything else is no setting.
    fn parse(value: &str) -> Option<Self> {
        let mut it = value.split(',').map(|v| v.trim().parse::<i32>().ok());
        let [x, y, w, h, folded] = [(); 5].map(|()| it.next().flatten());
        if it.next().is_some() {
            return None;
        }
        Some(Self { x: x?, y: y?, w: w?, h: h?, folded: folded? != 0 })
    }
}

/// The original's option globals, with their ranges.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// `WarSound`: sound effect volume 0..=100.
    pub sound_volume: i32,
    /// `MidiSound`: music volume 0..=100.
    pub music_volume: i32,
    /// Music mode: 0 no music (`NOCD`), 1 random tracks (`RNDMUS`). The removed third
    /// choice (2, "Spotify mitmischen") reads as no music.
    pub music_mode: usize,
    /// Game mode: 0 slow (`SLOWMOD`), 1 fast (`FASTMOD`).
    pub game_mode: usize,
    /// `ScrollSpeed`: 2..=10.
    pub scroll_speed: i32,
    /// `FPSTime`: frame delay 0..=100; the slider shows `100 - FPSTime`.
    pub frame_time: i32,
    /// Index into [`RESOLUTIONS`], or [`FULLSCREEN`].
    pub resolution: usize,
    /// Record games (`Spiel aufzeichnen`) into `record_file`.
    pub record: bool,
    pub record_file: Vec<u8>,
    /// ACR: the in-game control scheme (#129, see docs/controls.md).
    pub controls: Controls,
    /// ACR: the view scrolls with the cursor at the window edge. Always on with the original
    /// controls; the modern scheme can switch it off.
    pub edge_scroll: bool,
    /// ACR (#163): which objects are drawn as 3D models where a model exists
    /// (docs/rendering-3d.md). Spieleinstellungen page 3 sets it, as do `settings.txt` / `localStorage`.
    pub models: Models,
    /// ACR (#164): the original fixed camera or the free one.
    pub camera: CameraMode,
    /// ACR (#183): blood and gore of 3D corpses; sprites keep the original fade.
    pub gore: Gore,
    /// ACR: how long 3D corpses lie and decay, in minutes of game time (the simulation
    /// removes them after about a minute as the original does; the renderer keeps them).
    pub corpse_minutes: u32,
    /// ACR: how far 3D corpses rot (`corpse_decay=full|half`, full by default): `half`
    /// stops at the half-rotted stage, never the bones (`acr_render::model::HALF_DECAY`),
    /// to look at thrown remains.
    pub corpse_decay_half: bool,
    /// ACR (#225, #254): new games use the optional hit-location rule (wounds, lost limbs,
    /// bleeding out); `hit_locations=on|off`, off (the original rules) by default.
    pub hit_locations: bool,
    /// ACR: new games use the optional body-spacing rule (men, horses and animals take up
    /// space, docs/body-spacing.md); `body_spacing=on|off`, off by default.
    pub body_spacing: bool,
    /// ACR: new games use the optional mortars rule (`ArtMrt` units with engagement zones,
    /// docs/simulation.md "Mortar"); `mortars=on|off`, off by default.
    pub mortars: bool,
    /// ACR: new games use the optional corpse-piles rule (#222: dense corpse piles slow the
    /// men who cross them, big ones are walked around; docs/simulation.md "Corpse piles");
    /// `corpse_piles=on|off`, off by default.
    pub corpse_piles: bool,
    /// ACR: new games use the optional cannon-fire rule (a round-shot hit sets a man on fire
    /// under hit locations, docs/simulation.md "Shell fires"); `cannon_fire=on|off`, off by
    /// default.
    pub cannon_fire: bool,
    /// ACR: new games let close-combat formation members take a right-click attack like free
    /// units (`acr_sim::Rules::formation_attack`, docs/simulation.md "Formation attack");
    /// `formation_attack=on|off`, off by default (the original: they stay in line).
    pub formation_attack: bool,
    /// ACR: new games use the optional animal-leash rule (animals give up a chase when the
    /// target gets too far from its start; docs/simulation.md "Animals give up");
    /// `animal_give_up=on|off`, off by default.
    pub animal_give_up: bool,
    /// ACR: new games use the optional dart-fire rule (a blowpipe dart sets a man on fire
    /// under hit locations, docs/simulation.md "Shell fires"); `dart_fire=on|off`, off by
    /// default.
    pub dart_fire: bool,
    /// ACR: new games use the optional aimed-fire rule (shots beyond 3 m are more exact and
    /// reload longer, docs/simulation.md "Aimed fire"); `aimed_fire=on|off`, off by default.
    pub aimed_fire: bool,
    /// ACR: sun shadows of the 3D models (`shadows=on|off`, on by default;
    /// docs/rendering-3d.md "Shadows").
    pub shadows: bool,
    /// ACR: levels of detail of the 3D models (`lod=on|off`, on by default;
    /// docs/rendering-3d.md "Levels of detail"): distant figures drawn with fewer triangles.
    pub lod: bool,
    /// ACR: normal maps and a faint highlight from the glTF roughness and metallic of the 3D
    /// models (`material_detail=on|off`, on by default; docs/rendering-3d.md "Material detail").
    pub material_detail: bool,
    /// ACR: wind sways the trees and foliage of the 3D path (`wind=on|off`, on by default;
    /// docs/rendering-3d.md "Wind"): a vertex-shader bend from the models' `_WIND` weights.
    pub wind: bool,
    /// ACR: the map's trees and stones drawn as 3D models where `map_objects.json` names one
    /// (`map_models=on|off`, on by default; docs/rendering-3d.md "Map trees and stones").
    pub map_models: bool,
    /// ACR: the water surface of the 3D path (`water=detailed|original`, detailed by
    /// default; docs/water.md): waves, reflection and foam, or the original's depth tint.
    pub water_detailed: bool,
    /// ACR: grass tufts, flowers, ferns, leaf litter and pebbles on the detailed ground
    /// (`ground_cover=on|off`, on by default; docs/ground.md "Phase 5: ground cover").
    pub ground_cover: bool,
    /// ACR: the ground in 3D mode (`ground=detailed|original`, detailed by default):
    /// material textures over the original tiles (docs/ground.md). Sprite mode always
    /// draws the original ground.
    pub ground_detailed: bool,
    /// ACR: `battlefield_marks=fade|keep` (fade by default): with `keep` craters, scorch,
    /// earth scuffs, blood pools and the debris of the fallen stay for the whole battle
    /// (render only, capped and merged; `ingame/kept_marks.rs`, docs/rendering-3d.md).
    pub marks_keep: bool,
    /// ACR: `aim_guides=on|off` (on by default): the selected cannons' and mortars' aim
    /// guides on the ground (`ingame/gun_marks.rs`), switched by their command icon
    /// "Zielhilfe" in a game, which writes it back here (docs/ui.md "Gun marks").
    pub aim_guides: bool,
    /// ACR: `smooth_motion=on|off` (on by default): units and rounds are drawn on their way
    /// between the simulation's ten ticks a second (`ingame/smooth.rs`); off, they step from
    /// tick to tick as in the original. Render only: not in the rules or the savegames.
    pub smooth_motion: bool,
    /// ACR: `center_top_bar=on|off` (off by default): on a screen wider than 1024 the
    /// resource bar and the "M" plaque sit centred instead of at the right edge, where the
    /// original anchors them (docs/ui.md). A UI setting: not in the rules or the savegames.
    pub center_top_bar: bool,
    /// ACR: `top_bar=classic|touch`: `touch` replaces the resource bar and the "M" plaque by
    /// two finger-sized buttons, Menu and Resources (docs/ui.md "Touch top bar"). `None` (not
    /// in the file): follows the input mode, touch with fingers on Android and classic with a
    /// mouse or elsewhere ([`crate::input_mode::InputMode::top_bar`]). A UI setting: not in the
    /// rules or the savegames.
    pub top_bar: Option<TopBar>,
    /// ACR: `hud_scale=1.0..2.5`: the HUD panels (the command panel and unit list, the
    /// minimap, the side panels and army list) are drawn this many times larger about their
    /// screen corner, with their hit-testing scaled the same way; the map and the top bar keep
    /// their size ([`crate::hud::zoom`]). `None` (not in the file): 1 on a desktop or in a
    /// browser, on Android a size that makes a command icon about 7 mm wide. A UI setting:
    /// not in the rules or the savegames.
    pub hud_scale: Option<f32>,
    /// ACR: `decay_stain=on|off`: a decaying corpse's fluids soak into the ground under it
    /// (a cadaver decomposition island: a dark, greasy stain drying to brown, the grass
    /// dying around it; docs/rendering-3d.md). `None` (not in the file): on with
    /// `gore=full`, off otherwise ([`Settings::decay_stain`]).
    pub decay_stain: Option<bool>,
    /// ACR: `group_move=on|off`: group moves send every selected formation (the original
    /// only 32) and place several formations next to and behind each other
    /// (`acr_sim::Rules::group_move`, docs/simulation.md "Group moves"). `None` (not in the
    /// file): on with `controls=modern`, off otherwise ([`Settings::group_move`]).
    pub group_move: Option<bool>,
    /// ACR: `ball_terrain=on|off`: cannonballs break trees and knock stones aside
    /// (`acr_sim::Rules::ball_terrain`, docs/simulation.md "Balls against trees and stones";
    /// only with `hit_locations`). `None` (not in the file): on with `controls=modern`, off
    /// otherwise ([`Settings::ball_terrain`]).
    pub ball_terrain: Option<bool>,
    /// ACR: `editor_window=x,y,w,h,folded`: where the test editor's window stands, how big it
    /// is and whether it is folded (`ingame/editor/frame.rs`); unset: the original's place.
    /// A UI setting: not a rule, not in the savegames.
    pub editor_window: Option<EditorWindow>,
    /// ACR (#224): `weather=off|rain|snow|fog` (off by default): rain, snow or fog over the
    /// 3D path, a look only (docs/rendering-3d.md "Weather (#224)"); no gameplay effect.
    pub weather: Weather,
    /// ACR: `sea_state=calm|storm` (calm by default): a storm raises the waves, darkens the
    /// sky and brings rain and wind to water maps (docs/water.md), a look only.
    pub sea_state: SeaState,
    /// ACR: the graphics preset (`graphics=auto|low|medium|high|ultra`, auto by default;
    /// `ui/graphics.rs`, docs/rendering-3d.md "Graphics presets"): the frame's limits, and
    /// the single switches once when chosen.
    pub graphics: Graphics,
    /// ACR (#440): `frame_cap=off|30|60` (off by default): at most 30 or 60 frames per second;
    /// off draws at the display's rate (vsync). `pacing.rs`.
    pub frame_cap: FrameCap,
    /// ACR (#440): `power_save=on|off`: caps the rate at 30 fps. `None` (not in the file):
    /// follows Android's Game Mode (`BATTERY` saves power), off elsewhere
    /// ([`crate::pacing::cap_fps`]).
    pub power_save: Option<bool>,
    /// ACR (#440): `render_scale=100|85|75|50`: the share of the window's size the scene is
    /// drawn at, then stretched over the window. `None` (not in the file): 100; below it the
    /// view shows less of the world in sprite mode, so it is an opt-in. `acr_render::upscale`.
    pub render_scale: Option<RenderScale>,
    /// ACR (#333): `native_ui=engine|svelte` (engine by default): on desktop `svelte` shows the
    /// full-screen menus the Svelte UI claims in an opaque webview (docs/webui.md "Native host");
    /// the game itself stays engine-drawn. Read at start; needs the `webview-gtk` feature and the
    /// embedded bundle, else the engine draws.
    pub native_ui: NativeUi,
}

/// Who draws the menus on desktop (`native_ui` in `settings.txt`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NativeUi {
    /// The original menus, drawn by the engine.
    #[default]
    Engine,
    /// The Svelte UI in a webview, for the full-screen menus.
    Svelte,
}

impl NativeUi {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "engine" => Some(Self::Engine),
            "svelte" => Some(Self::Svelte),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Engine => "engine",
            Self::Svelte => "svelte",
        }
    }
}

/// Which top bar a game shows (`top_bar` in `settings.txt`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopBar {
    /// The original's resource bar and "M" plaque.
    Classic,
    /// Two finger-sized buttons: Menu, and Resources with a compact panel.
    Touch,
}

impl TopBar {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "classic" => Some(Self::Classic),
            "touch" => Some(Self::Touch),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Touch => "touch",
        }
    }
}

pub use super::graphics::Graphics;
pub use crate::pacing::FrameCap;
pub use acr_render::upscale::RenderScale;
pub use acr_render::water::SeaState;
pub use acr_render::weather::Weather;

/// `models=off|units|all`: sprites everywhere (the original), 3D units, 3D units and
/// buildings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Models {
    #[default]
    Off,
    Units,
    All,
}

/// `camera=fixed|free`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraMode {
    #[default]
    Fixed,
    Free,
}

/// `gore=full|reduced|off`: corpses decompose fully, decompose without dissolving (they
/// discolour, collapse and sink), or fade like the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Gore {
    #[default]
    Full,
    Reduced,
    Off,
}

/// The in-game controls: the original's, or the modern scheme with wheel zoom and drag
/// panning (docs/controls.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Controls {
    Original,
    #[default]
    Modern,
}

/// The lines of the control combo box ("Steuerung"), German like the game's texts, and the
/// scheme and edge scrolling each stands for.
pub const CONTROL_CHOICES: [(&[u8], Controls, bool); 3] = [
    (b"Steuerung: Original", Controls::Original, true),
    (b"Steuerung: Modern", Controls::Modern, true),
    (b"Steuerung: Modern, Rand aus", Controls::Modern, false),
];

/// Window sizes offered as "Grafikauflösung"; the menus always lay out 1024x768 and scale.
pub const RESOLUTIONS: [[u32; 2]; 4] = [[800, 600], [1024, 768], [1280, 960], [1600, 1200]];
/// The resolution line after [`RESOLUTIONS`]: borderless fullscreen on the current monitor
/// (ACR; the default in this fork).
pub const FULLSCREEN: usize = RESOLUTIONS.len();

/// The lines of the resolution combo box: the window sizes, then "Vollbild".
pub fn resolution_lines() -> Vec<Vec<u8>> {
    RESOLUTIONS.iter().map(|[w, h]| format!("{w}x{h}").into_bytes()).chain([b"Vollbild".to_vec()]).collect()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sound_volume: 100,
            music_volume: 70,
            music_mode: 1,
            game_mode: 0,
            scroll_speed: 4,
            // `FPSTime = 50` at start-up (0x4a8541).
            frame_time: 50,
            resolution: FULLSCREEN,
            record: false,
            record_file: Vec::new(),
            // Alex's fork: the modern scheme (wheel zoom, W/A/S/D) is the default.
            controls: Controls::Modern,
            edge_scroll: true,
            models: Models::Off,
            camera: CameraMode::Fixed,
            gore: Gore::Full,
            corpse_minutes: 5,
            corpse_decay_half: false,
            decay_stain: None,
            group_move: None,
            ball_terrain: None,
            editor_window: None,
            hit_locations: false,
            body_spacing: false,
            mortars: false,
            corpse_piles: false,
            cannon_fire: false,
            formation_attack: false,
            animal_give_up: false,
            dart_fire: false,
            aimed_fire: false,
            shadows: true,
            lod: true,
            material_detail: true,
            wind: true,
            map_models: true,
            water_detailed: true,
            ground_cover: true,
            ground_detailed: true,
            marks_keep: false,
            aim_guides: true,
            smooth_motion: true,
            center_top_bar: false,
            top_bar: None,
            hud_scale: None,
            weather: Weather::Off,
            sea_state: SeaState::Calm,
            graphics: Graphics::Auto,
            frame_cap: FrameCap::Off,
            power_save: None,
            render_scale: None,
            native_ui: NativeUi::Engine,
        }
    }
}

impl Settings {
    /// Whether decaying corpses stain the ground (`decay_stain`, by default with `gore=full`).
    pub fn decay_stain(&self) -> bool {
        self.decay_stain.unwrap_or(self.gore == Gore::Full)
    }

    /// Whether group moves follow the group-move rule (`group_move`, by default with the
    /// modern controls).
    pub fn group_move(&self) -> bool {
        self.group_move.unwrap_or(self.controls == Controls::Modern)
    }

    /// Whether new games use the ball-terrain rule: `ball_terrain`, by default with the modern
    /// controls, and only together with `hit_locations` (the rule acts on ploughing balls).
    pub fn ball_terrain(&self) -> bool {
        self.hit_locations && self.ball_terrain.unwrap_or(self.controls == Controls::Modern)
    }

    /// Effect and music gain for the mixer (0..=1).
    pub fn volumes(&self) -> (f32, f32) {
        let gain = |v: i32| (v.clamp(0, 100) as f32 / 100.0).powi(2);
        let music = if self.music_mode == 1 { gain(self.music_volume) } else { 0.0 };
        (gain(self.sound_volume), music)
    }

    /// Edge scrolling in effect: always with the original controls.
    pub fn edge_scrolls(&self) -> bool {
        self.controls == Controls::Original || self.edge_scroll
    }

    /// The line of [`CONTROL_CHOICES`] for these settings.
    pub fn control_choice(&self) -> usize {
        match self.controls {
            Controls::Original => 0,
            Controls::Modern if self.edge_scroll => 1,
            Controls::Modern => 2,
        }
    }

    /// Applies a line of [`CONTROL_CHOICES`].
    pub fn set_control_choice(&mut self, i: usize) {
        let (_, controls, edge) = CONTROL_CHOICES[i.min(CONTROL_CHOICES.len() - 1)];
        self.controls = controls;
        self.edge_scroll = edge;
    }

    /// The settings file (`settings.txt` in `%LOCALAPPDATA%\ACR\`, `localStorage` in the
    /// browser): `key=value` lines. The original keeps its options in the registry and
    /// `mode.dat`; ACR does not touch those.
    pub fn encode(&self) -> String {
        let hex: String = self.record_file.iter().map(|b| format!("{b:02x}")).collect();
        let controls = match self.controls {
            Controls::Original => "original",
            Controls::Modern => "modern",
        };
        let models = match self.models {
            Models::Off => "off",
            Models::Units => "units",
            Models::All => "all",
        };
        let camera = match self.camera {
            CameraMode::Fixed => "fixed",
            CameraMode::Free => "free",
        };
        let gore = match self.gore {
            Gore::Full => "full",
            Gore::Reduced => "reduced",
            Gore::Off => "off",
        };
        let top_bar = self.top_bar.map_or(String::new(), |b| format!("top_bar={}\n", b.name()));
        let hud_scale = self.hud_scale.map_or(String::new(), |s| format!("hud_scale={s}\n"));
        let native_ui = if self.native_ui == NativeUi::Engine {
            String::new()
        } else {
            format!("native_ui={}\n", self.native_ui.name())
        };
        format!(
            "sound_volume={}\nmusic_volume={}\nmusic_mode={}\ngame_mode={}\nscroll_speed={}\nframe_time={}\n\
             resolution={}\nrecord={}\nrecord_file={hex}\ncontrols={controls}\nedge_scroll={}\n\
             models={models}\ncamera={camera}\ngore={gore}\ncorpse_minutes={}\ncorpse_decay={}\nhit_locations={}\nbody_spacing={}\nmortars={}\ncorpse_piles={}\ncannon_fire={}\nformation_attack={}\nanimal_give_up={}\ndart_fire={}\naimed_fire={}\nshadows={}\nlod={}\nmaterial_detail={}\nwind={}\nmap_models={}\nwater={}\n\
             ground={}\nground_cover={}\nbattlefield_marks={}\nweather={}\nsea_state={}\naim_guides={}\nsmooth_motion={}\ncenter_top_bar={}\n{top_bar}{hud_scale}{native_ui}graphics={}\nframe_cap={}\n{}{}{}{}{}{}",
            self.sound_volume,
            self.music_volume,
            self.music_mode,
            self.game_mode,
            self.scroll_speed,
            self.frame_time,
            self.resolution,
            u8::from(self.record),
            u8::from(self.edge_scroll),
            self.corpse_minutes,
            if self.corpse_decay_half { "half" } else { "full" },
            if self.hit_locations { "on" } else { "off" },
            if self.body_spacing { "on" } else { "off" },
            if self.mortars { "on" } else { "off" },
            if self.corpse_piles { "on" } else { "off" },
            if self.cannon_fire { "on" } else { "off" },
            if self.formation_attack { "on" } else { "off" },
            if self.animal_give_up { "on" } else { "off" },
            if self.dart_fire { "on" } else { "off" },
            if self.aimed_fire { "on" } else { "off" },
            if self.shadows { "on" } else { "off" },
            if self.lod { "on" } else { "off" },
            if self.material_detail { "on" } else { "off" },
            if self.wind { "on" } else { "off" },
            if self.map_models { "on" } else { "off" },
            if self.water_detailed { "detailed" } else { "original" },
            if self.ground_detailed { "detailed" } else { "original" },
            if self.ground_cover { "on" } else { "off" },
            if self.marks_keep { "keep" } else { "fade" },
            self.weather.name(),
            self.sea_state.name(),
            if self.aim_guides { "on" } else { "off" },
            if self.smooth_motion { "on" } else { "off" },
            if self.center_top_bar { "on" } else { "off" },
            self.graphics.name(),
            self.frame_cap.name(),
            match self.power_save {
                Some(true) => "power_save=on\n",
                Some(false) => "power_save=off\n",
                None => "",
            },
            self.render_scale.map_or(String::new(), |s| format!("render_scale={}\n", s.name())),
            match self.decay_stain {
                Some(true) =>
                    "decay_stain=on
",
                Some(false) =>
                    "decay_stain=off
",
                None => "",
            },
            match self.group_move {
                Some(true) =>
                    "group_move=on
",
                Some(false) =>
                    "group_move=off
",
                None => "",
            },
            match self.ball_terrain {
                Some(true) =>
                    "ball_terrain=on
",
                Some(false) =>
                    "ball_terrain=off
",
                None => "",
            },
            match self.editor_window {
                Some(w) => format!("editor_window={},{},{},{},{}\n", w.x, w.y, w.w, w.h, u8::from(w.folded)),
                None => String::new(),
            },
        )
    }

    /// Reads [`Settings::encode`]'s format; missing, unknown or invalid entries keep their
    /// defaults, and values are clamped to the options' ranges.
    pub fn decode(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim());
            let int = value.parse::<i32>().ok();
            match key {
                "sound_volume" => s.sound_volume = int.map_or(s.sound_volume, |v| v.clamp(0, 100)),
                "music_volume" => s.music_volume = int.map_or(s.music_volume, |v| v.clamp(0, 100)),
                "music_mode" => s.music_mode = int.map_or(s.music_mode, |v| usize::from(v == 1)),
                "game_mode" => s.game_mode = int.map_or(s.game_mode, |v| v.clamp(0, 1) as usize),
                "scroll_speed" => s.scroll_speed = int.map_or(s.scroll_speed, |v| v.clamp(2, 10)),
                "frame_time" => s.frame_time = int.map_or(s.frame_time, |v| v.clamp(0, 100)),
                "resolution" => s.resolution = int.map_or(s.resolution, |v| v.clamp(0, FULLSCREEN as i32) as usize),
                "record" => s.record = value == "1",
                "record_file" => {
                    s.record_file = (0..value.len() / 2)
                        .filter_map(|i| u8::from_str_radix(value.get(2 * i..2 * i + 2)?, 16).ok())
                        .collect()
                }
                "controls" => {
                    s.controls = match value {
                        "modern" => Controls::Modern,
                        "original" => Controls::Original,
                        other => {
                            log::warn!(
                                "settings: unknown controls value {other:?} (original or modern), using original"
                            );
                            Controls::Original
                        }
                    }
                }
                "edge_scroll" => s.edge_scroll = value != "0",
                "models" => {
                    s.models = match value {
                        "units" => Models::Units,
                        "all" => Models::All,
                        "off" => Models::Off,
                        other => {
                            log::warn!("settings: unknown models value {other:?} (off, units or all), using off");
                            Models::Off
                        }
                    }
                }
                "camera" => s.camera = if value == "free" { CameraMode::Free } else { CameraMode::Fixed },
                "hit_locations" => s.hit_locations = value == "on",
                "corpse_decay" => s.corpse_decay_half = value == "half",
                "body_spacing" => s.body_spacing = value == "on",
                "mortars" => s.mortars = value == "on",
                "corpse_piles" => s.corpse_piles = value == "on",
                "cannon_fire" => s.cannon_fire = value == "on",
                "formation_attack" => s.formation_attack = value == "on",
                "animal_give_up" => s.animal_give_up = value == "on",
                "dart_fire" => s.dart_fire = value == "on",
                "aimed_fire" => s.aimed_fire = value == "on",
                "shadows" => s.shadows = value != "off",
                "lod" => s.lod = value != "off",
                "material_detail" => s.material_detail = value != "off",
                "wind" => s.wind = value != "off",
                "map_models" => s.map_models = value != "off",
                "water" => s.water_detailed = value != "original",
                "ground" => s.ground_detailed = value != "original",
                "ground_cover" => s.ground_cover = value != "off",
                "battlefield_marks" => s.marks_keep = value == "keep",
                "aim_guides" => s.aim_guides = value != "off",
                "smooth_motion" => s.smooth_motion = value != "off",
                "center_top_bar" => s.center_top_bar = value == "on",
                "top_bar" => s.top_bar = TopBar::parse(value),
                "native_ui" => {
                    s.native_ui = NativeUi::parse(value).unwrap_or_else(|| {
                        log::warn!("settings: unknown native_ui value {value:?} (engine or svelte), using engine");
                        NativeUi::Engine
                    })
                }
                "hud_scale" => s.hud_scale = crate::hud::zoom::parse(value),
                "weather" => s.weather = Weather::parse(value).unwrap_or_default(),
                "sea_state" => s.sea_state = SeaState::parse(value).unwrap_or_default(),
                "graphics" => s.graphics = Graphics::parse(value).unwrap_or_default(),
                "frame_cap" => {
                    s.frame_cap = FrameCap::parse(value).unwrap_or_else(|| {
                        log::warn!("settings: unknown frame_cap value {value:?} (off, 30 or 60), using off");
                        FrameCap::Off
                    })
                }
                "render_scale" => {
                    s.render_scale = RenderScale::parse(value);
                    if s.render_scale.is_none() {
                        log::warn!(
                            "settings: unknown render_scale value {value:?} (100, 85, 75 or 50), using the default"
                        );
                    }
                }
                "power_save" => {
                    s.power_save = match value {
                        "on" => Some(true),
                        "off" => Some(false),
                        _ => None,
                    }
                }
                "group_move" => {
                    s.group_move = match value {
                        "on" => Some(true),
                        "off" => Some(false),
                        _ => None,
                    }
                }
                "ball_terrain" => {
                    s.ball_terrain = match value {
                        "on" => Some(true),
                        "off" => Some(false),
                        _ => None,
                    }
                }
                "decay_stain" => {
                    s.decay_stain = match value {
                        "on" => Some(true),
                        "off" => Some(false),
                        _ => None,
                    }
                }
                "editor_window" => s.editor_window = EditorWindow::parse(value),
                "corpse_minutes" => s.corpse_minutes = int.map_or(s.corpse_minutes, |v| v.clamp(1, 60) as u32),
                "gore" => {
                    s.gore = match value {
                        "reduced" => Gore::Reduced,
                        "off" => Gore::Off,
                        _ => Gore::Full,
                    }
                }
                _ => {}
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_file_round_trip() {
        let s = Settings {
            sound_volume: 30,
            music_volume: 0,
            music_mode: 0,
            game_mode: 1,
            scroll_speed: 9,
            frame_time: 20,
            resolution: 3,
            record: true,
            record_file: b"Spiel \xe4".to_vec(),
            controls: Controls::Modern,
            edge_scroll: false,
            models: Models::Units,
            camera: CameraMode::Free,
            gore: Gore::Reduced,
            shadows: false,
            lod: false,
            material_detail: false,
            wind: false,
            map_models: false,
            water_detailed: false,
            ground_cover: false,
            ground_detailed: false,
            corpse_minutes: 12,
            corpse_decay_half: true,
            decay_stain: Some(false),
            group_move: Some(false),
            ball_terrain: Some(true),
            editor_window: Some(EditorWindow { x: 40, y: 12, w: 337, h: 500, folded: true }),
            hit_locations: true,
            body_spacing: true,
            mortars: true,
            corpse_piles: true,
            cannon_fire: true,
            formation_attack: true,
            animal_give_up: true,
            dart_fire: true,
            aimed_fire: true,
            marks_keep: true,
            aim_guides: false,
            smooth_motion: false,
            center_top_bar: true,
            top_bar: Some(TopBar::Touch),
            hud_scale: Some(1.8),
            weather: Weather::Snow,
            sea_state: SeaState::Storm,
            graphics: Graphics::Medium,
            frame_cap: FrameCap::Fps60,
            power_save: Some(true),
            render_scale: Some(RenderScale::P85),
            native_ui: NativeUi::Svelte,
        };
        assert_eq!(Settings::decode(&s.encode()), s);
        // The removed "Spotify mitmischen" (music_mode=2) reads as no music.
        assert_eq!(Settings::decode("music_mode=2\nspotify=1").music_mode, 0);
        assert_eq!(Settings::decode("music_mode=1").music_mode, 1);
        assert_eq!(Settings::decode("corpse_minutes=500").corpse_minutes, 60);
        // The decay stain follows the gore unless set.
        assert!(Settings::decode("").decay_stain());
        assert!(!Settings::decode("gore=reduced").decay_stain());
        assert!(
            Settings::decode(
                "gore=reduced
decay_stain=on"
            )
            .decay_stain()
        );
        assert!(!Settings::decode("decay_stain=off").decay_stain());
        // The group-move rule follows the controls unless set (modern by default in this fork).
        assert!(Settings::decode("").group_move());
        assert!(!Settings::decode("controls=original").group_move());
        assert!(Settings::decode("controls=modern").group_move());
        assert!(
            !Settings::decode(
                "controls=modern
group_move=off"
            )
            .group_move()
        );
        assert!(Settings::decode("group_move=on").group_move());
        assert_eq!(Settings::decode(""), Settings::default());
        // `frame_cap` is off and `power_save` unset (follows the Game Mode) by default.
        assert_eq!((Settings::default().frame_cap, Settings::default().power_save), (FrameCap::Off, None));
        assert_eq!(Settings::decode("frame_cap=30").frame_cap, FrameCap::Fps30);
        assert_eq!(Settings::decode("frame_cap=45").frame_cap, FrameCap::Off);
        assert_eq!(Settings::decode("power_save=off").power_save, Some(false));
        assert_eq!(Settings::decode("power_save=maybe").power_save, None);
        assert!(!Settings::default().encode().contains("power_save"));
        // `render_scale` unset is 100 % and stays out of the file.
        assert_eq!(Settings::default().render_scale, None);
        assert_eq!(Settings::decode("render_scale=50").render_scale, Some(RenderScale::P50));
        assert_eq!(Settings::decode("render_scale=60").render_scale, None);
        assert!(!Settings::default().encode().contains("render_scale"));
        // `top_bar`: absent or unknown follows the input mode, and stays out of the file.
        assert_eq!(Settings::decode("").top_bar, None);
        assert_eq!(Settings::decode("top_bar=touch").top_bar, Some(TopBar::Touch));
        assert_eq!(Settings::decode("top_bar=classic").top_bar, Some(TopBar::Classic));
        assert_eq!(Settings::decode("top_bar=huge").top_bar, None);
        assert!(Settings { top_bar: Some(TopBar::Touch), ..Settings::default() }.encode().contains("top_bar=touch\n"));
        assert!(!Settings::default().encode().contains("\ntop_bar="));
        // `hud_scale`: absent or no number is unset (the platform's), a number is kept in range.
        assert_eq!(Settings::decode("").hud_scale, None);
        assert_eq!(Settings::decode("hud_scale=1.8").hud_scale, Some(1.8));
        assert_eq!(Settings::decode("hud_scale=7").hud_scale, Some(2.5));
        assert_eq!(Settings::decode("hud_scale=small").hud_scale, None);
        assert!(Settings { hud_scale: Some(2.0), ..Settings::default() }.encode().contains("hud_scale=2\n"));
        assert!(!Settings::default().encode().contains("hud_scale"));
        assert_eq!(Settings::default().native_ui, NativeUi::Engine);
        assert!(!Settings::default().encode().contains("native_ui"));
        assert_eq!(Settings::decode("native_ui=svelte").native_ui, NativeUi::Svelte);
        assert_eq!(Settings::decode("native_ui=html").native_ui, NativeUi::Engine);
        assert_eq!(Settings::decode("weather=fog").weather, Weather::Fog);
        assert_eq!(Settings::decode("weather=hail").weather, Weather::Off);
        assert_eq!(Settings::decode("sea_state=storm").sea_state, SeaState::Storm);
        assert_eq!(Settings::decode("sea_state=gale").sea_state, SeaState::Calm);
        assert_eq!(Settings::default().sea_state, SeaState::Calm);
        let odd = Settings::decode("scroll_speed=99\nfoo=1\nresolution=x\ncontrols=modern\nmodels=3d\ngore=off");
        assert_eq!((odd.scroll_speed, odd.resolution, odd.controls), (10, FULLSCREEN, Controls::Modern));
        assert_eq!((odd.models, odd.camera, odd.gore), (Models::Off, CameraMode::Fixed, Gore::Off));
        let all = Settings::decode("models=all\ncamera=free");
        assert_eq!((all.models, all.camera, all.gore), (Models::All, CameraMode::Free, Gore::Full));
    }

    #[test]
    fn control_choices() {
        let mut s = Settings::default();
        assert_eq!(s.control_choice(), 1);
        for i in 0..CONTROL_CHOICES.len() {
            s.set_control_choice(i);
            assert_eq!(s.control_choice(), i);
        }
        assert!(!s.edge_scrolls());
        s.set_control_choice(0);
        assert!(s.edge_scrolls());
    }
}

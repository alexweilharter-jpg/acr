//! What the test driver (`crate::drive`) reads from a running game and the shortcuts it
//! takes: HUD icons in window pixels, units on the screen, the selection, commands.

use acr_sim::world::EntityId;
use acr_sim::{Command, Unit, World};

use super::InGame;
use super::interface::tick_rate;
use crate::hud::Hud;

/// The ground at one world pixel as the driver's `ground` command reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundProbe {
    /// The simulation's ground height there.
    pub height: i32,
    /// The height the terrain data draws.
    pub drawn: i32,
    /// The `TILE` texture of the nearest vertex of the map.
    pub tile: u8,
    /// The `SEA2` depth of the 32 px cell (0 without sea).
    pub depth: u8,
    /// The simulation's land and water locks of the 16 px cell.
    pub land_locked: bool,
    pub water_locked: bool,
}

/// An icon of the HUD's grid as the driver reports it.
pub struct HudIcon {
    /// `hud/<slot>` for the grid, `army/<slot>` for the army icons at the top left.
    pub id: String,
    /// Window pixels: x, y, width, height.
    pub rect: [f32; 4],
    pub hint: Vec<u8>,
    pub disabled: bool,
    pub selected: bool,
    /// Drawn gray: the player cannot afford it.
    pub gray: bool,
    pub count: Option<i32>,
    /// The number at the bottom right (a formation's number).
    pub number: Option<i32>,
    /// A left click does something.
    pub clickable: bool,
    /// A right click does something (cancelling production).
    pub right_clickable: bool,
}

impl InGame {
    pub fn world(&self) -> Option<&World> {
        self.world.as_ref()
    }

    /// The world to change directly: the close-up bench's units and scripted hits.
    pub fn world_mut(&mut self) -> Option<&mut World> {
        self.world.as_mut()
    }

    /// The driver's camera (bench, #277): the point `lift` true pixels above the ground at
    /// world pixel (`x`, `y`) in the middle of the window, at `zoom` (output pixels per
    /// original pixel, beyond the wheel's range if asked); with an `orbit` the free camera,
    /// turned and tilted so. The view is not kept inside the map.
    pub fn set_camera(
        &mut self,
        x: i32,
        y: i32,
        lift: f32,
        zoom: Option<f32>,
        orbit: Option<acr_render::view3d::Orbit>,
    ) {
        use acr_render::view3d::COS_E;
        if let Some(z) = zoom {
            self.camera.scale = z;
            self.interface.modern.zoom = z;
        }
        if let Some(o) = orbit {
            self.three_d.set_free(o);
        }
        let window = self.interface.window;
        let s = self.camera.scale;
        let h = self.terrain.as_ref().map_or(0, |t| t.height_at(x, y));
        // The point to show: on the model's ground (`view3d::ground_point`), lifted.
        let p = [x as f32, ((y >> 1) * 2) as f32, h as f32 / COS_E + lift];
        let target = match self.three_d.free_view(self.camera, window) {
            // The free camera turns about a point at z = 0: the one behind `p` on the view ray.
            Some(view) => {
                let f = view.basis().forward;
                let t = p[2] / f[2];
                [p[0] - t * f[0], p[1] - t * f[1]]
            }
            // The fixed camera draws height as a shift up the screen.
            None => {
                let up = lift * COS_E;
                [p[0], p[1] - 2.0 * (h as f32 + up)]
            }
        };
        self.camera.x = target[0] - window[0] / s / 2.0;
        self.camera.y = target[1] / 2.0 - window[1] / s / 2.0;
        self.centred = true;
    }

    /// The free camera's turn and tilt, if it is on (the driver's `state` `orbit`).
    pub fn free_orbit(&self) -> Option<acr_render::view3d::Orbit> {
        self.three_d.orbit()
    }

    /// The studio's camera (#299): the ground point `target` (world pixels, z = 0) in the
    /// middle of the window at `scale`, under the free camera turned and tilted by `orbit`.
    pub fn place_camera(&mut self, target: [f32; 2], scale: f32, orbit: acr_render::view3d::Orbit) {
        self.three_d.set_free(orbit);
        self.camera.scale = scale;
        self.interface.modern.zoom = scale;
        let window = self.interface.window;
        self.camera.x = target[0] - window[0] / scale / 2.0;
        self.camera.y = target[1] / 2.0 - window[1] / scale / 2.0;
        self.centred = true;
    }

    /// Height of the drawn ground (3D world pixels) under the 3D world point `(x, y)`.
    pub fn ground_z(&self, x: f32, y: f32) -> Option<f32> {
        let t = self.terrain.as_ref()?;
        Some(t.surface(x, y) / acr_render::view3d::COS_E)
    }

    /// The model and this frame's instance of a unit drawn as a model (#299).
    pub fn posed(
        &self,
        unit: u32,
    ) -> Option<(&acr_render::model::ModelData, &acr_render::model_renderer::ModelInstance)> {
        self.three_d.posed(unit)
    }

    /// The palette a unit's model was last drawn with when posed outside its clip (gait).
    pub fn shown_pose(&self, unit: u32) -> Option<&acr_render::model::Palette> {
        self.three_d.shown_pose(unit)
    }

    /// Holds a unit's model at `clip` and `time` seconds (`None`: the game's clip again).
    pub fn hold_pose(&mut self, unit: u32, pose: Option<(usize, f32)>) {
        match pose {
            Some(p) => self.three_d.held.insert(unit, p),
            None => self.three_d.held.remove(&unit),
        };
    }

    /// Chars a unit's model as if he had burned (`drive` `burn`, render only, #207).
    pub fn set_burn(&mut self, unit: u32, amount: f32) {
        self.three_d.burns.set(unit, amount);
    }

    /// The whole map revealed or the fog of war again (`drive` `fog`).
    pub fn set_battle_ai(&mut self, mask: u8) {
        if let Some(w) = self.world.as_mut() {
            w.battle_ai = mask;
        }
    }

    pub fn set_open_fog(&mut self, open: bool) {
        self.mission.set_open_fog(open);
    }

    #[cfg(not(target_arch = "wasm32"))]
    /// The last frame's model counts (`ThreeD::frame_stats`).
    pub fn frame_stats(&self) -> Option<serde_json::Value> {
        self.three_d.frame_stats()
    }

    /// The model textures' GPU memory (`drive` `textures`).
    pub fn texture_stats(&self) -> Option<acr_render::model_renderer::TextureStats> {
        self.three_d.texture_stats()
    }

    /// The map's trees and stones as models on or off (`drive` `map_models`).
    pub fn set_map_models(&mut self, on: bool) {
        self.three_d.set_map_models(on);
    }

    /// Rain, snow or fog over the setting (`drive` `weather`; `None`: the setting).
    pub fn set_weather(&mut self, weather: Option<acr_render::weather::Weather>) -> acr_render::weather::Weather {
        self.three_d.set_weather_override(weather);
        self.three_d.weather()
    }

    /// Calm or storm over the `sea_state` setting (`drive` `sea_state`; `None`: the setting).
    pub fn set_sea_state(&mut self, sea: Option<acr_render::water::SeaState>) -> acr_render::water::SeaState {
        self.three_d.set_sea_override(sea);
        self.three_d.sea_state()
    }

    /// Shows the classic or the touch top bar (`drive` `top_bar`); answers its mode and, in
    /// window pixels `[x, y, w, h]`, the Menu and Resources buttons and the panel, with
    /// whether the panel is open.
    pub fn set_top_bar(&mut self, mode: crate::ui::settings::TopBar) -> serde_json::Value {
        let hud = &mut self.interface.hud;
        hud.top_bar = mode;
        let l = hud.touch_layout();
        let rect = |r: crate::ui::draw::Rect| {
            self.interface.canvas.to_window([r.x0 as f32, r.y0 as f32, r.width() as f32, r.height() as f32])
        };
        serde_json::json!({
            "mode": mode.name(),
            "menu": rect(l.menu),
            "resources": rect(l.resources),
            "pause": rect(l.pause),
            "escape": rect(l.escape),
            "paused": self.paused(),
            "panel": rect(l.panel),
            "open": self.interface.hud.resources_open(),
            "dropdown": self.interface.hud.dropdown_open(),
        })
    }

    /// Sets the HUD panels' scale over the setting (`None`: the platform's default); answers
    /// the command panel's scale in force and the window rect of its first icon.
    pub fn set_hud_scale(&mut self, scale: Option<f32>) -> serde_json::Value {
        let hud = &mut self.interface.hud;
        hud.hud_scale = scale;
        serde_json::json!({
            "scale": hud.zoom(crate::hud::zoom::Group::Commands, &self.interface.view).scale,
            "icon0": self.interface.canvas.to_window(hud.icon_on_canvas(0, &self.interface.view)),
        })
    }

    /// The pose held for a unit, if any.
    /// Trees or foliage of model `name` at these ground points (render only; `drive` `props`).
    pub fn place_props(&mut self, name: &str, at: Vec<[i32; 2]>, wind: Option<bool>) {
        self.three_d.set_props(name, at, wind);
    }

    pub fn held_pose(&self, unit: u32) -> Option<&(usize, f32)> {
        self.three_d.held.get(&unit)
    }

    /// The current camera: scale and, with the free camera, yaw and pitch.
    pub fn camera_scale(&self) -> f32 {
        self.camera.scale
    }

    pub fn player(&self) -> u8 {
        self.local_player()
    }

    pub fn selection(&self) -> &[EntityId] {
        &self.selected
    }

    /// Replaces the selection with the given own, living units.
    pub fn set_selection(&mut self, ids: Vec<EntityId>) {
        let own = self.local_player();
        let world = self.world.as_ref();
        self.selected = ids
            .into_iter()
            .filter(|&id| world.and_then(|w| w.unit(id)).is_some_and(|u| u.alive && u.owner == own))
            .collect();
    }

    /// Queues a command for the next tick, as the interface does.
    pub fn push_command(&mut self, command: Command) {
        self.commands.push(command);
    }

    /// Seconds of one simulation tick at the current game speed.
    pub fn tick_seconds(&self) -> f64 {
        1.0 / f64::from(tick_rate(self.frame_time))
    }

    /// The icon grid of the last drawn interface.
    pub fn hud_icons(&self) -> Vec<HudIcon> {
        let hud = &self.interface.hud;
        let canvas = self.interface.canvas;
        self.interface
            .view
            .icons
            .iter()
            .filter(|i| Hud::shown(i.slot))
            .map(|i| HudIcon {
                id: format!("hud/{}", i.slot),
                rect: canvas.to_window(hud.icon_on_canvas(i.slot, &self.interface.view)),
                hint: i.hint.clone(),
                disabled: i.disabled,
                selected: i.selected,
                gray: i.gray,
                count: i.count,
                number: i.number,
                clickable: i.action.is_some() && !i.disabled,
                right_clickable: i.right.is_some() && !i.disabled,
            })
            .chain(Hud::army_icons(&self.interface.view).map(|i| {
                // The army icons have no hints; the driver names them `army` (the list
                // button) and `army <number>`.
                let label = match i.number {
                    Some(n) => format!("army {n}"),
                    None => "army".to_owned(),
                };
                HudIcon {
                    id: format!("army/{}", i.slot),
                    rect: canvas.to_window(hud.army_on_canvas(i.slot)),
                    hint: label.into_bytes(),
                    disabled: i.disabled,
                    selected: i.selected,
                    gray: i.gray,
                    count: i.count,
                    number: i.number,
                    clickable: i.action.is_some() && !i.disabled,
                    right_clickable: false,
                }
            }))
            .collect()
    }

    /// What a map click does now: `placing <type>`, `rally`, `patrol`, `attack_ground`,
    /// `mortar_zone` or `normal`.
    pub fn cursor_mode(&self) -> String {
        if let (Some(kind), Some(world)) = (self.interface.placing, &self.world) {
            return format!("placing {}", world.catalog.get(kind).id);
        }
        if self.interface.rally_mode {
            return "rally".into();
        }
        if self.interface.patrol_mode {
            return "patrol".into();
        }
        if self.interface.attack_ground_mode {
            return "attack_ground".into();
        }
        if self.interface.mortar.on {
            return "mortar_zone".into();
        }
        "normal".into()
    }

    /// The touch placement outline's window position while one is shown (#439).
    pub fn touch_outline(&self) -> Option<[f32; 2]> {
        (self.interface.touch && self.interface.placing.is_some()).then(|| self.touch_outline_at())
    }

    /// The field area shown with the building being placed (a mill): how many field points
    /// are free and how many blocked, at the outline (touch) or the pointer.
    pub fn field_preview_counts(&self) -> Option<(usize, usize)> {
        let (kind, world) = (self.interface.placing?, self.world.as_ref()?);
        let at = if self.interface.touch { self.touch_outline_at() } else { self.cursor? };
        let (x, y) = self.world_at(at);
        let (x, y) = self.placement_site(kind, x, y).unwrap_or((x, y));
        let spots = acr_sim::sprite::field_footprint(world, kind, x, y);
        (!spots.is_empty()).then(|| {
            let free = spots.iter().filter(|s| s.free).count();
            (free, spots.len() - free)
        })
    }

    /// The window size the interface was last laid out for.
    pub fn window_size_px(&self) -> [f32; 2] {
        self.interface.window
    }

    /// A unit's selection box in window pixels: x, y, width, height.
    pub fn unit_window_box(&self, u: &Unit) -> [f32; 4] {
        let (x, y, w, h) = self.unit_box(u);
        let s = self.camera.scale;
        [(x as f32 - self.camera.x) * s, (y as f32 - self.camera.y) * s, w as f32 * s, h as f32 * s]
    }

    /// The ground under a window position, in world pixels.
    pub fn ground_under(&self, at: [f32; 2]) -> (i32, i32) {
        self.world_at(at)
    }

    /// The ground at world pixel `(x, y)`: heights, texture, sea depth and locks. `None`
    /// before the world and the terrain are built.
    pub fn ground_probe(&self, x: i32, y: i32) -> Option<GroundProbe> {
        let (world, map, terrain) = (self.world.as_ref()?, self.map.as_ref()?, self.terrain.as_ref()?);
        let textures = map.textures.as_ref()?;
        // Vertex (col, row) lies at (32 col, 32 row - 16 (col & 1)).
        let col = ((x + 16) >> 5).clamp(0, textures.width as i32 - 1);
        let row = ((y + 16 * (col & 1) + 16) >> 5).clamp(0, textures.height as i32 - 1);
        let depth = map.water.as_ref().and_then(|w| w.depth.get((x >> 5).max(0) as usize, (y >> 5).max(0) as usize));
        let (cx, cy) = (x >> 4, y >> 4);
        Some(GroundProbe {
            height: world.map.heights.at(x, y),
            drawn: terrain.height_at(x, y),
            tile: textures.get(col as usize, row as usize)?,
            depth: depth.unwrap_or(0),
            land_locked: world.map.land.check_pt(cx, cy),
            water_locked: world.map.water.check_pt(cx, cy),
        })
    }

    /// The window position of a world pixel on the ground.
    pub fn world_to_window(&self, x: i32, y: i32) -> [f32; 2] {
        let h = self.terrain.as_ref().map_or(0, |t| t.height_at(x, y));
        self.camera.project(x, y, h)
    }

    /// Centres the view on a world pixel.
    pub fn centre_on(&mut self, x: i32, y: i32) {
        let window = self.interface.window;
        let s = self.camera.scale;
        self.camera.x = x as f32 - window[0] / s / 2.0;
        self.camera.y = (y / 2) as f32 - window[1] / s / 2.0;
        self.centred = true;
        self.clamp_camera(window);
    }

    /// Whether the player sees a world pixel through the fog (always without fog).
    pub fn sees(&self, x: i32, y: i32) -> bool {
        match (self.mission.fog(), &self.world) {
            (Some(fog), Some(world)) => fog.visible(world, x, y),
            _ => true,
        }
    }

    /// The mission has objectives (F1 shows them).
    pub fn has_objectives(&self) -> bool {
        self.mission.objectives().is_some()
    }
}

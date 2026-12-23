//! Resource sprites that change: fields (`COMPLEX`) and carcasses (`MEAT`). Each sprite type
//! has an `ObjCharacter` (loader 0x5011af) from its `.RSR`: what it supplies (`[SOURCES]`),
//! what it becomes after so many work cycles (`[WORKTRANSFORM]`) or so much time
//! (`[TIMETRANSFORM]`; `NONE` = it disappears). The sprite timer is `TimeReq::Handle`
//! (0x4d4440), work is `Sprite::PerformWork` (0x4d2cb0). Fields are planted by
//! `CreateObject` (0x5155c5) for `SPRITEOBJECT` types, around mills by 0x51522f; carcasses
//! appear when an animal with `TRANSFORMTOMEAT` has died (0x511f4b). See
//! `docs/simulation.md`.

use acr_formats::m3d::SpriteGroup;
use acr_formats::sprite_list::SpriteList;
use serde::{Deserialize, Serialize};

use crate::catalog::{TypeId, resource_index};
use crate::fixed::Pos;
use crate::trig::norma;
use crate::world::{FRM_DEC, World};

/// A sprite type's behaviour (`ObjCharacter`, 0x49 bytes, defaults at 0x501559).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjChar {
    /// `[SOURCES]` source type (`ResType`, 0xFF none).
    pub res_type: Option<u8>,
    /// Amount per work cycle (`ResPerWork`, u8).
    pub per_work: i32,
    /// Work radius in px (`WorkRadius`, default 32).
    pub radius: i32,
    /// `[WORKTRANSFORM]`: cycles (`WorkAmount`) and the next type (`WNextObj`, default the
    /// type itself; `None` = removed).
    pub work_amount: i32,
    pub work_next: Option<u16>,
    /// `[TIMETRANSFORM]`: frames (`TimeAmount`) and the next type.
    pub time_amount: i32,
    pub time_next: Option<u16>,
    /// `[INTERNAL_SOURCE]` resource (mine deposits); only deposits keep a spacing radius.
    pub deposit: bool,
    /// The list's radius (`.LST`), for the spacing of new sprites.
    pub list_radius: i32,
}

/// The `ObjCharacter`s of one sprite group, by type index, and their names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct SpriteKinds {
    pub chars: Vec<ObjChar>,
    pub names: Vec<String>,
    /// The largest `list_radius` of a deposit.
    pub deposit_radius: i32,
}

impl SpriteKinds {
    pub fn new(list: &SpriteList, rsr: &acr_formats::defs::SpriteResources) -> Self {
        let names: Vec<String> = list.entries.iter().map(|e| e.name.to_ascii_uppercase()).collect();
        let index = |n: &str| -> Option<u16> {
            if n.eq_ignore_ascii_case("NONE") {
                return None;
            }
            names.iter().position(|x| x.eq_ignore_ascii_case(n)).map(|i| i as u16)
        };
        let chars: Vec<ObjChar> = names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let own = Some(i as u16);
                let src = rsr.work_sources.get(n);
                let (work_amount, work_next) =
                    rsr.work_transform.get(n).map_or((0, own), |(next, a)| (*a, index(next)));
                let (time_amount, time_next) =
                    rsr.time_transform.get(n).map_or((0, own), |(next, a)| (*a, index(next)));
                ObjChar {
                    res_type: src.and_then(|s| resource_index(&s.0)).map(|r| r as u8),
                    per_work: src.map_or(0, |s| i32::from(s.1 as u8)),
                    radius: src.map_or(32, |s| i32::from(s.2 as u8)),
                    work_amount,
                    work_next,
                    time_amount: i32::from(time_amount as u16),
                    time_next,
                    deposit: rsr.sources.contains_key(n),
                    list_radius: list.entries[i].radius,
                }
            })
            .collect();
        let deposit_radius = chars.iter().filter(|c| c.deposit).map(|c| c.list_radius).max().unwrap_or(0).max(0);
        Self { chars, names, deposit_radius }
    }

    pub fn find(&self, name: &str) -> Option<u16> {
        self.names.iter().position(|n| n.eq_ignore_ascii_case(name)).map(|i| i as u16)
    }
}

/// A field or carcass on the map (a sprite of the `COMPLEX` or `MEAT` group).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ResSprite {
    pub group: SpriteGroup,
    /// Current type (`SGIndex`).
    pub index: u16,
    /// World pixels.
    pub x: i32,
    pub y: i32,
    /// Gone (`Enabled` cleared).
    pub removed: bool,
    /// Work cycles done on this type (`WorkOver`, u8).
    pub work_over: u8,
    /// Frames since the last time step (`TimePassed`, u16).
    pub time_passed: u16,
}

impl World {
    /// The `ObjCharacter` of a resource sprite.
    pub fn sprite_char(&self, s: &ResSprite) -> Option<&ObjChar> {
        let kinds = match s.group {
            SpriteGroup::Complex => &self.sprite_kinds.0,
            SpriteGroup::Meat => &self.sprite_kinds.1,
            _ => return None,
        };
        kinds.chars.get(usize::from(s.index))
    }

    /// Adds a resource sprite and returns its index in [`World::sprites`].
    pub fn add_sprite(&mut self, group: SpriteGroup, index: u16, x: i32, y: i32) -> usize {
        self.sprites.push(ResSprite { group, index, x, y, removed: false, work_over: 0, time_passed: 0 });
        self.sprite_cells.index(&self.sprites, &self.map);
        self.sprites.len() - 1
    }
}

/// [`World::sprites`] by 128 px cell, for the spacing check of new fields (ACR: the original
/// scans every field and carcass for every candidate spot). Sprites never move, and removed
/// ones, which stay in the list, leave the index; it covers the first `len` sprites and
/// [`SpriteCells::any_near`] scans any added past [`World::add_sprite`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteCells {
    cells: Option<crate::cells::CellGrid>,
    len: usize,
}

impl World {
    /// Takes sprite `k` off the map (its place in the list stays).
    fn remove_sprite(&mut self, k: usize) {
        let s = &mut self.sprites[k];
        s.removed = true;
        if let Some(cells) = &mut self.sprite_cells.cells {
            cells.remove(s.x, s.y, k);
        }
    }
}

impl SpriteCells {
    fn index(&mut self, sprites: &[ResSprite], map: &crate::map::MapGrid) {
        let cells = self.cells.get_or_insert_with(|| crate::world::map_cells(map));
        for (k, s) in sprites.iter().enumerate().skip(self.len) {
            cells.insert(s.x, s.y, k);
        }
        self.len = self.len.max(sprites.len());
    }

    /// Whether `f(index, x, y)` holds for a sprite in the 128 px cells at most `n` cells from
    /// the cell of `(x, y)` (px); a removed one may be among them.
    pub fn any_near(
        &self,
        sprites: &[ResSprite],
        x: i32,
        y: i32,
        n: i32,
        mut f: impl FnMut(usize, i32, i32) -> bool,
    ) -> bool {
        let len = self.len.min(sprites.len());
        if self.cells.as_ref().is_some_and(|c| c.any_near(x, y, n, |k, sx, sy| k < len && f(k, sx, sy))) {
            return true;
        }
        let (cx, cy) = (x >> 7, y >> 7);
        (len..sprites.len()).any(|k| {
            let s = &sprites[k];
            ((s.x >> 7) - cx).abs() <= n && ((s.y >> 7) - cy).abs() <= n && f(k, s.x, s.y)
        })
    }

    /// Calls `f(index, x, y)` for the sprites in ring `r` of 128 px cells around the cell of
    /// `(x, y)` (px) in no particular order; a removed one may be among them.
    pub fn in_ring(&self, sprites: &[ResSprite], x: i32, y: i32, r: i32, mut f: impl FnMut(usize, i32, i32)) {
        let len = self.len.min(sprites.len());
        if let Some(cells) = &self.cells {
            cells.in_ring(x, y, r, |k, sx, sy| {
                if k < len {
                    f(k, sx, sy);
                }
            });
        }
        let (cx, cy) = (x >> 7, y >> 7);
        for (k, s) in sprites.iter().enumerate().skip(len) {
            if ((s.x >> 7) - cx).abs().max(((s.y >> 7) - cy).abs()) == r {
                f(k, s.x, s.y);
            }
        }
    }
}

/// `TimeReq::Handle` (0x4d4440), every tick: each sprite's time advances by `FrmDec`; at its
/// type's `TimeAmount` it becomes the next type (a new type starts with no work done) or
/// disappears.
pub fn time_step(w: &mut World) {
    for k in 0..w.sprites.len() {
        let s = w.sprites[k];
        if s.removed {
            continue;
        }
        let Some(oc) = w.sprite_char(&s).cloned() else { continue };
        let s = &mut w.sprites[k];
        s.time_passed = s.time_passed.wrapping_add(FRM_DEC as u16);
        if i32::from(s.time_passed) >= oc.time_amount {
            s.time_passed = 0;
            match oc.time_next {
                None => w.remove_sprite(k),
                Some(next) => {
                    if s.index != next {
                        s.work_over = 0;
                        s.index = next;
                    }
                }
            }
        }
    }
}

/// `Sprite::PerformWork` (0x4d2cb0): one work cycle worth `amount` percent; returns the
/// amount gathered (the `ResPerWork` of the type before any change). After `WorkAmount ·
/// amount / 100` cycles the sprite becomes its next type or disappears.
pub fn perform_work(w: &mut World, k: usize, amount: i32) -> i32 {
    let s = w.sprites[k];
    let Some(oc) = w.sprite_char(&s).cloned() else { return 0 };
    let s = &mut w.sprites[k];
    s.work_over = s.work_over.wrapping_add(1);
    if oc.work_amount * (amount & 0xFFFF) / 100 <= i32::from(s.work_over) {
        match oc.work_next {
            Some(next) => {
                s.index = next;
                s.work_over = 0;
                s.time_passed = 0;
            }
            None => w.remove_sprite(k),
        }
    }
    oc.per_work
}

/// The spacing check of a new sprite (0x4d1b80 / 0x4d1aa0): no sprite of the map or of the
/// fields and carcasses may lie closer than `r` plus its own spacing radius (only deposits
/// have one) in the 128 px cells around.
fn spaced(w: &World, x: i32, y: i32, r: i32) -> bool {
    let rx = (r >> 7) + 1;
    // Both lists through their cell indices (the same sprites as a scan of the cells). The fields
    // come first: most spots around a mill are taken by one.
    let deposits = w.sprite_kinds.0.deposit_radius.max(w.sprite_kinds.1.deposit_radius);
    let taken = w.sprite_cells.any_near(&w.sprites, x, y, rx, |k, ox, oy| {
        let d = norma(ox - x, oy - y);
        if d >= r + deposits {
            return false;
        }
        let s = &w.sprites[k];
        !s.removed && d < r + w.sprite_char(s).filter(|c| c.deposit).map_or(0, |c| c.list_radius)
    });
    let widest = w.spacing_index.max_radius;
    !taken
        && !w.spacing_index.any_near(x, y, rx, |k, ox, oy| {
            let d = norma(ox - x, oy - y);
            d < r + widest && d < r + w.spacing[k].2
        })
}

/// The diamond snap of a sprite position to a grid of `g` px (0x514fea).
fn snap(x: i32, y: i32, g: i32) -> (i32, i32) {
    if g == 0 {
        return (x, y);
    }
    let x1 = x - g;
    let (a, b) = ((x1 + y) >> 1, (x1 - y) >> 1);
    let a = (a + (g >> 1)) / g * g;
    let b = (b + (g >> 1)) / g * g;
    (a + b, a - b)
}

/// The ground of a field at pixel `(px, py)`: free of locks (8 × 15 cells around) and flat
/// (the heights 64 px left, right, above and below differ from their mean by less than 40,
/// 32, 32, 32).
fn ground_free(w: &World, px: i32, py: i32) -> bool {
    let (cx, cy) = (px >> 4, py >> 4);
    if w.map.land.check_bar(cx - 4, cy - 3, 8, 15) {
        return false;
    }
    let h = |x, y| w.map.heights.at(x, y);
    let hs = [h(px - 64, py), h(px + 64, py), h(px, py - 64), h(px, py + 64)];
    let mean = hs.iter().sum::<i32>() >> 2;
    (hs[0] - mean).abs() < 40 && hs[1..].iter().all(|&v| (v - mean).abs() < 32)
}

/// One field of a mill's full-grown field area: its pixel position and whether a field can
/// grow there ([`field_footprint`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldSpot {
    pub x: i32,
    pub y: i32,
    /// The grid's pitch (px): the half diagonal of the point's diamond cell.
    pub step: i32,
    pub free: bool,
}

/// The area the fields of a mill of `kind` standing at world pixel `(x, y)` would cover once
/// grown: the `(2n + 1)²` points of its first product's `EXSPRITES` (a 7 × 7 grid 64 px
/// apart without), without the planting jitter. A point is free where [`create_sprite_object`]
/// would plant: on the map, free of locks (the finished mill's included) and flat, and no
/// sprite (a tree, a deposit) too close. Empty for a type that grows no fields. ACR's
/// addition for the placement preview; the original shows only the building.
pub fn field_footprint(w: &World, kind: TypeId, x: i32, y: i32) -> Vec<FieldSpot> {
    let Some(field) = w.catalog.get(kind).economy.mill.then(|| crate::economy::product_of(w, kind)).flatten() else {
        return Vec::new();
    };
    let (n, step, name) = match &w.catalog.get(field).economy.ex_sprites {
        Some(ex) => (ex.n, ex.step, Some(ex.name.clone())),
        None => (3, 64, None),
    };
    let mill_locks = crate::construction::lock_footprint(w, kind, Pos::from_pixels(x, y));
    let first = name.and_then(|name| w.sprite_kinds.0.find(&name));
    let r = first.and_then(|f| w.sprite_kinds.0.chars.get(usize::from(f))).map_or(0, |c| c.list_radius);
    // `create_sprite_object`'s map limits (1/16 px) in pixels.
    let (lo, hi) = (1024 >> 4, (((240 << w.map.shift) + 2) << 9) >> 4);
    let mut spots = Vec::new();
    for i in -n..=n {
        for j in -n..=n {
            let (px, py) = (x + (i + j) * step, y + (i - j) * step);
            let (cx, cy) = (px >> 4, py >> 4);
            let on_map = (lo..=hi).contains(&px) && (lo..=hi).contains(&py);
            let free = on_map
                && ground_free(w, px, py)
                && !mill_locks
                    .iter()
                    .any(|&(lx, ly)| (cx - 4..cx + 4).contains(&lx) && (cy - 3..cy + 12).contains(&ly))
                && spaced(w, px, py, r);
            spots.push(FieldSpot { x: px, y: py, step, free });
        }
    }
    spots
}

/// `CreateObject` (0x5155c5) for a `SPRITEOBJECT` type (a field) at `(x16, y16)` (1/16
/// px): the position snaps to the sprite's grid; the ground there must be free of locks
/// (8 × 15 cells around) and flat (the heights 64 px left, right, above and below differ
/// from their mean by less than 40, 32, 32, 32); a random variant of the first sprite type
/// is planted if no other sprite is too close, and the price is paid (unless `anyway`).
/// The random draws follow the engine's order. True if planted.
pub fn create_sprite_object(w: &mut World, player: u8, kind: TypeId, x16: i32, y16: i32, anyway: bool) -> bool {
    let catalog = w.catalog.clone();
    Field::new(w, &catalog, player, kind).create(w, x16, y16, anyway)
}

/// A field type of a player: what [`create_sprite_object`] needs at each of the thousands of
/// spots around a mill.
struct Field<'a> {
    player: u8,
    kind: TypeId,
    ex: Option<&'a crate::catalog::ExSprites>,
    /// The first of its sprite types.
    first: Option<u16>,
    /// Its price; `None` if it depends on the spot (`LOWCOSTRADIUS`).
    cost: Option<[i32; 8]>,
}

impl<'a> Field<'a> {
    fn new(w: &World, catalog: &'a crate::catalog::Catalog, player: u8, kind: TypeId) -> Self {
        let economy = &catalog.get(kind).economy;
        let ex = economy.ex_sprites.as_ref();
        let first = ex.and_then(|ex| w.sprite_kinds.0.find(&ex.name));
        let cost = (economy.low_cost_radius == 0).then(|| crate::economy::unit_cost(w, player, kind, None));
        Self { player, kind, ex, first, cost }
    }

    fn create(&self, w: &mut World, x16: i32, y16: i32, anyway: bool) -> bool {
        let limit = ((240 << w.map.shift) + 2) << 9;
        if x16 < 1024 || y16 < 1024 || x16 > limit || y16 > limit {
            return false;
        }
        w.random.rando();
        let at = Some((x16 >> 4, y16 >> 4));
        let cost = self.cost.unwrap_or_else(|| crate::economy::unit_cost(w, self.player, self.kind, at));
        if !anyway {
            // The territory permission (0x45f767) only applies with territories set up.
            if w.players[usize::from(self.player)].resources.iter().zip(&cost).any(|(s, c)| s < c) {
                return false;
            }
            w.random.rando();
        }
        w.random.rando();
        let Some(ex) = self.ex else { return false };
        w.random.rando();
        // `[DISCRET]` grid, 1 by default (no shipped sprite sets another). ACR tests the ground
        // before looking the sprite up by name: both only refuse, with no random draw between.
        let (px, py) = snap(x16 >> 4, y16 >> 4, 1);
        if !ground_free(w, px, py) {
            return false;
        }
        let Some(first) = self.first else { return false };
        let mut index = first;
        if ex.variants != 0 {
            index += (w.random.rando() % ex.variants) as u16;
        }
        let r = w.sprite_kinds.0.chars.get(usize::from(index)).map_or(0, |c| c.list_radius);
        if !spaced(w, px, py, r) {
            return false;
        }
        w.add_sprite(SpriteGroup::Complex, index, px, py);
        if !anyway {
            let stock = &mut w.players[usize::from(self.player)].resources;
            for (s, c) in stock.iter_mut().zip(&cost) {
                *s -= c;
            }
        }
        true
    }
}

/// 0x51522f: plants fields of `kind` around `(x16, y16)` on a diamond grid of `(2n+1)²`
/// points `step` px apart, each moved by up to `spread` px at random (`EXSPRITES name
/// variants n step spread`; without `EXSPRITES` a 7 × 7 grid 64 px apart). Each field is
/// paid. Returns the number planted.
pub fn plant_fields(w: &mut World, player: u8, x16: i32, y16: i32, kind: TypeId) -> usize {
    let mut n = 0;
    let catalog = w.catalog.clone();
    let field = Field::new(w, &catalog, player, kind);
    match field.ex {
        Some(ex) => {
            for i in -ex.n..=ex.n {
                for j in -ex.n..=ex.n {
                    let x = x16 + (((i + j) * ex.step) << 4) + ((w.random.rando() * ex.spread) >> 11);
                    let y = y16 + (((i - j) * ex.step) << 4) + ((w.random.rando() * ex.spread) >> 11);
                    n += usize::from(field.create(w, x, y, false));
                }
            }
        }
        None => {
            for i in -3..=3 {
                for j in -3..=3 {
                    let (x, y) = (x16 + ((i + j) << 10), y16 + ((i - j) << 10));
                    n += usize::from(field.create(w, x, y, false));
                }
            }
        }
    }
    n
}

/// The carcass of an animal whose death animation has ended (0x511f4b): a `MEAT` sprite of
/// its `TRANSFORMTOMEAT` type at its position.
pub fn leave_carcass(w: &mut World, i: usize) -> bool {
    let u = &w.units[i];
    let Some(meat) = w.catalog.get(u.kind).economy.meat else { return false };
    if usize::from(meat) >= w.sprite_kinds.1.chars.len() {
        return false;
    }
    let (x, y) = u.pos.pixels();
    w.add_sprite(SpriteGroup::Meat, u16::from(meat), x, y);
    true
}

/// The world position of a sprite as a [`Pos`].
pub fn sprite_pos(s: &ResSprite) -> Pos {
    Pos::from_pixels(s.x, s.y)
}

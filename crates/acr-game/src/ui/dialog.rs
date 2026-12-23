//! A screen's widgets: the counterpart of the original's `DialogsSystem` (`ProcessDialogs`
//! 0x47cfcd).
//!
//! Widgets are kept in creation order, which is the processing and drawing order. The
//! behaviour follows the original (see `docs/ui.md`):
//! - Hit rectangles are inclusive and also limited by the clip rectangle that was active
//!   when the widget was added (`addClipper`).
//! - A click happens on mouse **press**. A widget with a `param` reports it (the
//!   `OnUserClick = MMItemChoose` pattern) and plays the click sound.
//! - Widgets with a hover sound play it when the mouse enters them.
//! - Lists select on press, scrollbar arrows repeat every 100 ms while held, sliders and
//!   scrollbar thumbs can be dragged, combo boxes open a drop-down that takes all input.

use super::draw::{Draw, Rect};
use super::fonts::{FontId, Fonts};
use super::library::Library;

pub type WidgetId = usize;

/// Sounds of the menus (`SoundList.txt`).
pub mod sound {
    /// `STANDART`: every click on an entry (`DialogsSystem::ClickSound`).
    pub const CLICK: &str = "SOUND\\STANDARTKEY.WAV";
    /// `START`: the OK sound of screens that start a game.
    pub const START: &str = "SOUND\\START.WAV";
    /// `SCROLL` (`@MOUSESOUND` in `Const.lst`): the mouse enters a main menu entry; one
    /// of three variants at random.
    pub const HOVER: [&str; 3] = ["SOUND\\MENUSVITOK1.WAV", "SOUND\\MENUSVITOK2.WAV", "SOUND\\MENUSVITOK3.WAV"];
}

/// `UserParam` of OK and cancel buttons (`mcmOk`, `mcmCancel`), also produced by Enter and
/// Escape (`StdKeys` 0x59bde0).
pub const OK: i32 = 0xf5;
pub const CANCEL: i32 = 0xf6;

/// Scroll units per list row or text line.
const UNITS_PER_ROW: i32 = 32;

/// Horizontal text alignment relative to the anchor (`addTextButton`'s last argument).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
}

#[derive(Debug, Clone)]
pub struct TextButton {
    pub text: Vec<u8>,
    /// Font under the mouse.
    pub active: FontId,
    pub passive: FontId,
    pub disabled: FontId,
    pub align: Align,
    /// The x passed at creation: left edge or centre depending on `align`.
    pub anchor: i32,
}

#[derive(Debug, Clone)]
pub struct GpTextButton {
    pub text: Vec<u8>,
    pub gp: String,
    /// Highlight plate shown under the mouse.
    pub sprite: usize,
    pub active: FontId,
    pub passive: FontId,
    pub font_dy: i32,
}

#[derive(Debug, Clone)]
pub struct ListBox {
    pub items: Vec<Vec<u8>>,
    pub cur: usize,
    pub first: usize,
    pub rows: usize,
    pub row_h: i32,
    pub gp: String,
    /// Frames of the selected row highlight: `base + visible row % 3`.
    pub selected_base: i32,
    pub dx: i32,
    pub dy: i32,
    pub active: FontId,
    pub passive: FontId,
    pub hovered: Option<usize>,
    pub scroll: Option<WidgetId>,
    /// Keyboard focus (flag bit 1): Up/Down/PgUp/PgDn move the selection.
    pub focus: bool,
}

#[derive(Debug, Clone)]
pub struct ScrollBar {
    pub gp: String,
    pub base: usize,
    pub max: i32,
    pub pos: i32,
    pub step: i32,
    pub page: i32,
    arrow_h: i32,
    thumb: [i32; 2],
    track: i32,
    drag: Option<(f32, i32)>,
    held: Option<i32>,
    last_repeat: f64,
}

#[derive(Debug, Clone)]
pub struct Slider {
    pub gp: String,
    pub frame: usize,
    pub max: i32,
    pub pos: i32,
    size: [i32; 2],
    thumb: [i32; 2],
    offset: [i32; 2],
    drag: Option<(f32, i32)>,
}

#[derive(Debug, Clone)]
pub struct ComboBox {
    pub lines: Vec<Vec<u8>>,
    pub cur: usize,
    pub gp: String,
    pub up: usize,
    /// x offset of the drop-down from the box (`Center`, +0xa7).
    pub drop_dx: i32,
    pub active: FontId,
    pub passive: FontId,
    /// Text offset of the list rows (`FontDy`, +0x6f) and of the closed box (`OneDy`, +0x83).
    pub font_dy: i32,
    pub one_dy: i32,
    pub open: bool,
    light: usize,
    width: i32,
    /// `addGP_ComboBoxDLX`: the frame is this much wider than the box; it is drawn as a
    /// left and a right half (`DLX`, +0xc9).
    dlx: i32,
    row_h: i32,
    head_h: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    start: usize,
    len: usize,
    width: i32,
    spaces: i32,
    justify: bool,
}

#[derive(Debug, Clone)]
pub struct TextViewer {
    text: Vec<u8>,
    font: FontId,
    lines: Vec<Line>,
    pub line: usize,
    page: usize,
    line_h: i32,
    width: i32,
    pub scroll: Option<WidgetId>,
    pub focus: bool,
}

impl InputBox {
    /// Replaces the text and puts the caret at its end.
    pub fn set_text(&mut self, text: &[u8]) {
        self.text = text.to_vec();
        self.caret = text.len();
    }
}

impl TextViewer {
    /// Overrides the line height (`SymSize`, +0x7b) for a viewer `height` pixels tall.
    pub fn set_line_height(&mut self, line_h: i32, height: i32) {
        self.line_h = line_h.max(1);
        self.page = (height / self.line_h) as usize;
    }

    /// The height of all lines (`NLines` +0x6b times `SymSize` +0x7b).
    pub fn text_height(&self) -> i32 {
        self.lines.len() as i32 * self.line_h
    }

    /// The whole text (CP1252).
    pub fn text(&self) -> &[u8] {
        &self.text
    }

    /// Changes the font (`Font`, +0x7d); the lines stay wrapped as before.
    pub fn set_font(&mut self, font: FontId) {
        self.font = font;
    }
}

#[derive(Debug, Clone)]
pub struct InputBox {
    pub text: Vec<u8>,
    pub capacity: usize,
    caret: usize,
    pub passive: FontId,
    pub active: FontId,
    pub focus: bool,
}

#[derive(Debug, Clone)]
pub enum Kind {
    /// An area without drawing (`addViewPort`).
    Area,
    /// A one-pixel frame around the area in a colour (`ColoredBar` with `+0x64 = 1`,
    /// 0x476094).
    Outline([u8; 4]),
    /// A bitmap with its top-left corner at the widget position (`addPicture`, `addBPXView`).
    Picture {
        path: String,
    },
    /// A sprite frame with its origin at the widget position (`addGPPicture`).
    GpPicture {
        gp: String,
        frame: usize,
    },
    TextButton(TextButton),
    /// `addGP_Button`: `active` frame under the mouse, else `passive`.
    GpButton {
        gp: String,
        active: usize,
        passive: usize,
    },
    GpTextButton(GpTextButton),
    ListBox(ListBox),
    ScrollBar(ScrollBar),
    Slider(Slider),
    ComboBox(ComboBox),
    TextViewer(TextViewer),
    InputBox(InputBox),
    Universal(Universal),
}

/// `addUniversalButton` (0x46ff83): a strip of a left cap, middle pieces picked by
/// `random.lst` and a right cap with a centred text. `frames` holds `[left, mid, mid, mid,
/// right]` for the states normal, selected, selected again, then the same under the mouse.
#[derive(Debug, Clone)]
pub struct Universal {
    pub gp: String,
    pub frames: [[usize; 5]; 6],
    pub width: i32,
    pub text: Vec<u8>,
    pub active: Option<FontId>,
    pub passive: Option<FontId>,
    pub selected: Option<FontId>,
    /// 0 normal, 1 selected, 2 selected again (clicking a selected radio button).
    pub state: usize,
    /// Radio group: clicking selects this button and clears the others of the group.
    pub group: Option<i32>,
}

#[derive(Debug, Clone)]
pub struct Widget {
    /// Position: top-left for pictures and text, frame origin for sprites.
    pub x: i32,
    pub y: i32,
    /// Area that reacts to the mouse.
    pub rect: Rect,
    /// Clipping rectangle active when the widget was added (`addClipper`).
    pub clip: Rect,
    pub enabled: bool,
    pub visible: bool,
    pub hover: bool,
    /// Value reported on click (`UserParam` with `OnUserClick = MMItemChoose`).
    pub param: Option<i32>,
    /// Hint shown in the status line while hovered.
    pub hint: Option<Vec<u8>>,
    /// Plays [`sound::HOVER`] when the mouse enters (`AssignSound(.., 0x4321)`).
    pub hover_sound: bool,
    /// A scroll bar that moves this widget up by its position (`ParentSB`, +0x5b).
    pub scroll_owner: Option<WidgetId>,
    /// A name that stays with the widget however the screen is laid out (`Dialog::set_key`),
    /// for the touch skin.
    pub key: Option<String>,
    pub kind: Kind,
}

/// The result of an input event.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// `ItemChoose`: the `param` of a clicked widget, or [`OK`]/[`CANCEL`] from the keyboard.
    pub chosen: Option<i32>,
    /// Game paths of sounds to play.
    pub sounds: Vec<String>,
}

/// Keys the widgets react to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    PageUp,
    PageDown,
    Left,
    Right,
    Home,
    End,
    Backspace,
    Delete,
    Enter,
    Escape,
    /// A typed character (CP1252).
    Char(u8),
}

#[derive(Default)]
pub struct Dialog {
    pub widgets: Vec<Widget>,
    clip: Option<Rect>,
    /// The open combo box, which takes all mouse input inside its drop-down.
    modal: Option<WidgetId>,
    mouse: Option<[f32; 2]>,
    held: bool,
    /// Milliseconds since the dialog was created, advanced by [`Dialog::tick`].
    now: f64,
    /// Click sound of [`OK`] (`DialogsSystem::OkSound`), `STANDART` unless set.
    pub ok_sound: Option<&'static str>,
    /// `RANDOM.LST`: 8192 pseudo-random `i16` (row variants of drop-down lists, middle
    /// pieces of strips).
    random: Vec<i16>,
    hover_variant: u32,
    /// The part of a wheel notch not yet turned into a row (touchpads send small parts).
    wheel_rest: f32,
}

impl Dialog {
    /// Restricts the widgets added from now on to `rect` (`addClipper`); `None` resets.
    pub fn set_clip(&mut self, rect: Option<Rect>) {
        self.clip = rect;
    }

    fn push(&mut self, x: i32, y: i32, rect: Rect, kind: Kind) -> WidgetId {
        self.widgets.push(Widget {
            x,
            y,
            rect,
            clip: self.clip.unwrap_or(Rect::ALL),
            enabled: true,
            visible: true,
            hover: false,
            param: None,
            hint: None,
            hover_sound: false,
            scroll_owner: None,
            key: None,
            kind,
        });
        self.widgets.len() - 1
    }

    /// Loads `RANDOM.LST` (8192 little-endian `i16`).
    pub fn load_random(&mut self, lib: &Library) {
        if let Some(bytes) = lib.bytes(RANDOM_LST) {
            self.random = bytes.as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b)).collect();
        }
    }

    fn random(&self, i: usize) -> i32 {
        i32::from(self.random.get(i % self.random.len().max(1)).copied().unwrap_or(0))
    }

    /// A decorative strip of `width` pixels: a disabled [`Universal`] without text.
    pub fn add_strip(&mut self, lib: &Library, x: i32, y: i32, width: i32, gp: &str, frames: [usize; 5]) -> WidgetId {
        let id = self.add_universal(lib, x, y, width, b"", gp, [frames; 6], [None; 3], None);
        self.widgets[id].enabled = false;
        id
    }

    /// `addUniversalButton(x, y, Lx, text, gp, frames, group, selected, tiling, active,
    /// passive, selected)`; the rect is one pixel taller than the frame.
    #[allow(clippy::too_many_arguments)]
    pub fn add_universal(
        &mut self,
        lib: &Library,
        x: i32,
        y: i32,
        width: i32,
        text: &[u8],
        gp: &str,
        frames: [[usize; 5]; 6],
        [active, passive, selected]: [Option<FontId>; 3],
        group: Option<i32>,
    ) -> WidgetId {
        let h = lib.frame_size(gp, frames[0][0])[1];
        let button = Universal {
            gp: gp.to_owned(),
            frames,
            width,
            text: text.to_vec(),
            active,
            passive,
            selected,
            state: 0,
            group,
        };
        self.push(x, y, Rect::inclusive(x, y, x + width - 1, y + h), Kind::Universal(button))
    }

    pub fn universal_mut(&mut self, id: WidgetId) -> &mut Universal {
        match &mut self.widgets[id].kind {
            Kind::Universal(u) => u,
            _ => panic!("widget {id} is not a universal button"),
        }
    }

    pub fn add_area(&mut self, rect: Rect) -> WidgetId {
        self.push(rect.x0, rect.y0, rect, Kind::Area)
    }

    /// `ColoredBar(x, y, w, h, colour)` as an outline: covers `w + 1` × `h + 1` pixels.
    pub fn add_outline(&mut self, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) -> WidgetId {
        self.push(x, y, Rect::new(x, y, w + 1, h + 1), Kind::Outline(rgba))
    }

    pub fn add_picture(&mut self, lib: &Library, x: i32, y: i32, path: &str) -> WidgetId {
        let size = lib.bitmap(path).map_or([0, 0], |b| [b.width as i32, b.height as i32]);
        self.push(x, y, Rect::new(x, y, size[0], size[1]), Kind::Picture { path: path.to_owned() })
    }

    pub fn add_gp_picture(&mut self, lib: &Library, x: i32, y: i32, gp: &str, frame: usize) -> WidgetId {
        let [w, h] = lib.frame_size(gp, frame);
        self.push(x, y, Rect::new(x, y, w, h), Kind::GpPicture { gp: gp.to_owned(), frame })
    }

    /// `addTextButton(parent, x, y, text, active, passive, disabled, align)` (0x46ebc9): the
    /// mouse area is the text's width by the font height + 1.
    #[allow(clippy::too_many_arguments)]
    pub fn add_text_button(
        &mut self,
        lib: &Library,
        fonts: &Fonts,
        x: i32,
        y: i32,
        text: &[u8],
        [active, passive, disabled]: [FontId; 3],
        align: Align,
    ) -> WidgetId {
        let width = fonts.width(lib, passive, text);
        let left = if align == Align::Center { x - width / 2 } else { x };
        let rect = Rect::inclusive(left, y, left + width - 1, y + fonts.height(lib, passive));
        let button = TextButton { text: text.to_vec(), active, passive, disabled, align, anchor: x };
        self.push(left, y, rect, Kind::TextButton(button))
    }

    /// A text in one font (`addTextButton` with three equal fonts).
    #[allow(clippy::too_many_arguments)]
    pub fn add_text(
        &mut self,
        lib: &Library,
        fonts: &Fonts,
        x: i32,
        y: i32,
        text: &[u8],
        font: FontId,
        align: Align,
    ) -> WidgetId {
        self.add_text_button(lib, fonts, x, y, text, [font; 3], align)
    }

    /// `addGP_Button(parent, x, y, gp, active, passive)` (0x470a5c).
    pub fn add_gp_button(
        &mut self,
        lib: &Library,
        x: i32,
        y: i32,
        gp: &str,
        active: usize,
        passive: usize,
    ) -> WidgetId {
        let [w, h] = lib.frame_size(gp, passive);
        self.push(x, y, Rect::new(x, y, w, h), Kind::GpButton { gp: gp.to_owned(), active, passive })
    }

    /// `addGP_TextButton(parent, x, y, text, gp, sprite, active, passive)` (0x46f0eb): the
    /// text centred on the frame, the frame itself shown only under the mouse. `FontDy`
    /// starts at -1.
    #[allow(clippy::too_many_arguments)]
    pub fn add_gp_text_button(
        &mut self,
        lib: &Library,
        x: i32,
        y: i32,
        text: &[u8],
        gp: &str,
        sprite: usize,
        active: FontId,
        passive: FontId,
    ) -> WidgetId {
        let [w, h] = lib.frame_size(gp, sprite);
        let button = GpTextButton { text: text.to_vec(), gp: gp.to_owned(), sprite, active, passive, font_dy: -1 };
        self.push(x, y, Rect::new(x, y, w, h), Kind::GpTextButton(button))
    }

    /// `addNewGP_VScrollBar(parent, x, y, Ly, max, pos, gp, base)` (0x472884).
    #[allow(clippy::too_many_arguments)]
    pub fn add_scroll_bar(
        &mut self,
        lib: &Library,
        x: i32,
        y: i32,
        height: i32,
        max: i32,
        pos: i32,
        gp: &str,
        base: usize,
    ) -> WidgetId {
        let [w, arrow_h] = lib.frame_size(gp, base);
        let thumb = [w, lib.frame_size(gp, base + 4)[1]];
        let bar = ScrollBar {
            gp: gp.to_owned(),
            base,
            max,
            pos,
            step: 1,
            page: 0,
            arrow_h,
            thumb,
            track: height - 2 * arrow_h,
            drag: None,
            held: None,
            last_repeat: 0.0,
        };
        self.push(x, y, Rect::new(x, y, w, height), Kind::ScrollBar(bar))
    }

    /// `addGP_ScrollBarL(parent, x, y, max, pos, gp, thumb, Lx, Ly, 0, 0)` (0x472add): a
    /// horizontal slider whose thumb is centred on the value point.
    #[allow(clippy::too_many_arguments)]
    pub fn add_slider(
        &mut self,
        lib: &Library,
        x: i32,
        y: i32,
        max: i32,
        pos: i32,
        gp: &str,
        frame: usize,
        size: [i32; 2],
    ) -> WidgetId {
        let thumb = lib.frame_size(gp, frame);
        let slider = Slider {
            gp: gp.to_owned(),
            frame,
            max,
            pos: pos.clamp(0, max),
            size,
            thumb,
            offset: [-(thumb[0] / 2), -(thumb[1] / 2)],
            drag: None,
        };
        self.push(x, y, Rect::new(x, y, size[0], size[1]), Kind::Slider(slider))
    }

    /// `addGP_ListBox(parent, x, y, Ny, gp, frame, rowH, active, passive, scroll)` (0x474459).
    #[allow(clippy::too_many_arguments)]
    pub fn add_list_box(
        &mut self,
        lib: &Library,
        x: i32,
        y: i32,
        rows: usize,
        gp: &str,
        frame: i32,
        row_h: i32,
        active: FontId,
        passive: FontId,
        scroll: Option<WidgetId>,
    ) -> WidgetId {
        let width = lib.frame_size(gp, frame.max(0) as usize)[0];
        let list = ListBox {
            items: Vec::new(),
            cur: 0,
            first: 0,
            rows,
            row_h,
            gp: gp.to_owned(),
            selected_base: frame,
            dx: 24,
            dy: 0,
            active,
            passive,
            hovered: None,
            scroll,
            focus: false,
        };
        let rect = Rect::inclusive(x, y, x + width, y + rows as i32 * row_h);
        self.push(x, y, rect, Kind::ListBox(list))
    }

    /// `addGP_ComboBox(parent, x, y, gp, up, center, 0, active, passive, 0)` (0x47aad6).
    #[allow(clippy::too_many_arguments)]
    pub fn add_combo_box(
        &mut self,
        lib: &Library,
        x: i32,
        y: i32,
        gp: &str,
        up: usize,
        drop_dx: i32,
        active: FontId,
        passive: FontId,
    ) -> WidgetId {
        let [width, h] = lib.frame_size(gp, up);
        let combo = ComboBox {
            lines: Vec::new(),
            cur: 0,
            gp: gp.to_owned(),
            up,
            drop_dx,
            active,
            passive,
            font_dy: 2,
            one_dy: 3,
            open: false,
            light: 0,
            width,
            dlx: 0,
            row_h: lib.frame_size(gp, up + 5)[1].max(1),
            head_h: lib.frame_size(gp, up + 2)[1],
        };
        self.push(x, y, Rect::inclusive(x, y, x + width - 1, y + h), Kind::ComboBox(combo))
    }

    /// `addGP_ComboBoxDLX(parent, x, y, Lx, gp, up, center, 0, active, passive, 0)` (0x47ada9):
    /// a combo box `width` pixels wide built from the halves of a wider frame.
    #[allow(clippy::too_many_arguments)]
    pub fn add_combo_box_dlx(
        &mut self,
        lib: &Library,
        x: i32,
        y: i32,
        width: i32,
        gp: &str,
        up: usize,
        drop_dx: i32,
        active: FontId,
        passive: FontId,
    ) -> WidgetId {
        let id = self.add_combo_box(lib, x, y, gp, up, drop_dx, active, passive);
        let w = &mut self.widgets[id];
        w.rect.x1 = x + width;
        if let Kind::ComboBox(c) = &mut w.kind {
            c.dlx = c.width - width;
            c.width = width;
        }
        id
    }

    /// `addTextViewer(parent, x, y, Lx, Ly, file, font)` (0x47715b) with the file's bytes;
    /// the viewer takes keyboard focus.
    #[allow(clippy::too_many_arguments)]
    pub fn add_text_viewer(
        &mut self,
        lib: &Library,
        fonts: &Fonts,
        x: i32,
        y: i32,
        size: [i32; 2],
        text: &[u8],
        font: FontId,
    ) -> WidgetId {
        let line_h = fonts.height(lib, font).max(1);
        let lines = wrap(text, size[0], |c| fonts.char_width(lib, font, c));
        let viewer = TextViewer {
            text: text.to_vec(),
            font,
            lines,
            line: 0,
            page: (size[1] / line_h) as usize,
            line_h,
            width: size[0],
            scroll: None,
            focus: true,
        };
        self.push(x, y, Rect::new(x, y, size[0], size[1]), Kind::TextViewer(viewer))
    }

    /// `addInputBox(parent, x, y, buffer, capacity, Lx, Ly, passive, active)` (0x475150).
    #[allow(clippy::too_many_arguments)]
    pub fn add_input_box(
        &mut self,
        x: i32,
        y: i32,
        text: &[u8],
        capacity: usize,
        size: [i32; 2],
        passive: FontId,
        active: FontId,
    ) -> WidgetId {
        let input = InputBox { text: text.to_vec(), capacity, caret: text.len(), passive, active, focus: false };
        self.push(x, y, Rect::new(x, y, size[0], size[1]), Kind::InputBox(input))
    }

    /// Makes a widget report `param` when clicked (`UserParam`, `OnUserClick = MMItemChoose`).
    pub fn choose(&mut self, id: WidgetId, param: i32) {
        self.widgets[id].param = Some(param);
    }

    /// Names a widget for the touch skin; keys are unique within a screen.
    pub fn set_key(&mut self, id: WidgetId, key: impl Into<String>) {
        let key = key.into();
        debug_assert!(self.widgets.iter().all(|w| w.key.as_deref() != Some(&key)), "key {key} is used twice");
        self.widgets[id].key = Some(key);
    }

    pub fn set_hint(&mut self, id: WidgetId, hint: &[u8]) {
        self.widgets[id].hint = Some(hint.to_vec());
    }

    /// Moves a widget by (`dx`, `dy`).
    pub fn shift(&mut self, id: WidgetId, dx: i32, dy: i32) {
        let w = &mut self.widgets[id];
        w.x += dx;
        w.y += dy;
        w.rect = w.rect.offset(dx, dy);
        if let Kind::TextButton(b) = &mut w.kind {
            b.anchor += dx;
        }
    }

    pub fn list(&self, id: WidgetId) -> &ListBox {
        match &self.widgets[id].kind {
            Kind::ListBox(l) => l,
            _ => panic!("widget {id} is not a list box"),
        }
    }

    pub fn list_mut(&mut self, id: WidgetId) -> &mut ListBox {
        match &mut self.widgets[id].kind {
            Kind::ListBox(l) => l,
            _ => panic!("widget {id} is not a list box"),
        }
    }

    pub fn combo(&self, id: WidgetId) -> &ComboBox {
        match &self.widgets[id].kind {
            Kind::ComboBox(c) => c,
            _ => panic!("widget {id} is not a combo box"),
        }
    }

    pub fn combo_mut(&mut self, id: WidgetId) -> &mut ComboBox {
        match &mut self.widgets[id].kind {
            Kind::ComboBox(c) => c,
            _ => panic!("widget {id} is not a combo box"),
        }
    }

    pub fn slider(&self, id: WidgetId) -> &Slider {
        match &self.widgets[id].kind {
            Kind::Slider(s) => s,
            _ => panic!("widget {id} is not a slider"),
        }
    }

    pub fn viewer_mut(&mut self, id: WidgetId) -> &mut TextViewer {
        match &mut self.widgets[id].kind {
            Kind::TextViewer(t) => t,
            _ => panic!("widget {id} is not a text viewer"),
        }
    }

    pub fn input_box(&self, id: WidgetId) -> &InputBox {
        match &self.widgets[id].kind {
            Kind::InputBox(i) => i,
            _ => panic!("widget {id} is not an input box"),
        }
    }

    pub fn input_box_mut(&mut self, id: WidgetId) -> &mut InputBox {
        match &mut self.widgets[id].kind {
            Kind::InputBox(i) => i,
            _ => panic!("widget {id} is not an input box"),
        }
    }

    /// Whether the widget takes the point `p` in its own (unscrolled) coordinates. The clip
    /// window is on the screen, so callers test it with the screen point: testing it with
    /// the unscrolled point made rows scrolled in from below the clip unclickable (the random
    /// map's options from "Fog of War" on).
    fn hit(w: &Widget, p: [f32; 2]) -> bool {
        w.enabled && w.rect.contains(p)
    }

    /// The vertical shift of a widget by its scroll owner (0x47d273).
    fn owner_dy(&self, w: &Widget) -> i32 {
        match w.scroll_owner.map(|id| &self.widgets[id]) {
            Some(Widget { visible: true, kind: Kind::ScrollBar(bar), .. }) => -bar.pos,
            _ => 0,
        }
    }

    /// The mouse in the coordinates of widget `i` (undoing its scroll shift).
    fn local(&self, i: usize, p: [f32; 2]) -> [f32; 2] {
        [p[0], p[1] - self.owner_dy(&self.widgets[i]) as f32]
    }

    /// Where widget `id` is shown: its rectangle moved by its scroll owner (test driver).
    pub fn shown_rect(&self, id: WidgetId) -> Rect {
        let w = &self.widgets[id];
        w.rect.offset(0, self.owner_dy(w))
    }

    /// The rows of the open drop-down list: combo box, row and rectangle (test driver).
    pub fn dropdown_rows(&self) -> Vec<(WidgetId, usize, Rect)> {
        let Some((id, zone)) = self.modal_zone() else { return Vec::new() };
        let Kind::ComboBox(c) = &self.widgets[id].kind else { return Vec::new() };
        let y0 = zone.y0 + c.one_dy + c.font_dy + c.head_h;
        (0..c.lines.len()).map(|k| (id, k, Rect::new(zone.x0, y0 + k as i32 * c.row_h, c.width, c.row_h))).collect()
    }

    /// The drop-down area of the open combo box (`DS.ActiveX..ActiveY1`).
    fn modal_zone(&self) -> Option<(WidgetId, Rect)> {
        let id = self.modal?;
        let w = &self.widgets[id];
        let Kind::ComboBox(c) = &w.kind else { return None };
        let (x, y) = drop_origin(w, c);
        let y = y + self.owner_dy(w);
        Some((id, Rect::inclusive(x, y, x + c.width - 1, y + c.row_h * c.lines.len() as i32 + c.font_dy + c.head_h)))
    }

    /// Keeps lists, text viewers and their scroll bars in step (`ListBox` Refresh 0x473f81,
    /// `TextViewer` draw 0x476a18).
    fn sync_scrolls(&mut self) {
        for i in 0..self.widgets.len() {
            let (scroll, count, page, is_viewer) = match &self.widgets[i].kind {
                Kind::ListBox(l) => (l.scroll, l.items.len(), l.rows, false),
                Kind::TextViewer(t) => (t.scroll, t.lines.len(), t.page, true),
                _ => continue,
            };
            let Some(sb) = scroll else { continue };
            let max = (count as i32 - page as i32) * UNITS_PER_ROW;
            let Kind::ScrollBar(bar) = &mut self.widgets[sb].kind else { continue };
            bar.max = max;
            bar.step = UNITS_PER_ROW;
            bar.page = (page as i32 - 1).max(0) * UNITS_PER_ROW;
            bar.pos = bar.pos.clamp(0, max.max(0));
            let first = ((bar.pos + UNITS_PER_ROW / 2) / UNITS_PER_ROW) as usize;
            if is_viewer {
                self.widgets[sb].visible = max > 0;
            }
            if max > 0 {
                match &mut self.widgets[i].kind {
                    Kind::ListBox(l) => l.first = first,
                    Kind::TextViewer(t) => t.line = first,
                    _ => {}
                }
            }
        }
    }

    /// Advances time by `dt` seconds: scroll bar arrows repeat while the button is held.
    pub fn tick(&mut self, dt: f64) {
        self.now += dt * 1000.0;
        let now = self.now;
        for w in &mut self.widgets {
            if let Kind::ScrollBar(bar) = &mut w.kind
                && let Some(dir) = bar.held
                && now - bar.last_repeat > 100.0
            {
                bar.pos = (bar.pos + dir * bar.step).clamp(0, bar.max.max(0));
                bar.last_repeat = now;
            }
        }
        self.sync_scrolls();
    }

    /// Mouse moved to `p` (canvas coordinates): hover states, drags and drag-selection.
    pub fn mouse_move(&mut self, p: [f32; 2]) -> Outcome {
        let mut out = Outcome::default();
        self.mouse = Some(p);
        let zone = self.modal_zone();
        let in_zone = zone.is_some_and(|(_, r)| r.contains(p));
        let held = self.held;
        for i in 0..self.widgets.len() {
            let lp = self.local(i, p);
            let hit = !in_zone && Self::hit(&self.widgets[i], lp) && self.widgets[i].clip.contains(p);
            let w = &mut self.widgets[i];
            if hit && !w.hover && w.hover_sound {
                self.hover_variant = self.hover_variant.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                out.sounds.push(sound::HOVER[(self.hover_variant >> 16) as usize % 3].to_owned());
            }
            w.hover = hit;
            match &mut w.kind {
                Kind::ListBox(l) => {
                    l.hovered = None;
                    if hit {
                        let row = ((p[1] as i32 - w.rect.y0) / l.row_h) as usize;
                        let idx = l.first + row;
                        if row < l.rows && idx < l.items.len() {
                            l.hovered = Some(idx);
                            if held {
                                l.cur = idx;
                            }
                        }
                    }
                }
                Kind::ScrollBar(bar) => {
                    if let Some((y0, pos0)) = bar.drag {
                        let room = (bar.track - bar.thumb[1]).max(1);
                        bar.pos = ((p[1] - y0) as i32 * (bar.max + 1) / room + pos0).clamp(0, bar.max.max(0));
                    }
                }
                Kind::Slider(s) => {
                    if let Some((x0, pos0)) = s.drag {
                        let room = (s.size[0] - s.thumb[0]).max(1);
                        s.pos = ((p[0] - x0) as i32 * (s.max + 1) / room + pos0).clamp(0, s.max);
                    }
                }
                _ => {}
            }
        }
        if let Some((id, rect)) = zone
            && rect.contains(p)
            && let Kind::ComboBox(c) = &mut self.widgets[id].kind
        {
            let y = p[1] as i32 - rect.y0;
            let y0 = c.one_dy + c.font_dy + c.head_h;
            if y >= y0 {
                c.light = (((y - y0) / c.row_h) as usize).min(c.lines.len().saturating_sub(1));
            }
        }
        self.sync_scrolls();
        out
    }

    /// Left button pressed at `p`.
    pub fn press(&mut self, p: [f32; 2]) -> Outcome {
        let mut out = self.mouse_move(p);
        self.held = true;
        // An open drop-down takes the click; a click elsewhere closes it and goes on.
        if let Some((id, zone)) = self.modal_zone() {
            if zone.contains(p) {
                if let Kind::ComboBox(c) = &mut self.widgets[id].kind
                    && p[1] as i32 - zone.y0 >= c.one_dy
                {
                    c.cur = c.light;
                    c.open = false;
                    self.modal = None;
                }
                return out;
            }
            if !self.widgets[id].rect.contains(p) {
                self.close_dropdown();
            }
        }
        let now = self.now;
        for i in 0..self.widgets.len() {
            if !(Self::hit(&self.widgets[i], self.local(i, p)) && self.widgets[i].clip.contains(p)) {
                continue;
            }
            if self.choose_param(i, &mut out) {
                return out;
            }
            if self.press_plain(i) {
                break;
            }
            let w = &mut self.widgets[i];
            let consumed = match &mut w.kind {
                Kind::ListBox(l) => {
                    if let Some(idx) = l.hovered {
                        l.cur = idx;
                    }
                    false
                }
                Kind::ScrollBar(bar) if bar.max > 0 && w.visible => {
                    let (x, y) = (w.rect.x0 as f32, w.rect.y0 as f32);
                    let (x1, y1) = ((w.rect.x1 - 1) as f32, (w.rect.y1 - 1) as f32);
                    let arrow = bar.arrow_h as f32;
                    let ty = (w.rect.y0 + bar.arrow_h + bar.pos * (bar.track - bar.thumb[1]) / bar.max) as f32;
                    let up = p[0] > x && p[0] < x1 && p[1] > y && p[1] < y + arrow;
                    let down = p[0] > x && p[0] < x1 && p[1] < y1 && p[1] > y1 - arrow;
                    let on_thumb = p[0] > x
                        && p[1] > ty
                        && p[0] < x + (bar.thumb[0] - 1) as f32
                        && p[1] < ty + (bar.thumb[1] - 1) as f32;
                    if on_thumb {
                        bar.drag = Some((p[1], bar.pos));
                    } else if up || down {
                        let dir = if up { -1 } else { 1 };
                        bar.pos = (bar.pos + dir * bar.step).clamp(0, bar.max);
                        bar.held = Some(dir);
                        bar.last_repeat = now;
                    } else {
                        let dir = if p[1] < ty { -1 } else { 1 };
                        bar.pos = (bar.pos + dir * bar.page).clamp(0, bar.max);
                    }
                    true
                }
                Kind::Slider(s) => {
                    let (tx, ty) = slider_thumb(w.x, w.y, s);
                    let (tx, ty) = (tx as f32, ty as f32);
                    let on_thumb = p[0] > tx
                        && p[1] > ty
                        && p[0] < tx + (s.thumb[0] - 1) as f32
                        && p[1] < ty + (s.thumb[1] - 1) as f32;
                    if on_thumb {
                        s.drag = Some((p[0], s.pos));
                    }
                    on_thumb
                }
                _ => false,
            };
            if consumed {
                break;
            }
        }
        self.sync_scrolls();
        out
    }

    pub fn release(&mut self) {
        self.held = false;
        for w in &mut self.widgets {
            match &mut w.kind {
                Kind::ScrollBar(bar) => {
                    bar.drag = None;
                    bar.held = None;
                }
                Kind::Slider(s) => s.drag = None,
                _ => {}
            }
        }
    }

    /// Mouse wheel over a list or text with a scroll bar scrolls it by one row per notch.
    /// The original widgets ignore the wheel; this is a convenience.
    pub fn wheel(&mut self, notches: f32) {
        let Some(p) = self.mouse else { return };
        let rows = self.wheel_rows(notches);
        let target = self.widgets.iter().find_map(|w| match &w.kind {
            Kind::ListBox(l) if w.rect.contains(p) => l.scroll,
            Kind::TextViewer(t) if w.rect.contains(p) => t.scroll,
            _ => None,
        });
        if let Some(sb) = target
            && let Kind::ScrollBar(bar) = &mut self.widgets[sb].kind
        {
            bar.pos = (bar.pos + rows * UNITS_PER_ROW).clamp(0, bar.max.max(0));
        } else if self.modal.is_none() {
            // Widgets a scroll bar moves (the random map's option rows): one step per notch
            // while the mouse is over one of them inside its clip window.
            let owner = self.widgets.iter().find_map(|w| {
                let sb = w.scroll_owner?;
                (w.visible && w.clip.contains(p) && w.rect.offset(0, self.owner_dy(w)).contains(p)).then_some(sb)
            });
            if let Some(sb) = owner
                && let Kind::ScrollBar(bar) = &mut self.widgets[sb].kind
            {
                bar.pos = (bar.pos + rows * bar.step.max(1)).clamp(0, bar.max.max(0));
            }
        }
        self.sync_scrolls();
    }

    /// The whole rows of `notches` and what earlier ones left over, positive downwards.
    fn wheel_rows(&mut self, notches: f32) -> i32 {
        if self.wheel_rest * notches > 0.0 {
            self.wheel_rest = 0.0; // the direction changed
        }
        self.wheel_rest -= notches;
        let rows = self.wheel_rest.trunc();
        self.wheel_rest -= rows;
        rows as i32
    }

    /// The first visible scroll bar (a page with one).
    fn page_bar(&mut self) -> Option<&mut ScrollBar> {
        self.widgets.iter_mut().filter(|w| w.visible).find_map(|w| match &mut w.kind {
            Kind::ScrollBar(bar) => Some(bar),
            _ => None,
        })
    }

    /// Takes over how far `old`, the same page before it was built again, was scrolled, and
    /// the mouse on it.
    pub fn continue_page(&mut self, mut old: Dialog) {
        (self.mouse, self.held, self.now) = (old.mouse, old.held, old.now);
        // A text sets its bar's range here.
        self.sync_scrolls();
        if let (Some(old), Some(bar)) = (old.page_bar(), self.page_bar()) {
            bar.pos = old.pos.clamp(0, bar.max.max(0));
            (bar.drag, bar.held, bar.last_repeat) = (old.drag, old.held, old.last_repeat);
        }
        self.sync_scrolls();
    }

    /// Mouse wheel over a page with one scroll bar (the side panels): moves the bar by a
    /// text row, or about two lines of a page, per notch, wherever the mouse is on the page.
    pub fn wheel_page(&mut self, notches: f32) {
        let rows = self.wheel_rows(notches);
        if let Some(bar) = self.page_bar() {
            bar.pos = (bar.pos + rows * UNITS_PER_ROW).clamp(0, bar.max.max(0));
        }
        self.sync_scrolls();
    }

    /// A key: focused widgets take it first, otherwise Enter and Escape choose [`OK`] and
    /// [`CANCEL`].
    pub fn key(&mut self, key: Key) -> Outcome {
        let mut out = Outcome::default();
        let mut scroll_to: Option<(WidgetId, i32)> = None;
        let mut handled = false;
        for w in &mut self.widgets {
            match &mut w.kind {
                // A focused, non-empty list swallows every key (0x4737c4).
                Kind::ListBox(l) if l.focus && !l.items.is_empty() => {
                    let delta = match key {
                        Key::Down => 1,
                        Key::Up => -1,
                        Key::PageDown => 3,
                        Key::PageUp => -3,
                        _ => return out,
                    };
                    l.cur = (l.cur as i32 + delta).clamp(0, l.items.len() as i32 - 1) as usize;
                    scroll_to = reveal(l);
                    handled = true;
                }
                Kind::InputBox(b) if b.focus => {
                    handled = true;
                    match key {
                        Key::Left => b.caret = b.caret.saturating_sub(1),
                        Key::Right => b.caret = (b.caret + 1).min(b.text.len()),
                        Key::Home => b.caret = 0,
                        Key::End => b.caret = b.text.len(),
                        Key::Backspace if b.caret > 0 => {
                            b.text.remove(b.caret - 1);
                            b.caret -= 1;
                        }
                        Key::Delete if b.caret < b.text.len() => {
                            b.text.remove(b.caret);
                        }
                        Key::Backspace | Key::Delete => {}
                        Key::Char(c) if c >= 0x20 => {
                            if b.text.len() + 1 < b.capacity {
                                b.text.insert(b.caret, c);
                                b.caret += 1;
                            }
                        }
                        _ => handled = false,
                    }
                }
                Kind::TextViewer(t) if t.focus => {
                    let page = t.page.saturating_sub(1) as i32;
                    let delta = match key {
                        Key::Up => -1,
                        Key::Down => 1,
                        Key::PageUp => -page,
                        Key::PageDown => page,
                        _ => 0,
                    };
                    if delta != 0 {
                        let max = (t.lines.len() as i32 - t.page as i32).max(0);
                        t.line = (t.line as i32 + delta).clamp(0, max) as usize;
                        scroll_to = t.scroll.map(|sb| (sb, t.line as i32));
                        handled = true;
                    }
                }
                _ => {}
            }
            if handled {
                break;
            }
        }
        if let Some((sb, row)) = scroll_to
            && let Kind::ScrollBar(bar) = &mut self.widgets[sb].kind
        {
            bar.pos = row * UNITS_PER_ROW;
        }
        if !handled {
            out.chosen = match key {
                Key::Enter => Some(OK),
                Key::Escape => Some(CANCEL),
                _ => None,
            };
        }
        out
    }

    /// Closes the open drop-down without choosing (a click elsewhere).
    fn close_dropdown(&mut self) {
        if let Some(id) = self.modal.take()
            && let Kind::ComboBox(c) = &mut self.widgets[id].kind
        {
            c.open = false;
        }
    }

    /// A click on a widget with a `param` reports it with the click sound; true if it had one.
    fn choose_param(&mut self, i: usize, out: &mut Outcome) -> bool {
        let Some(param) = self.widgets[i].param else { return false };
        let sound = if param == OK { self.ok_sound.unwrap_or(sound::CLICK) } else { sound::CLICK };
        out.sounds.push(sound.to_owned());
        out.chosen = Some(param);
        true
    }

    /// What a click does to a widget whatever the point: opens or closes a combo box, selects
    /// a radio button or toggles a check, focuses a text viewer or input box. False for the
    /// other kinds, whose click depends on the point (lists, scroll bars, sliders).
    fn press_plain(&mut self, i: usize) -> bool {
        match &mut self.widgets[i].kind {
            Kind::ComboBox(c) => {
                if !c.lines.is_empty() {
                    c.open = !c.open;
                    c.light = c.cur;
                    self.modal = c.open.then_some(i);
                }
            }
            Kind::TextViewer(t) => t.focus = true,
            Kind::Universal(u) => {
                let group = u.group;
                u.state = match (group, u.state) {
                    (Some(_), 0) => 1,
                    (Some(_), 1) => 2,
                    (Some(_), _) => 1,
                    (None, 0) => 1,
                    (None, _) => 0,
                };
                if let Some(g) = group {
                    for (j, other) in self.widgets.iter_mut().enumerate() {
                        if let Kind::Universal(o) = &mut other.kind
                            && j != i
                            && o.group == Some(g)
                        {
                            o.state = 0;
                        }
                    }
                }
            }
            Kind::InputBox(b) => b.focus = true,
            _ => return false,
        }
        true
    }

    /// Whether `intent` can be applied now, without applying it.
    pub fn check(&self, intent: &Intent) -> Result<(), Reject> {
        let id = match intent {
            Intent::Activate(id)
            | Intent::SelectRow(id, _)
            | Intent::SelectOption(id, _)
            | Intent::SetValue(id, _)
            | Intent::SetText(id, _) => *id,
        };
        let w = self.widgets.get(id).ok_or(Reject::NoWidget)?;
        if !w.enabled {
            return Err(Reject::Disabled);
        }
        if !w.visible || self.shown_rect(id).intersect(&w.clip).is_empty() {
            return Err(Reject::Hidden);
        }
        match (intent, &w.kind) {
            (Intent::Activate(_), kind) => {
                let plain =
                    matches!(kind, Kind::ComboBox(_) | Kind::TextViewer(_) | Kind::Universal(_) | Kind::InputBox(_));
                if w.param.is_none() && !plain {
                    return Err(Reject::Kind("a button, a combo box, an input box or a text viewer"));
                }
            }
            (Intent::SelectRow(_, row), Kind::ListBox(l)) if *row >= l.items.len() => return Err(Reject::Range),
            (Intent::SelectRow(..), Kind::ListBox(_)) => {}
            (Intent::SelectRow(..), _) => return Err(Reject::Kind("a list")),
            (Intent::SelectOption(_, option), Kind::ComboBox(c)) if *option >= c.lines.len() => {
                return Err(Reject::Range);
            }
            (Intent::SelectOption(..), Kind::ComboBox(_)) => {}
            (Intent::SelectOption(..), _) => return Err(Reject::Kind("a combo box")),
            (Intent::SetValue(_, v), Kind::Slider(s)) if !(0..=s.max).contains(v) => {
                return Err(Reject::Range);
            }
            (Intent::SetValue(..), Kind::Slider(_)) => {}
            (Intent::SetValue(..), _) => return Err(Reject::Kind("a slider")),
            (Intent::SetText(_, text), Kind::InputBox(b)) => {
                if text.len() >= b.capacity || text.iter().any(|&c| c < 0x20) {
                    return Err(Reject::Text);
                }
            }
            (Intent::SetText(..), _) => return Err(Reject::Kind("an input box")),
        }
        Ok(())
    }

    /// Applies an intent of the touch skin: the effect of the original input on the widget,
    /// or a [`Reject`] with nothing changed.
    pub fn apply(&mut self, intent: &Intent) -> Result<Outcome, Reject> {
        self.check(intent)?;
        let mut out = Outcome::default();
        match intent {
            Intent::Activate(id) => self.do_activate(*id, &mut out),
            Intent::SelectRow(id, row) => self.do_select_row(*id, *row, &mut out),
            Intent::SelectOption(id, option) => self.do_select_option(*id, *option, &mut out),
            Intent::SetValue(id, value) => {
                self.close_modal_unless(*id);
                if let Kind::Slider(s) = &mut self.widgets[*id].kind {
                    s.pos = *value;
                }
            }
            Intent::SetText(id, text) => {
                self.close_modal_unless(*id);
                if let Kind::InputBox(b) = &mut self.widgets[*id].kind {
                    b.focus = true;
                    b.set_text(text);
                }
            }
        }
        Ok(out)
    }

    /// A click on widget `id` (the press at its centre): a button, picture or text reports
    /// its `param`; a combo box opens or closes; a radio button or check changes state; an
    /// input box or text viewer takes the focus. An open drop-down elsewhere closes first.
    pub fn activate(&mut self, id: WidgetId) -> Result<Outcome, Reject> {
        self.apply(&Intent::Activate(id))
    }

    /// A click on row `row` (an index into all rows, shown or not) of list `id`; a row out of
    /// view scrolls into view as the keys do.
    pub fn select_row(&mut self, id: WidgetId, row: usize) -> Result<Outcome, Reject> {
        self.apply(&Intent::SelectRow(id, row))
    }

    /// Entry `option` of combo box `id`: opening it and clicking the row.
    pub fn select_option(&mut self, id: WidgetId, option: usize) -> Result<Outcome, Reject> {
        self.apply(&Intent::SelectOption(id, option))
    }

    /// Slider `id` dragged to `value` (`0..=max`).
    pub fn set_value(&mut self, id: WidgetId, value: i32) -> Result<Outcome, Reject> {
        self.apply(&Intent::SetValue(id, value))
    }

    /// Input box `id` focused and holding `text` (CP1252), as if it was typed into the empty
    /// box: printable characters, and at most `capacity - 1` of them.
    pub fn set_text(&mut self, id: WidgetId, text: &[u8]) -> Result<Outcome, Reject> {
        self.apply(&Intent::SetText(id, text.to_vec()))
    }

    fn do_activate(&mut self, id: WidgetId, out: &mut Outcome) {
        // The press on the open drop-down's own box takes its lit row and closes it.
        if self.modal == Some(id) {
            if let Kind::ComboBox(c) = &mut self.widgets[id].kind {
                c.cur = c.light;
            }
            self.close_dropdown();
            return;
        }
        self.close_modal_unless(id);
        if !self.choose_param(id, out) {
            self.press_plain(id);
        }
    }

    fn do_select_row(&mut self, id: WidgetId, row: usize, out: &mut Outcome) {
        self.close_modal_unless(id);
        if !self.choose_param(id, out)
            && let Kind::ListBox(l) = &mut self.widgets[id].kind
        {
            l.cur = row;
            if let Some((sb, first)) = reveal(l)
                && let Kind::ScrollBar(bar) = &mut self.widgets[sb].kind
            {
                bar.pos = first * UNITS_PER_ROW;
            }
        }
        self.sync_scrolls();
    }

    fn do_select_option(&mut self, id: WidgetId, option: usize, out: &mut Outcome) {
        self.close_modal_unless(id);
        if !self.choose_param(id, out)
            && let Kind::ComboBox(c) = &mut self.widgets[id].kind
        {
            c.cur = option;
            c.light = option;
            c.open = false;
            self.modal = None;
        }
    }

    /// An open drop-down other than `id` closes: the click lands elsewhere.
    fn close_modal_unless(&mut self, id: WidgetId) {
        if self.modal.is_some_and(|m| m != id) {
            self.close_dropdown();
        }
    }

    /// The hint of the hovered widget, if any (the last one wins).
    pub fn hint(&self) -> Option<&[u8]> {
        self.widgets.iter().rev().find(|w| w.hover && w.visible && w.hint.is_some()).and_then(|w| w.hint.as_deref())
    }

    pub fn draw(&self, lib: &Library, fonts: &Fonts, out: &mut Vec<Draw>) {
        for i in 0..self.widgets.len() {
            out.extend(self.widget_draws(lib, fonts, i));
        }
        out.extend(self.dropdown_draws());
    }

    /// What widget `index` draws, placed and clipped (nothing if it is hidden). [`Dialog::draw`]
    /// is these for all widgets, then [`Dialog::dropdown_draws`].
    pub fn widget_draws(&self, lib: &Library, fonts: &Fonts, index: usize) -> Vec<Draw> {
        let w = &self.widgets[index];
        let mut out = Vec::new();
        if !w.visible {
            return out;
        }
        self.draw_widget(lib, fonts, w, &mut out);
        let dy = self.owner_dy(w);
        for d in &mut out {
            d.y += dy;
            d.clip = d.clip.intersect(&w.clip);
        }
        out
    }

    /// The open combo box's drop-down, on top of everything (`OnDrawActive`).
    pub fn dropdown_draws(&self) -> Vec<Draw> {
        let mut out = Vec::new();
        if let Some(id) = self.modal {
            self.draw_drop_down(&self.widgets[id], &mut out);
        }
        out
    }

    fn draw_widget(&self, lib: &Library, fonts: &Fonts, w: &Widget, out: &mut Vec<Draw>) {
        match &w.kind {
            Kind::Area => {}
            Kind::Outline(rgba) => {
                let r = w.rect;
                for edge in [
                    Rect::new(r.x0, r.y0, r.width(), 1),
                    Rect::new(r.x0, r.y1 - 1, r.width(), 1),
                    Rect::new(r.x0, r.y0, 1, r.height()),
                    Rect::new(r.x1 - 1, r.y0, 1, r.height()),
                ] {
                    out.push(Draw::fill(*rgba, edge));
                }
            }
            Kind::Picture { path } => out.push(Draw::bitmap(path, w.x, w.y)),
            Kind::GpPicture { gp, frame } => out.push(Draw::frame(gp, *frame, w.x, w.y)),
            Kind::GpButton { gp, active, passive } => {
                out.push(Draw::frame(gp, if w.hover { *active } else { *passive }, w.x, w.y))
            }
            Kind::TextButton(b) => {
                let font = if !w.enabled {
                    b.disabled
                } else if w.hover {
                    b.active
                } else {
                    b.passive
                };
                let width = fonts.width(lib, font, &b.text);
                let left = if b.align == Align::Center { b.anchor - width / 2 } else { b.anchor };
                out.push(Draw::text(font, &b.text, left, w.y));
            }
            Kind::GpTextButton(b) => {
                let (x1, y1) = (w.rect.x1 - 1, w.rect.y1 - 1);
                let clip = Rect::inclusive(w.x, w.y, x1 + 1, y1 + 10);
                let ty = (w.y + y1) / 2 - fonts.height(lib, b.active) / 2 + b.font_dy;
                let lit = w.enabled && w.hover;
                if lit {
                    out.push(Draw::frame(&b.gp, b.sprite, w.x, w.y).clipped(clip));
                }
                let font = if lit { b.active } else { b.passive };
                let d = fonts.width(lib, font, &b.text) + w.x - x1;
                out.push(Draw::text(font, &b.text, w.x - (d >> 1), ty).clipped(clip));
            }
            Kind::ListBox(l) => {
                let ty = ((l.row_h - fonts.height(lib, l.active)) >> 1) + l.dy;
                for r in 0..l.rows {
                    let idx = l.first + r;
                    let Some(text) = l.items.get(idx) else { continue };
                    let ry = w.y + r as i32 * l.row_h;
                    let font = if idx == l.cur {
                        let frame = l.selected_base + (r % 3) as i32;
                        if frame >= 0 {
                            out.push(Draw::frame(&l.gp, frame as usize, w.x, ry));
                        }
                        l.active
                    } else {
                        l.passive
                    };
                    out.push(Draw::text(font, text, w.x + l.dx, ry + ty));
                }
            }
            Kind::ScrollBar(bar) => {
                if bar.max > 0 && w.enabled {
                    self.draw_scroll_bar(lib, w, bar, out);
                }
            }
            Kind::Slider(s) => {
                let (tx, ty) = slider_thumb(w.x, w.y, s);
                out.push(Draw::frame(&s.gp, s.frame, tx, ty));
            }
            Kind::ComboBox(c) => {
                let Some(line) = c.lines.get(c.cur) else { return };
                if w.enabled {
                    let frame = c.up + 1 - usize::from(w.hover || c.open);
                    combo_frame(c, frame, w.x, w.y, out);
                }
                let font = if c.open && w.enabled { c.active } else { c.passive };
                out.push(Draw::text(font, line, w.x + 24, w.y + c.one_dy));
            }
            Kind::TextViewer(t) => {
                for i in 0..t.page {
                    let Some(line) = t.lines.get(t.line + i) else { continue };
                    let yy = w.y + t.line_h * i as i32;
                    let text = &t.text[line.start..line.start + line.len];
                    let extra =
                        if line.spaces > 0 && line.justify { ((t.width - line.width) / line.spaces).min(5) } else { 0 };
                    // Word by word so that justified lines can widen their spaces.
                    let mut xx = 0;
                    for word in text.split_inclusive(|&c| c == b' ') {
                        let visible: Vec<u8> = word.iter().copied().filter(|&c| c != b'~' && c != b'\n').collect();
                        out.push(Draw::text(t.font, &visible, w.x + xx, yy));
                        xx += fonts.width(lib, t.font, &visible);
                        if word.last() == Some(&b' ') {
                            xx += extra;
                        }
                    }
                }
            }
            Kind::Universal(u) => {
                // Draw 0x46f9f1: middle pieces between the caps, then the caps, then the text.
                let (gp, width) = (&u.gp, u.width);
                let frames = &u.frames[usize::from(w.hover) * 3 + u.state.min(2)];
                let size = |f: usize| lib.frame_size(gp, f)[0];
                let (mut left, right) = (w.x + size(frames[0]), w.x + width - size(frames[4]));
                let clip = Rect::inclusive(left, 0, right, 767);
                let mut seed = (left * 7 + w.y * 17) as usize;
                let mut n = 0;
                while left < right && n < 1000 {
                    let f = frames[1 + (self.random(seed & 0x1fff).rem_euclid(3)) as usize];
                    out.push(Draw::frame(gp, f, left, w.y).clipped(clip));
                    left += size(f).max(1);
                    seed += 1;
                    n += 1;
                }
                let mid = (w.x + w.x + width - 1) / 2;
                out.push(Draw::frame(gp, frames[0], w.x, w.y).clipped(Rect::inclusive(0, 0, mid, 767)));
                out.push(Draw::frame(gp, frames[4], w.x + width - 1 - size(frames[4]), w.y).clipped(Rect::inclusive(
                    mid + 1,
                    0,
                    1023,
                    767,
                )));
                let pick = |selected: bool| if selected { u.selected } else { u.passive };
                let font = if u.active == u.passive {
                    pick(u.state > 0)
                } else if w.hover {
                    u.active
                } else {
                    pick(u.state > 0)
                };
                if let Some(font) = font {
                    let (x1, y1) = (w.rect.x1 - 1, w.rect.y1 - 1);
                    let ty = (w.y + y1 - fonts.height(lib, font)) / 2 - 1;
                    let tx = (w.x + x1 - fonts.width(lib, font, &u.text)) / 2;
                    out.push(Draw::text(font, &u.text, tx, ty));
                }
            }
            Kind::InputBox(b) => {
                let width = w.rect.width() - 1;
                let caret_x = fonts.width(lib, b.passive, &b.text[..b.caret.min(b.text.len())]);
                let scroll = (caret_x - width + 32).max(0);
                if b.focus {
                    out.push(Draw::text(b.active, &b.text, w.x + 8 - scroll, w.y + 4).clipped(w.rect));
                    if (self.now as i64 / 250) & 1 == 1 {
                        out.push(Draw::text(b.passive, b"|", w.x + caret_x + 8 - scroll, w.y + 4).clipped(w.rect));
                    }
                } else {
                    out.push(Draw::text(b.passive, &b.text, w.x + 8, w.y + 4).clipped(w.rect));
                }
            }
        }
    }

    /// `DrawVBar` 0x47feaf: track tiles between the arrows, the arrows, then the thumb.
    fn draw_scroll_bar(&self, lib: &Library, w: &Widget, bar: &ScrollBar, out: &mut Vec<Draw>) {
        let p = self.mouse.unwrap_or([-1.0, -1.0]);
        let (x, y) = (w.rect.x0 as f32, w.rect.y0 as f32);
        let (x1, y1) = ((w.rect.x1 - 1) as f32, (w.rect.y1 - 1) as f32);
        let arrow = bar.arrow_h as f32;
        let up = p[0] > x && p[0] < x1 && p[1] > y && p[1] < y + arrow;
        let down = p[0] > x && p[0] < x1 && p[1] < y1 && p[1] > y1 - arrow;
        let height = w.rect.height();
        let h2 = bar.arrow_h / 2;
        let mid = bar.base + 5;
        let mh = lib.frame_size(&bar.gp, mid)[1];
        let clip = Rect::inclusive(w.x - 64, w.y + h2, w.x + 64, w.y + height - 1 - h2);
        if mh > 0 {
            for i in 0..=height / mh {
                out.push(Draw::frame(&bar.gp, mid + (i % 3) as usize, w.x, w.y + i * mh + h2).clipped(clip));
            }
        }
        out.push(Draw::frame(&bar.gp, bar.base + usize::from(up), w.x, w.y));
        let bottom = bar.base + 2 + usize::from(down);
        out.push(Draw::frame(&bar.gp, bottom, w.x, w.y + height - lib.frame_size(&bar.gp, bottom)[1]));
        let ty = w.y + bar.arrow_h + bar.pos * (bar.track - bar.thumb[1]) / bar.max;
        out.push(Draw::frame(&bar.gp, bar.base + 4, w.x, ty));
    }

    /// `ComboBox::OnDrawActive` 0x4798ca: header, alternating row backgrounds, footer, the
    /// hovered row highlight and the texts.
    fn draw_drop_down(&self, w: &Widget, out: &mut Vec<Draw>) {
        let Kind::ComboBox(c) = &w.kind else { return };
        let variant = |i: usize| (self.random(i * 17) & 1) as usize;
        let (dx, dy) = drop_origin(w, c);
        let dy = dy + self.owner_dy(w);
        combo_frame(c, c.up + 2, dx, dy, out);
        let mut yy = dy + c.head_h;
        for i in 0..c.lines.len() {
            combo_frame(c, c.up + 5 + variant(i), dx, yy, out);
            yy += c.row_h;
        }
        combo_frame(c, c.up + 7, dx, yy, out);
        for (i, line) in c.lines.iter().enumerate() {
            let ry = dy + c.head_h + i as i32 * c.row_h;
            let font = if i == c.light {
                combo_frame(c, c.up + 3 + variant(i), dx, ry, out);
                c.active
            } else {
                c.passive
            };
            out.push(Draw::text(font, line, w.x + 25, ry + c.font_dy));
        }
    }
}

/// `RANDOM.LST`: the fixed pseudo-random table of the original.
pub const RANDOM_LST: &str = "RANDOM.LST";

/// A combo box frame at (`x`, `y`); with `DLX` its left half up to the middle column and
/// its right half shifted left by `DLX` (0x4787bd).
fn combo_frame(c: &ComboBox, frame: usize, x: i32, y: i32, out: &mut Vec<Draw>) {
    if c.dlx == 0 {
        out.push(Draw::frame(&c.gp, frame, x, y));
        return;
    }
    let mid = x + (c.width - 1) / 2;
    out.push(Draw::frame(&c.gp, frame, x, y).clipped(Rect::inclusive(0, 0, mid, 767)));
    out.push(Draw::frame(&c.gp, frame, x - c.dlx, y).clipped(Rect::inclusive(mid, 0, 1023, 767)));
}

/// Top-left of a combo box's drop-down: `Center` pixels right of the box, on its last row.
fn drop_origin(w: &Widget, c: &ComboBox) -> (i32, i32) {
    (w.x + c.drop_dx, w.rect.y1 - 1)
}

fn slider_thumb(x: i32, y: i32, s: &Slider) -> (i32, i32) {
    let max = s.max.max(1);
    if s.size[0] > s.size[1] {
        (x + s.pos * (s.size[0] - s.thumb[0]) / max + s.offset[0], y + s.offset[1])
    } else {
        (x + s.offset[0], y + s.offset[1] + s.pos * (s.size[1] - s.thumb[1]) / max)
    }
}

/// Why the touch skin's intent could not be applied; nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    /// The screen is not the top one, not built yet, busy, or has no dialog.
    Screen,
    NoWidget,
    Disabled,
    /// Not shown, or outside its clip window.
    Hidden,
    /// The widget is not the kind the intent needs.
    Kind(&'static str),
    /// A row, option or value out of range.
    Range,
    /// Text with a control character or too long for the box.
    Text,
}

impl std::fmt::Display for Reject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Screen => f.write_str("the screen is not the top one, not ready or busy"),
            Self::NoWidget => f.write_str("no such widget"),
            Self::Disabled => f.write_str("the widget is disabled"),
            Self::Hidden => f.write_str("the widget is not shown"),
            Self::Kind(want) => write!(f, "the widget is not {want}"),
            Self::Range => f.write_str("the row, option or value is out of range"),
            Self::Text => f.write_str("the text has a control character or does not fit"),
        }
    }
}

/// What the touch skin can do to a widget without a pixel ([`Dialog::apply`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Activate(WidgetId),
    SelectRow(WidgetId, usize),
    SelectOption(WidgetId, usize),
    SetValue(WidgetId, i32),
    SetText(WidgetId, Vec<u8>),
}

/// Scrolls a list so its current row shows; the scroll bar and its position in scroll units.
fn reveal(l: &mut ListBox) -> Option<(WidgetId, i32)> {
    if l.cur < l.first {
        l.first = l.cur;
    }
    if l.cur >= l.first + l.rows {
        l.first = l.cur + 1 - l.rows;
    }
    l.scroll.map(|sb| (sb, l.first as i32))
}

/// Splits text into lines narrower than `width` pixels (`TextViewer::GetNextLine` 0x476386).
///
/// Words are separated by spaces; a line ends at CR (the following LF is skipped) or
/// before a word that does not fit, which makes it justified. A word wider than a whole
/// line is broken. Empty lines are dropped, as in the original. `~` has no width.
fn wrap(text: &[u8], width: i32, char_width: impl Fn(u8) -> i32) -> Vec<Line> {
    let cw = |c: u8| if c == b'~' || c == b'\n' { 0 } else { char_width(c) };
    let n = text.len();
    let mut lines = Vec::new();
    let mut start = 0;
    while start < n {
        let (mut offs, mut lw, mut ns) = (start, 0, 0);
        let (line, next) = loop {
            if offs >= n {
                break (Line { start, len: n - start, width: lw, spaces: ns, justify: false }, n);
            }
            let mut i = offs;
            let mut wid = 0;
            while i < n && text[i] == b' ' {
                wid += cw(b' ');
                i += 1;
            }
            let spaces = (i - offs) as i32;
            while i < n && text[i] != b' ' && text[i] != b'\r' {
                wid += cw(text[i]);
                i += 1;
            }
            if lw + wid < width {
                if text.get(i) == Some(&b'\r') {
                    break (
                        Line { start, len: i - start, width: lw + wid, spaces: ns, justify: false },
                        (i + 2).min(n),
                    );
                }
                lw += wid;
                ns += spaces;
                offs = i;
                continue;
            }
            if offs == start {
                // A word wider than the line: break it.
                let (mut j, mut w) = (offs, 0);
                while j < i && w + cw(text[j]) < width {
                    w += cw(text[j]);
                    j += 1;
                }
                let j = j.max(offs + 1);
                break (Line { start, len: j - start, width: w, spaces: 0, justify: true }, j);
            }
            break (Line { start, len: offs - start, width: lw, spaces: ns, justify: true }, offs + spaces as usize);
        };
        let content = &text[line.start..line.start + line.len];
        if !content.iter().all(|&c| c == b'\n') {
            lines.push(line);
        }
        start = next.max(start + 1);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str, width: i32) -> Vec<String> {
        wrap(text.as_bytes(), width, |_| 10)
            .iter()
            .map(|l| String::from_utf8_lossy(&text.as_bytes()[l.start..l.start + l.len]).into_owned())
            .collect()
    }

    #[test]
    fn wraps_words_and_paragraphs() {
        assert_eq!(lines("aaa bbb ccc", 75), ["aaa bbb", "ccc"]);
        assert_eq!(lines("aaa\r\nbbb", 200), ["aaa", "bbb"]);
        assert_eq!(lines("aaa\r\n\r\nbbb", 200), ["aaa", "bbb"]);
        assert_eq!(lines("abcdefghij", 45), ["abcd", "efgh", "ij"]);
    }

    #[test]
    fn justification_flags() {
        let l = wrap(b"aa bb cc\r\ndd", 75, |_| 10);
        assert!(l[0].justify);
        assert_eq!(l[0].spaces, 1);
        assert!(!l[1].justify);
    }

    #[test]
    fn clicks_report_params_with_sound() {
        let mut d = Dialog::default();
        let a = d.add_area(Rect::new(10, 10, 10, 10));
        d.choose(a, 7);
        let out = d.press([12.0, 12.0]);
        assert_eq!(out.chosen, Some(7));
        assert_eq!(out.sounds, [sound::CLICK]);
        assert_eq!(d.press([30.0, 30.0]).chosen, None);
        assert_eq!(d.key(Key::Escape).chosen, Some(CANCEL));
    }

    #[test]
    fn clip_limits_hits() {
        let mut d = Dialog::default();
        d.set_clip(Some(Rect::new(0, 0, 15, 15)));
        let a = d.add_area(Rect::new(10, 10, 10, 10));
        d.choose(a, 1);
        assert_eq!(d.press([12.0, 12.0]).chosen, Some(1));
        assert_eq!(d.press([17.0, 17.0]).chosen, None);
    }

    #[test]
    fn rows_scrolled_into_the_clip_take_clicks() {
        let mut d = Dialog::default();
        let bar = d.add_scroll_bar(&lib(), 200, 0, 78, 100, 0, "A.GP", 0);
        d.set_clip(Some(Rect::new(0, 0, 100, 30)));
        // Below the clip until the bar scrolls 30 px.
        let a = d.add_area(Rect::new(10, 40, 10, 10));
        d.widgets[a].scroll_owner = Some(bar);
        d.choose(a, 1);
        d.set_clip(None);
        assert_eq!(d.press([12.0, 42.0]).chosen, None);
        if let Kind::ScrollBar(b) = &mut d.widgets[bar].kind {
            b.pos = 30;
        }
        assert_eq!(d.press([12.0, 12.0]).chosen, Some(1));
        assert_eq!(d.press([12.0, 42.0]).chosen, None);
        // The wheel over a scrolled row moves its bar by the bar's step.
        if let Kind::ScrollBar(b) = &mut d.widgets[bar].kind {
            b.step = 10;
        }
        d.mouse = Some([12.0, 12.0]);
        d.wheel(1.0);
        let pos = |d: &Dialog| match &d.widgets[bar].kind {
            Kind::ScrollBar(b) => b.pos,
            _ => unreachable!(),
        };
        assert_eq!(pos(&d), 20);
        // A touchpad's parts of a notch add up (the row now lies at 20..30).
        d.mouse = Some([12.0, 22.0]);
        for _ in 0..4 {
            d.wheel(-0.25);
        }
        assert_eq!(pos(&d), 30);
        // A page with one bar scrolls from anywhere on it, within its range.
        d.mouse = None;
        d.wheel_page(-1.0);
        assert_eq!(pos(&d), 62);
        d.wheel_page(-9.0);
        assert_eq!(pos(&d), 100);
        // Built again, the page stays where it was, as far as it still reaches.
        let mut again = Dialog::default();
        again.add_scroll_bar(&lib(), 200, 0, 78, 90, 0, "A.GP", 0);
        again.continue_page(d);
        assert_eq!(pos(&again), 90);
    }

    #[test]
    fn draw_is_the_widgets_draws_in_order() {
        let (lib, fonts) = (Library::new(&[]), Fonts::default());
        let mut d = Dialog::default();
        d.set_clip(Some(Rect::new(0, 0, 50, 50)));
        let a = d.add_outline(5, 5, 10, 10, [1, 2, 3, 255]);
        let hidden = d.add_outline(0, 0, 4, 4, [9; 4]);
        d.widgets[hidden].visible = false;
        d.set_clip(None);
        d.add_outline(20, 20, 6, 6, [4, 5, 6, 255]);
        let mut all = Vec::new();
        d.draw(&lib, &fonts, &mut all);
        let per: Vec<Vec<Draw>> = (0..d.widgets.len()).map(|i| d.widget_draws(&lib, &fonts, i)).collect();
        assert_eq!((per[a].len(), per[hidden].len(), per[2].len()), (4, 0, 4));
        assert_eq!(per[a][0].clip, Rect::new(0, 0, 50, 50));
        let joined: Vec<Draw> = per.into_iter().flatten().collect();
        assert_eq!(format!("{all:?}"), format!("{joined:?}"));
        assert!(d.dropdown_draws().is_empty());
    }

    // The touch skin's intents give the Outcome and the state the press-based path gives on
    // the same widget. Without game files every frame is 0 x 0, so the widgets get their
    // rectangles by hand.

    fn lib() -> Library {
        Library::new(&[])
    }

    fn font() -> FontId {
        FontId("fon18w")
    }

    /// The widget's state as the tests compare it.
    fn state(d: &Dialog) -> String {
        let mut out = format!("modal {:?}", d.modal);
        for w in &d.widgets {
            out += &match &w.kind {
                Kind::Universal(u) => format!(" U{}", u.state),
                Kind::InputBox(b) => format!(" I{:?}/{}/{}", b.text, b.caret, b.focus),
                Kind::TextViewer(t) => format!(" T{}", t.focus),
                Kind::ComboBox(c) => format!(" C{}/{}/{}", c.cur, c.open, c.light),
                Kind::ListBox(l) => format!(" L{}/{}", l.cur, l.first),
                Kind::ScrollBar(b) => format!(" B{}", b.pos),
                Kind::Slider(s) => format!(" S{}/{}", s.pos, s.drag.is_some()),
                _ => " .".to_owned(),
            };
        }
        out
    }

    fn centre(r: Rect) -> [f32; 2] {
        [(r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0]
    }

    /// Two radio buttons, a check, a plain button, an input box, a text viewer and a combo box.
    fn buttons() -> Dialog {
        let (lib, fonts) = (lib(), Fonts::default());
        let mut d = Dialog::default();
        let frames = [[0; 5]; 6];
        for (k, group) in [Some(1), Some(1), None].into_iter().enumerate() {
            let w = d.add_universal(&lib, 0, 30 * k as i32, 50, b"x", "A.GP", frames, [None; 3], group);
            d.widgets[w].rect = Rect::new(0, 30 * k as i32, 50, 20);
        }
        let ok = d.add_area(Rect::new(0, 100, 50, 20));
        d.choose(ok, OK);
        let input = d.add_input_box(0, 130, b"ab", 8, [50, 20], font(), font());
        d.widgets[input].rect = Rect::new(0, 130, 50, 20);
        let viewer = d.add_text_viewer(&lib, &fonts, 0, 160, [50, 20], b"text", font());
        d.widgets[viewer].rect = Rect::new(0, 160, 50, 20);
        let c = d.add_combo_box(&lib, 100, 0, "A.GP", 0, 0, font(), font());
        d.combo_mut(c).lines = vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec()];
        d.combo_mut(c).cur = 1;
        let combo = d.combo_mut(c);
        (combo.width, combo.row_h, combo.head_h) = (60, 20, 10);
        d.widgets[c].rect = Rect::new(100, 0, 60, 20);
        d
    }

    #[test]
    fn activate_is_a_press_on_the_widget() {
        let count = buttons().widgets.len();
        for id in 0..count {
            let (mut pressed, mut activated) = (buttons(), buttons());
            let by_press = pressed.press(centre(pressed.widgets[id].rect));
            let by_intent = activated.activate(id).unwrap();
            assert_eq!(by_press, by_intent, "widget {id}");
            assert_eq!(state(&pressed), state(&activated), "widget {id}");
        }
        // Again: the second press toggles a check, re-selects a radio button, closes the box.
        let (mut pressed, mut activated) = (buttons(), buttons());
        for id in [1, 1, 2, 2, 6, 6, 0] {
            pressed.press(centre(pressed.widgets[id].rect));
            activated.activate(id).unwrap();
            assert_eq!(state(&pressed), state(&activated), "widget {id}");
        }
        // The open drop-down closes when another widget is clicked, and the click goes on.
        let (mut pressed, mut activated) = (buttons(), buttons());
        pressed.press(centre(pressed.widgets[6].rect));
        activated.activate(6).unwrap();
        pressed.press([500.0, 500.0]);
        let ok = pressed.press(centre(pressed.widgets[3].rect));
        assert_eq!(ok.chosen, activated.activate(3).unwrap().chosen);
        assert_eq!(state(&pressed), state(&activated));
        assert_eq!(activated.modal, None);
    }

    #[test]
    fn activate_refuses_what_a_click_does_not_reach() {
        let mut d = buttons();
        assert_eq!(d.activate(99), Err(Reject::NoWidget));
        let bar = d.add_scroll_bar(&lib(), 0, 200, 50, 10, 0, "A.GP", 0);
        d.widgets[bar].rect = Rect::new(0, 200, 10, 50);
        assert!(matches!(d.activate(bar), Err(Reject::Kind(_))));
        let plain = d.add_area(Rect::new(0, 0, 5, 5));
        assert!(matches!(d.activate(plain), Err(Reject::Kind(_))));
        let before = state(&d);
        d.widgets[3].enabled = false;
        assert_eq!(d.activate(3), Err(Reject::Disabled));
        d.widgets[3].enabled = true;
        d.widgets[3].visible = false;
        assert_eq!(d.activate(3), Err(Reject::Hidden));
        d.widgets[3].visible = true;
        d.widgets[3].clip = Rect::new(0, 0, 10, 10);
        assert_eq!(d.activate(3), Err(Reject::Hidden));
        d.widgets[3].clip = Rect::ALL;
        assert_eq!(before, state(&d));
    }

    /// A list of 10 rows, 3 shown, with its scroll bar.
    fn list(param: Option<i32>) -> (Dialog, WidgetId) {
        let lib = lib();
        let mut d = Dialog::default();
        let bar = d.add_scroll_bar(&lib, 200, 0, 78, 100, 0, "A.GP", 0);
        d.widgets[bar].rect = Rect::new(200, 0, 10, 78);
        let l = d.add_list_box(&lib, 0, 0, 3, "A.GP", 0, 26, font(), font(), Some(bar));
        d.widgets[l].rect = Rect::new(0, 0, 100, 78);
        d.list_mut(l).focus = true;
        d.list_mut(l).items = (0..10).map(|i| vec![b'a' + i]).collect();
        if let Some(p) = param {
            d.choose(l, p);
        }
        d.sync_scrolls();
        (d, l)
    }

    #[test]
    fn select_row_is_a_press_on_the_row_and_scrolls_like_the_keys() {
        for row in 0..3 {
            let ((mut pressed, l), (mut selected, _)) = (list(None), list(None));
            let by_press = pressed.press([10.0, 26.0 * row as f32 + 13.0]);
            let by_intent = selected.select_row(l, row).unwrap();
            assert_eq!(by_press, by_intent);
            assert_eq!(state(&pressed), state(&selected), "row {row}");
        }
        // A row below the shown ones: the list scrolls to it, as the Down key does.
        let ((mut keyed, l), (mut selected, _)) = (list(None), list(None));
        for _ in 0..7 {
            keyed.key(Key::Down);
        }
        selected.select_row(l, 7).unwrap();
        assert_eq!(state(&keyed), state(&selected));
        assert_eq!(selected.list(l).first, 5);
        selected.select_row(l, 0).unwrap();
        assert_eq!((selected.list(l).cur, selected.list(l).first), (0, 0));
        // A list that reports a param reports it and keeps its row, as the press does.
        let ((mut pressed, l), (mut selected, _)) = (list(Some(4)), list(Some(4)));
        let by_press = pressed.press([10.0, 40.0]);
        assert_eq!(by_press, selected.select_row(l, 1).unwrap());
        assert_eq!(by_press.chosen, Some(4));
        assert_eq!(state(&pressed), state(&selected));
        let before = state(&selected);
        assert_eq!(selected.select_row(l, 10), Err(Reject::Range));
        assert!(matches!(selected.select_row(l + 5, 0), Err(Reject::NoWidget)));
        assert!(matches!(selected.select_row(0, 0), Err(Reject::Kind(_))));
        assert_eq!(before, state(&selected));
    }

    #[test]
    fn select_option_is_the_click_on_the_box_then_on_its_row() {
        for option in 0..3 {
            let (mut pressed, mut selected) = (buttons(), buttons());
            let mut by_press = pressed.press(centre(pressed.widgets[6].rect));
            let (_, _, row) = pressed.dropdown_rows()[option];
            let second = pressed.press(centre(row));
            by_press.sounds.extend(second.sounds);
            by_press.chosen = by_press.chosen.or(second.chosen);
            let by_intent = selected.select_option(6, option).unwrap();
            assert_eq!(by_press, by_intent);
            assert_eq!(state(&pressed), state(&selected), "option {option}");
        }
        // Open already: the same end state. Another box open: it closes.
        let (mut pressed, mut selected) = (buttons(), buttons());
        pressed.press(centre(pressed.widgets[6].rect));
        selected.activate(6).unwrap();
        let (_, _, row) = pressed.dropdown_rows()[2];
        pressed.press(centre(row));
        selected.select_option(6, 2).unwrap();
        assert_eq!(state(&pressed), state(&selected));
        assert_eq!(selected.select_option(6, 3), Err(Reject::Range));
        assert!(matches!(selected.select_option(3, 0), Err(Reject::Kind(_))));
    }

    #[test]
    fn set_value_is_the_drag_to_the_position() {
        let make = || {
            let mut d = Dialog::default();
            let s = d.add_slider(&lib(), 0, 0, 89, 0, "A.GP", 0, [100, 10]);
            let Kind::Slider(slider) = &mut d.widgets[s].kind else { unreachable!() };
            slider.thumb = [10, 10];
            slider.offset = [0, 0];
            (d, s)
        };
        for value in [0, 1, 40, 89] {
            let ((mut dragged, s), (mut set, _)) = (make(), make());
            let (tx, ty) = slider_thumb(0, 0, dragged.slider(s));
            dragged.press([tx as f32 + 3.0, ty as f32 + 3.0]);
            dragged.mouse_move([tx as f32 + 3.0 + value as f32, ty as f32 + 3.0]);
            dragged.release();
            let by_intent = set.set_value(s, value).unwrap();
            assert_eq!(by_intent, Outcome::default());
            assert_eq!(state(&dragged), state(&set), "value {value}");
            assert_eq!(set.slider(s).pos, value);
        }
        let (mut d, s) = make();
        assert_eq!(d.set_value(s, 90), Err(Reject::Range));
        assert_eq!(d.set_value(s, -1), Err(Reject::Range));
        assert!(matches!(d.set_value(s + 1, 0), Err(Reject::NoWidget)));
        assert_eq!(d.slider(s).pos, 0);
    }

    #[test]
    fn set_text_is_typing_into_the_emptied_box() {
        let (mut typed, mut set) = (buttons(), buttons());
        typed.press(centre(typed.widgets[4].rect));
        for key in [Key::End, Key::Backspace, Key::Backspace, Key::Char(b'H'), Key::Char(b'i'), Key::Char(0xe4)] {
            typed.key(key);
        }
        let by_intent = set.set_text(4, b"Hi\xe4").unwrap();
        assert_eq!(by_intent, Outcome::default());
        assert_eq!(state(&typed), state(&set));
        // The capacity is 8: seven characters fit, as typing them gives.
        set.set_text(4, b"1234567").unwrap();
        assert_eq!(set.input_box(4).text, b"1234567");
        let before = state(&set);
        assert_eq!(set.set_text(4, b"12345678"), Err(Reject::Text));
        assert_eq!(set.set_text(4, b"a\tb"), Err(Reject::Text));
        assert!(matches!(set.set_text(3, b"a"), Err(Reject::Kind(_))));
        assert_eq!(before, state(&set));
    }

    #[test]
    fn keys_name_widgets_and_stay_unique() {
        let mut d = buttons();
        d.set_key(3, "ok");
        assert_eq!(d.widgets[3].key.as_deref(), Some("ok"));
        assert_eq!(d.widgets[0].key, None);
    }
}

//! Shared widget state — port of the fields every one of the 547 C++
//! widget classes carries (`x1_/y1_/x2_/y2_`, `visible_`, `enabled_`,
//! `focused_`, `text_`, `style_name_`, `name_`, plus the `value_` /
//! `min_` / `max_` triple the 150 valued widgets share).
//!
//! The C++ classes store bounds as two corners; Rust stores one [`Rect`].
//! `pressed` / `hover` are the transient pointer state the C++ classes
//! keep as `pressed_` / `hover_` (or equivalent) members.

/// Pixel rectangle: top-left `(x, y)`, size `w` x `h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    /// Right edge (exclusive, as in C++ `x2_ = x + width`).
    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    /// Bottom edge (exclusive).
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    /// C++ `contains`: `visible && x >= x1 && x <= x2 && y >= y1 && y <= y2`.
    /// The C++ test is inclusive of the far edge; keep it inclusive here
    /// so hit-testing matches the originals.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
}

/// The state every widget carries, whatever its archetype.
#[derive(Debug, Clone)]
pub struct WidgetState {
    /// Bounds (C++ `x1_/y1_/x2_/y2_`).
    pub bounds: Rect,
    pub visible: bool,
    pub enabled: bool,
    pub focused: bool,
    /// Pointer button held down inside the widget (C++ `pressed_`).
    pub pressed: bool,
    /// Pointer currently over the widget (C++ `hover_`).
    pub hover: bool,
    /// Numeric value (sliders, gauges, spin buttons, progress bars).
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// Label / entry text (C++ `text_`).
    pub text: String,
    /// Style name ("" = the manager's active style).
    pub style_name: String,
    /// Widget name (C++ `name_`, e.g. "GtkButton").
    pub name: String,
}

impl WidgetState {
    pub fn new(name: &str, x: i32, y: i32, w: i32, h: i32) -> WidgetState {
        WidgetState {
            bounds: Rect::new(x, y, w, h),
            visible: true,
            enabled: true,
            focused: false,
            pressed: false,
            hover: false,
            value: 0.0,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            text: String::new(),
            style_name: String::new(),
            name: name.to_string(),
        }
    }

    pub fn width(&self) -> i32 {
        self.bounds.w
    }

    pub fn height(&self) -> i32 {
        self.bounds.h
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.visible && self.bounds.contains(x, y)
    }

    /// Clamp a value into `[min, max]` (C++ `std::max(min, std::min(max, v))`).
    /// A degenerate range (`max <= min`) pins the value to `min`: `f64::clamp`
    /// panics when min > max, and the Inspector lets the user cross the
    /// bounds (e.g. minimum 80 with maximum 0), which aborted the designer
    /// from inside a GTK callback. Pinning to `min` matches the C++ widgets
    /// (value == min -> fraction 0.0; see `RangeWidget::frac`).
    pub fn clamp_value(&self, v: f64) -> f64 {
        if self.max <= self.min {
            self.min
        } else {
            v.clamp(self.min, self.max)
        }
    }
}

/// Mouse buttons, by X number (C++ `button` in `on_button_press`).
pub mod button {
    pub const LEFT: u32 = 1;
    pub const MIDDLE: u32 = 2;
    pub const RIGHT: u32 = 3;
    pub const WHEEL_UP: u32 = 4;
    pub const WHEEL_DOWN: u32 = 5;
}

/// A key, as the C++ `on_key(KeySym key, const char* str)` receives it.
/// `Char` carries a printable character (the `str` argument); the named
/// variants are the `XK_*` keysyms the widgets switch on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Return,
    Escape,
    Tab,
    BackSpace,
    Delete,
    F2,
    Plus,
    Minus,
    Equal,
    Char(char),
    /// Any other keysym, by value.
    Other(u32),
}

impl Key {
    /// Map an X11 keysym (+ the printable char the XLookupString gave,
    /// if any) to a [`Key`]. Keysym values are the standard `XK_*` ones.
    pub fn from_keysym(keysym: u32, text: Option<char>) -> Key {
        match keysym {
            0xff51 => Key::Left,
            0xff53 => Key::Right,
            0xff52 => Key::Up,
            0xff54 => Key::Down,
            0xff50 => Key::Home,
            0xff57 => Key::End,
            0xff55 => Key::PageUp,
            0xff56 => Key::PageDown,
            0xff0d | 0xff8d => Key::Return,
            0xff1b => Key::Escape,
            0xff09 => Key::Tab,
            0xff08 => Key::BackSpace,
            0xffff => Key::Delete,
            0xffc1 => Key::F2,
            0x2b => Key::Plus,
            0x2d => Key::Minus,
            0x3d => Key::Equal,
            _ => match text {
                Some(c) if (32..127).contains(&(c as u32)) => Key::Char(c),
                _ => Key::Other(keysym),
            },
        }
    }

    /// The printable character, if this key types one.
    pub fn as_char(&self) -> Option<char> {
        match self {
            Key::Char(c) => Some(*c),
            _ => None,
        }
    }
}

//! Font metrics + font loading.
//!
//! The C++ core holds an `XFontStruct*` per style (`SStyle::font_`) and
//! reads `ascent` / `descent` from it for centred text. The Rust port
//! carries the same numbers in [`FontMetrics`]; a live X target fills them
//! in from the server (see [`crate::x11::X11Target::load_font`]).

/// Ascent / descent / per-character width of a font, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontMetrics {
    /// Pixels above the baseline.
    pub ascent: i32,
    /// Pixels below the baseline.
    pub descent: i32,
    /// Width of one character (used for the no-font fallback estimate).
    pub char_width: i32,
}

impl FontMetrics {
    /// The `fixed`-ish metrics used when a real font is unavailable.
    /// `char_width` 8 matches the C++ `text_width` fallback (`size * 8`).
    pub const FALLBACK: FontMetrics = FontMetrics {
        ascent: 11,
        descent: 3,
        char_width: 8,
    };

    /// Total line height in pixels.
    pub fn height(&self) -> i32 {
        self.ascent + self.descent
    }
}

/// Something that can resolve a font name to metrics, mirroring the C++
/// `XLoadQueryFont` attempts in `SStyle_Manager::add_style_ex` (requested
/// name first, then `fixed`, then `helvetica`).
pub trait FontSource {
    /// Return metrics for `name`, or `None` when the font cannot load.
    fn load_font(&mut self, name: &str) -> Option<FontMetrics>;
}

/// A font source that never loads anything (headless / pure-Rust use).
/// Styles keep their requested name and `None` metrics; text measurement
/// then uses the 8 px/char fallback, as in C++ when `font_` is null.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullFontSource;

impl FontSource for NullFontSource {
    fn load_font(&mut self, _name: &str) -> Option<FontMetrics> {
        None
    }
}

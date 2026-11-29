//! `SStyle` / `SStyle_Manager` — port of the `SStyle` struct and
//! `SStyle_Manager` class in `widgets/core/xframe_core.h`.
//!
//! Colours are `u32` `0xRRGGBB` pixels. In C++ they are X pixel values
//! allocated with `XAllocColor`; the pure-Rust manager packs the RGB
//! triple directly (see [`StyleManager::get_color_srgb`]). A live X target
//! can resolve colours through the server instead — see
//! [`crate::x11::X11Target::alloc_color`].

use crate::font::FontMetrics;

/// An RGB colour triple, as in C++ `Srgb { int r, g, b; }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Srgb {
    pub r: i32,
    pub g: i32,
    pub b: i32,
}

impl Srgb {
    pub const fn new(r: i32, g: i32, b: i32) -> Srgb {
        Srgb { r, g, b }
    }

    /// Pack into a `0xRRGGBB` pixel, clamping each channel to 0..=255.
    pub fn to_pixel(&self) -> u32 {
        let c = |v: i32| -> u32 { v.clamp(0, 255) as u32 };
        (c(self.r) << 16) | (c(self.g) << 8) | c(self.b)
    }
}

/// One named widget style — C++ `SStyle`.
///
/// `fill_color` / `outline_color` / `line_color` / `text_color` are pixel
/// values; `font_name` records the requested X font and `font_metrics` its
/// resolved metrics (`None` until a font source loads it).
#[derive(Debug, Clone)]
pub struct Style {
    pub fill_color: u32,
    pub outline_color: u32,
    pub line_color: u32,
    pub text_color: u32,
    pub radius: u32,
    pub line_width: u32,
    pub font_name: String,
    pub font_metrics: Option<FontMetrics>,
    pub style_name: String,
}

impl Default for Style {
    fn default() -> Style {
        Style {
            fill_color: 0,
            outline_color: 0,
            line_color: 0,
            text_color: 0,
            radius: 0,
            line_width: 1,
            font_name: String::new(),
            font_metrics: None,
            style_name: String::new(),
        }
    }
}

impl Style {
    /// Width of `text` in pixels: measured with the style's font metrics
    /// when present, else 8 px/char — the C++ fallback when `font_` is null.
    pub fn text_width(&self, text: &str) -> i32 {
        match self.font_metrics {
            Some(m) => text.chars().count() as i32 * m.char_width,
            None => text.chars().count() as i32 * 8,
        }
    }
}

/// Named-style table — C++ `SStyle_Manager`, minus the X connection.
///
/// The C++ manager holds `Display*` / `Window` / `GC` and allocates colours
/// and fonts against the server. The Rust manager is pure state; colour
/// allocation is the direct RGB pack and font loading is deferred to a
/// [`crate::font::FontSource`] / live target (see the crate docs).
#[derive(Debug, Default)]
pub struct StyleManager {
    styles: Vec<Style>,
    active_style: usize,
}

impl StyleManager {
    pub fn new() -> StyleManager {
        StyleManager::default()
    }

    /// C++ `add_style`: fill + outline colours, line colour = outline,
    /// text colour black. Returns 0 on success (the C++ `-1` font-failure
    /// path cannot happen in pure code — see the crate docs).
    pub fn add_style(
        &mut self,
        style_name: &str,
        fill_color: Srgb,
        outline_color: Srgb,
        radius: i32,
        line_width: i32,
        font_name: &str,
    ) -> i32 {
        self.add_style_ex(
            style_name,
            fill_color,
            outline_color,
            outline_color,
            Srgb::new(0, 0, 0),
            radius,
            line_width,
            font_name,
        )
    }

    /// C++ `add_style_ex`: full colour set. Returns 0 on success.
    #[allow(clippy::too_many_arguments)]
    pub fn add_style_ex(
        &mut self,
        style_name: &str,
        fill_color: Srgb,
        outline_color: Srgb,
        line_color: Srgb,
        text_color: Srgb,
        radius: i32,
        line_width: i32,
        font_name: &str,
    ) -> i32 {
        let mut style = Style {
            fill_color: self.get_color_srgb(fill_color),
            outline_color: self.get_color_srgb(outline_color),
            line_color: self.get_color_srgb(line_color),
            text_color: self.get_color_srgb(text_color),
            radius: radius.max(0) as u32,
            line_width: line_width.max(1) as u32,
            font_name: font_name.to_string(),
            font_metrics: None,
            style_name: style_name.to_string(),
        };
        // Mirror the C++ fallback intent: a named font that cannot be
        // resolved yet keeps `None` metrics (8 px/char measurement).
        let _ = &mut style;
        self.styles.push(style);
        0
    }

    /// Fill in font metrics for a style from a font source, trying the
    /// style's own font name first, then the C++ fallbacks `fixed` and
    /// `helvetica`. Returns `true` when some font resolved.
    pub fn resolve_font(
        &mut self,
        style_name: &str,
        source: &mut dyn crate::font::FontSource,
    ) -> bool {
        let Some(style) = self
            .styles
            .iter_mut()
            .find(|s| s.style_name == style_name)
        else {
            return false;
        };
        if style.font_metrics.is_some() {
            return true;
        }
        let mut tried = style.font_name.clone();
        if !tried.is_empty() {
            if let Some(m) = source.load_font(&tried) {
                style.font_metrics = Some(m);
                return true;
            }
        }
        for fallback in ["fixed", "helvetica"] {
            tried = fallback.to_string();
            if let Some(m) = source.load_font(&tried) {
                style.font_metrics = Some(m);
                return true;
            }
        }
        false
    }

    /// C++ `delete_style`: remove a style by name, keeping `active_style`
    /// in range. Returns 0 on success, -1 when not found.
    pub fn delete_style(&mut self, style_name: &str) -> i32 {
        let Some(pos) = self.styles.iter().position(|s| s.style_name == style_name) else {
            return -1;
        };
        self.styles.remove(pos);
        if !self.styles.is_empty() && self.active_style >= self.styles.len() {
            self.active_style = self.styles.len() - 1;
        }
        0
    }

    /// C++ `style_count`.
    pub fn style_count(&self) -> i32 {
        self.styles.len() as i32
    }

    /// C++ `get_color_Srgb`: allocate an RGB colour. Pure-Rust version
    /// packs `0xRRGGBB` directly (the C++ `XAllocColor` path needs a live
    /// display; see `X11Target::alloc_color`).
    pub fn get_color_srgb(&self, color: Srgb) -> u32 {
        color.to_pixel()
    }

    /// C++ `get_color_rgb(r, g, b)`.
    pub fn get_color_rgb(&self, r: u8, g: u8, b: u8) -> u32 {
        ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
    }

    /// C++ `set_active_style_byName`: returns the new active index, or -1.
    pub fn set_active_style_by_name(&mut self, style_name: &str) -> i32 {
        match self.styles.iter().position(|s| s.style_name == style_name) {
            Some(i) => {
                self.active_style = i;
                i as i32
            }
            None => -1,
        }
    }

    /// C++ `get_active_style_byName`: the named style, or the active style
    /// when the name is unknown.
    pub fn get_active_style_by_name(&mut self, style_name: &str) -> Style {
        match self.styles.iter().find(|s| s.style_name == style_name) {
            Some(s) => s.clone(),
            None => self.get_active_style(),
        }
    }

    /// C++ `get_active_style`: the active style, clamping the index into
    /// range; a default style when the table is empty.
    pub fn get_active_style(&mut self) -> Style {
        if self.styles.is_empty() {
            return Style::default();
        }
        if self.active_style >= self.styles.len() {
            self.active_style = 0;
        }
        self.styles[self.active_style].clone()
    }

    /// C++ `get_index_style`: the style at `index`, or the active style
    /// when out of range.
    pub fn get_index_style(&mut self, index: i32) -> Style {
        if index >= 0 && (index as usize) < self.styles.len() {
            self.styles[index as usize].clone()
        } else {
            self.get_active_style()
        }
    }

    /// C++ `resolve`: a widget's own named style when set, else the
    /// manager's active style.
    pub fn resolve(&mut self, style_name: &str) -> Style {
        if !style_name.is_empty() {
            self.get_active_style_by_name(style_name)
        } else {
            self.get_active_style()
        }
    }

    /// Read-only view of the table (iteration / inspection).
    pub fn styles(&self) -> &[Style] {
        &self.styles
    }

    /// Current active index.
    pub fn active_index(&self) -> usize {
        self.active_style
    }
}

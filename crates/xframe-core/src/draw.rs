//! Drawing primitives — port of the `namespace xf` helpers in
//! `widgets/core/xframe_core.h` (Part 4 construction).
//!
//! The C++ helpers take `Display*` / `Window` / `GC` and call Xlib
//! directly. The Rust helpers take a [`DrawTarget`] instead, so the same
//! geometry works on a [`crate::Canvas`] framebuffer and on a live X11
//! drawable. Arc angles are in 64ths of a degree, as in Xlib
//! (`90 * 64` = a quarter circle).

use crate::font::FontMetrics;
use crate::style::Style;

/// Anything that can be drawn into with X-like primitives.
///
/// Coordinates are pixels; `(0, 0)` is the top-left. `fill_*` / `draw_*`
/// calls are clipped by the implementation where applicable.
pub trait DrawTarget {
    /// Set the foreground (pen) colour, as a `0xRRGGBB` pixel.
    fn set_foreground(&mut self, pixel: u32);
    /// Set the line width for subsequent `draw_*` calls.
    fn set_line_width(&mut self, width: u32);
    /// Install a font for subsequent `draw_string` calls.
    fn set_font(&mut self, metrics: FontMetrics);
    /// Fill a rectangle (top-left `x, y`, size `w` x `h`).
    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32);
    /// Draw a rectangle outline.
    fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32);
    /// Fill an elliptical arc sector. `x, y, w, h` bound the ellipse;
    /// angles are in 64ths of a degree, 0 = 3 o'clock, positive
    /// counter-clockwise in X coordinates (y down, so visually clockwise).
    fn fill_arc(&mut self, x: i32, y: i32, w: i32, h: i32, angle1: i32, angle2: i32);
    /// Draw an elliptical arc outline.
    fn draw_arc(&mut self, x: i32, y: i32, w: i32, h: i32, angle1: i32, angle2: i32);
    /// Draw a line from `(x1, y1)` to `(x2, y2)`.
    fn draw_line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32);
    /// Draw text with its left edge at `(x, y)` (baseline `y`).
    fn draw_string(&mut self, x: i32, y: i32, text: &str);
    /// Width of `text` in the current font, or 8 px/char when no font is
    /// installed (the C++ fallback when `font_` is null).
    fn text_width(&self, text: &str) -> i32;
    /// Metrics of the currently installed font, if any.
    fn font_metrics(&self) -> Option<FontMetrics>;
    /// Install a bold font at `px` pixels (`proportional` selects a
    /// proportional face, else monospace) for subsequent `draw_string`
    /// calls, returning its metrics. Default: unsupported (returns
    /// `None`); live X targets override it. This is the sized-font
    /// plumbing for the Inst* proportions fix (audit Dec 2026): the
    /// single 13 px demo font cannot render 16-32 px labels.
    fn set_font_px(&mut self, px: i32, proportional: bool) -> Option<FontMetrics> {
        let _ = (px, proportional);
        None
    }
    /// Restore the font installed before the last `set_font_px` call
    /// (the demo's base font). Default: no-op.
    fn restore_font(&mut self) {}
    /// Width of `text` in the font currently installed by `set_font_px`
    /// (or the base font when none). Default: `text_width`.
    fn text_width_current(&self, text: &str) -> i32 {
        self.text_width(text)
    }
    /// Blit `w` x `h` `0xRRGGBB` pixels at `(x, y)` (row-major).
    /// Default: one 1x1 fill per pixel; live targets override it.
    /// (C++ `ico.h` `rgba_to_ximage` + `XPutImage`.)
    fn put_image(&mut self, x: i32, y: i32, w: i32, h: i32, pixels: &[u32]) {
        if w <= 0 || h <= 0 {
            return;
        }
        for (i, px) in pixels.iter().enumerate() {
            let i = i as i32;
            if i >= w * h {
                break;
            }
            self.set_foreground(*px);
            self.fill_rect(x + i % w, y + i / w, 1, 1);
        }
    }
}

/// C++ `xf::set_line_width`.
pub fn set_line_width(target: &mut (impl DrawTarget + ?Sized), line_width: i32) {
    target.set_line_width(line_width.max(1) as u32);
}

/// C++ `xf::fill_rounded_rect`: the Part 4 rounded body — Rectangle A +
/// Rectangle B + 4 fill arcs. Degenerate radii fall back to a plain fill.
pub fn fill_rounded_rect(
    target: &mut (impl DrawTarget + ?Sized),
    style: &Style,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
) {
    let r = style.radius as i32;
    let w = x2 - x1;
    let h = y2 - y1;
    target.set_foreground(style.fill_color);
    if r <= 0 || w <= 2 * r || h <= 2 * r {
        target.fill_rect(x1, y1, w, h);
        return;
    }
    // Rectangle A (middle band, full height).
    target.fill_rect(x1 + r, y1, w - 2 * r, h);
    // Rectangle B (middle band, full width).
    target.fill_rect(x1, y1 + r, w, h - 2 * r);
    // Arc C top-left, D top-right, E bottom-right, F bottom-left.
    target.fill_arc(x1, y1, 2 * r, 2 * r, 90 * 64, 90 * 64);
    target.fill_arc(x2 - 2 * r, y1, 2 * r, 2 * r, 0, 90 * 64);
    target.fill_arc(x2 - 2 * r, y2 - 2 * r, 2 * r, 2 * r, 270 * 64, 90 * 64);
    target.fill_arc(x1, y2 - 2 * r, 2 * r, 2 * r, 180 * 64, 90 * 64);
}

/// C++ `xf::draw_rounded_outline`: 4 line bars + 4 draw arcs, in
/// `line_color_`. A zero radius draws a plain rectangle.
pub fn draw_rounded_outline(
    target: &mut (impl DrawTarget + ?Sized),
    style: &Style,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
) {
    let r = style.radius as i32;
    target.set_foreground(style.line_color);
    set_line_width(&mut *target, style.line_width as i32);
    if r <= 0 {
        target.draw_rect(x1, y1, x2 - x1, y2 - y1);
        return;
    }
    // 4 line bars.
    target.draw_line(x1 + r, y1, x2 - r, y1);
    target.draw_line(x2, y1 + r, x2, y2 - r);
    target.draw_line(x1, y1 + r, x1, y2 - r);
    target.draw_line(x1 + r, y2, x2 - r, y2);
    // 4 arcs.
    target.draw_arc(x1, y1, 2 * r, 2 * r, 90 * 64, 90 * 64);
    target.draw_arc(x2 - 2 * r, y1, 2 * r, 2 * r, 0, 90 * 64);
    target.draw_arc(x2 - 2 * r, y2 - 2 * r, 2 * r, 2 * r, 270 * 64, 90 * 64);
    target.draw_arc(x1, y2 - 2 * r, 2 * r, 2 * r, 180 * 64, 90 * 64);
}

/// C++ `xf::draw_polished`: body + outline in one call.
pub fn draw_polished(
    target: &mut (impl DrawTarget + ?Sized),
    style: &Style,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
) {
    fill_rounded_rect(&mut *target, style, x1, y1, x2, y2);
    draw_rounded_outline(&mut *target, style, x1, y1, x2, y2);
}

/// C++ `xf::text_width`: measured width, or 8 px/char when the style has
/// no font metrics.
pub fn text_width(style: &Style, text: &str) -> i32 {
    style.text_width(text)
}

/// C++ `xf::draw_text_centered`: centred text via `XTextWidth` + font
/// ascent / descent. No-ops when the style has no font metrics or the
/// text is empty, exactly as in C++.
pub fn draw_text_centered(
    target: &mut (impl DrawTarget + ?Sized),
    style: &Style,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    text: &str,
) {
    let Some(metrics) = style.font_metrics else {
        return;
    };
    if text.is_empty() {
        return;
    }
    target.set_font(metrics);
    target.set_foreground(style.text_color);
    let tw = text_width(style, text);
    let text_x = x1 + ((x2 - x1) - tw) / 2;
    let text_y = y1 + ((y2 - y1) + metrics.ascent - metrics.descent) / 2;
    target.draw_string(text_x, text_y, text);
}

/// C++ `xf::draw_text_left`: left-aligned text, vertically centred.
pub fn draw_text_left(
    target: &mut (impl DrawTarget + ?Sized),
    style: &Style,
    x: i32,
    y1: i32,
    y2: i32,
    text: &str,
) {
    let Some(metrics) = style.font_metrics else {
        return;
    };
    if text.is_empty() {
        return;
    }
    target.set_font(metrics);
    target.set_foreground(style.text_color);
    let text_y = y1 + ((y2 - y1) + metrics.ascent - metrics.descent) / 2;
    target.draw_string(x, text_y, text);
}

/// C++ `xf::draw_text_at`: baseline text at an explicit position.
pub fn draw_text_at(
    target: &mut (impl DrawTarget + ?Sized),
    style: &Style,
    x: i32,
    baseline_y: i32,
    text: &str,
) {
    let Some(metrics) = style.font_metrics else {
        return;
    };
    if text.is_empty() {
        return;
    }
    target.set_font(metrics);
    target.set_foreground(style.text_color);
    target.draw_string(x, baseline_y, text);
}

/// Cap-height convention (audit Dec 2026): audit px numbers are cap
/// heights; a core font's pixel size is cap / 0.72 (measured: an 18 px
/// font renders ~13 px cap-height digits).
pub fn cap_px(cap: i32) -> i32 {
    (cap * 100 + 71) / 72
}

/// C++ `xf::draw_text_at` with a sized bold font: `cap` is the target
/// cap height in px, `proportional` selects the proportional face.
/// Falls back to the base-font `draw_text_at` when the target has no
/// sized-font support. Restores the base font afterwards, so a
/// following base-font draw still renders in the base font.
pub fn draw_text_at_cap(
    target: &mut (impl DrawTarget + ?Sized),
    style: &Style,
    x: i32,
    baseline_y: i32,
    text: &str,
    cap: i32,
    proportional: bool,
) {
    if text.is_empty() {
        return;
    }
    if target.set_font_px(cap_px(cap), proportional).is_some() {
        target.set_foreground(style.text_color);
        target.draw_string(x, baseline_y, text);
        target.restore_font();
    } else {
        draw_text_at(target, style, x, baseline_y, text);
    }
}

/// `draw_text_centered` with a sized bold font. Width is measured in
/// the sized font (exact extents), not the style's char-width estimate.
pub fn draw_text_centered_cap(
    target: &mut (impl DrawTarget + ?Sized),
    style: &Style,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    text: &str,
    cap: i32,
    proportional: bool,
) {
    if text.is_empty() {
        return;
    }
    if let Some(m) = target.set_font_px(cap_px(cap), proportional) {
        let tw = target.text_width_current(text);
        let text_x = x1 + ((x2 - x1) - tw) / 2;
        let text_y = y1 + ((y2 - y1) + m.ascent - m.descent) / 2;
        target.set_foreground(style.text_color);
        target.draw_string(text_x, text_y, text);
        target.restore_font();
    } else {
        draw_text_centered(target, style, x1, y1, x2, y2, text);
    }
}

/// Right-aligned sized text: `right_x` is the right edge, `baseline_y`
/// the baseline.
pub fn draw_text_right_cap(
    target: &mut (impl DrawTarget + ?Sized),
    style: &Style,
    right_x: i32,
    baseline_y: i32,
    text: &str,
    cap: i32,
    proportional: bool,
) {
    if text.is_empty() {
        return;
    }
    if target.set_font_px(cap_px(cap), proportional).is_some() {
        let tw = target.text_width_current(text);
        target.set_foreground(style.text_color);
        target.draw_string(right_x - tw, baseline_y, text);
        target.restore_font();
    } else {
        let tw = text_width(style, text);
        draw_text_at(target, style, right_x - tw, baseline_y, text);
    }
}

/// Width of `text` in a sized bold font (exact extents when the target
/// supports sized fonts).
pub fn text_width_cap(
    target: &mut (impl DrawTarget + ?Sized),
    text: &str,
    cap: i32,
    proportional: bool,
) -> i32 {
    if target.set_font_px(cap_px(cap), proportional).is_some() {
        let w = target.text_width_current(text);
        target.restore_font();
        w
    } else if proportional {
        text.chars().count() as i32 * cap_px(cap) / 2
    } else {
        text.chars().count() as i32 * cap_px(cap)
    }
}

/// C++ `xf::draw_checkmark`: two lines forming a tick, line width 2,
/// restored to 1 afterwards.
pub fn draw_checkmark(
    target: &mut (impl DrawTarget + ?Sized),
    color: u32,
    cx: i32,
    cy: i32,
    size: i32,
) {
    target.set_foreground(color);
    set_line_width(&mut *target, 2);
    let s = size / 2;
    target.draw_line(cx - s, cy, cx - s / 3, cy + s);
    target.draw_line(cx - s / 3, cy + s, cx + s, cy - s);
    set_line_width(&mut *target, 1);
}

/// C++ `xf::draw_triangle_down`: filled downward triangle, drawn as
/// `size` horizontal lines.
pub fn draw_triangle_down(
    target: &mut (impl DrawTarget + ?Sized),
    color: u32,
    cx: i32,
    cy: i32,
    size: i32,
) {
    target.set_foreground(color);
    for i in 0..size {
        target.draw_line(cx - (size - i), cy + i, cx + (size - i), cy + i);
    }
}

/// C++ `xf::draw_triangle_up`.
pub fn draw_triangle_up(
    target: &mut (impl DrawTarget + ?Sized),
    color: u32,
    cx: i32,
    cy: i32,
    size: i32,
) {
    target.set_foreground(color);
    for i in 0..size {
        target.draw_line(cx - (size - i), cy - i, cx + (size - i), cy - i);
    }
}

/// C++ `xf::draw_triangle_right`.
pub fn draw_triangle_right(
    target: &mut (impl DrawTarget + ?Sized),
    color: u32,
    cx: i32,
    cy: i32,
    size: i32,
) {
    target.set_foreground(color);
    for i in 0..size {
        target.draw_line(cx + i, cy - (size - i), cx + i, cy + (size - i));
    }
}

/// C++ `xf::draw_triangle_left` (mirror of `draw_triangle_right`).
pub fn draw_triangle_left(
    target: &mut (impl DrawTarget + ?Sized),
    color: u32,
    cx: i32,
    cy: i32,
    size: i32,
) {
    target.set_foreground(color);
    for i in 0..size {
        target.draw_line(cx - i, cy - (size - i), cx - i, cy + (size - i));
    }
}

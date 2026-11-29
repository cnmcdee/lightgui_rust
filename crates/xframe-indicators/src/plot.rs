//! `Indicator::draw` geometry — port of `fdi::Indicator::draw` in
//! `src/indicators.h`, minus cairo.
//!
//! The C++ method draws into a `cairo_t*` inside a `PlotArea`. The Rust
//! port computes the same pixel geometry and returns it as data:
//!
//! * [`line_points`] — one polyline per line (with the palette colour),
//!   with `NaN` gaps breaking the pen, exactly as the C++ stroke loop;
//! * [`bar_rects`] — one rectangle per finite value for `Style::Bars`;
//! * [`markers`] — one triangle per firing for `PlotKind::Markers`.
//!
//! The render test (`tests/indicator_render_test.cpp`) asserts palette
//! ink in the price pane and in the oscillator pane; the equivalent Rust
//! assertions live in `tests/indicator_tests.rs` and check that the
//! computed points land in those panes with the right palette colours.

use crate::{Bar, Def, Lines, PlotKind, Style};

/// The 14-colour line palette, as in C++ `fdi::kPalette`
/// (RGB triples, 0..1).
pub const PLOT_PALETTE: [[f64; 3]; 14] = [
    [0.13, 0.35, 0.85], // blue
    [0.95, 0.55, 0.10], // orange
    [0.55, 0.25, 0.80], // purple
    [0.00, 0.60, 0.60], // teal
    [0.85, 0.20, 0.55], // magenta
    [0.55, 0.35, 0.15], // brown
    [0.20, 0.65, 0.25], // green
    [0.80, 0.15, 0.15], // red
    [0.10, 0.55, 0.80], // steel blue
    [0.65, 0.65, 0.10], // olive
    [0.35, 0.35, 0.35], // grey
    [0.90, 0.70, 0.10], // gold
    [0.25, 0.25, 0.70], // indigo
    [0.60, 0.20, 0.20], // brick
];

pub const PALETTE_SIZE: usize = 14;

/// Palette colour for line `j` of the indicator with base colour `color`
/// (`kPalette[(color + j) % kPaletteSize]`).
pub fn line_color(color: i32, j: usize) -> [f64; 3] {
    PLOT_PALETTE[(color + j as i32).rem_euclid(PALETTE_SIZE as i32) as usize]
}

/// Area an indicator draws into, as in C++ `fdi::PlotArea` (minus the
/// cairo context). Covers bars `[begin, begin+count)` of the series;
/// `lo`/`hi` are the price scale for overlays and markers.
#[derive(Debug, Clone, Copy)]
pub struct PlotArea {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub begin: usize,
    pub count: usize,
    pub lo: f64,
    pub hi: f64,
}

impl PlotArea {
    pub fn new(x: f64, y: f64, w: f64, h: f64, begin: usize, count: usize, lo: f64, hi: f64) -> PlotArea {
        PlotArea { x, y, w, h, begin, count, lo, hi }
    }

    /// The C++ `X` lambda: centre x of bar `i`'s slot.
    pub fn x_at(&self, i: usize) -> f64 {
        self.x + (i as f64 - self.begin as f64 + 0.5) * (self.w / self.count as f64)
    }

    /// Whether the area can draw at all (the C++ early return).
    pub fn drawable(&self) -> bool {
        self.count > 0 && self.w >= 4.0 && self.h >= 4.0
    }

    /// End index, clamped to the series length (C++ `end`).
    pub fn end(&self, len: usize) -> usize {
        len.min(self.begin + self.count)
    }
}

/// One plotted line: its palette colour and its polyline points.
/// Consecutive points are joined; a `NaN` in the source series breaks
/// the line (the C++ code lifts the pen).
#[derive(Debug, Clone)]
pub struct LinePoints {
    pub color: [f64; 3],
    /// (x, y) pixel points, in bar order, skipping non-finite values.
    /// `breaks` holds the indices into `points` where a new segment
    /// starts (i.e. the previous value was non-finite).
    pub points: Vec<(f64, f64)>,
    pub breaks: Vec<usize>,
}

/// One bar-style rectangle: (x, y, width, height) in pixels.
#[derive(Debug, Clone, Copy)]
pub struct BarRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub color: [f64; 3],
}

/// One marker triangle: centre, tip y, half-width, and bull/bear sense.
#[derive(Debug, Clone, Copy)]
pub struct Marker {
    pub cx: f64,
    pub py: f64,
    pub half_width: f64,
    pub bull: bool,
    pub color: [f64; 3],
}

/// Resolve the y-scale for a `Pane` indicator: the min/max of its own
/// finite values in the window (C++ `Indicator::draw`, pane branch).
/// Returns `None` when nothing finite is in view.
fn pane_scale(lines: &Lines, area: &PlotArea, end: usize) -> Option<(f64, f64)> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for s in lines {
        for i in area.begin..end.min(s.len()) {
            if s[i].is_finite() {
                lo = lo.min(s[i]);
                hi = hi.max(s[i]);
            }
        }
    }
    if lo > hi {
        return None;
    }
    Some((lo, hi))
}

/// Line polylines for an indicator, mirroring the C++ stroke loop
/// (including the `Bars` style's zero-baseline rule for pane scaling).
/// Returns an empty vec when the area cannot draw or there is nothing
/// finite to draw.
pub fn line_points(def: &Def, lines: &Lines, area: &PlotArea, bars: &[Bar]) -> Vec<LinePoints> {
    let _ = bars;
    if !area.drawable() || lines.is_empty() {
        return Vec::new();
    }
    let end = area.end(bars.len());
    let (mut lo, mut hi) = (area.lo, area.hi);
    if def.kind == PlotKind::Pane {
        let Some((plo, phi)) = pane_scale(lines, area, end) else {
            return Vec::new();
        };
        lo = plo;
        hi = phi;
        if def.style == Style::Bars {
            lo = lo.min(0.0);
            hi = hi.max(0.0);
        }
        if hi - lo < 1e-12 {
            hi = lo + 1.0;
        }
    }
    let y_of = |v: f64| -> f64 { area.y + (hi - v) / (hi - lo) * area.h };
    let mut out = Vec::new();
    for (j, s) in lines.iter().enumerate() {
        let mut points = Vec::new();
        let mut breaks = Vec::new();
        let mut pen = false;
        for i in area.begin..end.min(s.len()) {
            if !s[i].is_finite() {
                pen = false;
                continue;
            }
            if !pen {
                breaks.push(points.len());
                pen = true;
            }
            points.push((area.x_at(i), y_of(s[i])));
        }
        out.push(LinePoints { color: line_color(def.color, j), points, breaks });
    }
    out
}

/// Bar rectangles for a `Style::Bars` indicator, mirroring the C++
/// rectangle loop.
pub fn bar_rects(def: &Def, lines: &Lines, area: &PlotArea, bars: &[Bar]) -> Vec<BarRect> {
    if !area.drawable() || lines.is_empty() {
        return Vec::new();
    }
    let end = area.end(bars.len());
    let (mut lo, mut hi) = (area.lo, area.hi);
    if def.kind == PlotKind::Pane {
        let Some((plo, phi)) = pane_scale(lines, area, end) else {
            return Vec::new();
        };
        lo = plo;
        hi = phi;
        if def.style == Style::Bars {
            lo = lo.min(0.0);
            hi = hi.max(0.0);
        }
        if hi - lo < 1e-12 {
            hi = lo + 1.0;
        }
    }
    let y_of = |v: f64| -> f64 { area.y + (hi - v) / (hi - lo) * area.h };
    let bw = (1.0f64).max(area.w / area.count as f64 * 0.7);
    let y0 = y_of(0.0);
    let mut out = Vec::new();
    for (j, s) in lines.iter().enumerate() {
        for i in area.begin..end.min(s.len()) {
            if !s[i].is_finite() {
                continue;
            }
            let y1 = y_of(s[i]);
            out.push(BarRect {
                x: area.x_at(i) - bw / 2.0,
                y: y0.min(y1),
                w: bw,
                h: (y1 - y0).abs().max(1.0),
                color: line_color(def.color, j),
            });
        }
    }
    out
}

/// Marker triangles for a `PlotKind::Markers` indicator, mirroring the
/// C++ triangle loop (bullish markers hang below the low, bearish above
/// the high, both clamped 8px inside the area).
pub fn markers(def: &Def, lines: &Lines, area: &PlotArea, bars: &[Bar]) -> Vec<Marker> {
    if !area.drawable() || lines.is_empty() {
        return Vec::new();
    }
    let end = area.end(bars.len());
    let m = &lines[0];
    let color = line_color(def.color, 0);
    let slot = area.w / area.count as f64;
    let hw = 3.0f64.max(slot * 0.35);
    let mut out = Vec::new();
    for i in area.begin..end {
        if i >= m.len() || !m[i].is_finite() || m[i] == 0.0 {
            continue;
        }
        let cx = area.x_at(i);
        let bull = m[i] > 0.0;
        let py = if bull {
            area.y + area.h - (bars[i].low - area.lo) / (area.hi - area.lo) * area.h + 8.0
        } else {
            area.y + (area.hi - bars[i].high) / (area.hi - area.lo) * area.h - 8.0
        };
        let py = py.clamp(area.y + 8.0, area.y + area.h - 8.0);
        out.push(Marker { cx, py, half_width: hw, bull, color });
    }
    out
}

/// Price scale (lo, hi) over a bar window, as the C++ test's
/// `draw_candles` computes it.
pub fn candle_scale(bars: &[Bar], begin: usize, count: usize) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for i in begin..(begin + count).min(bars.len()) {
        lo = lo.min(bars[i].low);
        hi = hi.max(bars[i].high);
    }
    if hi - lo < 1e-9 {
        hi = lo + 1.0;
    }
    (lo, hi)
}

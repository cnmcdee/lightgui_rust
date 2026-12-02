//! XGraph — port of `widgets/components/XGraph/XGraph.h` (1,277 lines).
//!
//! Multiple data series on one plot (line, OHLC bars, candlesticks),
//! value axis with nice 1/2/5 grid steps, index/time axis, legend, mouse
//! crosshair with a data readout, wheel zoom around the cursor, drag
//! panning — the same interaction model as the lightgui StockChart, in
//! raw X11 (here: through a [`DrawTarget`], so it renders into a
//! [`Canvas`] or a live X11 drawable).
//!
//! The view/plot geometry also backs [`crate::archetypes::ChartWidget`]
//! and [`crate::archetypes::IndicatorWidget`] (the Ind widgets share
//! the same plot numbers: axis 56 / header 20, plot offset 6).

use xframe_core::draw::{draw_text_at, draw_text_left};
use xframe_core::{DrawTarget, Srgb, StyleManager};

use crate::state::{button, Key, Rect, WidgetState};
use crate::widget::{resolve_style, Archetype, Widget};

/// One OHLC bar (C++ `XGraphBar`).
#[derive(Debug, Clone, Copy, Default)]
pub struct XGraphBar {
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
}

impl XGraphBar {
    pub fn new(open: f64, high: f64, low: f64, close: f64) -> XGraphBar {
        XGraphBar {
            open,
            high,
            low,
            close,
        }
    }
}

/// How a series is drawn (C++ `Series::kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesKind {
    Line = 0,
    OhlcBars = 1,
    Candlesticks = 2,
    /// Vertical bars from the zero line (volume). Values live in `line`,
    /// like `Line` — see `GraphSeries::bar_series`.
    Bars = 3,
}

/// One data series (C++ `XGraph::Series`).
#[derive(Debug, Clone)]
pub struct GraphSeries {
    pub name: String,
    pub color: Srgb,
    pub kind: SeriesKind,
    /// Kind 0 data.
    pub line: Vec<f64>,
    /// Kind 1 / 2 data.
    pub bars: Vec<XGraphBar>,
    pub up_color: Srgb,
    pub down_color: Srgb,
}

impl GraphSeries {
    pub fn line_series(name: &str, color: Srgb, values: Vec<f64>) -> GraphSeries {
        GraphSeries {
            name: name.to_string(),
            color,
            kind: SeriesKind::Line,
            line: values,
            bars: Vec::new(),
            up_color: Srgb::new(0, 150, 0),
            down_color: Srgb::new(200, 30, 30),
        }
    }

    pub fn ohlc_series(
        name: &str,
        color: Srgb,
        bars: Vec<XGraphBar>,
        candlesticks: bool,
    ) -> GraphSeries {
        GraphSeries {
            name: name.to_string(),
            color,
            kind: if candlesticks {
                SeriesKind::Candlesticks
            } else {
                SeriesKind::OhlcBars
            },
            line: Vec::new(),
            bars,
            up_color: Srgb::new(0, 150, 0),
            down_color: Srgb::new(200, 30, 30),
        }
    }

    /// Volume-style series: vertical bars from the zero line, values in
    /// `line` (see `SeriesKind::Bars`).
    pub fn bar_series(name: &str, color: Srgb, values: Vec<f64>) -> GraphSeries {
        GraphSeries {
            name: name.to_string(),
            color,
            kind: SeriesKind::Bars,
            line: values,
            bars: Vec::new(),
            up_color: Srgb::new(0, 150, 0),
            down_color: Srgb::new(200, 30, 30),
        }
    }

    pub fn len(&self) -> usize {
        match self.kind {
            SeriesKind::Line | SeriesKind::Bars => self.line.len(),
            _ => self.bars.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The shared view + plot geometry (C++ `view_first_` / `view_count_` /
/// `auto_y_` / `y_min_` / `y_max_` and the `plot_*` / `x_at` / `y_at`
/// helpers). `bounds` is the widget's bounds; the axis sizes are the
/// C++ constants (axis_w 56, axis_h 20).
#[derive(Debug, Clone)]
pub struct PlotView {
    pub bounds: Rect,
    pub first: f64,
    pub count: f64,
    pub auto_y: bool,
    pub y_min: f64,
    pub y_max: f64,
    pub axis_w: i32,
    pub axis_h: i32,
}

impl PlotView {
    pub fn new(bounds: Rect) -> PlotView {
        PlotView {
            bounds,
            first: 0.0,
            count: 0.0,
            auto_y: true,
            y_min: 0.0,
            y_max: 1.0,
            axis_w: 56,
            axis_h: 20,
        }
    }

    /// C++ `effective_count`: `view_count_` when it is in `(0, total]`,
    /// else the total.
    pub fn effective_count(&self, total: usize) -> f64 {
        let total = total as f64;
        if self.count <= 0.0 || self.count > total {
            total
        } else {
            self.count
        }
    }

    pub fn reset(&mut self, total: usize) {
        self.first = 0.0;
        self.count = total as f64;
    }

    /// C++ `zoom_at`: zoom `factor` around the fractional cursor `frac_x`
    /// (0..1 across the plot), clamped to at least 5 visible items.
    pub fn zoom_at(&mut self, total: usize, factor: f64, frac_x: f64) {
        let total = total as f64;
        if total <= 0.0 {
            return;
        }
        let count = self.effective_count(total as usize);
        let idx = self.first + frac_x * count;
        let nc = 5.0f64.max(total.min(count * factor));
        self.first = 0.0f64.max((total - nc).min(idx - frac_x * nc));
        self.count = nc;
    }

    /// C++ `y_range`: the value range of the visible window (auto), or
    /// the fixed `[y_min, y_max]` when `auto_y` is off. Padded 6%.
    pub fn y_range(&self, series: &[GraphSeries]) -> (f64, f64) {
        if !self.auto_y {
            return (self.y_min, self.y_max);
        }
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let total = series.iter().map(|s| s.len()).max().unwrap_or(0);
        let i0 = self.first.floor() as i32;
        let i1 = (self.first + self.effective_count(total)).ceil() as i32;
        for s in series {
            match s.kind {
                SeriesKind::Line | SeriesKind::Bars => {
                    for i in i0..i1 {
                        if i < 0 || i as usize >= s.line.len() {
                            continue;
                        }
                        let v = s.line[i as usize];
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                }
                _ => {
                    for i in i0..i1 {
                        if i < 0 || i as usize >= s.bars.len() {
                            continue;
                        }
                        let b = s.bars[i as usize];
                        lo = lo.min(b.low);
                        hi = hi.max(b.high);
                    }
                }
            }
        }
        if lo > hi {
            return (0.0, 1.0);
        }
        // Bars series draw from the zero line, so the range must contain
        // zero or the bars overflow the plot area below the axis.
        if series.iter().any(|s| s.kind == SeriesKind::Bars) {
            lo = lo.min(0.0);
            hi = hi.max(0.0);
        }
        let pad = (hi - lo) * 0.06 + 1e-9;
        (lo - pad, hi + pad)
    }

    pub fn plot_x(&self) -> i32 {
        self.bounds.x + self.axis_w
    }
    pub fn plot_y(&self) -> i32 {
        self.bounds.y + 6
    }
    pub fn plot_w(&self) -> i32 {
        self.bounds.w - self.axis_w - 8
    }
    pub fn plot_h(&self) -> i32 {
        self.bounds.h - self.axis_h - 12
    }
    /// Width of one item's slot.
    pub fn item_w(&self, total: usize) -> f64 {
        let c = self.effective_count(total);
        if c > 0.0 {
            self.plot_w() as f64 / c
        } else {
            self.plot_w() as f64
        }
    }
    pub fn x_at(&self, index: f64, total: usize) -> i32 {
        self.plot_x() + ((index - self.first) * self.item_w(total)) as i32
    }
    pub fn x_center(&self, i: i32, total: usize) -> i32 {
        self.plot_x() + ((i as f64 - self.first + 0.5) * self.item_w(total)) as i32
    }
    pub fn y_at(&self, v: f64, lo: f64, hi: f64) -> i32 {
        self.plot_y() + ((hi - v) / (hi - lo) * self.plot_h() as f64) as i32
    }
    pub fn value_at_y(&self, y: i32, lo: f64, hi: f64) -> f64 {
        hi - (y - self.plot_y()) as f64 / self.plot_h() as f64 * (hi - lo)
    }

    /// C++ `nice_step`: a 1/2/5/10 grid step for `range` with `target` lines.
    pub fn nice_step(range: f64, target: i32) -> f64 {
        let raw = range / target as f64;
        let mag = 10f64.powf(raw.log10().floor());
        let norm = raw / mag;
        let step = if norm < 1.5 {
            1.0
        } else if norm < 3.5 {
            2.0
        } else if norm < 7.5 {
            5.0
        } else {
            10.0
        };
        step * mag
    }

    /// C++ `fmt`: fixed 2 decimals, trailing zeros (and a trailing dot) stripped.
    pub fn fmt(v: f64) -> String {
        let s = format!("{v:.2}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s.is_empty() || s == "-" {
            "0".to_string()
        } else {
            s.to_string()
        }
    }
}

/// XGraph itself.
pub struct XGraph {
    pub state: WidgetState,
    /// The chart kind tag (registry `kind`; `"XGraph"` for the widget itself).
    pub kind: String,
    pub series: Vec<GraphSeries>,
    pub x_labels: Vec<String>,
    /// Grid-line colour (was hardcoded 0xe1e1e1 in `draw`).
    pub grid_color: Srgb,
    /// Y-axis label colour (C++ `set_axis_color`).
    pub axis_color: Srgb,
    /// Line-series colour / width (C++ `set_line_color` / `set_line_width`).
    pub line_color: Srgb,
    pub line_width: i32,
    /// Candle / OHLC up-down colours (C++ `set_up_color` / `set_down_color`).
    pub up_color: Srgb,
    pub down_color: Srgb,
    /// Candle-body colours (C++ `set_candle_up_color` / `set_candle_down_color`).
    pub candle_up_color: Srgb,
    pub candle_down_color: Srgb,
    /// Annotation overlay text colour (C++ `set_annotation_color` /
    /// `set_text_color`); stored — the Rust chart draws no overlays yet.
    pub annotation_color: Srgb,
    pub text_color: Srgb,
    pub view: PlotView,
    pub dragging: bool,
    pub drag_start_x: i32,
    pub drag_start_first: f64,
    pub cross_valid: bool,
    pub cross_x: i32,
    pub cross_y: i32,
    pub on_view_change: Option<Box<dyn FnMut(f64, f64)>>,
}

impl XGraph {
    pub fn new(name: &str, x: i32, y: i32, w: i32, h: i32) -> XGraph {
        XGraph::new_widget(name, "XGraph", x, y, w, h)
    }

    /// Factory signature (name, kind, bounds), as the registry calls it.
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> XGraph {
        let mut state = WidgetState::new(name, x, y, w, h);
        state.text = "Graph".to_string();
        // Phase 4 colours: per-kind table defaults (see props.rs).
        // (axis, line, line_width, up, down, candle_up, candle_down,
        //  annotation, text)
        let phase4 = match kind {
            "AccumulationDistribution" => (Srgb::new(150, 150, 150), Srgb::new(0, 150, 0), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "AreaChart" => (Srgb::new(150, 150, 150), Srgb::new(0, 100, 200), 2, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "Arrow" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 3, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "BaselineChart" => (Srgb::new(150, 150, 150), Srgb::new(0, 100, 200), 2, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "Brush" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 4, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "CandlestickChart" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "CorrelationView" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "Ellipse" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 2, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "FibExtension" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "FibRetracement" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "HeikinAshi" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "HollowCandles" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "HorizontalLine" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 2, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "IndexedComparison" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "LineChart" => (Srgb::new(150, 150, 150), Srgb::new(0, 100, 200), 2, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "MeasureTool" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 2, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "MoneyFlowChart" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "MultiSymbolChart" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "OBVChart" => (Srgb::new(150, 150, 150), Srgb::new(0, 100, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "OHLCBarChart" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "OverlayChart" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "ParallelChannel" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 2, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "Pitchfork" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 2, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "PriceLabel" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "RatioChart" => (Srgb::new(150, 150, 150), Srgb::new(120, 60, 180), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "Rectangle" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 2, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "RelativePerformance" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "Renko" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "SectorComparison" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "SpreadChart" => (Srgb::new(150, 150, 150), Srgb::new(0, 100, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "TextAnnotation" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "Trendline" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 2, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "VWAP" => (Srgb::new(150, 150, 150), Srgb::new(0, 100, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "VerticalLine" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 2, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "VolumeBars" => (Srgb::new(150, 150, 150), Srgb::new(0, 100, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "VolumeCandles" => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            "VolumeProfile" => (Srgb::new(150, 150, 150), Srgb::new(0, 100, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
            _ => (Srgb::new(150, 150, 150), Srgb::new(0, 120, 200), 1, Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), Srgb::new(120, 190, 120), Srgb::new(200, 120, 120), Srgb::new(160, 90, 0), Srgb::new(20, 20, 20)),
        };
        XGraph {
            view: PlotView::new(state.bounds),
            state,
            kind: kind.to_string(),
            series: Vec::new(),
            x_labels: Vec::new(),
            grid_color: Srgb::new(225, 225, 225),
            axis_color: phase4.0,
            line_color: phase4.1,
            line_width: phase4.2,
            up_color: phase4.3,
            down_color: phase4.4,
            candle_up_color: phase4.5,
            candle_down_color: phase4.6,
            annotation_color: phase4.7,
            text_color: phase4.8,
            dragging: false,
            drag_start_x: 0,
            drag_start_first: 0.0,
            cross_valid: false,
            cross_x: 0,
            cross_y: 0,
            on_view_change: None,
        }
    }

    fn fire_view_change(&mut self) {
        let total = self.item_count();
        let first = self.view.first;
        let count = self.view.effective_count(total);
        if let Some(cb) = self.on_view_change.as_mut() {
            cb(first, count);
        }
    }

    pub fn item_count(&self) -> usize {
        self.series.iter().map(|s| s.len()).max().unwrap_or(0)
    }

    pub fn series_count(&self) -> usize {
        self.series.len()
    }

    pub fn clear_series(&mut self) {
        self.series.clear();
        self.view.reset(0);
    }

    /// Drop every series AND every x label, and reset the view.
    /// (`clear_series` drops the series but keeps the labels.)
    pub fn clear_data(&mut self) {
        self.series.clear();
        self.x_labels.clear();
        self.view.reset(0);
    }

    pub fn add_line_series(&mut self, name: &str, color: Srgb, values: Vec<f64>) {
        self.series.push(GraphSeries::line_series(name, color, values));
    }

    pub fn add_ohlc_series(
        &mut self,
        name: &str,
        color: Srgb,
        bars: Vec<XGraphBar>,
        candlesticks: bool,
    ) {
        self.series
            .push(GraphSeries::ohlc_series(name, color, bars, candlesticks));
    }

    // ------------------------------------------------------------ CSV loading
    //
    // Every loader parses with `crate::csv::parse_ohlcv_csv` (format:
    // `date,open,high,low,close[,volume]`, header row optional) and
    // returns the number of CSV rows loaded. The `load_*` loaders replace
    // all plotted data (clear-then-add); `add_ohlc_csv` appends a second
    // series (two-symbol compare). A parse error leaves the chart
    // untouched: the rows are parsed before anything is cleared.

    fn push_ohlcv(&mut self, name: &str, rows: &[crate::csv::OhlcvRow], candlesticks: bool) {
        let bars: Vec<XGraphBar> = rows
            .iter()
            .map(|r| XGraphBar::new(r.open, r.high, r.low, r.close))
            .collect();
        self.add_ohlc_series(name, self.line_color, bars, candlesticks);
        self.x_labels.extend(rows.iter().map(|r| r.date.clone()));
        self.view.reset(self.item_count());
    }

    fn replace_line(&mut self, name: &str, values: Vec<f64>, labels: Vec<String>) {
        self.clear_data();
        self.add_line_series(name, self.line_color, values);
        self.x_labels = labels;
        self.view.reset(self.item_count());
    }

    fn labels_of(rows: &[crate::csv::OhlcvRow]) -> Vec<String> {
        rows.iter().map(|r| r.date.clone()).collect()
    }

    /// Replace the chart with one OHLC series from CSV text
    /// (`candlesticks`: candles vs plain OHLC bars).
    pub fn load_ohlcv_csv(
        &mut self,
        name: &str,
        text: &str,
        candlesticks: bool,
    ) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        self.clear_data();
        self.push_ohlcv(name, &rows, candlesticks);
        Ok(rows.len())
    }

    /// Append an OHLC series from CSV text without clearing the ones
    /// already plotted (two-symbol compare: load the first symbol with
    /// `load_ohlcv_csv`, the second with this, then `add_ratio_line` /
    /// `add_spread_line`).
    pub fn add_ohlc_csv(
        &mut self,
        name: &str,
        text: &str,
        candlesticks: bool,
    ) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        self.push_ohlcv(name, &rows, candlesticks);
        Ok(rows.len())
    }

    /// Replace the chart with one line series of close prices.
    pub fn load_close_line_csv(&mut self, name: &str, text: &str) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let values = crate::csv::closes(&rows);
        let labels = Self::labels_of(&rows);
        let n = rows.len();
        self.replace_line(name, values, labels);
        Ok(n)
    }

    /// Replace the chart with close prices indexed to 100 at the first
    /// bar (IndexedComparison / RelativePerformance / SectorComparison).
    /// Errors when the first close is 0.
    pub fn load_indexed_close_csv(&mut self, name: &str, text: &str) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let first = rows[0].close;
        if first == 0.0 {
            return Err("first close is 0, cannot index to 100".to_string());
        }
        let values: Vec<f64> = crate::csv::closes(&rows)
            .iter()
            .map(|c| c / first * 100.0)
            .collect();
        let labels = Self::labels_of(&rows);
        let n = rows.len();
        self.replace_line(name, values, labels);
        Ok(n)
    }

    /// Replace the chart with one volume series (vertical bars from zero).
    pub fn load_volume_csv(&mut self, name: &str, text: &str) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let values = crate::csv::volumes(&rows);
        let labels = Self::labels_of(&rows);
        let n = rows.len();
        self.clear_data();
        self.series
            .push(GraphSeries::bar_series(name, self.line_color, values));
        self.x_labels = labels;
        self.view.reset(self.item_count());
        Ok(n)
    }

    /// Replace the chart with volume candles: each bar's open is the
    /// previous bar's volume, close the bar's own volume (up when volume
    /// grew, down when it shrank).
    pub fn load_volume_candles_csv(&mut self, name: &str, text: &str) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let vols = crate::csv::volumes(&rows);
        let mut bars = Vec::with_capacity(vols.len());
        for (i, &v) in vols.iter().enumerate() {
            let o = if i == 0 { v } else { vols[i - 1] };
            bars.push(XGraphBar::new(o, o.max(v), o.min(v), v));
        }
        let labels = Self::labels_of(&rows);
        let n = rows.len();
        self.clear_data();
        self.add_ohlc_series(name, self.line_color, bars, true);
        self.x_labels = labels;
        self.view.reset(self.item_count());
        Ok(n)
    }

    /// Replace the chart with the price candles plus the VWAP line
    /// (two series: the candles named `name`, the line named `"VWAP"`).
    pub fn load_vwap_csv(&mut self, name: &str, text: &str) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let vwap = crate::csv::vwap_line(&rows);
        let n = rows.len();
        self.clear_data();
        self.push_ohlcv(name, &rows, true);
        self.add_line_series("VWAP", self.line_color, vwap);
        self.view.reset(self.item_count());
        Ok(n)
    }

    /// Replace the chart with the On-Balance Volume line.
    pub fn load_obv_csv(&mut self, name: &str, text: &str) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let values = crate::csv::obv_line(&rows);
        let labels = Self::labels_of(&rows);
        let n = rows.len();
        self.replace_line(name, values, labels);
        Ok(n)
    }

    /// Replace the chart with the Accumulation/Distribution line.
    pub fn load_accum_dist_csv(&mut self, name: &str, text: &str) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let values = crate::csv::accum_dist_line(&rows);
        let labels = Self::labels_of(&rows);
        let n = rows.len();
        self.replace_line(name, values, labels);
        Ok(n)
    }

    /// Replace the chart with the per-bar money-flow line.
    pub fn load_money_flow_csv(&mut self, name: &str, text: &str) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let values = crate::csv::money_flow_line(&rows);
        let labels = Self::labels_of(&rows);
        let n = rows.len();
        self.replace_line(name, values, labels);
        Ok(n)
    }

    /// Replace the chart with Heikin-Ashi candles computed from the rows.
    pub fn load_heikin_ashi_csv(&mut self, name: &str, text: &str) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let bars = crate::csv::heikin_ashi_bars(&rows);
        let labels = Self::labels_of(&rows);
        let n = rows.len();
        self.clear_data();
        self.add_ohlc_series(name, self.line_color, bars, true);
        self.x_labels = labels;
        self.view.reset(self.item_count());
        Ok(n)
    }

    /// Replace the chart with fixed-brick Renko candles computed from the
    /// closes. `brick`: the brick size in price units; `None` picks 1%
    /// of the first close (at least 0.01).
    pub fn load_renko_csv(
        &mut self,
        name: &str,
        text: &str,
        brick: Option<f64>,
    ) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let brick = match brick {
            Some(b) if b > 0.0 && b.is_finite() => b,
            Some(_) => return Err("renko brick size must be a positive finite number".to_string()),
            None => (rows[0].close * 0.01).max(0.01),
        };
        let bars = crate::csv::renko_bars(&rows, brick);
        let labels = Self::labels_of(&rows);
        let n = rows.len();
        self.clear_data();
        self.add_ohlc_series(name, self.line_color, bars, true);
        self.x_labels = labels;
        self.view.reset(self.item_count());
        Ok(n)
    }

    /// Replace the chart with the volume profile: per-price-bin volume
    /// bars (`bins` bins, clamped to 1..=50) with `"lo-hi"` price labels.
    pub fn load_volume_profile_csv(
        &mut self,
        name: &str,
        text: &str,
        bins: usize,
    ) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let (vols, labels) = crate::csv::volume_profile(&rows, bins);
        let n = rows.len();
        self.clear_data();
        self.series
            .push(GraphSeries::bar_series(name, self.line_color, vols));
        self.x_labels = labels;
        self.view.reset(self.item_count());
        Ok(n)
    }

    fn close_values(&self, index: usize) -> Option<Vec<f64>> {
        self.series.get(index).map(|s| match s.kind {
            SeriesKind::Line | SeriesKind::Bars => s.line.clone(),
            _ => s.bars.iter().map(|b| b.close).collect(),
        })
    }

    fn two_close_series(&self) -> Result<(Vec<f64>, Vec<f64>), String> {
        match (self.close_values(0), self.close_values(1)) {
            (Some(a), Some(b)) => Ok((a, b)),
            _ => Err(
                "needs two loaded series: load the first symbol with load_ohlcv_csv, the second with add_ohlc_csv"
                    .to_string(),
            ),
        }
    }

    /// Add a ratio line (series 0 closes / series 1 closes) on top of the
    /// two series already loaded. Returns the line length. A zero
    /// divisor plots as a gap (NaN), not a crash.
    pub fn add_ratio_line(&mut self) -> Result<usize, String> {
        let (a, b) = self.two_close_series()?;
        let values: Vec<f64> = a
            .iter()
            .zip(b.iter())
            .map(|(x, y)| if *y != 0.0 { x / y } else { f64::NAN })
            .collect();
        let n = values.len();
        self.add_line_series("Ratio", self.line_color, values);
        Ok(n)
    }

    /// Add a spread line (series 0 closes - series 1 closes) on top of
    /// the two series already loaded. Returns the line length.
    pub fn add_spread_line(&mut self) -> Result<usize, String> {
        let (a, b) = self.two_close_series()?;
        let values: Vec<f64> = a.iter().zip(b.iter()).map(|(x, y)| x - y).collect();
        let n = values.len();
        self.add_line_series("Spread", self.line_color, values);
        Ok(n)
    }

    pub fn set_series_kind(&mut self, index: usize, kind: SeriesKind) {
        if let Some(s) = self.series.get_mut(index) {
            s.kind = kind;
        }
    }

    pub fn set_series_up_down(&mut self, index: usize, up: Srgb, down: Srgb) {
        if let Some(s) = self.series.get_mut(index) {
            s.up_color = up;
            s.down_color = down;
        }
    }

    /// Series line colour (default per `add_line_series` / `add_ohlc_series`).
    pub fn get_series_color(&self, index: usize) -> Option<Srgb> {
        self.series.get(index).map(|s| s.color)
    }
    pub fn set_series_color(&mut self, index: usize, color: Srgb) {
        if let Some(s) = self.series.get_mut(index) {
            s.color = color;
        }
    }

    /// Grid-line colour (default (225,225,225), as before).
    pub fn get_grid_color(&self) -> Srgb {
        self.grid_color
    }
    pub fn set_grid_color(&mut self, c: Srgb) {
        self.grid_color = c;
    }

    pub fn set_x_labels(&mut self, labels: Vec<String>) {
        self.x_labels = labels;
    }

    pub fn set_y_range(&mut self, lo: f64, hi: f64) {
        self.view.auto_y = false;
        self.view.y_min = lo;
        self.view.y_max = hi;
    }

    pub fn set_auto_y(&mut self, on: bool) {
        self.view.auto_y = on;
    }

    pub fn reset_view(&mut self) {
        let total = self.item_count();
        self.view.reset(total);
        self.fire_view_change();
    }

    pub fn view_first(&self) -> f64 {
        self.view.first
    }

    pub fn view_count(&self) -> f64 {
        self.view.effective_count(self.item_count())
    }

    pub fn zoom_at(&mut self, factor: f64, frac_x: f64) {
        let total = self.item_count();
        self.view.zoom_at(total, factor, frac_x);
        self.fire_view_change();
    }

    pub fn y_range(&self) -> (f64, f64) {
        self.view.y_range(&self.series)
    }

    /// Crosshair readout: (series values at the crosshair bar, value at the
    /// crosshair y). Empty when the crosshair is not set.
    pub fn crosshair_values(&self) -> Vec<(String, f64)> {
        if !self.cross_valid {
            return Vec::new();
        }
        let total = self.item_count();
        let (lo, hi) = self.y_range();
        let v = self.view.value_at_y(self.cross_y, lo, hi);
        let idx = ((self.cross_x - self.view.plot_x()) as f64 / self.view.item_w(total)
            + self.view.first)
            .floor() as i32;
        let mut out = Vec::new();
        for s in &self.series {
            if idx < 0 {
                continue;
            }
            match s.kind {
                SeriesKind::Line | SeriesKind::Bars => {
                    if (idx as usize) < s.line.len() {
                        out.push((s.name.clone(), s.line[idx as usize]));
                    }
                }
                _ => {
                    if (idx as usize) < s.bars.len() {
                        out.push((s.name.clone(), s.bars[idx as usize].close));
                    }
                }
            }
        }
        out.push(("y".to_string(), v));
        out
    }

    fn draw_series(&self, target: &mut dyn DrawTarget) {
        let total = self.item_count();
        if total == 0 {
            return;
        }
        let (lo, hi) = self.y_range();
        let px = self.view.plot_x();
        let pw = self.view.plot_w();
        for s in &self.series {
            target.set_foreground(s.color.to_pixel());
            match s.kind {
                SeriesKind::Line => {
                    target.set_line_width(self.line_width.max(1) as u32);
                    let mut prev: Option<(i32, i32)> = None;
                    for i in 0..s.line.len() {
                        let v = s.line[i];
                        if !v.is_finite() {
                            prev = None;
                            continue;
                        }
                        let cx = self.view.x_center(i as i32, total);
                        let cy = self.view.y_at(v, lo, hi);
                        if cx < px || cx > px + pw {
                            prev = None;
                            continue;
                        }
                        if let Some((ox, oy)) = prev {
                            target.draw_line(ox, oy, cx, cy);
                        }
                        prev = Some((cx, cy));
                    }
                    target.set_line_width(1);
                }
                SeriesKind::Bars => {
                    // Vertical bars from the zero line (volume): one filled
                    // rect per value, from y(0) to y(v).
                    let bw = ((self.view.item_w(total) * 0.6) as i32).max(1);
                    let y0 = self.view.y_at(0.0, lo, hi);
                    for (i, &v) in s.line.iter().enumerate() {
                        if !v.is_finite() {
                            continue;
                        }
                        let cx = self.view.x_center(i as i32, total);
                        if cx < px || cx > px + pw {
                            continue;
                        }
                        let yv = self.view.y_at(v, lo, hi);
                        target.fill_rect(cx - bw / 2, yv.min(y0), bw, (y0 - yv).abs().max(1));
                    }
                }
                SeriesKind::OhlcBars | SeriesKind::Candlesticks => {
                    let bw = ((self.view.item_w(total) * 0.6) as i32).max(1);
                    for i in 0..s.bars.len() {
                        let b = s.bars[i];
                        let cx = self.view.x_center(i as i32, total);
                        if cx < px || cx > px + pw {
                            continue;
                        }
                        let col = if b.close >= b.open {
                            s.up_color
                        } else {
                            s.down_color
                        };
                        target.set_foreground(col.to_pixel());
                        let yo = self.view.y_at(b.open, lo, hi);
                        let yh = self.view.y_at(b.high, lo, hi);
                        let yl = self.view.y_at(b.low, lo, hi);
                        let yc = self.view.y_at(b.close, lo, hi);
                        if s.kind == SeriesKind::Candlesticks {
                            target.fill_rect(cx - bw / 2, yo.min(yc), bw, (yo - yc).abs().max(1));
                            target.draw_line(cx, yh, cx, yl);
                        } else {
                            target.draw_line(cx, yh, cx, yl);
                            target.draw_line(cx - bw / 2, yo, cx, yo);
                            target.draw_line(cx, yc, cx + bw / 2, yc);
                        }
                    }
                }
            }
        }
    }
}

impl Widget for XGraph {
    fn name(&self) -> &str {
        &self.state.name
    }
    fn archetype(&self) -> Archetype {
        Archetype::Graph
    }
    fn kind(&self) -> &str {
        &self.kind
    }
    fn load_csv_data(&mut self, csv: &str) -> Result<usize, String> {
        // The bare XGraph widget plots OHLCV as candles.
        let name = self.state.name.clone();
        self.load_ohlcv_csv(&name, csv, true)
    }
    fn state(&self) -> &WidgetState {
        &self.state
    }
    fn state_mut(&mut self) -> &mut WidgetState {
        &mut self.state
    }
    fn set_bounds(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.state.bounds = Rect::new(x, y, w, h);
        self.view.bounds = self.state.bounds;
    }

    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        target.set_foreground(style.fill_color);
        target.fill_rect(b.x, b.y, b.w, b.h);
        if self.series.is_empty() {
            return;
        }
        let (lo, hi) = self.y_range();
        // Y-axis labels use the widget's axis colour.
        let mut axis_style = style.clone();
        axis_style.text_color = self.axis_color.to_pixel();
        // Grid + y labels.
        let step = PlotView::nice_step(hi - lo, 6);
        let mut v = (lo / step).ceil() * step;
        while v <= hi {
            let gy = self.view.y_at(v, lo, hi);
            target.set_foreground(self.grid_color.to_pixel());
            target.draw_line(
                self.view.plot_x(),
                gy,
                self.view.plot_x() + self.view.plot_w(),
                gy,
            );
            let lab = PlotView::fmt(v);
            let tw = style.text_width(&lab);
            draw_text_at(
                target,
                &axis_style,
                self.view.plot_x() - tw - 6,
                gy + 4,
                &lab,
            );
            v += step;
        }
        self.draw_series(target);
        // Legend.
        let mut ly = b.y + 8;
        for s in &self.series {
            target.set_foreground(s.color.to_pixel());
            target.fill_rect(b.x + 8, ly, 12, 3);
            draw_text_left(target, &style, b.x + 24, ly, ly + 12, &s.name);
            ly += 14;
        }
        // Crosshair.
        if self.cross_valid {
            target.set_foreground(style.line_color);
            target.draw_line(
                self.cross_x,
                self.view.plot_y(),
                self.cross_x,
                self.view.plot_y() + self.view.plot_h(),
            );
            target.draw_line(
                self.view.plot_x(),
                self.cross_y,
                self.view.plot_x() + self.view.plot_w(),
                self.cross_y,
            );
        }
    }

    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        if !self.state.contains(x, y) || !self.state.enabled {
            return false;
        }
        self.state.focused = true;
        let pw = self.view.plot_w();
        let frac = if pw > 0 {
            ((x - self.view.plot_x()) as f64 / pw as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
        match button {
            button::WHEEL_UP => {
                self.zoom_at(0.8, frac);
                true
            }
            button::WHEEL_DOWN => {
                self.zoom_at(1.25, frac);
                true
            }
            button::LEFT => {
                self.dragging = true;
                self.drag_start_x = x;
                self.drag_start_first = self.view.first;
                true
            }
            _ => false,
        }
    }

    fn on_button_release(&mut self, _x: i32, _y: i32, button: u32) -> bool {
        if button == button::LEFT && self.dragging {
            self.dragging = false;
            return true;
        }
        false
    }

    fn on_motion(&mut self, x: i32, y: i32) -> bool {
        self.cross_valid = true;
        self.cross_x = x;
        self.cross_y = y;
        if self.dragging {
            let total = self.item_count() as f64;
            let count = self.view.effective_count(self.item_count());
            let delta = -(x - self.drag_start_x) as f64 / self.view.item_w(self.item_count());
            self.view.first = 0.0f64.max(
                (0.0f64.max(total - count)).min(self.drag_start_first + delta),
            );
            self.fire_view_change();
        }
        true
    }

    fn on_key(&mut self, key: Key, _text: Option<char>) -> bool {
        if !self.state.focused || !self.state.enabled {
            return false;
        }
        let total = self.item_count() as f64;
        let count = self.view.effective_count(self.item_count());
        match key {
            Key::Left => {
                self.view.first = 0.0f64.max(self.view.first - count * 0.1);
                self.fire_view_change();
                true
            }
            Key::Right => {
                self.view.first =
                    (0.0f64.max(total - count)).min(self.view.first + count * 0.1);
                self.fire_view_change();
                true
            }
            Key::Plus | Key::Equal => {
                self.zoom_at(0.8, 0.5);
                true
            }
            Key::Minus => {
                self.zoom_at(1.25, 0.5);
                true
            }
            Key::Home => {
                self.reset_view();
                true
            }
            Key::Char('r') | Key::Char('R') => {
                self.reset_view();
                true
            }
            _ => false,
        }
    }
}

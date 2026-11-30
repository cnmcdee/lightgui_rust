//! Technical indicators — port of `src/indicators.h` (lightgui `eb0b5fc`,
//! 3,885 lines, 250 indicator modules in namespace `fdi`).
//!
//! Layout:
//!
//! * [`helpers`] — the shared math primitives (`sma_s`, `ema_s`, ...),
//!   de-duplicated once (the C++ header repeats them per module).
//! * [`generated`] — the 265 indicator/helper functions, transpiled from
//!   the C++ by `generator/transpile.py` (see its header; do not edit).
//! * [`hand`] — the five functions the transpiler cannot handle
//!   (`f_frama`, `f_stc`, `f_cyber_cycle`, `f_pivots`, `hilbert`).
//! * [`defs_gen`] — the 250-entry registry, extracted from the C++
//!   `defs_*` tables and cross-checked against `data/indicators.json`.
//! * [`plot`] — the `Indicator::draw` geometry as pure point/rect data
//!   (no cairo dependency): line polylines, bar rects, marker triangles.
//!
//! Every indicator is a pure `&[Bar] + params -> Lines` function with the
//! C++ NaN warm-up semantics: outputs are `f64::NAN` until the window is
//! full, and non-finite inputs are skipped, never averaged in.

pub mod defs_gen;
pub mod generated;
pub mod hand;
pub mod helpers;
pub mod plot;

pub use helpers::{
    atof, combine, diff_s, ema_s, fin, hlc3, hl2, highs, lows, lower_str, nanv,
    ohlc4, opens, parse_params, pd, pi, rolling_max, rolling_min, rolling_sum,
    rsi_s, scale_s, shift_s, sma_s, smma_s, stdev_s, true_range, trim_str,
    vols, wma_s, DiAdx, HilbertData, LinReg, PC,
};
pub use plot::{BarRect, LinePoints, Marker, PlotArea, PLOT_PALETTE, PALETTE_SIZE};

/// One OHLCV bar (Massive aggregates), as in C++ `fdi::Bar`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bar {
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    /// Window start, nanoseconds since epoch (`long long` in C++).
    pub time: i64,
}

impl Bar {
    pub fn new(open: f64, high: f64, low: f64, close: f64, volume: f64, time: i64) -> Bar {
        Bar { open, high, low, close, volume, time }
    }
}

/// A series of values, one per bar. `fdi::Series`.
pub type Series = Vec<f64>;

/// One or more series. `fdi::Lines`.
pub type Lines = Vec<Series>;

/// Where an indicator plots, as in C++ `fdi::PlotKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotKind {
    Overlay,
    Pane,
    Markers,
}

/// How an indicator renders, as in C++ `fdi::Style`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Lines,
    Bars,
}

/// One indicator's compute function: bars + params -> lines.
pub type ComputeFn = fn(&[Bar], &[f64]) -> Lines;

/// One registry entry, as in C++ `fdi::Def`.
#[derive(Debug, Clone, Copy)]
pub struct Def {
    pub name: &'static str,
    pub kind: PlotKind,
    pub style: Style,
    /// Palette index (line j uses `color + j`).
    pub color: i32,
    /// Comma-separated default parameters.
    pub defaults: &'static str,
    pub func: ComputeFn,
}

/// All 250 registered indicators, in C++ registration order.
pub fn all_defs() -> &'static [Def] {
    defs_gen::DEFS
}

/// Find a definition by exact name (`fdi::find_def`).
pub fn find_def(name: &str) -> Option<&'static Def> {
    all_defs().iter().find(|d| d.name == name)
}

/// All indicator names (`fdi::indicator_names`).
pub fn indicator_names() -> Vec<&'static str> {
    all_defs().iter().map(|d| d.name).collect()
}

/// An indicator instance: a definition plus its parameters, as in C++
/// `fdi::Indicator`.
#[derive(Debug, Clone)]
pub struct Indicator {
    def: &'static Def,
    params: Vec<f64>,
    /// Line-colour override (palette index): `None` means the def's
    /// `color` (C++ `set_line_color` / `get_line_color`).
    color_override: Option<i32>,
}

impl Indicator {
    pub fn new(def: &'static Def, params: Vec<f64>) -> Indicator {
        Indicator {
            def,
            params,
            color_override: None,
        }
    }

    /// Effective definition (a copy with the colour override applied).
    fn effective_def(&self) -> Def {
        let mut d = *self.def;
        if let Some(c) = self.color_override {
            d.color = c;
        }
        d
    }

    pub fn name(&self) -> &'static str {
        self.def.name
    }

    pub fn kind(&self) -> PlotKind {
        self.def.kind
    }

    pub fn style(&self) -> Style {
        self.def.style
    }

    /// Line colour (palette index): the override when set, else the def's.
    pub fn color(&self) -> i32 {
        self.color_override.unwrap_or(self.def.color)
    }

    /// Line colour (palette index), as in C++ `get_line_color`.
    pub fn get_line_color(&self) -> i32 {
        self.color()
    }

    /// Line colour (palette index), as in C++ `set_line_color`. Assigns
    /// state only; the next `compute` / draw picks it up.
    pub fn set_line_color(&mut self, color: i32) {
        self.color_override = Some(color);
    }

    pub fn params(&self) -> &[f64] {
        &self.params
    }

    /// One parameter by index (C++ `get_period` / `get_mult` are
    /// positional reads of these). `None` when out of range.
    pub fn get_param(&self, index: usize) -> Option<f64> {
        self.params.get(index).copied()
    }

    /// Set one parameter by index (no-op when out of range). Unlike the
    /// C++ widgets, lines are recomputed from the parameters on every
    /// `compute` call, so a setter cannot desync them (the reason the C
    /// pass added no `set_period` does not apply here).
    pub fn set_param(&mut self, index: usize, value: f64) {
        if let Some(p) = self.params.get_mut(index) {
            *p = value;
        }
    }

    /// Replace all parameters.
    pub fn set_params(&mut self, params: Vec<f64>) {
        self.params = params;
    }

    pub fn def(&self) -> &'static Def {
        self.def
    }

    /// `fdi::Indicator::compute`.
    pub fn compute(&self, bars: &[Bar]) -> Lines {
        (self.def.func)(bars, &self.params)
    }

    /// Line-plot geometry for this indicator in `area` (see [`plot`]).
    pub fn line_points(&self, area: &PlotArea, bars: &[Bar]) -> Vec<LinePoints> {
        let def = self.effective_def();
        plot::line_points(&def, &self.compute(bars), area, bars)
    }

    /// Marker triangles for a `Markers` indicator in `area` (see [`plot`]).
    pub fn markers(&self, area: &PlotArea, bars: &[Bar]) -> Vec<Marker> {
        let def = self.effective_def();
        plot::markers(&def, &self.compute(bars), area, bars)
    }

    /// Bar rectangles for a `Bars` indicator in `area` (see [`plot`]).
    pub fn bar_rects(
        &self,
        lines: &Lines,
        area: &PlotArea,
        bars: &[Bar],
    ) -> Vec<plot::BarRect> {
        let def = self.effective_def();
        plot::bar_rects(&def, lines, area, bars)
    }
}

/// Parse a spec like `"SMA(20)"` or `"RSI"` into an indicator
/// (`fdi::make_indicator`). Returns `Err(message)` when the name is
/// unknown. Parameters override the definition's defaults positionally:
/// `"T3(10)"` yields `[10, 0.7]`, and extra parameters are appended —
/// exactly as in C++.
pub fn make_indicator(spec: &str) -> Result<Indicator, String> {
    let spec = trim_str(spec);
    let (name, given) = match spec.find('(') {
        Some(open) => {
            let name = trim_str(&spec[..open]);
            let close = spec.rfind(')').unwrap_or(spec.len());
            let inner = if close > open { &spec[open + 1..close] } else { "" };
            (name, parse_params(inner))
        }
        None => (spec, Vec::new()),
    };
    let def = find_def(name)
        .ok_or_else(|| format!("unknown indicator: {name}"))?;
    let mut params = parse_params(def.defaults);
    for (i, v) in given.into_iter().enumerate() {
        if i < params.len() {
            params[i] = v;
        } else {
            params.push(v);
        }
    }
    Ok(Indicator::new(def, params))
}

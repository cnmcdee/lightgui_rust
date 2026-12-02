//! The indicator widget: one `fdi` indicator drawn as a chart.
//!
//! Each of the 250 `Ind*` widgets is a standalone chart-like widget
//! holding an OHLCV series, a view (first/count, drag, crosshair) and
//! one indicator definition from `xframe-indicators`. The 50 widgets
//! with no def are the `Ind*.h` headers whose computation is local to
//! the widget (no `fdi` def): 38 of them are panes (grid + view only)
//! and 12 draw candles (`NO_DEF_CANDLES`). The draw follows the C++
//! Ind widgets: white background, grid, candles of the underlying
//! series, indicator lines (or bars / markers), legend, crosshair.
//! The view model is the `XGraph` one (`graph::PlotView`).
//!
//! The C++ headers do not agree on one candle style, so the widget
//! carries the per-widget facts the headers record (surveyed from
//! `widgets/components/Ind*/Ind*.h` + `main_Ind*.cpp`, lightgui
//! eb0b5fc; see the tables below `demo_bars`): the demo bar count
//! (120 vs 250), the candle palette (muted / standard / grey), and
//! the screenshot end-state (wheel-up once for 80 widgets).
//!
//! Single-pane simplification: the C++ draws a `Pane` indicator in a
//! second pane below the price candles. This widget has one pane, so
//! for `Pane` indicators the pane scale is used for the grid and the
//! indicator lines, and the candles are not drawn (they would need
//! the price scale). Overlays and Markers share the candle scale, so
//! their candles are drawn.

use xframe_core::draw::{draw_text_at, draw_text_left, draw_triangle_down, draw_triangle_up};
use xframe_core::{DrawTarget, Srgb, StyleManager};

use xframe_indicators::plot::{candle_scale, PlotArea};
use xframe_indicators::{find_def, parse_params, Bar, Indicator, Lines, PlotKind, Style as IndStyle};

use crate::graph::PlotView;
use crate::state::{button, Key, WidgetState};
use crate::widget::resolve_style;

/// Deterministic demo series: a port of C++ `xframe::make_seeded_series(n, 42)`
/// (`widgets/components/StockData.h`, lightgui eb0b5fc) — the same
/// splitmix-style state update and the same uniform draws in the same
/// order (shock, [one extra draw only if the close clamps], high, low,
/// volume), so the bars are identical to the C++ demo series. Bar `i`
/// is dated 2026-01-01 + `i` days, as in C++.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
// (The negated comparison below is the C++ condition verbatim: a NaN
// close clamps, where a plain <= comparison would not.)
pub fn demo_bars(n: usize) -> Vec<Bar> {
    fn next_u64(state: &mut u64) -> u64 {
        let mut x = *state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        *state = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn uniform(state: &mut u64) -> f64 {
        (next_u64(state) >> 11) as f64 * (1.0 / 9007199254740992.0)
    }
    let mut state: u64 = 0x9E3779B97F4A7C15 ^ (42u64.wrapping_mul(0xBF58476D1CE4E5B9));
    if state == 0 {
        state = 0x2545F4914F6CDD1D;
    }
    let day0: i64 = 1767225600; // 2026-01-01 00:00:00 UTC
    let mut prev_close = 100.0f64;
    let mut bars = Vec::with_capacity(n);
    for i in 0..n {
        let open = prev_close;
        let shock = (uniform(&mut state) - 0.5) * 2.4;
        let mut close = open + 0.02 + shock;
        if !(close > 1.0) {
            close = 1.0 + uniform(&mut state);
        }
        let high = open.max(close) + uniform(&mut state) * 0.9;
        let low = open.min(close) - uniform(&mut state) * 0.9;
        let volume = 500000.0 + uniform(&mut state) * 1500000.0;
        bars.push(Bar::new(open, high, low, close, volume, day0 + i as i64 * 86400));
        prev_close = close;
    }
    bars
}

/// Candle rendering colours for an `Ind*` widget. The C++ headers use
/// three palettes, and the `fdi` def's `plot_kind` does not record
/// which one a widget uses:
/// * `Muted`: the `pane_` template (`draw_candles` gated by `!pane_`,
///   `pane_ = false`): up (150, 190, 150), down (210, 130, 130).
/// * `Standard`: the `if (true)` candle block: up (0, 150, 0),
///   down (200, 30, 30).
/// * `Grey`: the grey-overlay template: light-grey (180, 180, 180)
///   bodies on the price scale, no wicks.
/// Returns (up, down, wicks).
fn candle_colors(name: &str) -> (Srgb, Srgb, bool) {
    if CANDLES_MUTED.binary_search(&name).is_ok() {
        (Srgb::new(150, 190, 150), Srgb::new(210, 130, 130), true)
    } else if CANDLES_GREY.binary_search(&name).is_ok() {
        (Srgb::new(180, 180, 180), Srgb::new(180, 180, 180), false)
    } else {
        (Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), true)
    }
}

/// Widgets whose C++ main uses `make_seeded_series(120, 42)` (85 of
/// 250; the rest use the 250-bar default). Surveyed from the mains.
const BARS_120: &[&str] = &[
    "IndADX", "IndADXR", "IndALMA", "IndAccumulativeSwingIndex", "IndAlligatorJaw", "IndAlligatorLips",
    "IndAlligatorTeeth", "IndAroonDown", "IndAroonOscillator", "IndAroonUp", "IndChandeKrollStop", "IndChandelierExitLong",
    "IndChandelierExitShort", "IndChikouSpan", "IndDEMA", "IndDPO", "IndDX", "IndDonchianLower",
    "IndDonchianMiddle", "IndDonchianUpper", "IndEMA", "IndEhlersDecycler", "IndEhlersSuperSmoother", "IndEhlersTrendline",
    "IndElderRayBear", "IndElderRayBull", "IndElderSafeZone", "IndFAMA", "IndFRAMA", "IndFractalDimensionIndex",
    "IndFractalDown", "IndFractalUp", "IndGatorOscillator", "IndGaussianMA", "IndGuppyMMA", "IndHMA",
    "IndHalfTrend", "IndKAMA", "IndKijunSen", "IndLSMA", "IndLinReg", "IndLinRegAngle",
    "IndLinRegIntercept", "IndLinRegSlope", "IndMAEnvelopeLower", "IndMAEnvelopeUpper", "IndMAMA", "IndMcGinley",
    "IndMedianMA", "IndMinusDI", "IndMovingAverageRibbon", "IndPSAR", "IndPivotPoint", "IndPlusDI",
    "IndQStick", "IndRMA", "IndRWIHigh", "IndRWILow", "IndRegressionChannel", "IndSMA",
    "IndSMMA", "IndSSLChannel", "IndSenkouSpanA", "IndSenkouSpanB", "IndSineWMA", "IndSupertrend",
    "IndSwingIndex", "IndT3", "IndTEMA", "IndTRIMA", "IndTRIX", "IndTSF",
    "IndTSMA", "IndTenkanSen", "IndTrendIntensityIndex", "IndUTBot", "IndVHF", "IndVIDYA",
    "IndVWEMA", "IndVWMA", "IndVortex", "IndWMA", "IndWildersMA", "IndZLEMA",
    "IndZigZag",
];
const ZOOMED_ONCE: &[&str] = &[
    "IndATR", "IndAccumulationDistributionLine", "IndAnchoredVWAP", "IndAutocorrelation", "IndBollingerBands", "IndBollingerBandwidth",
    "IndBollingerPercentB", "IndCamarillaPivotPoints", "IndChaikinMoneyFlow", "IndChaikinOscillator", "IndChaikinVolatility", "IndChandelierExit",
    "IndCloseVolatility", "IndCorrelation", "IndCovariance", "IndCumulativeVolumeDelta", "IndDemandIndex", "IndDominantCyclePeriod",
    "IndDonchianChannels", "IndEaseOfMovement", "IndEfficiencyRatio", "IndFibonacciPivotPoints", "IndFractalDimension", "IndGarmanKlassVolatility",
    "IndGopalakrishnanRangeIndex", "IndHighLowRange", "IndHistoricalVolatility", "IndHurstExponent", "IndIntradayIntensityIndex", "IndKeltnerBandwidth",
    "IndKeltnerChannels", "IndKlingerVolumeOscillator", "IndKurtosis", "IndLinearRegressionForecast", "IndLinearRegressionIntercept", "IndLinearRegressionSlope",
    "IndMassIndex", "IndMedianPrice", "IndMoneyFlowIndex", "IndMoneyFlowVolume", "IndNATR", "IndNegativeVolumeIndex",
    "IndOBV", "IndParkinsonVolatility", "IndPercentageVolumeOscillator", "IndPercentileRank", "IndPositiveVolumeIndex", "IndRSquared",
    "IndRelativeVolatilityIndex", "IndRelativeVolume", "IndRogersSatchellVolatility", "IndShannonEntropy", "IndSkewness", "IndStandardError",
    "IndStandardPivotPoints", "IndStdDev", "IndTTMSqueeze", "IndTrueRange", "IndTwiggsMoneyFlow", "IndTypicalPrice",
    "IndUlcerIndex", "IndUpDownRatio", "IndUpDownVolumeRatio", "IndVWAP", "IndVWAPBands", "IndVariance",
    "IndVolatilityRatio", "IndVolatilityStop", "IndVolumeAverage", "IndVolumeDelta", "IndVolumeOscillator", "IndVolumePriceTrend",
    "IndVolumeRateOfChange", "IndVolumeWeightedMovingAverage", "IndVolumeZoneOscillator", "IndWeightedClose", "IndWilderVolatilitySystem", "IndWoodiePivotPoints",
    "IndYangZhangVolatility", "IndZScore",
];
const CANDLES_MUTED: &[&str] = &[
    "IndALMA", "IndAlligatorJaw", "IndAlligatorLips", "IndAlligatorTeeth", "IndChandeKrollStop", "IndChandelierExitLong",
    "IndChandelierExitShort", "IndChikouSpan", "IndDEMA", "IndDonchianLower", "IndDonchianMiddle", "IndDonchianUpper",
    "IndEMA", "IndEhlersDecycler", "IndEhlersSuperSmoother", "IndEhlersTrendline", "IndElderSafeZone", "IndFAMA",
    "IndFRAMA", "IndFractalDown", "IndFractalUp", "IndGaussianMA", "IndGuppyMMA", "IndHMA",
    "IndHalfTrend", "IndKAMA", "IndKijunSen", "IndLSMA", "IndLinReg", "IndMAEnvelopeLower",
    "IndMAEnvelopeUpper", "IndMAMA", "IndMcGinley", "IndMedianMA", "IndMovingAverageRibbon", "IndPSAR",
    "IndPivotPoint", "IndRMA", "IndRegressionChannel", "IndSMA", "IndSMMA", "IndSSLChannel",
    "IndSenkouSpanA", "IndSenkouSpanB", "IndSineWMA", "IndSupertrend", "IndT3", "IndTEMA",
    "IndTRIMA", "IndTSF", "IndTSMA", "IndTenkanSen", "IndUTBot", "IndVIDYA",
    "IndVWEMA", "IndVWMA", "IndWMA", "IndWildersMA", "IndZLEMA", "IndZigZag",
];
const CANDLES_GREY: &[&str] = &[
    "IndDecycler", "IndElderImpulse", "IndGannHiLoActivator", "IndJurikMovingAverage", "IndLaguerreFilter", "IndSuperSmoother",
];
const NO_DEF_CANDLES: &[&str] = &[
    "IndChandeKrollStop", "IndElderSafeZone", "IndGannHiLoActivator", "IndHalfTrend", "IndMedianMA", "IndMovingAverageRibbon",
    "IndSSLChannel", "IndTSMA", "IndUTBot", "IndVWEMA", "IndVolatilityStop", "IndWilderVolatilitySystem",
];

/// The one Overlay-def widget whose C++ header draws no candles (its
/// candle block is `if (false)`).
const NO_CANDLES_OVERLAY: &[&str] = &["IndLinearRegressionForecast"];

/// Demo bar count for a widget, from its C++ main's series.
fn demo_bar_count(name: &str) -> usize {
    if BARS_120.binary_search(&name).is_ok() {
        120
    } else {
        250
    }
}

/// One indicator widget (the inner implementation; the `Widget` trait
/// impl lives on `archetypes::IndicatorWidget`, which delegates here).
pub struct IndicatorWidget {
    pub state: WidgetState,
    pub kind: String,
    /// The indicator definition, or `None` for the 50 widgets with no
    /// `fdi` def (38 panes render grid + view only; the 12 in
    /// `NO_DEF_CANDLES` render their candles).
    pub indicator: Option<Indicator>,
    /// Registry line index for multi-line defs (e.g. Donchian Upper=0).
    pub line: Option<usize>,
    pub bars: Vec<Bar>,
    /// Whether the current bars came from a CSV load
    /// (`populate_from_csv` / `load_csv_data`) rather than the built-in
    /// demo series. Cleared by `set_bars` and `reset_to_demo`.
    pub loaded_from_csv: bool,
    pub view: PlotView,
    /// Chart background / grid / candle colours (were hardcoded in `draw`).
    pub background_color: Srgb,
    pub grid_color: Srgb,
    pub candle_up_color: Srgb,
    pub candle_down_color: Srgb,
    pub candle_wicks: bool,
    pub dragging: bool,
    pub drag_start_x: i32,
    pub drag_start_first: f64,
    pub cross_valid: bool,
    pub cross_x: i32,
    pub cross_y: i32,
    pub on_view_change: Option<Box<dyn FnMut(f64, f64)>>,
}

impl IndicatorWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> IndicatorWidget {
        let indicator = find_def(kind).map(|def| Indicator::new(def, parse_params(def.defaults)));
        let state = WidgetState::new(name, x, y, w, h);
        let mut view = PlotView::new(state.bounds);
        // The C++ mains end zoomed once (wheel-up, zoom 1.25) for 80 of
        // the 250 widgets: 200 of 250 bars visible, first still 0.
        if ZOOMED_ONCE.binary_search(&name).is_ok() {
            view.count = 200.0;
        }
        let (candle_up_color, candle_down_color, candle_wicks) = candle_colors(name);
        IndicatorWidget {
            view,
            state,
            kind: kind.to_string(),
            indicator,
            line: None,
            bars: demo_bars(demo_bar_count(name)),
            loaded_from_csv: false,
            background_color: Srgb::new(255, 255, 255),
            grid_color: Srgb::new(225, 225, 225),
            candle_up_color,
            candle_down_color,
            candle_wicks,
            dragging: false,
            drag_start_x: 0,
            drag_start_first: 0.0,
            cross_valid: false,
            cross_x: 0,
            cross_y: 0,
            on_view_change: None,
        }
    }

    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> IndicatorWidget {
        IndicatorWidget::new(name, kind, x, y, w, h)
    }

    /// Current zoom factor (bars per window), derived from the view.
    pub fn zoom(&self) -> f64 {
        let n = self.bars.len();
        let c = self.view.effective_count(n);
        if c > 0.0 {
            n as f64 / c
        } else {
            1.0
        }
    }

    pub fn set_bars(&mut self, bars: Vec<Bar>) {
        self.bars = bars;
        self.loaded_from_csv = false;
        self.view.reset(self.bars.len());
    }

    /// The bars this widget currently computes from (the demo series
    /// until a CSV is loaded).
    pub fn bars(&self) -> &[Bar] {
        &self.bars
    }

    /// Whether the current bars came from a CSV load
    /// (`populate_from_csv` / `load_csv_data`) rather than the built-in
    /// demo series.
    pub fn loaded_from_csv(&self) -> bool {
        self.loaded_from_csv
    }

    /// Load OHLCV CSV text (`csv::parse_ohlcv_csv` format:
    /// `date,open,high,low,close[,volume]`) and recompute this
    /// indicator's lines from the loaded bars. Every `Ind*` kind loads
    /// the same way: the lines are recomputed from `self.bars` at draw
    /// time (`lines()`), so no per-kind wiring is needed — the def's
    /// `compute` runs over whatever bars are current. Returns the
    /// number of rows loaded. A failed load leaves the previous bars
    /// (demo or earlier CSV) untouched. The view resets to show the
    /// loaded series from the first bar.
    pub fn populate_from_csv(&mut self, text: &str) -> Result<usize, String> {
        let rows = crate::csv::parse_ohlcv_csv(text)?;
        let n = rows.len();
        let bars = crate::csv::bars_from_rows(&rows);
        self.set_bars(bars);
        self.loaded_from_csv = true;
        Ok(n)
    }

    /// Alias for `populate_from_csv`, matching the
    /// `Widget::load_csv_data` name the demo binary and embedders call.
    pub fn load_csv_data(&mut self, text: &str) -> Result<usize, String> {
        self.populate_from_csv(text)
    }

    /// Drop loaded bars and go back to the built-in demo series
    /// (`demo_bars`, 120 or 250 bars per widget, as the C++ mains used).
    pub fn reset_to_demo(&mut self) {
        let n = demo_bar_count(&self.state.name);
        self.set_bars(demo_bars(n));
    }

    /// The indicator lines for the current bars, recomputed on every
    /// call — the same values `draw` plots.
    pub fn computed_lines(&self) -> Lines {
        self.lines()
    }

    /// Background colour (default white, as before).
    pub fn get_background_color(&self) -> Srgb {
        self.background_color
    }
    pub fn set_background_color(&mut self, c: Srgb) {
        self.background_color = c;
    }
    /// Grid-line colour (default (225,225,225), as before).
    pub fn get_grid_color(&self) -> Srgb {
        self.grid_color
    }
    pub fn set_grid_color(&mut self, c: Srgb) {
        self.grid_color = c;
    }
    /// Candle up/down colours and wicks (defaults from the C++ header
    /// palette for this widget, as before).
    pub fn get_candle_up_color(&self) -> Srgb {
        self.candle_up_color
    }
    pub fn set_candle_up_color(&mut self, c: Srgb) {
        self.candle_up_color = c;
    }
    pub fn get_candle_down_color(&self) -> Srgb {
        self.candle_down_color
    }
    pub fn set_candle_down_color(&mut self, c: Srgb) {
        self.candle_down_color = c;
    }
    pub fn get_candle_wicks(&self) -> bool {
        self.candle_wicks
    }
    pub fn set_candle_wicks(&mut self, v: bool) {
        self.candle_wicks = v;
    }
    /// Registry line index for multi-line defs (read-only: from the registry).
    pub fn get_line_index(&self) -> Option<usize> {
        self.line
    }
    /// Indicator line colour (palette index; `None` when this widget has
    /// no `fdi` def). Delegates to `xframe_indicators::Indicator`.
    pub fn get_line_color(&self) -> Option<i32> {
        self.indicator.as_ref().map(|ind| ind.get_line_color())
    }
    pub fn set_line_color(&mut self, color: i32) {
        if let Some(ind) = self.indicator.as_mut() {
            ind.set_line_color(color);
        }
    }
    /// Indicator parameters by index (`None` when no def / out of range).
    pub fn get_param(&self, index: usize) -> Option<f64> {
        self.indicator.as_ref().and_then(|ind| ind.get_param(index))
    }
    pub fn set_param(&mut self, index: usize, value: f64) {
        if let Some(ind) = self.indicator.as_mut() {
            ind.set_param(index, value);
        }
    }
    /// View accessors (as on `XGraph`).
    pub fn set_y_range(&mut self, lo: f64, hi: f64) {
        self.view.auto_y = false;
        self.view.y_min = lo;
        self.view.y_max = hi;
    }
    pub fn set_auto_y(&mut self, on: bool) {
        self.view.auto_y = on;
    }
    pub fn view_first(&self) -> f64 {
        self.view.first
    }
    pub fn view_count(&self) -> f64 {
        self.view.effective_count(self.bars.len())
    }
    pub fn zoom_at(&mut self, factor: f64, frac_x: f64) {
        let total = self.bars.len();
        self.view.zoom_at(total, factor, frac_x);
        self.fire_view_change();
    }
    pub fn reset_view(&mut self) {
        self.view.reset(self.bars.len());
        self.fire_view_change();
    }

    fn fire_view_change(&mut self) {
        let first = self.view.first;
        let count = self.view.effective_count(self.bars.len());
        if let Some(cb) = self.on_view_change.as_mut() {
            cb(first, count);
        }
    }

    fn lines(&self) -> Lines {
        match &self.indicator {
            Some(ind) => ind.compute(&self.bars),
            None => Vec::new(),
        }
    }

    /// The y-scale for the single pane: the candle scale (6% pad) for
    /// overlays / markers / no-def, the indicator's own window scale
    /// for panes (mirroring `plot::line_points`' pane branch).
    fn y_scale(&self, lines: &Lines) -> (f64, f64) {
        let total = self.bars.len();
        let first = self.view.first.max(0.0) as usize;
        let count = self.view.effective_count(total) as usize;
        match &self.indicator {
            Some(ind) if ind.kind() == PlotKind::Pane => {
                let end = total.min(first + count);
                let mut lo = f64::INFINITY;
                let mut hi = f64::NEG_INFINITY;
                for s in lines {
                    for i in first..end.min(s.len()) {
                        if s[i].is_finite() {
                            lo = lo.min(s[i]);
                            hi = hi.max(s[i]);
                        }
                    }
                }
                if ind.style() == IndStyle::Bars {
                    lo = lo.min(0.0);
                    hi = hi.max(0.0);
                }
                if lo > hi {
                    return (0.0, 1.0);
                }
                if hi - lo < 1e-12 {
                    hi = lo + 1.0;
                }
                (lo, hi)
            }
            _ => {
                let (lo, hi) = candle_scale(&self.bars, first, count);
                let pad = (hi - lo) * 0.06 + 1e-9;
                (lo - pad, hi + pad)
            }
        }
    }

    pub fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        let total = self.bars.len();
        let count = self.view.effective_count(total);
        let lines = self.lines();
        let (lo, hi) = self.y_scale(&lines);
        let area = PlotArea::new(
            self.view.plot_x() as f64,
            self.view.plot_y() as f64,
            self.view.plot_w() as f64,
            self.view.plot_h() as f64,
            self.view.first.max(0.0) as usize,
            count as usize,
            lo,
            hi,
        );
        // Background.
        target.set_foreground(self.background_color.to_pixel());
        target.fill_rect(b.x, b.y, b.w, b.h);
        // Grid + y labels (left gutter, as in XGraph).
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
            draw_text_at(target, &style, self.view.plot_x() - tw - 6, gy + 4, &lab);
            v += step;
        }
        // Candles of the underlying series. With a def, the def's
        // `plot_kind` decides (Pane hides them) — except the one
        // Overlay-def widget whose C++ header draws none. Without a
        // def, only the 12 no-def widgets whose C++ header draws
        // candles show them; the other 38 are panes.
        let show_candles = match &self.indicator {
            Some(ind) => {
                ind.kind() != PlotKind::Pane
                    && NO_CANDLES_OVERLAY
                        .binary_search(&self.state.name.as_str())
                        .is_err()
            }
            None => NO_DEF_CANDLES
                .binary_search(&self.state.name.as_str())
                .is_ok(),
        };
        if show_candles {
            let px = self.view.plot_x();
            let pw = self.view.plot_w();
            let bw = ((self.view.item_w(total) * 0.7) as i32).max(1);
            for (i, bar) in self.bars.iter().enumerate() {
                let cx = self.view.x_center(i as i32, total);
                if cx < px || cx > px + pw {
                    continue;
                }
                let (up, down, wicks) = (
                    self.candle_up_color.to_pixel(),
                    self.candle_down_color.to_pixel(),
                    self.candle_wicks,
                );
                let col = if bar.close >= bar.open { up } else { down };
                target.set_foreground(col);
                let y_hi = self.view.y_at(bar.high, lo, hi);
                let y_lo = self.view.y_at(bar.low, lo, hi);
                if wicks {
                    target.draw_line(cx, y_hi, cx, y_lo);
                }
                let y_o = self.view.y_at(bar.open, lo, hi);
                let y_c = self.view.y_at(bar.close, lo, hi);
                target.fill_rect(cx - bw / 2, y_o.min(y_c), bw, (y_o - y_c).abs().max(1));
            }
        }
        // Indicator lines / bars / markers.
        if let Some(ind) = &self.indicator {
            match ind.style() {
                IndStyle::Bars => {
                    // BarRects carry no line index, so pass only the
                    // wanted line (the palette shift is cosmetic).
                    let shown: Lines = match self.line {
                        Some(j) if j < lines.len() => vec![lines[j].clone()],
                        _ => lines.clone(),
                    };
                    for rect in ind.bar_rects(&shown, &area, &self.bars)
                    {
                        let (r, g, bl) = (
                            (rect.color[0] * 255.0) as u32,
                            (rect.color[1] * 255.0) as u32,
                            (rect.color[2] * 255.0) as u32,
                        );
                        target.set_foreground((r << 16) | (g << 8) | bl);
                        target.fill_rect(
                            rect.x as i32,
                            rect.y as i32,
                            rect.w.max(1.0) as i32,
                            rect.h.max(1.0) as i32,
                        );
                    }
                }
                IndStyle::Lines => {
                    for (j, lp) in ind.line_points(&area, &self.bars).iter().enumerate() {
                        if let Some(want) = self.line {
                            if j != want {
                                continue;
                            }
                        }
                        let (r, g, bl) = (
                            (lp.color[0] * 255.0) as u32,
                            (lp.color[1] * 255.0) as u32,
                            (lp.color[2] * 255.0) as u32,
                        );
                        target.set_foreground((r << 16) | (g << 8) | bl);
                        let mut prev: Option<(i32, i32)> = None;
                        let mut seg_start = true;
                        for (k, &(px, py)) in lp.points.iter().enumerate() {
                            if lp.breaks.contains(&k) {
                                seg_start = true;
                            }
                            let pt = (px as i32, py as i32);
                            if let Some(p) = prev {
                                if !seg_start {
                                    target.draw_line(p.0, p.1, pt.0, pt.1);
                                }
                            }
                            prev = Some(pt);
                            seg_start = false;
                        }
                    }
                }
            }
            if ind.kind() == PlotKind::Markers {
                for m in ind.markers(&area, &self.bars) {
                    let (r, g, bl) = (
                        (m.color[0] * 255.0) as u32,
                        (m.color[1] * 255.0) as u32,
                        (m.color[2] * 255.0) as u32,
                    );
                    let cx = m.cx as i32;
                    let py = m.py as i32;
                    let hw = m.half_width as i32;
                    if m.bull {
                        draw_triangle_up(target, (r << 16) | (g << 8) | bl, cx, py + hw, hw);
                    } else {
                        draw_triangle_down(target, (r << 16) | (g << 8) | bl, cx, py - hw, hw);
                    }
                }
            }
        }
        // Legend: name + the value at the crosshair (or the last bar).
        let legend = match &self.indicator {
            Some(ind) => {
                let idx = if self.cross_valid {
                    let iw = self.view.item_w(total);
                    let idx = ((self.cross_x - self.view.plot_x()) as f64 / iw
                        + self.view.first)
                        .floor() as i32;
                    idx.clamp(0, (total as i32 - 1).max(0))
                } else {
                    (total as i32 - 1).max(0)
                };
                let mut parts = vec![ind.name().to_string()];
                for (j, line) in lines.iter().enumerate() {
                    if let Some(want) = self.line {
                        if j != want {
                            continue;
                        }
                    }
                    let v = line.get(idx as usize).copied().unwrap_or(f64::NAN);
                    parts.push(if v.is_finite() {
                        PlotView::fmt(v)
                    } else {
                        "-".to_string()
                    });
                }
                parts.join(" ")
            }
            None => self.kind.clone(),
        };
        draw_text_left(target, &style, b.x + 4, b.y + 2, b.y + 16, &legend);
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
        // Frame.
        target.set_foreground(style.line_color);
        target.draw_rect(b.x, b.y, b.w, b.h);
    }

    pub fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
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
                self.view.zoom_at(self.bars.len(), 0.8, frac);
                self.fire_view_change();
                true
            }
            button::WHEEL_DOWN => {
                self.view.zoom_at(self.bars.len(), 1.25, frac);
                self.fire_view_change();
                true
            }
            button::LEFT => {
                self.dragging = true;
                self.drag_start_x = x;
                self.drag_start_first = self.view.first;
                self.cross_valid = true;
                self.cross_x = x;
                self.cross_y = y;
                true
            }
            _ => false,
        }
    }

    pub fn on_button_release(&mut self, _x: i32, _y: i32, button: u32) -> bool {
        if button == button::LEFT && self.dragging {
            self.dragging = false;
            return true;
        }
        false
    }

    pub fn on_motion(&mut self, x: i32, y: i32) -> bool {
        self.cross_valid = true;
        self.cross_x = x;
        self.cross_y = y;
        if self.dragging {
            let total = self.bars.len() as f64;
            let count = self.view.effective_count(self.bars.len());
            let delta = -(x - self.drag_start_x) as f64 / self.view.item_w(self.bars.len());
            self.view.first = 0.0f64.max(
                (0.0f64.max(total - count)).min(self.drag_start_first + delta),
            );
            self.fire_view_change();
        }
        true
    }

    pub fn on_key(&mut self, key: Key, _text: Option<char>) -> bool {
        if !self.state.focused || !self.state.enabled {
            return false;
        }
        let total = self.bars.len() as f64;
        let count = self.view.effective_count(self.bars.len());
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
                self.view.zoom_at(self.bars.len(), 0.8, 0.5);
                self.fire_view_change();
                true
            }
            Key::Minus => {
                self.view.zoom_at(self.bars.len(), 1.25, 0.5);
                self.fire_view_change();
                true
            }
            Key::Home => {
                self.view.reset(self.bars.len());
                self.fire_view_change();
                true
            }
            Key::Char('r') | Key::Char('R') => {
                self.view.reset(self.bars.len());
                self.fire_view_change();
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod indicator_tests {
    use super::*;

    /// The repo's 30-row sample (weekday bars, 2026-01-05..2026-02-13).
    const SAMPLE_CSV: &str = include_str!("../../xframe-demo/examples/data/sample-ohlcv.csv");

    #[test]
    fn demo_series_matches_cpp_stockdata() {
        // First bars of C++ make_seeded_series(250, 42), recomputed
        // from StockData.h's stock_next/stock_uniform.
        let bars = demo_bars(250);
        assert_eq!(bars.len(), 250);
        let b0 = &bars[0];
        assert!((b0.open - 100.0).abs() < 1e-9);
        assert!((b0.high - 100.767331).abs() < 1e-5);
        assert!((b0.low - 99.834323).abs() < 1e-5);
        assert!((b0.close - 99.987635).abs() < 1e-5);
        assert!((b0.volume - 1072551.2).abs() < 1.0);
        assert_eq!(b0.time, 1767225600);
        let b1 = &bars[1];
        assert!((b1.close - 99.347706).abs() < 1e-5);
        assert!((b1.high - 100.483908).abs() < 1e-5);
        assert_eq!(b1.time, 1767225600 + 86400);
        assert_eq!(demo_bars(120).len(), 120);
        assert_eq!(demo_bars(250), demo_bars(250));
    }

    #[test]
    fn demo_bar_count_zoom_and_candles_follow_cpp_mains() {
        assert_eq!(demo_bar_count("IndSMA"), 120);
        assert_eq!(demo_bar_count("IndBollingerBands"), 250);
        assert_eq!(demo_bar_count("IndAutocorrelation"), 250);
        assert!(ZOOMED_ONCE.binary_search(&"IndBollingerBands").is_ok());
        assert!(ZOOMED_ONCE.binary_search(&"IndSMA").is_err());
        assert_eq!(
            candle_colors("IndSMA"),
            (Srgb::new(150, 190, 150), Srgb::new(210, 130, 130), true)
        );
        assert_eq!(
            candle_colors("IndBollingerBands"),
            (Srgb::new(0, 150, 0), Srgb::new(200, 30, 30), true)
        );
        assert_eq!(
            candle_colors("IndGannHiLoActivator"),
            (Srgb::new(180, 180, 180), Srgb::new(180, 180, 180), false)
        );
        assert!(NO_DEF_CANDLES.binary_search(&"IndAutocorrelation").is_err());
        assert!(NO_DEF_CANDLES.binary_search(&"IndChandeKrollStop").is_ok());
        assert!(NO_DEF_CANDLES.binary_search(&"IndVolatilityStop").is_ok());
    }

    #[test]
    fn widget_demo_state_follows_cpp_mains() {
        let w = IndicatorWidget::new("IndSMA", "SMA", 0, 0, 200, 90);
        assert_eq!(w.bars.len(), 120);
        let w2 = IndicatorWidget::new("IndBollingerBands", "Bollinger Bands", 0, 0, 200, 90);
        assert_eq!(w2.bars.len(), 250);
        assert_eq!(w2.view.count, 200.0);
        let w3 = IndicatorWidget::new("IndAutocorrelation", "autocorrelation", 0, 0, 200, 90);
        assert_eq!(w3.bars.len(), 250);
        assert_eq!(w3.view.count, 200.0);
    }

    #[test]
    fn csv_load_recomputes_lines_from_loaded_bars() {
        let mut w = IndicatorWidget::new("IndSMA", "SMA", 0, 0, 200, 90);
        assert_eq!(w.bars.len(), 120);
        assert!(!w.loaded_from_csv());
        let demo_lines = w.computed_lines();
        let n = w.populate_from_csv(SAMPLE_CSV).expect("sample CSV loads");
        assert_eq!(n, 30);
        assert_eq!(w.bars.len(), 30);
        assert!(w.loaded_from_csv());
        assert!((w.bars[0].close - 100.01).abs() < 1e-9);
        assert_eq!(w.bars[0].time, 1_767_571_200_000_000_000);
        let loaded_lines = w.computed_lines();
        assert_eq!(loaded_lines.len(), demo_lines.len());
        assert!(!loaded_lines.is_empty());
        for s in &loaded_lines {
            assert_eq!(s.len(), 30);
        }
        // The recomputed values differ from the demo ones (same window
        // length, different data): compare the last N finite demo values
        // against the loaded finite values.
        let demo_finite: Vec<f64> = demo_lines
            .iter()
            .flatten()
            .filter(|v| v.is_finite())
            .copied()
            .collect();
        let loaded_finite: Vec<f64> = loaded_lines
            .iter()
            .flatten()
            .filter(|v| v.is_finite())
            .copied()
            .collect();
        assert!(!loaded_finite.is_empty());
        let n = loaded_finite.len();
        assert_ne!(loaded_finite, demo_finite[demo_finite.len() - n..].to_vec());
        // View reset to the loaded series.
        assert_eq!(w.view_first(), 0.0);
    }

    #[test]
    fn csv_load_failure_keeps_demo_bars() {
        let mut w = IndicatorWidget::new("IndRSI", "RSI", 0, 0, 200, 90);
        let before = w.bars.clone();
        let err = w
            .populate_from_csv("date,open,high,low,close,volume\nnot-a-date,1,2,3,4,5\n")
            .unwrap_err();
        assert!(err.contains("line 2"), "{err}");
        assert_eq!(w.bars, before);
        assert!(!w.loaded_from_csv());
        assert!(w.populate_from_csv("").is_err());
        assert_eq!(w.bars, before);
    }

    #[test]
    fn csv_load_all_250_kinds() {
        // 30-row sample file: every kind must load and recompute without
        // crashing; def kinds must return lines.
        let mut checked = 0;
        let mut with_finite_30 = 0;
        let mut with_def = 0;
        let mut no_finite_30: Vec<&str> = Vec::new();
        for e in crate::registry::REGISTRY
            .iter()
            .filter(|e| e.family == "Ind")
        {
            let mut w = IndicatorWidget::new(e.name, e.kind, 0, 0, 200, 90);
            let n = w
                .populate_from_csv(SAMPLE_CSV)
                .unwrap_or_else(|err| panic!("{}: CSV load failed: {err}", e.name));
            assert_eq!(n, 30, "{}", e.name);
            assert_eq!(w.bars.len(), 30, "{}", e.name);
            assert!(w.loaded_from_csv(), "{}", e.name);
            let lines = w.computed_lines();
            if w.indicator.is_some() {
                with_def += 1;
                assert!(!lines.is_empty(), "{}: def kind with no lines", e.name);
                for s in &lines {
                    assert!(s.len() <= 30, "{}: line longer than bars", e.name);
                }
            }
            // The 50 no-def kinds return no lines at all (see the
            // module docs), so they can never have a finite value.
            if lines.iter().flatten().any(|v| v.is_finite()) {
                with_finite_30 += 1;
            } else {
                no_finite_30.push(e.name);
            }
            checked += 1;
        }
        assert_eq!(checked, 250);
        assert_eq!(with_def, 200, "expected 200 def kinds, got {with_def}");
        // 30 bars is shorter than many indicators' warmups (e.g. 50-bar
        // spans), so some def kinds legitimately return all-NaN here
        // (measured: 189 of 200 def kinds finite); the 250-bar load
        // below is the real check. The floor only guards against a mass
        // regression.
        assert!(
            with_finite_30 >= 180,
            "only {with_finite_30}/200 def kinds produced a finite value from 30 bars: {no_finite_30:?}"
        );

        // 250-row CSV (the demo series, epoch dates): warmups are met,
        // so every def kind should produce at least one finite value.
        let mut long_csv = String::from(
            "date,open,high,low,close,volume
",
        );
        for (i, b) in demo_bars(250).iter().enumerate() {
            long_csv.push_str(&format!(
                "{},{:.6},{:.6},{:.6},{:.6},{:.1}
",
                1767225600 + i as i64 * 86400,
                b.open,
                b.high,
                b.low,
                b.close,
                b.volume
            ));
        }
        let mut with_finite_250 = 0;
        let mut no_finite_250: Vec<&str> = Vec::new();
        for e in crate::registry::REGISTRY
            .iter()
            .filter(|e| e.family == "Ind")
        {
            let mut w = IndicatorWidget::new(e.name, e.kind, 0, 0, 200, 90);
            let n = w.populate_from_csv(&long_csv).unwrap();
            assert_eq!(n, 250, "{}", e.name);
            let lines = w.computed_lines();
            if lines.iter().flatten().any(|v| v.is_finite()) {
                with_finite_250 += 1;
            } else {
                // The only kinds allowed to stay all-NaN on 250 bars are
                // the no-def ones (no lines at all); a def kind with no
                // finite value is a real bug.
                assert!(
                    w.indicator.is_none(),
                    "{}: def kind produced no finite value from 250 bars",
                    e.name
                );
                no_finite_250.push(e.name);
            }
        }
        assert_eq!(
            with_finite_250, with_def,
            "only {with_finite_250}/{with_def} def kinds produced a finite value from 250 bars"
        );
        assert_eq!(
            no_finite_250.len(),
            250 - with_def,
            "unexpected all-NaN kinds: {no_finite_250:?}"
        );
    }

    #[test]
    fn csv_loaded_indicators_draw_headlessly() {
        use xframe_core::{Canvas, StyleManager};
        let mut canvas = Canvas::new(200, 90);
        let mut styles = StyleManager::new();
        let mut drawn = 0;
        for e in crate::registry::REGISTRY
            .iter()
            .filter(|e| e.family == "Ind")
        {
            let mut w = IndicatorWidget::new(e.name, e.kind, 0, 0, 200, 90);
            w.populate_from_csv(SAMPLE_CSV).unwrap();
            canvas.clear(0x202020);
            w.draw(&mut canvas, &mut styles);
            // Every indicator draws at least a background + grid, so the
            // canvas must differ from the clear colour.
            assert!(
                canvas.data().iter().any(|&p| p != 0x202020),
                "{}: draw left a blank canvas",
                e.name
            );
            drawn += 1;
        }
        assert_eq!(drawn, 250);
    }

    #[test]
    fn csv_load_gives_pivot_indicators_real_lines() {
        // `f_pivots` groups bars by `Bar::time` in days (nanoseconds).
        // The demo series stores seconds in `time`, so every demo bar
        // lands on day 0 and the pivot lines are all NaN; CSV-loaded
        // bars carry real nanosecond dates, so the pivots compute.
        let mut w = IndicatorWidget::new(
            "IndStandardPivotPoints",
            "Pivot Points Standard",
            0,
            0,
            200,
            90,
        );
        let demo_lines = w.computed_lines();
        assert!(!demo_lines.is_empty(), "pivot kind should have a def");
        assert!(
            demo_lines.iter().flatten().all(|v| !v.is_finite()),
            "demo pivots should be all-NaN (day-0 time quirk)"
        );
        w.populate_from_csv(SAMPLE_CSV).unwrap();
        let lines = w.computed_lines();
        assert!(
            lines.iter().flatten().any(|v| v.is_finite()),
            "loaded pivots should have finite values"
        );
    }

    #[test]
    fn reset_to_demo_restores_demo_bars() {
        let mut w = IndicatorWidget::new("IndSMA", "SMA", 0, 0, 200, 90);
        w.populate_from_csv(SAMPLE_CSV).unwrap();
        assert!(w.loaded_from_csv());
        w.reset_to_demo();
        assert!(!w.loaded_from_csv());
        assert_eq!(w.bars.len(), 120);
        assert_eq!(w.bars, demo_bars(120));
    }

    #[test]
    fn widget_trait_load_csv_data_reaches_indicators() {
        let mut w = crate::create("IndSMA").expect("IndSMA exists");
        let n = w.load_csv_data(SAMPLE_CSV).expect("load via Widget trait");
        assert_eq!(n, 30);
    }
}

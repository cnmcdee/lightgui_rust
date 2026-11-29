//! The indicator widget: one `fdi` indicator drawn as a chart.
//!
//! Each of the 250 `Ind*` widgets is a standalone chart-like widget
//! holding an OHLCV series, a view (first/count, drag, crosshair) and
//! one indicator definition from `xframe-indicators` (see
//! `generator/ind_map.json` for the widget -> def mapping; the 50
//! widgets with no def render the bars and view with no computed
//! lines). The draw follows the C++ Ind widgets: white background,
//! grid, candles of the underlying series, indicator lines (or bars /
//! markers), legend, crosshair. The view model is the `XGraph` one
//! (`graph::PlotView`).
//!
//! Single-pane simplification: the C++ draws a `Pane` indicator in a
//! second pane below the price candles. This widget has one pane, so
//! for `Pane` indicators the pane scale is used for the grid and the
//! indicator lines, and the candles are not drawn (they would need
//! the price scale). Overlays and Markers share the candle scale, so
//! their candles are drawn.

use xframe_core::draw::{draw_text_at, draw_text_left, draw_triangle_down, draw_triangle_up};
use xframe_core::{DrawTarget, StyleManager};

use xframe_indicators::plot::{candle_scale, PlotArea};
use xframe_indicators::{find_def, parse_params, Bar, Indicator, Lines, PlotKind, Style as IndStyle};

use crate::graph::PlotView;
use crate::state::{button, Key, WidgetState};
use crate::widget::resolve_style;

/// Deterministic demo series (C++ `xframe::make_seeded_series(250)`):
/// a random walk from 100 with a fixed xorshift64 seed, so every
/// indicator widget shows the same bars.
pub fn demo_bars(n: usize) -> Vec<Bar> {
    let mut state: u64 = 0x9E3779B97F4A7C15;
    let mut next_u64 = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut price = 100.0f64;
    let mut bars = Vec::with_capacity(n);
    for i in 0..n {
        let drift = ((next_u64() % 2000) as f64 / 1000.0) - 1.0;
        let open = price;
        let close = (open + drift * 1.5).max(1.0);
        let high = open.max(close) + (next_u64() % 100) as f64 / 100.0;
        let low = (open.min(close) - (next_u64() % 100) as f64 / 100.0).max(0.5);
        let volume = 1000.0 + (next_u64() % 9000) as f64;
        bars.push(Bar::new(open, high, low, close, volume, i as i64));
        price = close;
    }
    bars
}

/// One indicator widget (the inner implementation; the `Widget` trait
/// impl lives on `archetypes::IndicatorWidget`, which delegates here).
pub struct IndicatorWidget {
    pub state: WidgetState,
    pub kind: String,
    /// The indicator definition, or `None` for the 50 widgets with no
    /// `fdi` def (they render bars + view only).
    pub indicator: Option<Indicator>,
    /// Registry line index for multi-line defs (e.g. Donchian Upper=0).
    pub line: Option<usize>,
    pub bars: Vec<Bar>,
    pub view: PlotView,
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
        IndicatorWidget {
            view: PlotView::new(state.bounds),
            state,
            kind: kind.to_string(),
            indicator,
            line: None,
            bars: demo_bars(250),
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
        self.view.reset(self.bars.len());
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
        target.set_foreground(0xffffff);
        target.fill_rect(b.x, b.y, b.w, b.h);
        // Grid + y labels (left gutter, as in XGraph).
        let step = PlotView::nice_step(hi - lo, 6);
        let mut v = (lo / step).ceil() * step;
        while v <= hi {
            let gy = self.view.y_at(v, lo, hi);
            target.set_foreground(0xe1e1e1);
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
        // Candles of the underlying series (overlay / marker / no-def
        // only — pane indicators use their own scale, see module docs).
        let show_candles = match &self.indicator {
            Some(ind) => ind.kind() != PlotKind::Pane,
            None => true,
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
                let col = if bar.close >= bar.open { 0x2a9d3f } else { 0xc0392b };
                target.set_foreground(col);
                let y_hi = self.view.y_at(bar.high, lo, hi);
                let y_lo = self.view.y_at(bar.low, lo, hi);
                target.draw_line(cx, y_hi, cx, y_lo);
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
                    for rect in
                        xframe_indicators::plot::bar_rects(ind.def(), &shown, &area, &self.bars)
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

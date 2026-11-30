//! Port of `tests/indicator_test.cpp` (numeric half) and
//! `tests/indicator_render_test.cpp` (geometry half).
//!
//! The C++ test renders every indicator onto a cairo surface and counts
//! palette-coloured pixels ("ink"). There is no cairo here, so the render
//! assertions are replaced by their geometric equivalent: the computed
//! line/bar/marker geometry must land inside the target pane with the
//! indicator's palette colour. The numeric assertions — finite values,
//! pattern firing, crafted-bar detection, bounded-oscillator ranges —
//! are ported verbatim, on the same data: `tests/data/SPY_fake_long.csv`
//! (copied from the C repo) and the same seeded `make_gapped_bars`
//! generator.

use std::fs;
use xframe_indicators::plot::{candle_scale, PlotArea};
use xframe_indicators::{
    all_defs, find_def, indicator_names, make_indicator, Bar, Indicator, PlotKind,
};

// ------------------------------------------------------------ test data

fn load_csv(path: &str) -> Vec<Bar> {
    let text = fs::read_to_string(path).expect("read SPY_fake_long.csv");
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if n == 0 {
            continue; // header
        }
        let f: Vec<&str> = line.split(',').collect();
        let get = |i: usize| -> f64 { f.get(i).and_then(|s| s.parse().ok()).unwrap_or(0.0) };
        out.push(Bar {
            volume: get(1),
            open: get(2),
            close: get(3),
            high: get(4),
            low: get(5),
            time: get(6) as i64,
        });
    }
    out
}

/// Port of the C++ test's `make_gapped_bars`: xorshift64* with the same
/// seed, 3000 bars, forced doji every 37 bars, big bodies every 53.
fn make_gapped_bars() -> Vec<Bar> {
    let mut s: u64 = 88172645463325252;
    let mut rnd = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / 9007199254740992.0
    };
    let mut out = Vec::new();
    let mut price = 100.0;
    for i in 0..3000 {
        let gap = (rnd() - 0.5) * 1.6;
        let open = price + gap;
        let mut body = (rnd() - 0.48) * 3.0;
        if i % 37 == 0 {
            body = (rnd() - 0.5) * 0.06; // forced doji
        }
        if i % 53 == 0 {
            body = (if rnd() > 0.5 { 1.0 } else { -1.0 }) * (2.5 + rnd());
        }
        let close = open + body;
        let high = open.max(close) + rnd() * 0.9;
        let low = open.min(close) - rnd() * 0.9;
        let volume = 1000.0 + rnd() * 40000.0;
        let time = i as i64 * 60_000_000_000;
        out.push(Bar { open, high, low, close, volume, time });
        price = close;
        if price < 20.0 {
            price = 100.0;
        }
    }
    out
}

fn spy_bars() -> Vec<Bar> {
    load_csv("tests/data/SPY_fake_long.csv")
}

// ------------------------------------------------------------ registry

#[test]
fn registry_has_250_unique_indicators() {
    let defs = all_defs();
    assert_eq!(defs.len(), 250);
    let names = indicator_names();
    assert_eq!(names.len(), 250);
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 250, "indicator names must be unique");
    assert!(find_def("SMA").is_some());
    assert!(find_def("RSI").is_some());
    assert!(find_def("Doji").is_some());
    assert!(find_def("No Such Indicator").is_none());
    // Every def's function is callable and its defaults parse.
    for d in defs {
        let params = xframe_indicators::parse_params(d.defaults);
        let ind = Indicator::new(d, params);
        assert!(!ind.name().is_empty());
    }
}

#[test]
fn make_indicator_spec_parsing() {
    // No params -> defaults.
    let sma = make_indicator("SMA").unwrap();
    assert_eq!(sma.params(), &[20.0]);
    // Positional override keeps the remaining defaults (C++ merge).
    let t3 = make_indicator("T3(10)").unwrap();
    assert_eq!(t3.params(), &[10.0, 0.7]);
    let t3b = make_indicator("T3(10, 0.5)").unwrap();
    assert_eq!(t3b.params(), &[10.0, 0.5]);
    // Extra params are appended.
    let alma = make_indicator("ALMA(9, 0.85, 6, 99)").unwrap();
    assert_eq!(alma.params(), &[9.0, 0.85, 6.0, 99.0]);
    // Whitespace tolerated.
    assert!(make_indicator("  RSI(14) ").is_ok());
    assert!(make_indicator("Nope").is_err());
    assert!(make_indicator("Nope(1,2)").is_err());
}

// ------------------------------------------------------------ helpers

#[test]
fn helper_exact_values_and_nan_warmup() {
    use xframe_indicators::{ema_s, rsi_s, sma_s};
    let closes = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
    let sma3 = sma_s(&closes, 3);
    // NaN until the window fills, then exact means.
    assert!(sma3[0].is_nan() && sma3[1].is_nan());
    assert_eq!(sma3[2], 2.0);
    assert_eq!(sma3[9], 9.0);
    // EMA seeds on the first finite value and emits from index n-1.
    let ema3 = ema_s(&closes, 3);
    assert!(ema3[0].is_nan() && ema3[1].is_nan());
    assert!(ema3[2].is_finite());
    // RSI on a rising series trends to 100; warm-up is NaN.
    let rsi = rsi_s(&closes, 3);
    assert!(rsi[0].is_nan() && rsi[1].is_nan() && rsi[2].is_nan());
    assert!(rsi[9] > 99.0);
    // Non-finite inputs are skipped, never averaged in.
    let gappy = vec![1.0, f64::NAN, 3.0, 4.0, 5.0];
    let s = sma_s(&gappy, 3);
    assert!(s[2].is_nan(), "window with a NaN must not emit");
    assert_eq!(s[4], 4.0, "3 finite values in the window");
}

#[test]
fn combine_scale_shift_diff() {
    use xframe_indicators::{combine, diff_s, scale_s, shift_s};
    let a = vec![1.0, 2.0, f64::NAN, 4.0];
    let b = vec![10.0, 20.0, 30.0, 0.0];
    // NaN-aware series comparison (assert_eq! fails on NaN != NaN).
    fn assert_series_eq(got: &[f64], want: &[f64]) {
        assert_eq!(got.len(), want.len(), "series length");
        for (i, (g, w)) in got.iter().zip(want.iter()).enumerate() {
            if w.is_nan() {
                assert!(g.is_nan(), "index {i}: expected NaN, got {g}");
            } else {
                assert_eq!(*g, *w, "index {i}");
            }
        }
    }

    assert_series_eq(&combine(&a, &b, '+'), &[11.0, 22.0, f64::NAN, 4.0]);
    assert!(combine(&a, &b, '/')[3].is_nan()); // divide by zero -> NaN
    assert_series_eq(&scale_s(&a, 2.0), &[2.0, 4.0, f64::NAN, 8.0]);
    assert_series_eq(&shift_s(&a, 1), &[f64::NAN, 1.0, 2.0, f64::NAN]);
    assert_series_eq(&diff_s(&a, 1), &[f64::NAN, 1.0, f64::NAN, f64::NAN]);
    // atof / parse_params mirror std::atof.
    assert_eq!(xframe_indicators::parse_params("20,0.7"), vec![20.0, 0.7]);
    assert_eq!(xframe_indicators::parse_params(""), Vec::<f64>::new());
    assert_eq!(xframe_indicators::atof("abc"), 0.0);
    assert_eq!(xframe_indicators::atof("12.5x"), 12.5);
}

// ------------------------------------------------- all-250 numeric sweep
// Mirrors steps 1-2 of the C++ test (compute + draw), with geometry in
// place of cairo pixels.

#[test]
fn all_250_compute_and_draw_geometry() {
    let bars = spy_bars();
    assert!(bars.len() >= 200, "only {} bars loaded", bars.len());
    let gapped = make_gapped_bars();
    assert_eq!(gapped.len(), 3000);
    const VISIBLE: usize = 400;
    let begin = bars.len() - VISIBLE;
    let (lo, hi) = candle_scale(&bars, begin, VISIBLE);

    let mut failed: Vec<String> = Vec::new();
    let mut nofire: Vec<String> = Vec::new();
    for def in all_defs() {
        let ind = make_indicator(def.name).unwrap();
        let lines = ind.compute(&bars);
        let mut finite = 0usize;
        let mut fired = 0usize;
        for s in &lines {
            for &v in s {
                if v.is_finite() {
                    finite += 1;
                }
                if def.kind == PlotKind::Markers && v != 0.0 && v.is_finite() {
                    fired += 1;
                }
            }
        }
        // Patterns also run on the gapped series.
        let mut rbegin = begin;
        let mut rbars = &bars;
        let mut rlo = lo;
        let mut rhi = hi;
        if def.kind == PlotKind::Markers {
            let gl = ind.compute(&gapped);
            let mut gfired = 0usize;
            let mut last_fire = 0usize;
            if !gl.is_empty() {
                for (i, &v) in gl[0].iter().enumerate() {
                    if v != 0.0 && v.is_finite() {
                        gfired += 1;
                        last_fire = i;
                    }
                }
            }
            fired += gfired;
            if gfired > 0 {
                rbars = &gapped;
                rbegin = last_fire.saturating_sub(VISIBLE - 1);
                let (glo, ghi) = candle_scale(&gapped, rbegin, VISIBLE);
                rlo = glo;
                rhi = ghi;
            }
        }
        // Geometry in place of cairo ink: the draw must produce points
        // inside the target area, in the indicator's palette colour.
        // (Markers draw triangles, not lines; Bars draw rectangles.)
        let is_pane = def.kind == PlotKind::Pane;
        let area = if is_pane {
            PlotArea::new(4.0, 206.0, 472.0, 90.0, rbegin, VISIBLE, rlo, rhi)
        } else {
            PlotArea::new(4.0, 4.0, 472.0, 292.0, rbegin, VISIBLE, rlo, rhi)
        };
        let mut geom = 0usize;
        if def.kind == PlotKind::Markers {
            let marks = ind.markers(&area, rbars);
            for mk in &marks {
                assert!(mk.cx >= area.x && mk.cx <= area.x + area.w, "{} marker x out of area", def.name);
                assert!(mk.py >= area.y && mk.py <= area.y + area.h, "{} marker y out of area", def.name);
            }
            if fired == 0 {
                nofire.push(def.name.to_string());
            } else if marks.is_empty() {
                failed.push(format!("{} (fired but drew nothing)", def.name));
            }
            continue;
        }
        let pts = ind.line_points(&area, rbars);
        for lp in &pts {
            for &(x, y) in &lp.points {
                assert!(x >= area.x && x <= area.x + area.w, "{} point x out of area", def.name);
                // Panes self-scale, so their points must be in-bounds.
                // Overlays use the price scale, and a band/channel can
                // legitimately exceed the price range (Bollinger upper
                // = mid + 2σ) — the C++ draws those outside the area
                // too (its test counts ink, it never asserts in-bounds).
                // For overlays, require only a finite y.
                if def.kind == PlotKind::Pane {
                    assert!(y >= area.y - 1.0 && y <= area.y + area.h + 1.0, "{} point y out of area", def.name);
                } else {
                    assert!(y.is_finite(), "{} point y not finite", def.name);
                }
                geom += 1;
            }
            // Colour must be a palette colour.
            assert!(
                xframe_indicators::plot::PLOT_PALETTE.contains(&lp.color),
                "{} line colour not in palette",
                def.name
            );
        }
        if def.style == xframe_indicators::Style::Bars {
            let rects = xframe_indicators::plot::bar_rects(def, &ind.compute(rbars), &area, rbars);
            geom += rects.len();
        }
        if finite == 0 {
            failed.push(format!("{} (no finite values)", def.name));
        } else if geom == 0 {
            failed.push(format!("{} (computed but drew nothing)", def.name));
        }
    }
    eprintln!("nofire patterns ({}): {:?}", nofire.len(), nofire);
    assert!(failed.is_empty(), "failures:\n{}", failed.join("\n"));
}

// ------------------------------------------------------- crafted patterns

fn mk(o: f64, h: f64, l: f64, c: f64) -> Bar {
    Bar { open: o, high: h, low: l, close: c, volume: 1000.0, time: 0 }
}

#[test]
fn crafted_pattern_detection() {
    // (name, bars, index, expected sign) — verbatim from indicator_test.cpp.
    let cases: Vec<(&str, Vec<Bar>, usize, f64)> = vec![
        ("Doji", vec![mk(100.0, 101.0, 99.0, 100.05)], 0, 1.0),
        ("Engulfing", vec![mk(102.0, 102.5, 99.5, 100.0), mk(99.5, 103.0, 99.0, 102.5)], 1, 1.0),
        ("Hammer", vec![mk(100.0, 100.5, 96.5, 97.0), mk(100.0, 100.5, 96.8, 100.4)], 1, 1.0),
        ("Morning Star", vec![mk(110.0, 110.5, 99.5, 100.0), mk(98.0, 98.8, 97.5, 98.5), mk(99.0, 107.5, 98.5, 107.0)], 2, 1.0),
        ("Shooting Star", vec![mk(100.0, 101.0, 99.0, 100.8), mk(102.0, 105.0, 101.9, 102.15)], 1, -1.0),
        ("Takuri", vec![mk(100.0, 101.3, 99.7, 101.0), mk(101.0, 102.3, 100.7, 102.0), mk(102.0, 103.3, 101.7, 103.0), mk(100.0, 100.4, 97.5, 100.3)], 3, 1.0),
        ("Thrusting", vec![mk(100.0, 110.4, 99.6, 110.0), mk(111.0, 111.3, 106.5, 107.0)], 1, -1.0),
        ("Two Crows", vec![mk(100.0, 110.4, 99.6, 110.0), mk(112.0, 112.3, 107.6, 108.0), mk(111.0, 111.3, 104.6, 105.0)], 2, -1.0),
        ("Concealing Baby Swallow", vec![mk(110.0, 110.2, 103.8, 104.0), mk(103.0, 103.4, 98.6, 99.0), mk(100.5, 101.0, 96.6, 97.0), mk(102.0, 102.3, 94.7, 95.0)], 3, 1.0),
        ("Kicking By Length", vec![mk(103.0, 103.2, 99.8, 100.0), mk(106.0, 112.2, 105.8, 112.0)], 1, 1.0),
        ("Gap Side Side White", vec![mk(100.0, 101.3, 99.7, 101.0), mk(103.0, 105.4, 102.5, 105.0), mk(103.1, 106.3, 102.9, 106.0)], 2, 1.0),
        ("Piercing Line", vec![mk(110.0, 110.5, 99.5, 100.0), mk(99.0, 106.5, 98.8, 106.0)], 1, 1.0),
        ("Dark Cloud Cover", vec![mk(100.0, 110.5, 99.5, 110.0), mk(111.0, 111.5, 103.5, 104.0)], 1, -1.0),
        ("Three White Soldiers", vec![mk(100.0, 104.5, 99.5, 104.0), mk(103.0, 107.5, 102.5, 107.0), mk(106.0, 110.5, 105.5, 110.0)], 2, 1.0),
        ("Abandoned Baby", vec![mk(110.0, 110.5, 99.5, 100.0), mk(97.0, 97.3, 96.7, 97.05), mk(99.0, 106.5, 98.5, 106.0)], 2, 1.0),
        ("Kicking", vec![mk(105.0, 105.2, 99.8, 100.0), mk(107.0, 112.2, 106.8, 112.0)], 1, 1.0),
        ("Tristar", vec![mk(100.0, 100.6, 99.4, 100.0), mk(102.0, 102.6, 101.4, 102.0), mk(100.0, 100.6, 99.4, 100.0)], 2, -1.0),
    ];
    let mut mismatches = Vec::new();
    for (name, seq, at, sign) in cases {
        let ind = make_indicator(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        let lines = ind.compute(&seq);
        let got = lines.first().and_then(|s| s.get(at)).copied().unwrap_or(0.0);
        let ok = (sign > 0.0 && got > 0.0) || (sign < 0.0 && got < 0.0);
        if !ok {
            mismatches.push(format!("{name} at {at}: got {got:+}"));
        }
    }
    assert!(mismatches.is_empty(), "crafted mismatches:\n{}", mismatches.join("\n"));
}

#[test]
fn bounded_oscillator_ranges() {
    let bars = spy_bars();
    let checks = [
        ("RSI", 0.0, 100.0),
        ("Stochastic Fast", 0.0, 100.0),
        ("Williams %R", -100.0, 0.0),
        ("MFI", 0.0, 100.0),
        ("Stochastic RSI", 0.0, 100.0),
    ];
    let mut bad = Vec::new();
    for (name, lo, hi) in checks {
        let ind = make_indicator(name).unwrap();
        let lines = ind.compute(&bars);
        let mut any = false;
        let mut ok = true;
        for s in &lines {
            for &v in s {
                if v.is_finite() {
                    any = true;
                    if v < lo - 1e-6 || v > hi + 1e-6 {
                        ok = false;
                    }
                }
            }
        }
        if !ok || !any {
            bad.push(format!("{name} range [{lo}, {hi}] ok={ok} any={any}"));
        }
    }
    assert!(bad.is_empty(), "range failures:\n{}", bad.join("\n"));
}

// ------------------------------------------------- render-test geometry
// Port of tests/indicator_render_test.cpp: the SMA's palette-blue line
// must appear in the price pane, and palette-coloured points must appear
// in the oscillator pane strip (RSI/MACD live there). Geometry in place
// of cairo pixels.

#[test]
fn render_test_geometry_sma_and_rsi_panes() {
    let bars = spy_bars();
    let (lo, hi) = candle_scale(&bars, 0, bars.len());
    // Price pane (top 2/3) and oscillator strip (bottom 1/3), mirroring
    // the C++ test's 1000x700 layout split at 0.66.
    let price = PlotArea::new(4.0, 4.0, 992.0, 462.0, 0, bars.len(), lo, hi);
    let pane = PlotArea::new(4.0, 470.0, 992.0, 226.0, 0, bars.len(), lo, hi);
    let sma = make_indicator("SMA(20)").unwrap();
    let pts = sma.line_points(&price, &bars);
    assert_eq!(pts.len(), 1);
    assert!(!pts[0].points.is_empty());
    // Palette blue (SMA line colour 0).
    assert_eq!(pts[0].color, [0.13, 0.35, 0.85]);
    assert!(pts[0].points.iter().all(|&(_, y)| y >= price.y && y <= price.y + price.h));
    assert!(pts[0].points.len() > 100, "SMA should plot most bars");
    // RSI + MACD in the oscillator pane.
    let rsi = make_indicator("RSI").unwrap();
    let rpts = rsi.line_points(&pane, &bars);
    assert!(!rpts[0].points.is_empty());
    assert!(rpts[0].points.iter().all(|&(_, y)| y >= pane.y - 1.0 && y <= pane.y + pane.h + 1.0));
    let macd = make_indicator("MACD").unwrap();
    let mpts = macd.line_points(&pane, &bars);
    assert_eq!(mpts.len(), 2, "MACD plots line + signal");
    assert!(mpts.iter().all(|lp| !lp.points.is_empty()));
}

#[test]
fn line_color_override_and_params() {
    // Getter/setter pass: line colour override + parameter accessors.
    let bars = load_csv("tests/data/SPY_fake_long.csv");
    let area = PlotArea::new(4.0, 4.0, 472.0, 292.0, 0, 60, 0.0, 300.0);
    let mut sma = make_indicator("SMA").unwrap();
    let def_color = sma.get_line_color();
    assert_eq!(sma.color(), def_color);
    assert_eq!(sma.get_param(0), Some(20.0));
    let pts0 = sma.line_points(&area, &bars);
    assert!(!pts0.is_empty());
    assert_eq!(pts0[0].color, xframe_indicators::plot::line_color(def_color, 0));
    sma.set_line_color(3);
    assert_eq!(sma.get_line_color(), 3);
    let pts1 = sma.line_points(&area, &bars);
    assert_eq!(pts1[0].color, xframe_indicators::plot::line_color(3, 0));
    assert_ne!(pts1[0].color, pts0[0].color);
    // Parameters: a different period recomputes the lines (no desync:
    // compute() re-derives from params on every call).
    sma.set_param(0, 5.0);
    assert_eq!(sma.get_param(0), Some(5.0));
    let pts2 = sma.line_points(&area, &bars);
    assert_ne!(pts2[0].points, pts0[0].points);
    sma.set_params(vec![20.0]);
    assert_eq!(sma.get_param(0), Some(20.0));
    assert_eq!(sma.get_param(99), None);
    sma.set_param(99, 1.0); // out of range: no-op, no panic
    assert_eq!(sma.get_param(99), None);
}

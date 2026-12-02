//! Stock chart CSV tests: parsing, derived series, per-kind population,
//! clear/populate refresh, two-symbol ratio/spread, and headless renders
//! proving the loaded CSV data actually plots (vs the blank template —
//! a fresh chart has no series at all, so any series-coloured pixel is
//! CSV data on screen).

use xframe_core::{Canvas, StyleManager};
use xframe_widgets::archetypes::ChartWidget;
use xframe_widgets::csv::{
    accum_dist_line, closes, heikin_ashi_bars, money_flow_line, obv_line, parse_ohlcv_csv,
    renko_bars, volume_profile, volumes, vwap_line,
};
use xframe_widgets::graph::SeriesKind;
use xframe_widgets::{create, Widget, XGraph};

const CSV5: &str = "date,open,high,low,close,volume
2026-01-05,10,12,9,11,100
2026-01-06,11,13,10,12,200
2026-01-07,12,12,11,11,150
";

const SAMPLE_CSV: &str = include_str!("../../xframe-demo/examples/data/sample-ohlcv.csv");

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn parse_header_and_rows() {
    let rows = parse_ohlcv_csv(CSV5).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].date, "2026-01-05");
    assert!(approx(rows[0].open, 10.0));
    assert!(approx(rows[2].close, 11.0));
    assert!(approx(rows[2].volume, 150.0));
    assert_eq!(closes(&rows), vec![11.0, 12.0, 11.0]);
    assert_eq!(volumes(&rows), vec![100.0, 200.0, 150.0]);
}

#[test]
fn parse_no_header_volume_optional_comments_blanks() {
    let text = "# comment\n\n2026-01-05,10,12,9,11\n2026-01-06, 11 , 13 , 10 , 12\n";
    let rows = parse_ohlcv_csv(text).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(approx(rows[0].volume, 0.0));
    assert!(approx(rows[1].close, 12.0));
}

#[test]
fn parse_date_formats() {
    for date in [
        "2026-01-05",
        "2026/01/05",
        "20260105",
        "1767571200",
        "2026-01-05 09:30:00",
    ] {
        let text = format!("{},10,12,9,11,100\n", date);
        assert!(parse_ohlcv_csv(&text).is_ok(), "date {}", date);
    }
    let bad = "05/01/2026,10,12,9,11,100\n";
    assert!(parse_ohlcv_csv(bad).is_err());
}

#[test]
fn parse_errors_name_the_line() {
    // Too few columns on line 3.
    let e = parse_ohlcv_csv(
        "date,open,high,low,close,volume\n2026-01-05,10,12,9,11,100\n2026-01-06,11,13\n",
    )
    .unwrap_err();
    assert!(e.contains("line 3"), "{}", e);
    // Non-numeric close on line 2.
    let e = parse_ohlcv_csv("2026-01-05,10,12,9,xx,100\n").unwrap_err();
    assert!(e.contains("line 1"), "{}", e);
    // Empty / header-only.
    assert!(parse_ohlcv_csv("").is_err());
    assert!(parse_ohlcv_csv("date,open,high,low,close,volume\n").is_err());
}

#[test]
fn parse_sample_file() {
    let rows = parse_ohlcv_csv(SAMPLE_CSV).unwrap();
    assert_eq!(rows.len(), 30);
    assert_eq!(rows[0].date, "2026-01-05");
    assert_eq!(rows[29].date, "2026-02-13");
    assert!(rows.iter().all(|r| r.high >= r.open.max(r.close)));
    assert!(rows.iter().all(|r| r.low <= r.open.min(r.close)));
}

#[test]
fn derived_series_math() {
    let rows = parse_ohlcv_csv(CSV5).unwrap();
    // VWAP: typicals 10.6667 / 11.6667 / 11.3333.
    let v = vwap_line(&rows);
    assert!(approx(v[0], 32.0 / 3.0));
    assert!(approx(v[1], 3400.0 / 300.0));
    assert!(approx(v[2], 5100.0 / 450.0));
    // OBV: 100, +200, -150.
    assert_eq!(obv_line(&rows), vec![100.0, 300.0, 150.0]);
    // A/D: 100/3, +200/3, -150.
    let ad = accum_dist_line(&rows);
    assert!(approx(ad[0], 100.0 / 3.0));
    assert!(approx(ad[1], 100.0));
    assert!(approx(ad[2], -50.0));
    // Money flow is the per-bar (non-cumulative) value.
    let mf = money_flow_line(&rows);
    assert!(approx(mf[0], 100.0 / 3.0));
    assert!(approx(mf[1], 200.0 / 3.0));
    assert!(approx(mf[2], -150.0));
    // Heikin-Ashi, hand-computed.
    let ha = heikin_ashi_bars(&rows);
    assert!(approx(ha[0].open, 10.0) && approx(ha[0].close, 10.5));
    assert!(approx(ha[0].high, 12.0) && approx(ha[0].low, 9.0));
    assert!(approx(ha[1].open, 10.25) && approx(ha[1].close, 11.5));
    assert!(approx(ha[2].open, 10.875) && approx(ha[2].close, 11.5));
    // Renko, brick 1.0: up brick then down brick.
    let rk = renko_bars(&rows, 1.0);
    assert_eq!(rk.len(), 2);
    assert!(approx(rk[0].open, 11.0) && approx(rk[0].close, 12.0));
    assert!(approx(rk[1].open, 12.0) && approx(rk[1].close, 11.0));
    // Volume profile, 2 bins over [9, 13]: [100, 350].
    let (vols, labels) = volume_profile(&rows, 2);
    assert_eq!(vols, vec![100.0, 350.0]);
    assert_eq!(labels, vec!["9-11".to_string(), "11-13".to_string()]);
}

/// The 23 stock kinds that plot a data series: (widget name, kind tag).
const DATA_KINDS: &[(&str, &str)] = &[
    ("StockAccumulationDistribution", "AccumulationDistribution"),
    ("StockAreaChart", "AreaChart"),
    ("StockBaselineChart", "BaselineChart"),
    ("StockCandlestickChart", "CandlestickChart"),
    ("StockCorrelationView", "CorrelationView"),
    ("StockHeikinAshi", "HeikinAshi"),
    ("StockHollowCandles", "HollowCandles"),
    ("StockIndexedComparison", "IndexedComparison"),
    ("StockLineChart", "LineChart"),
    ("StockMoneyFlowChart", "MoneyFlowChart"),
    ("StockMultiSymbolChart", "MultiSymbolChart"),
    ("StockOBVChart", "OBVChart"),
    ("StockOHLCBarChart", "OHLCBarChart"),
    ("StockOverlayChart", "OverlayChart"),
    ("StockRatioChart", "RatioChart"),
    ("StockRelativePerformance", "RelativePerformance"),
    ("StockRenko", "Renko"),
    ("StockSectorComparison", "SectorComparison"),
    ("StockSpreadChart", "SpreadChart"),
    ("StockVWAP", "VWAP"),
    ("StockVolumeBars", "VolumeBars"),
    ("StockVolumeCandles", "VolumeCandles"),
    ("StockVolumeProfile", "VolumeProfile"),
];

/// The 14 drawing/annotation kinds: no data input, CSV load must fail.
const DRAWING_KINDS: &[&str] = &[
    "StockArrow",
    "StockBrush",
    "StockEllipse",
    "StockFibExtension",
    "StockFibRetracement",
    "StockHorizontalLine",
    "StockMeasureTool",
    "StockParallelChannel",
    "StockPitchfork",
    "StockPriceLabel",
    "StockRectangle",
    "StockTextAnnotation",
    "StockTrendline",
    "StockVerticalLine",
];

#[test]
fn every_data_kind_plots_the_sample_csv() {
    for (name, kind) in DATA_KINDS {
        let mut w = create(name).unwrap_or_else(|| panic!("no widget {}", name));
        assert_eq!(w.kind(), *kind);
        let n = w
            .load_csv_data(SAMPLE_CSV)
            .unwrap_or_else(|e| panic!("{} failed to load CSV: {}", name, e));
        assert_eq!(n, 30, "{}", name);
    }
}

#[test]
fn drawing_kinds_reject_csv() {
    for name in DRAWING_KINDS {
        let mut w = create(name).unwrap();
        assert!(w.load_csv_data(SAMPLE_CSV).is_err(), "{}", name);
    }
    // A non-chart widget rejects CSV too (default trait method).
    let mut b = create("GtkButton").unwrap();
    assert!(b.load_csv_data(SAMPLE_CSV).is_err());
}

#[test]
fn populate_series_shapes() {
    // VWAP plots two series: candles + the VWAP line.
    let mut vwap = ChartWidget::new("StockVWAP", "VWAP", 0, 0, 400, 300);
    assert_eq!(vwap.populate_from_csv(SAMPLE_CSV).unwrap(), 30);
    assert_eq!(vwap.graph.series.len(), 2);
    assert_eq!(vwap.graph.series[0].kind, SeriesKind::Candlesticks);
    assert_eq!(vwap.graph.series[1].name, "VWAP");
    assert_eq!(vwap.graph.series[1].kind, SeriesKind::Line);
    // VolumeProfile plots 10 volume bars with price-bin labels.
    let mut vp = ChartWidget::new("StockVolumeProfile", "VolumeProfile", 0, 0, 400, 300);
    assert_eq!(vp.populate_from_csv(SAMPLE_CSV).unwrap(), 30);
    assert_eq!(vp.graph.series[0].kind, SeriesKind::Bars);
    assert_eq!(vp.graph.series[0].len(), 10);
    assert_eq!(vp.graph.x_labels.len(), 10);
    // IndexedComparison plots closes indexed to 100 at the first bar.
    let mut idx = ChartWidget::new(
        "StockIndexedComparison",
        "IndexedComparison",
        0,
        0,
        400,
        300,
    );
    idx.populate_from_csv(SAMPLE_CSV).unwrap();
    assert!(approx(idx.graph.series[0].line[0], 100.0));
    // Renko plots bricks, not the 30 input bars.
    let mut rk = ChartWidget::new("StockRenko", "Renko", 0, 0, 400, 300);
    rk.populate_from_csv(SAMPLE_CSV).unwrap();
    assert_eq!(rk.graph.series[0].kind, SeriesKind::Candlesticks);
    assert!(!rk.graph.series[0].bars.is_empty());
    // A failed load leaves the previous data in place.
    let before = rk.graph.series[0].len();
    assert!(rk.populate_from_csv("nonsense\n").is_err());
    assert_eq!(rk.graph.series[0].len(), before);
}

#[test]
fn clear_then_populate_refresh() {
    let mut w = ChartWidget::new("StockCandlestickChart", "CandlestickChart", 0, 0, 400, 300);
    w.populate_from_csv(SAMPLE_CSV).unwrap();
    assert_eq!(w.graph.series.len(), 1);
    assert_eq!(w.graph.x_labels.len(), 30);
    // Re-populating replaces, never accumulates.
    w.populate_from_csv(CSV5).unwrap();
    assert_eq!(w.graph.series.len(), 1);
    assert_eq!(w.graph.series[0].len(), 3);
    assert_eq!(w.graph.x_labels.len(), 3);
    // Clear drops series and labels.
    w.clear_data();
    assert!(w.graph.series.is_empty());
    assert!(w.graph.x_labels.is_empty());
}

#[test]
fn volume_y_range_contains_zero() {
    // Bars draw from the zero line: the range must contain 0, or the
    // bars overflow the plot area below the axis.
    let mut g = XGraph::new("XGraph", 0, 0, 400, 300);
    g.load_volume_csv("v", SAMPLE_CSV).unwrap();
    let (lo, hi) = g.y_range();
    assert!(lo < 0.0, "lo {}", lo);
    assert!(hi > 1_000_000.0, "hi {}", hi);
}

#[test]
fn two_symbol_ratio_and_spread() {
    let mut g = XGraph::new("XGraph", 0, 0, 400, 300);
    assert!(g.add_ratio_line().is_err());
    g.load_ohlcv_csv("A", SAMPLE_CSV, true).unwrap();
    g.add_ohlc_csv("B", SAMPLE_CSV, true).unwrap();
    let n = g.add_ratio_line().unwrap();
    assert_eq!(n, 30);
    assert!(g.series[2].line.iter().all(|v| approx(*v, 1.0)));
    g.add_spread_line().unwrap();
    assert!(g.series[3].line.iter().all(|v| approx(*v, 0.0)));
}

fn canvas(w: i32, h: i32) -> (Canvas, StyleManager) {
    (Canvas::new(w, h), StyleManager::new())
}

#[test]
fn csv_data_renders_and_blank_chart_does_not() {
    // Blank (template) chart: no series, so no series-coloured pixels.
    let (mut target, mut styles) = canvas(400, 300);
    let blank = ChartWidget::new("StockCandlestickChart", "CandlestickChart", 0, 0, 400, 300);
    blank.draw(&mut target, &mut styles);
    let blank_candles = target.count_pixels(0x009600) + target.count_pixels(0xc81e1e);
    assert_eq!(blank_candles, 0);

    // Same widget + CSV: candle bodies and wicks are on screen.
    let (mut target, mut styles) = canvas(400, 300);
    let mut w = ChartWidget::new("StockCandlestickChart", "CandlestickChart", 0, 0, 400, 300);
    w.populate_from_csv(SAMPLE_CSV).unwrap();
    w.draw(&mut target, &mut styles);
    let candles = target.count_pixels(0x009600) + target.count_pixels(0xc81e1e);
    assert!(candles > 100, "candles painted: {}", candles);

    // Line chart: the close line is on screen in the kind's line colour.
    let (mut target, mut styles) = canvas(400, 300);
    let mut line = ChartWidget::new("StockLineChart", "LineChart", 0, 0, 400, 300);
    line.populate_from_csv(SAMPLE_CSV).unwrap();
    line.draw(&mut target, &mut styles);
    assert!(target.count_pixels(0x0064c8) > 50);

    // Volume bars: vertical bars in the kind's line colour.
    let (mut target, mut styles) = canvas(400, 300);
    let mut vol = ChartWidget::new("StockVolumeBars", "VolumeBars", 0, 0, 400, 300);
    vol.populate_from_csv(SAMPLE_CSV).unwrap();
    vol.draw(&mut target, &mut styles);
    assert!(target.count_pixels(0x0064c8) > 500);
}

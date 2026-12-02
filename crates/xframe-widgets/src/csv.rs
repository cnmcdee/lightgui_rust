//! OHLCV CSV loading for the stock chart widgets (`XGraph` / `ChartWidget`).
//!
//! # CSV format
//!
//! One bar per line, comma-separated, in this column order:
//!
//! ```text
//! date,open,high,low,close,volume
//! 2026-01-05,100.00,101.20,99.10,100.80,850000
//! ```
//!
//! * A header row is optional: the first non-blank line is skipped when
//!   its second field is not a number (so `date,open,high,low,close,volume`
//!   is recognised as a header, and a file without one just works).
//! * `volume` is optional and defaults to `0.0` when the column is absent.
//!   Columns after `volume` are ignored.
//! * Blank lines and lines starting with `#` are skipped. Surrounding
//!   whitespace and surrounding double quotes on a field are stripped.
//! * `date` is kept verbatim as the chart's x-axis label. It must look
//!   like a date: `YYYY-MM-DD`, `YYYY/MM/DD`, `YYYYMMDD`, epoch seconds
//!   (all digits, 9+), or a date followed by a time
//!   (`YYYY-MM-DD HH:MM:SS`). Anything else is an error naming the line.
//! * The four prices must parse as finite numbers. A bad row is an error
//!   naming its line number — the whole load fails, nothing is plotted
//!   half-way (callers clear-then-load, so a failed load leaves the
//!   previous data in place only if they loaded into a fresh chart; see
//!   `XGraph::load_ohlcv_csv`).
//!
//! No network, no live market data: the repo's sample file is
//! `crates/xframe-demo/examples/data/sample-ohlcv.csv` (30 weekday bars,
//! 2026-01-05..2026-02-13). Derived series below (VWAP, OBV, Heikin-Ashi,
//! Renko, ...) are computed from the loaded rows, never fetched.

use crate::graph::{PlotView, XGraphBar};

/// One OHLCV row: the `date` label plus the four prices and volume.
#[derive(Debug, Clone, PartialEq)]
pub struct OhlcvRow {
    /// Date label, kept verbatim (also used as the x-axis label).
    pub date: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    /// 0.0 when the CSV has no volume column.
    pub volume: f64,
}

/// Does `s` look like a date (see the module docs)?
fn looks_like_date(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        // YYYYMMDD, or epoch seconds (9+ digits).
        return s.len() == 8 || s.len() >= 9;
    }
    let b = s.as_bytes();
    if b.len() < 10 {
        return false;
    }
    let date_ok = b[0..4].iter().all(|c| c.is_ascii_digit())
        && (b[4] == b'-' || b[4] == b'/')
        && b[5..7].iter().all(|c| c.is_ascii_digit())
        && (b[7] == b'-' || b[7] == b'/')
        && b[8..10].iter().all(|c| c.is_ascii_digit());
    if !date_ok {
        return false;
    }
    // Anything after the date must be a time separator (space or 'T').
    b.len() == 10 || b[10] == b' ' || b[10] == b'T'
}

/// Parse OHLCV CSV text into rows. See the module docs for the format;
/// errors name the offending line number.
pub fn parse_ohlcv_csv(text: &str) -> Result<Vec<OhlcvRow>, String> {
    let mut rows: Vec<OhlcvRow> = Vec::new();
    let mut seen_row = false;
    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line
            .split(',')
            .map(|f| f.trim().trim_matches('"'))
            .collect();
        if !seen_row {
            seen_row = true;
            // Header row: the open field is not a number.
            if fields.len() < 2 || fields[1].parse::<f64>().is_err() {
                continue;
            }
        }
        if fields.len() < 5 {
            return Err(format!(
                "line {}: expected at least 5 columns (date,open,high,low,close), got {}",
                line_no,
                fields.len()
            ));
        }
        let date = fields[0];
        if !looks_like_date(date) {
            return Err(format!(
                "line {}: bad date {:?} (expected YYYY-MM-DD, YYYY/MM/DD, YYYYMMDD, or epoch seconds)",
                line_no, date
            ));
        }
        let num = |i: usize| -> Result<f64, String> {
            match fields[i].parse::<f64>() {
                Ok(v) if v.is_finite() => Ok(v),
                _ => Err(format!(
                    "line {}: {:?} is not a finite number",
                    line_no, fields[i]
                )),
            }
        };
        let open = num(1)?;
        let high = num(2)?;
        let low = num(3)?;
        let close = num(4)?;
        let volume = if fields.len() >= 6 { num(5)? } else { 0.0 };
        rows.push(OhlcvRow {
            date: date.to_string(),
            open,
            high,
            low,
            close,
            volume,
        });
    }
    if rows.is_empty() {
        return Err("no data rows (empty file, or header only)".to_string());
    }
    Ok(rows)
}

/// Close prices, in row order.
pub fn closes(rows: &[OhlcvRow]) -> Vec<f64> {
    rows.iter().map(|r| r.close).collect()
}

/// Volumes, in row order.
pub fn volumes(rows: &[OhlcvRow]) -> Vec<f64> {
    rows.iter().map(|r| r.volume).collect()
}

/// Heikin-Ashi bars: `ha_close = (o+h+l+c)/4`,
/// `ha_open = (prev_ha_open + prev_ha_close)/2` (first bar: the raw open),
/// `ha_high = max(h, ha_open, ha_close)`, `ha_low = min(l, ha_open, ha_close)`.
pub fn heikin_ashi_bars(rows: &[OhlcvRow]) -> Vec<XGraphBar> {
    let mut out = Vec::with_capacity(rows.len());
    let mut prev_open = 0.0;
    let mut prev_close = 0.0;
    for (i, r) in rows.iter().enumerate() {
        let ha_close = (r.open + r.high + r.low + r.close) / 4.0;
        let ha_open = if i == 0 {
            r.open
        } else {
            (prev_open + prev_close) / 2.0
        };
        let ha_high = r.high.max(ha_open).max(ha_close);
        let ha_low = r.low.min(ha_open).min(ha_close);
        out.push(XGraphBar::new(ha_open, ha_high, ha_low, ha_close));
        prev_open = ha_open;
        prev_close = ha_close;
    }
    out
}

/// Fixed-brick Renko bars from the close series. The anchor starts at the
/// first close; each time the close moves one `brick` past the anchor a
/// brick is emitted (up: open=anchor, close=anchor+brick; down: the
/// mirror) and the anchor steps by `brick`. Returns no bricks for an
/// empty series or a non-positive brick; capped at 50,000 bricks so a
/// pathological brick size cannot blow up memory.
pub fn renko_bars(rows: &[OhlcvRow], brick: f64) -> Vec<XGraphBar> {
    let mut out = Vec::new();
    if rows.is_empty() || !brick.is_finite() || brick <= 0.0 {
        return out;
    }
    let mut anchor = rows[0].close;
    for r in rows {
        while r.close >= anchor + brick && out.len() < 50_000 {
            out.push(XGraphBar::new(
                anchor,
                anchor + brick,
                anchor,
                anchor + brick,
            ));
            anchor += brick;
        }
        while r.close <= anchor - brick && out.len() < 50_000 {
            out.push(XGraphBar::new(
                anchor,
                anchor,
                anchor - brick,
                anchor - brick,
            ));
            anchor -= brick;
        }
    }
    out
}

/// VWAP line: cumulative `typical * volume / cumulative volume`, with
/// `typical = (high + low + close) / 3`. Bars with zero volume fall back
/// to the typical price, so an all-zero-volume file still yields a line.
pub fn vwap_line(rows: &[OhlcvRow]) -> Vec<f64> {
    let mut out = Vec::with_capacity(rows.len());
    let mut cum_pv = 0.0;
    let mut cum_v = 0.0;
    for r in rows {
        let typical = (r.high + r.low + r.close) / 3.0;
        cum_pv += typical * r.volume;
        cum_v += r.volume;
        out.push(if cum_v > 0.0 { cum_pv / cum_v } else { typical });
    }
    out
}

/// On-Balance Volume: starts at the first bar's volume, then adds the
/// bar's volume when the close rose, subtracts it when the close fell,
/// unchanged on a flat close.
pub fn obv_line(rows: &[OhlcvRow]) -> Vec<f64> {
    let mut out = Vec::with_capacity(rows.len());
    let mut obv = 0.0;
    for (i, r) in rows.iter().enumerate() {
        if i == 0 {
            obv = r.volume;
        } else {
            let prev = rows[i - 1].close;
            if r.close > prev {
                obv += r.volume;
            } else if r.close < prev {
                obv -= r.volume;
            }
        }
        out.push(obv);
    }
    out
}

/// Chaikin money-flow multiplier for one bar: `((c-l)-(h-c))/(h-l)`,
/// 0 when `high == low`.
fn money_flow_multiplier(r: &OhlcvRow) -> f64 {
    if r.high != r.low {
        ((r.close - r.low) - (r.high - r.close)) / (r.high - r.low)
    } else {
        0.0
    }
}

/// Accumulation/Distribution line: the cumulative sum of
/// `multiplier * volume` per bar.
pub fn accum_dist_line(rows: &[OhlcvRow]) -> Vec<f64> {
    let mut out = Vec::with_capacity(rows.len());
    let mut ad = 0.0;
    for r in rows {
        ad += money_flow_multiplier(r) * r.volume;
        out.push(ad);
    }
    out
}

/// Per-bar money flow (`multiplier * volume`, not cumulative — that is
/// what `accum_dist_line` is).
pub fn money_flow_line(rows: &[OhlcvRow]) -> Vec<f64> {
    rows.iter()
        .map(|r| money_flow_multiplier(r) * r.volume)
        .collect()
}

/// Volume profile: the rows' volume bucketed by typical price into `bins`
/// bins (clamped to 1..=50) spanning `[min low, max high]`. Returns the
/// per-bin volumes and `"lo-hi"` labels for the x axis.
pub fn volume_profile(rows: &[OhlcvRow], bins: usize) -> (Vec<f64>, Vec<String>) {
    let bins = bins.clamp(1, 50);
    if rows.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let lo = rows.iter().map(|r| r.low).fold(f64::INFINITY, f64::min);
    let hi = rows
        .iter()
        .map(|r| r.high)
        .fold(f64::NEG_INFINITY, f64::max);
    let mut vols = vec![0.0; bins];
    let width = (hi - lo) / bins as f64;
    for r in rows {
        let typical = (r.high + r.low + r.close) / 3.0;
        let mut b = if width > 0.0 {
            ((typical - lo) / width) as usize
        } else {
            0
        };
        if b >= bins {
            b = bins - 1;
        }
        vols[b] += r.volume;
    }
    let labels = (0..bins)
        .map(|i| {
            format!(
                "{}-{}",
                PlotView::fmt(lo + i as f64 * width),
                PlotView::fmt(lo + (i + 1) as f64 * width)
            )
        })
        .collect();
    (vols, labels)
}

//! Shared math primitives — port of the `inline Series` helpers at the top
//! of `src/indicators.h` (lightgui `eb0b5fc`), plus `pi` / `pd`.
//!
//! The C++ header copy-pastes these into each indicator module; here they
//! live once. NaN warm-up semantics are preserved exactly: every rolling
//! helper emits `f64::NAN` until its window is full, and non-finite inputs
//! are skipped (never averaged in) unless the C++ code says otherwise.

use crate::{Bar, Series};

/// `fdi::nanv()` — quiet NaN.
pub fn nanv() -> f64 {
    f64::NAN
}

/// `fdi::fin(v)` — `std::isfinite`.
pub fn fin(v: f64) -> bool {
    v.is_finite()
}

/// Parameter helpers, mirroring the `static` `pi` / `pd` in indicators.h:
/// `pi` takes the i-th parameter when present and positive, else the
/// default; `pd` takes it when present, else the default.
pub fn pi(p: &[f64], i: usize, dflt: usize) -> usize {
    if i < p.len() && p[i] > 0.0 {
        p[i] as usize
    } else {
        dflt
    }
}

pub fn pd(p: &[f64], i: usize, dflt: f64) -> f64 {
    if i < p.len() {
        p[i]
    } else {
        dflt
    }
}

// ------------------------------------------------------------- fields

pub fn closes(b: &[Bar]) -> Series {
    b.iter().map(|x| x.close).collect()
}

pub fn highs(b: &[Bar]) -> Series {
    b.iter().map(|x| x.high).collect()
}

pub fn lows(b: &[Bar]) -> Series {
    b.iter().map(|x| x.low).collect()
}

pub fn opens(b: &[Bar]) -> Series {
    b.iter().map(|x| x.open).collect()
}

pub fn vols(b: &[Bar]) -> Series {
    b.iter().map(|x| x.volume).collect()
}

pub fn hl2(b: &[Bar]) -> Series {
    b.iter().map(|x| (x.high + x.low) / 2.0).collect()
}

pub fn hlc3(b: &[Bar]) -> Series {
    b.iter().map(|x| (x.high + x.low + x.close) / 3.0).collect()
}

pub fn ohlc4(b: &[Bar]) -> Series {
    b.iter()
        .map(|x| (x.open + x.high + x.low + x.close) / 4.0)
        .collect()
}

pub fn true_range(b: &[Bar]) -> Series {
    let mut s = vec![f64::NAN; b.len()];
    for i in 0..b.len() {
        let mut tr = b[i].high - b[i].low;
        if i > 0 {
            tr = tr.max((b[i].high - b[i - 1].close).abs());
            tr = tr.max((b[i].low - b[i - 1].close).abs());
        }
        s[i] = tr;
    }
    s
}

// ------------------------------------------------------------- rolling

pub fn sma_s(input: &Series, n: usize) -> Series {
    let mut out = vec![f64::NAN; input.len()];
    if n < 1 {
        return out;
    }
    let mut sum = 0.0;
    let mut cnt = 0usize;
    for i in 0..input.len() {
        if input[i].is_finite() {
            sum += input[i];
            cnt += 1;
        }
        if i >= n && input[i - n].is_finite() {
            sum -= input[i - n];
            cnt -= 1;
        }
        if cnt == n {
            out[i] = sum / n as f64;
        }
    }
    out
}

pub fn ema_s(input: &Series, n: usize) -> Series {
    let mut out = vec![f64::NAN; input.len()];
    if n < 1 {
        return out;
    }
    let k = 2.0 / (n as f64 + 1.0);
    let mut e = 0.0;
    let mut started = false;
    for i in 0..input.len() {
        if !input[i].is_finite() {
            continue;
        }
        if !started {
            e = input[i];
            started = true;
        } else {
            e = input[i] * k + e * (1.0 - k);
        }
        if i >= n - 1 {
            out[i] = e;
        }
    }
    out
}

/// Wilder's smoothing (SMMA / RMA).
pub fn smma_s(input: &Series, n: usize) -> Series {
    let mut out = vec![f64::NAN; input.len()];
    if n < 1 {
        return out;
    }
    let mut e = 0.0;
    let mut started = false;
    for i in 0..input.len() {
        if !input[i].is_finite() {
            continue;
        }
        if !started {
            e = input[i];
            started = true;
        } else {
            e = (e * (n as f64 - 1.0) + input[i]) / n as f64;
        }
        if i >= n - 1 {
            out[i] = e;
        }
    }
    out
}

pub fn wma_s(input: &Series, n: usize) -> Series {
    let mut out = vec![f64::NAN; input.len()];
    if n < 1 {
        return out;
    }
    let denom = n as f64 * (n as f64 + 1.0) / 2.0;
    for i in (n - 1)..input.len() {
        let mut sum = 0.0;
        let mut ok = true;
        for j in 0..n {
            let v = input[i - j];
            if !v.is_finite() {
                ok = false;
                break;
            }
            sum += v * (n - j) as f64;
        }
        if ok {
            out[i] = sum / denom;
        }
    }
    out
}

pub fn rolling_max(input: &Series, n: usize) -> Series {
    let mut out = vec![f64::NAN; input.len()];
    for i in 0..input.len() {
        if i + 1 < n {
            continue;
        }
        let mut m = -1e300f64;
        let mut ok = true;
        for j in 0..n {
            if !input[i - j].is_finite() {
                ok = false;
            }
            m = m.max(input[i - j]);
        }
        if ok {
            out[i] = m;
        }
    }
    out
}

pub fn rolling_min(input: &Series, n: usize) -> Series {
    let mut out = vec![f64::NAN; input.len()];
    for i in 0..input.len() {
        if i + 1 < n {
            continue;
        }
        let mut m = 1e300f64;
        let mut ok = true;
        for j in 0..n {
            if !input[i - j].is_finite() {
                ok = false;
            }
            m = m.min(input[i - j]);
        }
        if ok {
            out[i] = m;
        }
    }
    out
}

pub fn rolling_sum(input: &Series, n: usize) -> Series {
    let mut out = vec![f64::NAN; input.len()];
    let mut sum = 0.0;
    let mut cnt = 0usize;
    for i in 0..input.len() {
        if input[i].is_finite() {
            sum += input[i];
            cnt += 1;
        }
        if i >= n && input[i - n].is_finite() {
            sum -= input[i - n];
            cnt -= 1;
        }
        if cnt == n {
            out[i] = sum;
        }
    }
    out
}

pub fn stdev_s(input: &Series, n: usize, sample: bool) -> Series {
    let mut out = vec![f64::NAN; input.len()];
    let mean = sma_s(input, n);
    for i in 0..input.len() {
        if !mean[i].is_finite() {
            continue;
        }
        let mut ss = 0.0;
        for j in 0..n {
            let d = input[i - j] - mean[i];
            ss += d * d;
        }
        let div = if sample { n - 1 } else { n } as f64;
        out[i] = (ss / div).sqrt();
    }
    out
}

pub fn atr_s(b: &[Bar], n: usize) -> Series {
    smma_s(&true_range(b), n)
}

/// RSI on a price series (Wilder).
pub fn rsi_s(input: &Series, n: usize) -> Series {
    let mut out = vec![f64::NAN; input.len()];
    if n < 1 || input.len() < 2 {
        return out;
    }
    let mut gain = 0.0;
    let mut loss = 0.0;
    for i in 1..input.len() {
        let d = input[i] - input[i - 1];
        let g = if d > 0.0 { d } else { 0.0 };
        let l = if d < 0.0 { -d } else { 0.0 };
        if i == 1 {
            gain = g;
            loss = l;
        } else {
            gain = (gain * (n as f64 - 1.0) + g) / n as f64;
            loss = (loss * (n as f64 - 1.0) + l) / n as f64;
        }
        if i >= n {
            if loss == 0.0 {
                out[i] = 100.0;
            } else {
                let rs = gain / loss;
                out[i] = 100.0 - 100.0 / (1.0 + rs);
            }
        }
    }
    out
}

// ------------------------------------------------------------- element-wise

pub fn combine(a: &Series, b: &Series, op: char) -> Series {
    let mut out = vec![f64::NAN; a.len()];
    for i in 0..a.len().min(b.len()) {
        if !a[i].is_finite() || !b[i].is_finite() {
            continue;
        }
        out[i] = match op {
            '+' => a[i] + b[i],
            '-' => a[i] - b[i],
            '*' => a[i] * b[i],
            '/' => {
                if b[i] != 0.0 {
                    a[i] / b[i]
                } else {
                    f64::NAN
                }
            }
            _ => f64::NAN,
        };
    }
    out
}

pub fn scale_s(a: &Series, k: f64) -> Series {
    let mut out = vec![f64::NAN; a.len()];
    for i in 0..a.len() {
        if a[i].is_finite() {
            out[i] = a[i] * k;
        }
    }
    out
}

/// Delay by `n` bars (C++ `shift_s`; `n` is never negative at call sites).
pub fn shift_s(a: &Series, n: usize) -> Series {
    let mut out = vec![f64::NAN; a.len()];
    for i in 0..a.len() {
        if i >= n && a[i - n].is_finite() {
            out[i] = a[i - n];
        }
    }
    out
}

pub fn diff_s(a: &Series, n: usize) -> Series {
    let mut out = vec![f64::NAN; a.len()];
    for i in 0..a.len() {
        if i >= n && a[i].is_finite() && a[i - n].is_finite() {
            out[i] = a[i] - a[i - n];
        }
    }
    out
}

// ------------------------------------------------------------- shared structs

/// One OHLCV candle, as in C++ `PC`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PC {
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
    pub body: f64,
    pub range: f64,
    pub upper: f64,
    pub lower: f64,
    pub bull: bool,
}

/// Linear-regression bundle, as in C++ `LinReg`.
#[derive(Debug, Clone, Default)]
pub struct LinReg {
    pub slope: Series,
    pub intercept: Series,
    pub value: Series,
}

/// ADX bundle, as in C++ `DiAdx`.
#[derive(Debug, Clone, Default)]
pub struct DiAdx {
    pub plus_di: Series,
    pub minus_di: Series,
    pub dx: Series,
    pub adx: Series,
}

/// Hilbert-transform bundle, as in C++ `HilbertData`.
#[derive(Debug, Clone, Default)]
pub struct HilbertData {
    pub period: Series,
    pub phase: Series,
    pub inphase: Series,
    pub quadrature: Series,
}

// ------------------------------------------------------------- string utils
// Port of lower_str / trim_str / parse_params in indicators.h.

pub fn lower_str(s: &str) -> String {
    s.to_ascii_lowercase()
}

pub fn trim_str(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t')
}

/// Split a comma-separated parameter string, parsing each token as f64
/// (`std::atof` semantics: leading junk parses as 0.0). Empty tokens are
/// skipped, as in C++.
pub fn parse_params(s: &str) -> Vec<f64> {
    let mut out = Vec::new();
    for tok in s.split(',') {
        let tok = trim_str(tok);
        if tok.is_empty() {
            continue;
        }
        out.push(atof(tok));
    }
    out
}

/// `std::atof`: parse a leading float, or 0.0 when there is none.
pub fn atof(s: &str) -> f64 {
    let s = s.trim_start();
    let end: usize;
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let mut digits = false;
    while i < b.len() && b[i].is_ascii_digit() {
        digits = true;
        i += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            digits = true;
            i += 1;
        }
    }
    if digits && i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let mut edigits = false;
        while j < b.len() && b[j].is_ascii_digit() {
            edigits = true;
            j += 1;
        }
        if edigits {
            i = j;
        }
    }
    end = i;
    if !digits {
        return 0.0;
    }
    s[..end].parse::<f64>().unwrap_or(0.0)
}

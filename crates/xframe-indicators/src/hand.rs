//! Hand-ported indicator functions — the five `static Lines` functions
//! the transpiler (`generator/transpile.py`) cannot handle: `f_frama`,
//! `f_stc` and `f_cyber_cycle` use C++ lambdas, `f_pivots` uses a
//! `switch`, and `hilbert` (a `Series` helper) uses a lambda.
//!
//! Each is a direct line-for-line port of the C++ original in
//! `src/indicators.h` (lightgui `eb0b5fc`); lambdas become Rust closures
//! or small local `fn`s, the `switch` becomes a `match`.

use crate::generated::*;
use crate::helpers::*;
use crate::{Bar, HilbertData, Lines, Series};

pub(crate) fn f_frama(b: &[Bar], p: &[f64]) -> Lines {
    let mut n = pi(p, 0, 16);
    if n % 2 == 1 {
        n += 1;
    }
    let c = closes(b);
    let mut out = vec![f64::NAN; c.len()];
    let hh = highs(b);
    let ll = lows(b);
    // C++ size_t arithmetic wraps: at i == 2n-1, `i - 2n + 1` wraps
    // through usize::MAX back to 0. Use wrapping ops so Rust debug
    // mode does not panic (the wrapped `from > to` range is empty,
    // exactly as the C++ loop that never runs).
    for i in (2 * n).wrapping_sub(1)..c.len() {
        // C++ lambda: range of (high-low) over [from, to].
        let range = |from: usize, to: usize| -> f64 {
            let mut mx = -1e300f64;
            let mut mn = 1e300f64;
            for k in from..=to {
                mx = mx.max(hh[k]);
                mn = mn.min(ll[k]);
            }
            mx - mn
        };
        let n1 = range(i.wrapping_sub(2 * n).wrapping_add(1), i.wrapping_sub(n)) / n as f64;
        let n2 = range(i.wrapping_sub(n).wrapping_add(1), i) / n as f64;
        let n3 = range(i.wrapping_sub(2 * n).wrapping_add(1), i) / (2.0 * n as f64);
        if n1 <= 0.0 || n2 <= 0.0 || n3 <= 0.0 {
            continue;
        }
        let dim = ((n1 + n2).ln() - n3.ln()) / 2.0f64.ln();
        let mut alpha = (-4.6 * (dim - 1.0)).exp();
        alpha = 1.0f64.min(0.01f64.max(alpha));
        out[i] = if out[i - 1].is_finite() {
            alpha * c[i] + (1.0 - alpha) * out[i - 1]
        } else {
            c[i]
        };
    }
    vec![out]
}

pub(crate) fn f_stc(b: &[Bar], _p: &[f64]) -> Lines {
    let m = macd_line(b, 23, 50);
    // C++ lambda: stochastic of a series, as a 0..1 ratio.
    let stoch_of = |s: &Series, n: usize| -> Series {
        let mx = rolling_max(s, n);
        let mn = rolling_min(s, n);
        let mut out = vec![f64::NAN; s.len()];
        for i in 0..s.len() {
            if mx[i].is_finite() && mn[i].is_finite() && mx[i] > mn[i] {
                out[i] = (s[i] - mn[i]) / (mx[i] - mn[i]);
            }
        }
        out
    };
    let s1 = stoch_of(&m, 10);
    let sm1 = ema_s(&s1, 3);
    let s2 = stoch_of(&sm1, 10);
    vec![scale_s(&ema_s(&s2, 3), 100.0)]
}

pub(crate) fn f_cyber_cycle(b: &[Bar], p: &[f64]) -> Lines {
    let a = pd(p, 0, 0.07);
    let c = closes(b);
    let mut cyc = vec![f64::NAN; c.len()];
    for i in 0..c.len() {
        // C++ lambda: smoothed price k bars back, clamped at bar 0.
        let sm = |k: i64| -> f64 {
            let i0 = i as i64 - k;
            let at = |j: i64| -> f64 { c[0i64.max(j) as usize] };
            let v0 = at(i0);
            let v1 = at(i0 - 1);
            let v2 = at(i0 - 2);
            let v3 = at(i0 - 3);
            (v0 + 2.0 * v1 + 2.0 * v2 + v3) / 6.0
        };
        let s0 = sm(0);
        let s1 = sm(1);
        let s2 = sm(2);
        let c1 = if i > 0 && cyc[i - 1].is_finite() { cyc[i - 1] } else { 0.0 };
        let c2 = if i > 1 && cyc[i - 2].is_finite() { cyc[i - 2] } else { 0.0 };
        let k = 1.0 - 0.5 * a;
        cyc[i] = k * k * (s0 - 2.0 * s1 + s2) + 2.0 * (1.0 - a) * c1
            - (1.0 - a) * (1.0 - a) * c2;
    }
    vec![cyc.clone(), shift_s(&cyc, 1)]
}

pub(crate) fn f_pivots(b: &[Bar], p: &[f64]) -> Lines {
    let mode = pi(p, 0, 0); // 0 standard 1 woodie 2 camarilla 3 fib 4 demark
    const NL: usize = 8;
    let mut out: Lines = vec![vec![f64::NAN; b.len()]; NL];
    let (mut h, mut l, mut c_prev, mut o) = (0.0, 0.0, 0.0, 0.0);
    let mut have_prev = false;
    let mut in_day = false;
    let mut day: i64 = -1;
    let (mut dh, mut dl, mut dc, mut d_o) = (0.0, 0.0, 0.0, 0.0);
    for i in 0..b.len() {
        let d = b[i].time / 86_400_000_000_000i64;
        if !in_day || d != day {
            if in_day {
                h = dh;
                l = dl;
                c_prev = dc;
                o = d_o;
                have_prev = true;
            }
            day = d;
            in_day = true;
            dh = b[i].high;
            dl = b[i].low;
            d_o = b[i].open;
        }
        dh = dh.max(b[i].high);
        dl = dl.min(b[i].low);
        dc = b[i].close;
        if !have_prev {
            continue;
        }
        // pv/r1/s1 are assigned in every match arm (once per path, so
        // that assignment is their initialization — no `mut`, no init).
        // r2/s2/r3/s3 are NOT assigned by the DeMark arm (4), so they
        // keep a 0.0 init that the mode-4 path reads.
        let (pv, r1, s1): (f64, f64, f64);
        let (mut r2, mut s2, mut r3, mut s3) = (0.0, 0.0, 0.0, 0.0);
        let (mut r4, mut s4) = (0.0, 0.0);
        let range = h - l;
        match mode {
            1 => {
                // Woodie
                pv = (h + l + 2.0 * c_prev) / 4.0;
                r1 = 2.0 * pv - l;
                s1 = 2.0 * pv - h;
                r2 = pv + range;
                s2 = pv - range;
                r3 = h + 2.0 * (pv - l);
                s3 = l - 2.0 * (h - pv);
            }
            2 => {
                // Camarilla
                pv = (h + l + c_prev) / 3.0;
                r1 = c_prev + range * 1.1 / 12.0;
                s1 = c_prev - range * 1.1 / 12.0;
                r2 = c_prev + range * 1.1 / 6.0;
                s2 = c_prev - range * 1.1 / 6.0;
                r3 = c_prev + range * 1.1 / 4.0;
                s3 = c_prev - range * 1.1 / 4.0;
                r4 = c_prev + range * 1.1 / 2.0;
                s4 = c_prev - range * 1.1 / 2.0;
            }
            3 => {
                // Fibonacci
                pv = (h + l + c_prev) / 3.0;
                r1 = pv + 0.382 * range;
                s1 = pv - 0.382 * range;
                r2 = pv + 0.618 * range;
                s2 = pv - 0.618 * range;
                r3 = pv + range;
                s3 = pv - range;
            }
            4 => {
                // DeMark
                let x = if c_prev < o {
                    h + 2.0 * l + c_prev
                } else if c_prev > o {
                    2.0 * h + l + c_prev
                } else {
                    h + l + 2.0 * c_prev
                };
                pv = x / 4.0;
                r1 = x / 2.0 - l;
                s1 = x / 2.0 - h;
            }
            _ => {
                // Standard (floor)
                pv = (h + l + c_prev) / 3.0;
                r1 = 2.0 * pv - l;
                s1 = 2.0 * pv - h;
                r2 = pv + range;
                s2 = pv - range;
                r3 = h + 2.0 * (pv - l);
                s3 = l - 2.0 * (h - pv);
            }
        }
        let vals = [
            pv,
            r1,
            s1,
            r2,
            s2,
            r3,
            s3,
            if mode == 2 { r4 } else { f64::NAN },
        ];
        let _ = s4;
        for j in 0..NL {
            out[j][i] = vals[j];
        }
        if mode == 2 {
            out[7][i] = r4;
            out[6][i] = s3; // keep R4 visible
        }
    }
    out
}

/// Hilbert transform — port of the `static HilbertData hilbert(...)`
/// helper in indicators.h. The C++ `at` lambda clamps out-of-range
/// indices to the first/last value.
pub(crate) fn hilbert(price: &Series) -> HilbertData {
    let n = price.len();
    let mut r = HilbertData {
        period: vec![f64::NAN; n],
        phase: vec![f64::NAN; n],
        inphase: vec![f64::NAN; n],
        quadrature: vec![f64::NAN; n],
    };
    let mut smooth = vec![0.0; n];
    let mut detr = vec![0.0; n];
    let mut q1 = vec![0.0; n];
    let mut i1 = vec![0.0; n];
    let mut ji = vec![0.0; n];
    let mut jq = vec![0.0; n];
    let mut re = vec![0.0; n];
    let mut im = vec![0.0; n];
    let at = |v: &Series, i: i64| -> f64 {
        if i < 0 {
            v.first().copied().unwrap_or(0.0)
        } else if i as usize >= v.len() {
            v.last().copied().unwrap_or(0.0)
        } else {
            v[i as usize]
        }
    };
    let mut period = 20.0;
    let mut phase = 0.0;
    for i in 0..n {
        let ii = i as i64;
        smooth[i] = (4.0 * price[i]
            + 3.0 * at(price, ii - 1)
            + 2.0 * at(price, ii - 2)
            + at(price, ii - 3))
            / 10.0;
        let adj = 0.075 * period + 0.54;
        detr[i] = (0.0962 * smooth[i] + 0.5769 * at(&smooth, ii - 2)
            - 0.5769 * at(&smooth, ii - 4)
            - 0.0962 * at(&smooth, ii - 6))
            * adj;
        q1[i] = (0.0962 * detr[i] + 0.5769 * at(&detr, ii - 2)
            - 0.5769 * at(&detr, ii - 4)
            - 0.0962 * at(&detr, ii - 6))
            * adj;
        i1[i] = at(&detr, ii - 3);
        ji[i] = (0.0962 * i1[i] + 0.5769 * at(&i1, ii - 2)
            - 0.5769 * at(&i1, ii - 4)
            - 0.0962 * at(&i1, ii - 6))
            * adj;
        jq[i] = (0.0962 * q1[i] + 0.5769 * at(&q1, ii - 2)
            - 0.5769 * at(&q1, ii - 4)
            - 0.0962 * at(&q1, ii - 6))
            * adj;
        let re_raw = i1[i] * ji[i] + q1[i] * jq[i];
        let im_raw = i1[i] * jq[i] - q1[i] * ji[i];
        re[i] = 0.2 * re_raw + 0.8 * at(&re, ii - 1);
        im[i] = 0.2 * im_raw + 0.8 * at(&im, ii - 1);
        if im[i] != 0.0 && re[i] != 0.0 {
            let mut p = 2.0 * std::f64::consts::PI / (im[i] / re[i]).atan();
            p = p.min(1.5 * period);
            p = p.max(0.67 * period);
            p = 50.0f64.min(6.0f64.max(p));
            period = 0.2 * p + 0.8 * period;
        }
        if i > 6 {
            r.period[i] = period;
            r.inphase[i] = i1[i];
            r.quadrature[i] = q1[i];
            let dp = if i1[i] != 0.0 {
                (q1[i] / i1[i]).atan() * 180.0 / std::f64::consts::PI
            } else {
                0.0
            };
            phase += dp;
            while phase >= 360.0 {
                phase -= 360.0;
            }
            while phase < 0.0 {
                phase += 360.0;
            }
            r.phase[i] = phase;
        }
    }
    r
}

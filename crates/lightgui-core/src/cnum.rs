//! C numeric helpers — the exact `printf`/`strtod`/`atoi` behaviour the
//! C++ code relies on, reproduced in Rust.
//!
//! * `fmt_g`: C `%g` with the default precision (6 significant digits).
//! * `atof_c` / `atoi_c`: C `atof` / `atoi` (leading-number prefix parse).

/// Format `v` the way C `snprintf(buf, "%g", v)` does (6 significant
/// digits, `%e` form when the decimal exponent is < -4 or >= 6).
pub fn fmt_g(v: f64) -> String {
    if v.is_nan() {
        return "nan".to_string();
    }
    if v.is_infinite() {
        return if v > 0.0 {
            "inf".to_string()
        } else {
            "-inf".to_string()
        };
    }
    if v == 0.0 {
        // C prints "-0" for negative zero.
        return if v.is_sign_negative() {
            "-0".to_string()
        } else {
            "0".to_string()
        };
    }
    // Rust's {:.5e} rounds to 6 significant digits, exactly like %g's
    // default precision; parse that and re-lay it out per %g's rules.
    let sci = format!("{v:.5e}"); // e.g. "-1.23450e-7", "4.25000e1"
    let (mant, exp) = sci.split_once('e').unwrap();
    let exp10: i32 = exp.parse().unwrap();
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    debug_assert_eq!(digits.len(), 6);
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    if (-4..6).contains(&exp10) {
        // Fixed notation: decimal point after exp10+1 digits.
        let point = exp10 + 1; // digits before the point; may be <= 0
        if point <= 0 {
            out.push_str("0.");
            for _ in 0..(-point) {
                out.push('0');
            }
            out.push_str(&digits);
        } else if point as usize >= digits.len() {
            out.push_str(&digits);
            for _ in 0..(point as usize - digits.len()) {
                out.push('0');
            }
        } else {
            out.push_str(&digits[..point as usize]);
            out.push('.');
            out.push_str(&digits[point as usize..]);
        }
        // %g strips trailing zeros from the fractional part only
        // (and a trailing point) — "100000" keeps its zeros.
        if out.contains('.') {
            while out.ends_with('0') {
                out.pop();
            }
            if out.ends_with('.') {
                out.pop();
            }
        }
        out
    } else {
        // Scientific: d[.ddd]e(+|-)XX, exponent at least two digits.
        out.push_str(&digits[..1]);
        let rest = digits[1..].trim_end_matches('0');
        if !rest.is_empty() {
            out.push('.');
            out.push_str(rest);
        }
        out.push('e');
        out.push(if exp10 < 0 { '-' } else { '+' });
        out.push_str(&format!("{:02}", exp10.abs()));
        out
    }
}

/// Parse a C floating-point prefix: optional whitespace, sign, then
/// `inf`/`infinity`/`nan` (case-insensitive), a hex float, or a decimal
/// float. Returns the value and how many bytes were consumed, or `None`
/// when no number starts here.
fn parse_c_float_prefix(s: &str) -> Option<(f64, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    let start = i;
    let mut neg = false;
    if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        neg = b[i] == b'-';
        i += 1;
    }
    let rest = &s[i..];
    let lower = rest.to_ascii_lowercase();
    for (word, val) in [
        ("infinity", f64::INFINITY),
        ("inf", f64::INFINITY),
        ("nan", f64::NAN),
    ] {
        if lower.starts_with(word) {
            let mut n = i + word.len();
            // C strtod accepts nan(...) — consume the parenthesised part.
            if word == "nan" && n < b.len() && b[n] == b'(' {
                if let Some(close) = s[n..].find(')') {
                    n += close + 1;
                }
            }
            let v = if neg { -val } else { val };
            return Some((v, n));
        }
    }
    // Hex float: 0x[hexdigits][.hexdigits][p[+-]exp] (p exponent required
    // by C when there is no point, but accept it either way).
    if lower.starts_with("0x") {
        let mut j = i + 2;
        let mut mant: u64 = 0;
        let mut ndigits = 0usize;
        let mut frac_digits = 0usize;
        let mut seen_point = false;
        let mut overflow = false;
        while j < b.len() {
            let c = b[j];
            if c == b'.' && !seen_point {
                seen_point = true;
                j += 1;
                continue;
            }
            let d = (c as char).to_digit(16);
            match d {
                Some(d) => {
                    if ndigits < 15 {
                        mant = mant * 16 + d as u64;
                    } else {
                        overflow = true;
                    }
                    ndigits += 1;
                    if seen_point {
                        frac_digits += 1;
                    }
                    j += 1;
                }
                None => break,
            }
        }
        if ndigits == 0 {
            return None;
        }
        let _ = overflow;
        let mut v = mant as f64;
        // Scale: value = mant * 16^(-frac_digits) * 2^exp.
        v *= 16f64.powi(-(frac_digits as i32));
        if j < b.len() && (b[j] == b'p' || b[j] == b'P') {
            let mut k = j + 1;
            let mut eneg = false;
            if k < b.len() && (b[k] == b'-' || b[k] == b'+') {
                eneg = b[k] == b'-';
                k += 1;
            }
            let mut e: i32 = 0;
            let mut nd = 0;
            while k < b.len() && b[k].is_ascii_digit() {
                e = e.saturating_mul(10).saturating_add((b[k] - b'0') as i32);
                k += 1;
                nd += 1;
            }
            if nd > 0 {
                v *= 2f64.powi(if eneg { -e } else { e });
                j = k;
            }
        }
        return Some((if neg { -v } else { v }, j));
    }
    // Decimal float: digits [. digits] | . digits, optional e[+-]digits.
    let mut j = i;
    let mut int_digits = 0usize;
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
        int_digits += 1;
    }
    let mut frac_digits = 0usize;
    if j < b.len() && b[j] == b'.' {
        j += 1;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
            frac_digits += 1;
        }
    }
    if int_digits == 0 && frac_digits == 0 {
        return None;
    }
    if j < b.len() && (b[j] == b'e' || b[j] == b'E') {
        let mut k = j + 1;
        if k < b.len() && (b[k] == b'-' || b[k] == b'+') {
            k += 1;
        }
        let mut nd = 0;
        while k < b.len() && b[k].is_ascii_digit() {
            k += 1;
            nd += 1;
        }
        if nd > 0 {
            j = k;
        }
    }
    let _ = start;
    let v: f64 = s[..j].trim().parse().ok()?;
    Some((v, j))
}

/// C `strtod`: the whole string must be one number (after the same
/// leading-whitespace skip `strtod` itself does).
pub fn strtod_c(s: &str) -> Option<f64> {
    let (v, n) = parse_c_float_prefix(s)?;
    if n == s.len() {
        Some(v)
    } else {
        None
    }
}

/// C `atof`: value of the leading numeric prefix, or 0.0.
pub fn atof_c(s: &str) -> f64 {
    parse_c_float_prefix(s).map(|(v, _)| v).unwrap_or(0.0)
}

/// C `strtol` prefix (base 10): optional whitespace, sign, digits.
/// Returns the value and bytes consumed, or `None` with no digits.
fn parse_c_long_prefix(s: &str) -> Option<(i64, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    let mut neg = false;
    if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        neg = b[i] == b'-';
        i += 1;
    }
    let mut v: i64 = 0;
    let mut nd = 0usize;
    while i < b.len() && b[i].is_ascii_digit() {
        let d = (b[i] - b'0') as i64;
        v = v.saturating_mul(10).saturating_add(d);
        i += 1;
        nd += 1;
    }
    if nd == 0 {
        return None;
    }
    Some((if neg { v.saturating_neg() } else { v }, i))
}

/// C `strtol` (base 10) requiring the whole string to be consumed.
pub fn strtol_c(s: &str) -> Option<i64> {
    let (v, n) = parse_c_long_prefix(s)?;
    if n == s.len() {
        Some(v)
    } else {
        None
    }
}

/// C `atoi`: leading integer prefix, or 0; saturates to `i32`.
pub fn atoi_c(s: &str) -> i32 {
    match parse_c_long_prefix(s) {
        Some((v, _)) => v.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_g_matches_c() {
        // Values cross-checked against C printf("%g") on the server.
        let cases: &[(f64, &str)] = &[
            (0.0, "0"),
            (-0.0, "-0"),
            (1.0, "1"),
            (42.5, "42.5"),
            (120.0, "120"),
            (100000.0, "100000"),
            (999999.0, "999999"),
            (1000000.0, "1e+06"),
            (999999.5, "1e+06"),
            (0.5, "0.5"),
            (0.25, "0.25"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (0.000015, "1.5e-05"),
            (1e20, "1e+20"),
            (1.5e-7, "1.5e-07"),
            (1234567.0, "1.23457e+06"),
            (123456.0, "123456"),
            (1234567.8, "1.23457e+06"),
            (-42.5, "-42.5"),
            (12345.6789, "12345.7"),
            (1000.0, "1000"),
            (0.000123456, "0.000123456"),
            (f64::NAN, "nan"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
        ];
        for (v, want) in cases {
            assert_eq!(fmt_g(*v), *want, "fmt_g({v})");
        }
    }

    #[test]
    fn atof_atoi() {
        assert_eq!(atof_c("42.5"), 42.5);
        assert_eq!(atof_c("  -3.25xyz"), -3.25);
        assert_eq!(atof_c("abc"), 0.0);
        assert_eq!(atof_c("1e3"), 1000.0);
        assert_eq!(atof_c("0x10"), 16.0);
        assert_eq!(atoi_c("42"), 42);
        assert_eq!(atoi_c("  -7 rest"), -7);
        assert_eq!(atoi_c("abc"), 0);
        assert_eq!(atoi_c(""), 0);
        assert_eq!(strtod_c("42.5"), Some(42.5));
        assert_eq!(strtod_c("42.5x"), None);
        assert_eq!(strtod_c(" 42.5"), Some(42.5));
        assert_eq!(strtod_c("0x1p3"), Some(8.0));
        assert_eq!(strtol_c("+42"), Some(42));
        assert_eq!(strtol_c("42 "), None);
    }
}

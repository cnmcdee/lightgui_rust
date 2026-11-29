//! Property canonicalization — port of `canonicalize()` in
//! `src/main.cpp` (lightgui eb0b5fc).
//!
//! Validate + canonicalize a raw value for a property definition.
//! Returns `None` when the value is invalid for the definition.
//!
//! NOTE on the brief's wording ("canonicalize clamping"): the C++ code
//! does not clamp — out-of-range Int/Double values are *rejected*
//! (`false`). The matrix test clamps test values into range *before*
//! handing them to the designer. This port reproduces the rejection.

use crate::cnum::{fmt_g, strtod_c, strtol_c};
use crate::props::{PropDef, PropKind};

/// The C++ `trim()`: strip `" \t\r\n"` from both ends.
pub fn trim_c(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t' || c == '\r' || c == '\n')
}

fn lower_ascii(s: &str) -> String {
    s.chars().map(|c| c.to_ascii_lowercase()).collect()
}

/// Validate + canonicalize `raw` for `def`.
pub fn canonicalize(def: &PropDef, raw: &str) -> Option<String> {
    let v = trim_c(raw);
    match def.kind {
        PropKind::Str => Some(v.to_string()),
        PropKind::Bool => {
            let l = lower_ascii(v);
            match l.as_str() {
                "true" | "1" | "yes" | "on" => Some("true".to_string()),
                "false" | "0" | "no" | "off" => Some("false".to_string()),
                _ => None,
            }
        }
        PropKind::Int => {
            if v.is_empty() {
                return None;
            }
            let n = strtol_c(v)?;
            // Enforce the table's range when it carries one: out-of-range
            // values make GTK reject the property at runtime.
            if def.hi > def.lo && ((n as f64) < def.lo || (n as f64) > def.hi) {
                return None;
            }
            Some(n.to_string())
        }
        PropKind::Double => {
            if v.is_empty() {
                return None;
            }
            let d = strtod_c(v)?;
            if def.hi > def.lo && (d < def.lo || d > def.hi) {
                return None;
            }
            Some(fmt_g(d))
        }
        PropKind::Color => {
            // Same parser + canonical printer as the C++ code
            // (`gdk_rgba_parse` / `gdk_rgba_to_string`), via gdk-rs.
            let rgba: gdk::RGBA = v.parse().ok()?;
            Some(rgba.to_string())
        }
        PropKind::Enum => {
            // Accept a numeric value from the table, or a label.
            if !v.is_empty() && (v.as_bytes()[0].is_ascii_digit() || v.as_bytes()[0] == b'-') {
                if let Some(n) = strtol_c(v) {
                    return Some(n.to_string());
                }
            }
            if let Some(labels) = def.enum_labels {
                for (idx, one) in labels.split('|').enumerate() {
                    if lower_ascii(one) == lower_ascii(v) {
                        let values = def.enum_values.unwrap_or(&[]);
                        let val = values.get(idx).copied().unwrap_or(0);
                        return Some(val.to_string());
                    }
                }
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::{find_prop, props_for};

    fn canon(widget_type: &str, prop: &str, raw: &str) -> Option<String> {
        canonicalize(find_prop(widget_type, prop).unwrap(), raw)
    }

    #[test]
    fn str_and_bool() {
        assert_eq!(canon("Button", "label", "  hi  "), Some("hi".to_string()));
        for good in ["true", "True", "1", "yes", "ON", " on "] {
            assert_eq!(
                canon("Button", "focus-on-click", good),
                Some("true".to_string()),
                "{good}"
            );
        }
        for good in ["false", "0", "no", "off"] {
            assert_eq!(
                canon("Button", "focus-on-click", good),
                Some("false".to_string()),
                "{good}"
            );
        }
        assert_eq!(canon("Button", "focus-on-click", "maybe"), None);
        assert_eq!(canon("Button", "focus-on-click", ""), None);
    }

    #[test]
    fn int_and_double_ranges() {
        // Entry max-length 0..100000.
        assert_eq!(canon("Entry", "max-length", "42"), Some("42".to_string()));
        assert_eq!(canon("Entry", "max-length", "+42"), Some("42".to_string()));
        assert_eq!(canon("Entry", "max-length", "100001"), None);
        assert_eq!(canon("Entry", "max-length", "-1"), None);
        assert_eq!(canon("Entry", "max-length", "4x"), None);
        assert_eq!(canon("Entry", "max-length", ""), None);
        // Label xalign 0..1 — the past bug this guards (see props.h).
        assert_eq!(canon("Label", "xalign", "0.25"), Some("0.25".to_string()));
        assert_eq!(canon("Label", "xalign", "1.5"), None);
        assert_eq!(canon("Label", "xalign", "1"), Some("1".to_string()));
        assert_eq!(
            canon("Label", "xalign", "0.00001"),
            Some("1e-05".to_string())
        );
        // No range carried (lo == hi == 0): any value passes.
        let def = &props_for("Button")[0];
        assert_eq!(canonicalize(def, "anything"), Some("anything".to_string()));
    }

    #[test]
    fn color() {
        assert_eq!(
            canon("Shape", "fill-color", "#336699"),
            Some("rgb(51,102,153)".to_string())
        );
        assert_eq!(
            canon("Shape", "fill-color", "white"),
            Some("rgb(255,255,255)".to_string())
        );
        assert_eq!(
            canon("Shape", "fill-color", "rgb(53,132,228)"),
            Some("rgb(53,132,228)".to_string())
        );
        assert_eq!(canon("Shape", "fill-color", "notacolor"), None);
        assert_eq!(canon("Shape", "fill-color", ""), None);
    }

    #[test]
    fn enums() {
        // Numeric values pass through unchecked (as in the C++ code).
        assert_eq!(canon("Button", "relief", "2"), Some("2".to_string()));
        assert_eq!(canon("Button", "relief", "7"), Some("7".to_string()));
        // Labels map case-insensitively to table values.
        assert_eq!(canon("Button", "relief", "Half"), Some("1".to_string()));
        assert_eq!(canon("Button", "relief", "NONE"), Some("2".to_string()));
        assert_eq!(
            canon("Frame", "shadow-type", "Etched out"),
            Some("4".to_string())
        );
        assert_eq!(canon("Button", "relief", "Nope"), None);
        assert_eq!(canon("Button", "relief", "-"), None);
    }
}

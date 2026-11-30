//! `.fdj` project files — port of `src/project_io.cpp` (lightgui eb0b5fc).
//!
//! Format version 1:
//!
//! ```json
//! { "format": "lightgui", "version": 1,
//!   "window": { "title", "class_name", "width", "height", "background", "menubar", "border_style", "icon", "position", "window_state" },
//!   "widgets": [ { "name", "type", "x", "y", "width", "height",
//!                  "props": { name: value, ... }, "signals": [...] } ] }
//! ```
//!
//! Loading is tolerant of unknown keys and missing fields, but strict
//! about the format tag. Property values are NOT validated here — the
//! designer re-validates every property through `canonicalize()` when it
//! rebuilds the canvas.
//!
//! Saving is byte-identical to the C++ saver for the same project
//! (same field order, indentation, and escaping — see
//! `tests/project_io_tests.rs`, which diffs against files written by the
//! C++ saver itself).

use crate::model::{Project, Widget};
use std::path::Path;

/// Escape a string the way the C++ `json_escape` does: `"` `\` `\n`
/// `\r` `\t`, other control bytes as `\u00xx` (lowercase hex); bytes
/// >= 0x20 pass through unchanged (UTF-8 preserved as-is).
pub fn json_escape(s: &str) -> String {
    // Byte-wise: escapes are ASCII, other bytes (incl. multi-byte UTF-8)
    // pass through unchanged, exactly like the C++ loop over `char`.
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    for &c in s.as_bytes() {
        match c {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            0x00..=0x1f => out.extend_from_slice(format!("\\u{c:04x}").as_bytes()),
            _ => out.push(c),
        }
    }
    // Safe: input was valid UTF-8 and only ASCII escapes were inserted.
    String::from_utf8(out).expect("json_escape produced invalid UTF-8")
}

/// Serialize a project exactly as the C++ saver writes it.
pub fn save_to_string(p: &Project) -> String {
    let mut o = String::new();
    o.push_str("{\n");
    o.push_str("  \"format\": \"lightgui\",\n");
    o.push_str("  \"version\": 1,\n");
    o.push_str("  \"window\": {\n");
    o.push_str(&format!("    \"title\": \"{}\",\n", json_escape(&p.title)));
    o.push_str(&format!(
        "    \"class_name\": \"{}\",\n",
        json_escape(&p.class_name)
    ));
    o.push_str(&format!("    \"width\": {},\n", p.win_width));
    o.push_str(&format!("    \"height\": {},\n", p.win_height));
    o.push_str(&format!(
        "    \"background\": \"{}\",\n",
        json_escape(&p.background)
    ));
    o.push_str(&format!(
        "    \"menubar\": \"{}\",\n",
        json_escape(&p.menubar)
    ));
    o.push_str(&format!("    \"border_style\": {},\n", p.border_style));
    o.push_str(&format!(
        "    \"icon\": \"{}\",\n",
        json_escape(&p.icon)
    ));
    o.push_str(&format!("    \"position\": {},\n", p.position));
    o.push_str(&format!("    \"window_state\": {}\n", p.window_state));
    o.push_str("  },\n");
    o.push_str("  \"widgets\": [");
    for (i, w) in p.widgets.iter().enumerate() {
        o.push_str(if i == 0 { "\n" } else { ",\n" });
        o.push_str("    {\n");
        o.push_str(&format!("      \"name\": \"{}\",\n", json_escape(&w.name)));
        o.push_str(&format!(
            "      \"type\": \"{}\",\n",
            json_escape(&w.widget_type)
        ));
        o.push_str(&format!(
            "      \"x\": {}, \"y\": {}, \"width\": {}, \"height\": {},\n",
            w.x, w.y, w.width, w.height
        ));
        o.push_str("      \"props\": {");
        let mut first = true;
        for (k, v) in &w.props {
            o.push_str(if first { "" } else { "," });
            o.push_str(&format!(
                "\n        \"{}\": \"{}\"",
                json_escape(k),
                json_escape(v)
            ));
            first = false;
        }
        o.push_str(if w.props.is_empty() { "" } else { "\n      " });
        o.push_str("},\n");
        o.push_str("      \"signals\": [");
        for (j, s) in w.signals.iter().enumerate() {
            o.push_str(if j == 0 { "" } else { ", " });
            o.push_str(&format!("\"{}\"", json_escape(s)));
        }
        o.push_str("]\n");
        o.push_str("    }");
    }
    o.push_str(if p.widgets.is_empty() { "" } else { "\n  " });
    o.push_str("]\n}\n");
    o
}

fn jstr(j: Option<&serde_json::Value>, dflt: &str) -> String {
    match j {
        Some(serde_json::Value::String(s)) => s.clone(),
        _ => dflt.to_string(),
    }
}

fn jint(j: Option<&serde_json::Value>, dflt: i32) -> i32 {
    match j {
        Some(v) => match v.as_f64() {
            // C++: (int)double — truncate toward zero.
            Some(n) => n as i64 as i32,
            None => dflt,
        },
        None => dflt,
    }
}

/// Parse `.fdj` text with the C++ loader's semantics. `path` is used
/// only in error messages, mirroring the C++ strings.
pub fn load_from_str(text: &str, path: &str) -> Result<Project, String> {
    let root: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("invalid JSON in {path}: {e}"))?;
    if jstr(root.get("format"), "") != "lightgui" {
        return Err(format!("{path} is not an lightgui project file"));
    }
    if jint(root.get("version"), 0) != 1 {
        return Err(format!("{path} has an unsupported format version"));
    }

    let mut p = Project::default();
    if let Some(win) = root.get("window") {
        p.title = jstr(win.get("title"), &p.title.clone());
        p.class_name = jstr(win.get("class_name"), &p.class_name.clone());
        p.win_width = jint(win.get("width"), p.win_width);
        p.win_height = jint(win.get("height"), p.win_height);
        p.background = jstr(win.get("background"), "");
        p.menubar = jstr(win.get("menubar"), "");
        p.border_style = jint(win.get("border_style"), 0).clamp(0, 3);
        p.icon = jstr(win.get("icon"), "");
        p.position = jint(win.get("position"), 0).clamp(0, 4);
        p.window_state = jint(win.get("window_state"), 0).clamp(0, 3);
    }
    if !(50..=20000).contains(&p.win_width) {
        p.win_width = 800;
    }
    if !(50..=20000).contains(&p.win_height) {
        p.win_height = 600;
    }

    if let Some(serde_json::Value::Array(widgets)) = root.get("widgets") {
        for jw in widgets {
            let name = jstr(jw.get("name"), "");
            let widget_type = jstr(jw.get("type"), "");
            if name.is_empty() || widget_type.is_empty() {
                continue;
            }
            let mut w = Widget {
                name,
                widget_type,
                ..Widget::default()
            };
            w.x = jint(jw.get("x"), 0);
            w.y = jint(jw.get("y"), 0);
            w.width = jint(jw.get("width"), 100);
            w.height = jint(jw.get("height"), 30);
            if w.width < 10 {
                w.width = 10;
            }
            if w.height < 10 {
                w.height = 10;
            }
            if let Some(serde_json::Value::Object(props)) = jw.get("props") {
                for (k, v) in props {
                    if let serde_json::Value::String(s) = v {
                        w.props.insert(k.clone(), s.clone());
                    }
                }
            }
            if let Some(serde_json::Value::Array(sigs)) = jw.get("signals") {
                for s in sigs {
                    if let serde_json::Value::String(s) = s {
                        w.signals.push(s.clone());
                    }
                }
            }
            p.widgets.push(w);
        }
    }
    Ok(p)
}

/// Save a project file. Mirrors `save_project_file()`.
pub fn save_project_file(path: &Path, project: &Project) -> Result<(), String> {
    let text = save_to_string(project);
    std::fs::write(path, text).map_err(|_| format!("cannot open {} for writing", path.display()))
}

/// Load a project file. Mirrors `load_project_file()`.
pub fn load_project_file(path: &Path) -> Result<Project, String> {
    let text =
        std::fs::read_to_string(path).map_err(|_| format!("cannot open {}", path.display()))?;
    load_from_str(&text, &path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_matches_cpp() {
        assert_eq!(json_escape("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
        assert_eq!(
            json_escape("\u{1}\u{8}\u{c}\u{1f}"),
            "\\u0001\\u0008\\u000c\\u001f"
        );
        assert_eq!(json_escape("café — ☕"), "café — ☕");
        assert_eq!(json_escape("\t\r"), "\\t\\r");
    }

    #[test]
    fn empty_project_saves_like_cpp() {
        let want = "{\n  \"format\": \"lightgui\",\n  \"version\": 1,\n  \"window\": {\n    \"title\": \"Main Window\",\n    \"class_name\": \"MyWindow\",\n    \"width\": 800,\n    \"height\": 600,\n    \"background\": \"\",\n    \"menubar\": \"\",\n    \"border_style\": 0,\n    \"icon\": \"\",\n    \"position\": 0,\n    \"window_state\": 0\n  },\n  \"widgets\": []\n}\n";
        assert_eq!(save_to_string(&Project::default()), want);
    }

    #[test]
    fn load_tolerances() {
        // Unknown keys ignored, missing fields defaulted, bad widgets
        // skipped, non-string props/signals ignored, sizes clamped.
        let text = r#"{"format":"lightgui","version":1,"unknown":true,
          "window":{"title":"T","width":30,"height":99999},
          "widgets":[
            {"name":"","type":"Button"},
            {"name":"B","type":"Button","width":5,"height":5,
             "props":{"label":"x","n":42},"signals":["clicked",7]},
            {"name":"C","type":"Label","x":1.9,"y":2}
          ]}"#;
        let p = load_from_str(text, "t.fdj").unwrap();
        assert_eq!(p.title, "T");
        assert_eq!((p.win_width, p.win_height), (800, 600));
        assert_eq!(p.widgets.len(), 2);
        assert_eq!((p.widgets[0].width, p.widgets[0].height), (10, 10));
        assert_eq!(p.widgets[0].props.get("label").unwrap(), "x");
        assert!(!p.widgets[0].props.contains_key("n"));
        assert_eq!(p.widgets[0].signals, vec!["clicked"]);
        assert_eq!((p.widgets[1].x, p.widgets[1].y), (1, 2));

        assert!(load_from_str(r#"{"format":"other","version":1}"#, "t.fdj").is_err());
        assert!(load_from_str(r#"{"format":"lightgui","version":2}"#, "t.fdj").is_err());
        assert!(load_from_str(r#"{"format":"lightgui","version":1} trailing"#, "t.fdj").is_err());
        assert!(load_from_str(r#"not json"#, "t.fdj").is_err());
    }
}

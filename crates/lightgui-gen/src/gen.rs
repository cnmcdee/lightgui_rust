//! Code generator — transliteration of `src/generator.cpp` (lightgui
//! f2effa0, step 4 of the unified XFrame-native canvas).
//!
//! Turns the designed window (`Project` + widgets) into a compilable,
//! self-contained C++/XFrame project. The output is ALL CODE — one
//! `main.cpp` that opens the display, creates the top-level window,
//! sets up the `SStyle_Manager`, constructs one `lg::Holder<T>` per
//! placed widget (T is the XFrame class for the widget), applies the
//! widget's properties through the getter/setter API, wires connected
//! signals to stub handlers via the widgets' `std::function`
//! callbacks, and runs an X event loop dispatching through
//! `lg::IWidget` — plus a `CMakeLists.txt`, a `Makefile`, and a
//! `README.md`. No GTK, no `.ui` file.
//!
//! The generator keeps emitting C++ (it does not emit Rust); the
//! acceptance test is byte-identical output against the C++
//! generator's fixtures (`tests/fixtures/`, regenerated from the C++
//! `gen_matrix` harness).

use crate::ns_classes::XFRAME_NS_CLASSES;
use lightgui_core::canonicalize::trim_c;
use lightgui_core::cnum::{atof_c, atoi_c, fmt_g};
use lightgui_core::events::{find_event, EventKind};
use lightgui_core::model::{Project, Widget};
use lightgui_core::{class_kind, find_prop, looks_like_class, PropKind};
use std::path::Path;

pub struct GenResult {
    pub ok: bool,
    pub error: String,
    /// Paths written, in order.
    pub files: Vec<String>,
}

// ---------------------------------------------------------------- helpers

/// Escape a string for a C++ string literal. Control bytes become
/// octal `\ooo` (unlike the `.fdj` JSON escaping, which uses `\u00xx`).
pub fn esc_c(s: &str) -> String {
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    for &c in s.as_bytes() {
        match c {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            0x00..=0x1f => out.extend_from_slice(format!("\\{c:03o}").as_bytes()),
            _ => out.push(c),
        }
    }
    String::from_utf8(out).expect("esc_c produced invalid UTF-8")
}

/// Format a stored double for a C++ literal (varargs need a real double:
/// `"0"` would pass an int, so make sure a `.` or exponent is present).
fn fmt_double(v: &str) -> String {
    let s = fmt_g(atof_c(v));
    if s.find(['.', 'e', 'E', 'n', 'N']).is_none() {
        format!("{s}.0")
    } else {
        s
    }
}

/// Split a spec on one separator, trimming parts, dropping empties.
fn split_on(sep: char, spec: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let bytes = spec.as_bytes();
    let mut i = 0usize;
    while i <= bytes.len() {
        if i == bytes.len() || bytes[i] == sep as u8 {
            let one = trim_c(&spec[start..i]);
            if !one.is_empty() {
                out.push(one.to_string());
            }
            start = i + 1;
        }
        i += 1;
    }
    out
}

fn prop_or(w: &Widget, name: &str, dflt: &str) -> String {
    w.props
        .get(name)
        .cloned()
        .unwrap_or_else(|| dflt.to_string())
}

fn prop_bool(w: &Widget, name: &str, dflt: bool) -> bool {
    match w.props.get(name) {
        None => dflt,
        Some(v) => v == "true" || v == "1",
    }
}

fn prop_int(w: &Widget, name: &str, dflt: i32) -> i32 {
    match w.props.get(name) {
        None => dflt,
        // std::stoi semantics (the C++ side): a value with no numeric
        // prefix throws and the caller gets dflt. atoi_c would return
        // 0 for such a value (e.g. ListView columns "Name|Value"),
        // which wrongly emits a `columns=0` model-only note.
        Some(v) => {
            let t = v.trim_start();
            let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
            if digits.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                atoi_c(v)
            } else {
                dflt
            }
        }
    }
}

/// Parse a designer colour: `#rrggbb`, `#rgb`, `rgb(r,g,b)`, or a basic
/// colour name. The designer canonicalises Color props to `rgb(...)`,
/// but loaded .fdj files may carry the other forms.
fn parse_color(v: &str) -> Option<(i32, i32, i32)> {
    let s = trim_c(v);
    if s.is_empty() {
        return None;
    }
    let low = s.to_ascii_lowercase();
    let named: Option<(i32, i32, i32)> = match low.as_str() {
        "black" => Some((0, 0, 0)),
        "white" => Some((255, 255, 255)),
        "red" => Some((255, 0, 0)),
        "green" => Some((0, 128, 0)),
        "blue" => Some((0, 0, 255)),
        "yellow" => Some((255, 255, 0)),
        "cyan" => Some((0, 255, 255)),
        "magenta" => Some((255, 0, 255)),
        "gray" | "grey" => Some((128, 128, 128)),
        "orange" => Some((255, 165, 0)),
        "purple" => Some((128, 0, 128)),
        _ => None,
    };
    if let Some(rgb) = named {
        return Some(rgb);
    }
    if let Some(h) = s.strip_prefix('#') {
        let h = if h.len() == 3 {
            let mut e = String::with_capacity(6);
            for c in h.chars() {
                e.push(c);
                e.push(c);
            }
            e
        } else {
            h.to_string()
        };
        if h.len() != 6 {
            return None;
        }
        let r = i32::from_str_radix(&h[0..2], 16).ok()?;
        let g = i32::from_str_radix(&h[2..4], 16).ok()?;
        let b = i32::from_str_radix(&h[4..6], 16).ok()?;
        return Some((r, g, b));
    }
    if low.starts_with("rgb(") && s.ends_with(')') {
        let inner = &s[4..s.len() - 1];
        let parts = split_on(',', inner);
        if parts.len() < 3 {
            return None;
        }
        let r = parts[0].parse::<i32>().ok()?;
        let g = parts[1].parse::<i32>().ok()?;
        let b = parts[2].parse::<i32>().ok()?;
        return Some((r, g, b));
    }
    None
}

/// `"r, g, b"` for a `*_rgb(...)` call, or `""` when the prop is
/// absent/unparsable.
fn prop_rgb_args(w: &Widget, name: &str) -> String {
    let Some(v) = w.props.get(name) else {
        return String::new();
    };
    match parse_color(v) {
        Some((r, g, b)) => format!("{r}, {g}, {b}"),
        None => String::new(),
    }
}

fn sanitize_class(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        }
    }
    if out.is_empty() {
        out = "MyWindow".to_string();
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out = format!("W{out}");
    }
    out
}

/// Widget name -> C++ identifier (names are already Button_001-style,
/// but loaded projects could carry anything).
fn sanitize_ident(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        }
    }
    if out.is_empty() {
        out = "widget".to_string();
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out = format!("w_{out}");
    }
    out
}

/// Identifier fragment from a label (`"Save As"` -> `"save_as"`).
fn id_part(label: &str) -> String {
    let mut out = String::new();
    for c in label.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "item".to_string()
    } else {
        out
    }
}

/// Signal name -> identifier fragment (`"value-changed"` ->
/// `"value_changed"`).
fn sig_part(signal: &str) -> String {
    signal
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

// ---------------------------------------------------------------- menus

struct MenuDef {
    label: String,
    items: Vec<String>,
}

/// Parse the designer's menu spec: one `"Label: Item | Item | -"` per line.
fn parse_menus(spec: &str) -> Vec<MenuDef> {
    let mut out = Vec::new();
    for line in spec.split('\n') {
        let Some(colon) = line.find(':') else {
            continue;
        };
        let label = trim_c(&line[..colon]);
        if label.is_empty() {
            continue;
        }
        let mut m = MenuDef {
            label: label.to_string(),
            items: Vec::new(),
        };
        for item in line[colon + 1..].split('|') {
            let item = trim_c(item);
            if !item.is_empty() {
                m.items.push(item.to_string());
            }
        }
        out.push(m);
    }
    out
}

// ------------------------------------------------------- type -> XFrame class
//
// One row per designer palette type. `fill` names the setter the
// generated code uses for the common background prop, or "" when the
// class has no such setter (then a per-widget style clone carries the
// colour instead — see emit_widget_styles). `srgb` marks setters taking
// Srgb{r, g, b} rather than (r, g, b) ints. The setter names below were
// verified against widgets/components/<Cls>/<Cls>.h (getter/setter pass,
// Nov 29 2026); only setters that exist on that class are named, so the
// generated code always compiles.
//
// Foreground (`text`) is ALWAYS "" — it rides the per-widget style.
// The widgets' set_text_color_rgb only affects the DISABLED text, while
// the enabled text colour comes from the style — verified by rendering
// Nov 30 2026. The one exception in the other direction: ComboBox fill
// is "" too, because set_fill_color_rgb colours only the dropdown list,
// not the main field.

#[derive(Clone, Copy)]
struct XFrameMap {
    key: &'static str,  // designer palette type key
    cls: &'static str,  // XFrame class (widgets/common/registry.h)
    fill: &'static str, // background setter, "" = none (use a style)
    text: &'static str, // foreground setter, "" = none (use a style)
    fill_srgb: bool,    // fill setter takes Srgb, not (r, g, b)
    text_srgb: bool,
}

static K_XFRAME_MAP: &[XFrameMap] = &[
    XFrameMap {
        key: "Button",
        cls: "GtkButton",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Label",
        cls: "GtkLabel",
        fill: "set_fill_color_rgb",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Entry",
        cls: "GtkEntry",
        fill: "set_fill_color_rgb",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Checkbutton",
        cls: "GtkCheckButton",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "ToggleButton",
        cls: "GtkToggleButton",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Radiobutton",
        cls: "GtkRadioButton",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Frame",
        cls: "GtkFrame",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Combobox",
        cls: "GtkComboBoxText",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Listbox",
        cls: "GtkListBox",
        fill: "set_frame_background_color_rgb",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "CheckListBox",
        cls: "TCheckListBox",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Menubutton",
        cls: "GtkMenuButton",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Canvas",
        cls: "GtkDrawingArea",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Scale",
        cls: "GtkScale",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Scrollbar",
        cls: "GtkScrollbar",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Text",
        cls: "GtkTextView",
        fill: "set_fill_color_rgb",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Toplevel",
        cls: "GtkWindow",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Spreadsheet",
        cls: "XSpreadsheet",
        fill: "set_white_color_rgb",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "StockChart",
        cls: "StockCandlestickChart",
        fill: "set_bg_color",
        text: "",
        fill_srgb: true,
        text_srgb: false,
    },
    XFrameMap {
        key: "Memo",
        cls: "TMemo",
        fill: "set_fill_color_rgb",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "GroupBox",
        cls: "GtkFrame",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Panel",
        cls: "GtkFrame",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Image",
        cls: "GtkImage",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Shape",
        cls: "TShape",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Notebook",
        cls: "GtkNotebook",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "ScrollBox",
        cls: "GtkScrolledWindow",
        fill: "set_viewport_background_color_rgb",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Splitter",
        cls: "GtkPaned",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "StatusBar",
        cls: "GtkStatusbar",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "ToolBar",
        cls: "GtkToolbar",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "MenuBar",
        cls: "GtkMenuBar",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "SpinEdit",
        cls: "GtkSpinButton",
        fill: "set_fill_color_rgb",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "TrackBar",
        cls: "GtkScale",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "ProgressBar",
        cls: "GtkProgressBar",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "DateTimePicker",
        cls: "GtkCalendar",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "ColorBox",
        cls: "GtkColorButton",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "ListView",
        cls: "GtkListView",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "TreeView",
        cls: "GtkTreeView",
        fill: "",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "StringGrid",
        cls: "XSpreadsheet",
        fill: "set_white_color_rgb",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
    XFrameMap {
        key: "Plot",
        cls: "XGraph",
        fill: "set_white_color_rgb",
        text: "",
        fill_srgb: false,
        text_srgb: false,
    },
];

fn find_map(key: &str) -> Option<&'static XFrameMap> {
    K_XFRAME_MAP.iter().find(|m| m.key == key)
}

/// Namespace-qualify a widget class name for use as a C++ type. Most
/// classes are global, but 165 indicator classes live in `xframe::`.
fn qualified_class(cls: &str) -> String {
    if XFRAME_NS_CLASSES.binary_search(&cls).is_ok() {
        format!("xframe::{cls}")
    } else {
        cls.to_string()
    }
}

/// A widget resolved to its XFrame class. `kind` is the prop/event
/// branch key: the palette key for mapped rows, the class kind for
/// direct class names.
struct Resolved<'a> {
    w: &'a Widget,
    cls: &'a str,
    kind: String,
    map: XFrameMap,
    var: String,
}

fn resolve(w: &Widget) -> Option<Resolved<'_>> {
    if let Some(m) = find_map(&w.widget_type) {
        return Some(Resolved {
            w,
            cls: m.cls,
            kind: m.key.to_string(),
            map: *m,
            var: sanitize_ident(&w.name),
        });
    }
    if looks_like_class(&w.widget_type) {
        let kind = class_kind(&w.widget_type)
            .unwrap_or(&w.widget_type)
            .to_string();
        return Some(Resolved {
            w,
            cls: &w.widget_type,
            kind,
            map: XFrameMap {
                key: "",
                cls: "",
                fill: "",
                text: "",
                fill_srgb: false,
                text_srgb: false,
            },
            var: sanitize_ident(&w.name),
        });
    }
    None
}

// ------------------------------------------------------- per-widget styles
//
// Colours the widget class cannot take directly (no fill/text setter)
// and the Inspector border props ride on a per-widget style cloned from
// the default: add_style_ex(<var>_style, fill, outline, line, text,
// radius, linewidth, font) + set_style_name. This is the same mechanism
// the canvas uses for borders.

struct StyleSpec {
    needed: bool,
    fill_r: i32,
    fill_g: i32,
    fill_b: i32,
    line_r: i32,
    line_g: i32,
    line_b: i32,
    text_r: i32,
    text_g: i32,
    text_b: i32,
    radius: i32,
    linewidth: i32,
    // Font argument for add_style_ex: the default XLFD literal, or a
    // lightgui_pick_font(...) call when the widget has a custom font.
    font_expr: String,
}

fn style_for(w: &Widget, m: &XFrameMap) -> StyleSpec {
    let mut s = StyleSpec {
        needed: false,
        fill_r: 225,
        fill_g: 225,
        fill_b: 225,
        line_r: 60,
        line_g: 60,
        line_b: 60,
        text_r: 20,
        text_g: 20,
        text_b: 20,
        radius: 6,
        linewidth: 1,
        font_expr: "\"-misc-fixed-medium-r-normal--13-*\"".to_string(),
    };
    let has_bg =
        w.props.contains_key("background") && parse_color(&prop_or(w, "background", "")).is_some();
    let has_fg =
        w.props.contains_key("foreground") && parse_color(&prop_or(w, "foreground", "")).is_some();
    let bw = prop_int(w, "border-width", 0);
    let br = prop_int(w, "border-radius", 0);
    let has_bc = w.props.contains_key("border-color")
        && parse_color(&prop_or(w, "border-color", "")).is_some();
    let font_custom = widget_font_custom(w);
    s.needed = (has_bg && m.fill.is_empty())
        || (has_fg && m.text.is_empty())
        || bw > 0
        || br > 0
        || has_bc
        || font_custom;
    if !s.needed {
        return s;
    }
    s.font_expr = widget_font_expr(w);
    if has_bg && m.fill.is_empty() {
        if let Some((r, g, b)) = parse_color(&prop_or(w, "background", "")) {
            s.fill_r = r;
            s.fill_g = g;
            s.fill_b = b;
        }
    }
    if has_fg && m.text.is_empty() {
        if let Some((r, g, b)) = parse_color(&prop_or(w, "foreground", "")) {
            s.text_r = r;
            s.text_g = g;
            s.text_b = b;
        }
    }
    if has_bc {
        if let Some((r, g, b)) = parse_color(&prop_or(w, "border-color", "")) {
            s.line_r = r;
            s.line_g = g;
            s.line_b = b;
        }
    }
    if br > 0 {
        s.radius = br;
    }
    if bw > 0 {
        s.linewidth = bw;
    }
    s
}

fn emit_widget_styles(o: &mut String, widgets: &[Widget]) {
    for w in widgets {
        let Some(r) = resolve(w) else {
            continue;
        };
        let s = style_for(w, &r.map);
        if !s.needed {
            continue;
        }
        let var = &r.var;
        o.push_str(&format!(
            "    styles.add_style_ex(\"{var}_style\", Srgb{{{fill_r}, {fill_g}, {fill_b}}}, Srgb{{120, 120, 120}}, Srgb{{{line_r}, {line_g}, {line_b}}}, Srgb{{{text_r}, {text_g}, {text_b}}}, {radius}, {linewidth}, {font_expr});\n",
            fill_r = s.fill_r,
            fill_g = s.fill_g,
            fill_b = s.fill_b,
            line_r = s.line_r,
            line_g = s.line_g,
            line_b = s.line_b,
            text_r = s.text_r,
            text_g = s.text_g,
            text_b = s.text_b,
            radius = s.radius,
            linewidth = s.linewidth,
            font_expr = s.font_expr,
        ));
    }
}

// ------------------------------------------------------- widget properties
//
// One setter call per designer prop, but ONLY where the mapped XFrame
// class has that setter (verified against the widget headers). A prop
// with no setter on the class is left out — the generated code must
// compile for every design, and a wrong guess would not. Unmapped
// design data is noted in a comment where the loss is visible
// (Shape/Canvas/Plot/StockChart), and in the generated README.

fn emit_color_call(o: &mut String, var: &str, setter: &str, srgb: bool, rgb_args: &str) {
    if srgb {
        o.push_str(&format!("    {var}.w.{setter}(Srgb{{{rgb_args}}});\n"));
    } else {
        o.push_str(&format!("    {var}.w.{setter}({rgb_args});\n"));
    }
}

/// Recursive GtkTreeView::Node aggregate: `"Root/Leaf"` ->
/// `GtkTreeView::Node{{"Root"}, {GtkTreeView::Node{{"Leaf"}, {}, true}}, true}`
fn tree_node_expr(segs: &[String], i: usize) -> String {
    let mut o = String::new();
    o.push_str(&format!(
        "GtkTreeView::Node{{{{\"{}\"}}, {{",
        esc_c(&segs[i])
    ));
    if i + 1 < segs.len() {
        o.push_str(&tree_node_expr(segs, i + 1));
    }
    o.push_str("}, true}");
    o
}

// Emit set_marks({v, v, ...}) for a Scale/TrackBar from tick-marks +
// frequency over [mn, mx] (mirrors refresh_range_marks in the canvas).
fn emit_scale_marks(o: &mut String, w: &Widget, var: &str, mn: f64, mx: f64) {
    if prop_int(w, "tick-marks", 0) == 0 {
        return;
    }
    let freq = prop_int(w, "frequency", 10);
    if freq <= 0 || mx <= mn {
        return;
    }
    let mut marks: Vec<f64> = Vec::new();
    let mut v = mn;
    while v <= mx {
        marks.push(v);
        v += freq as f64;
    }
    if marks.is_empty() || marks[marks.len() - 1] != mx {
        marks.push(mx);
    }
    let lit: Vec<String> = marks.iter().map(|v| fmt_double(&v.to_string())).collect();
    o.push_str(&format!("    {var}.w.set_marks({{{}}});\n", lit.join(", ")));
}

// ---- Phase 4 (proposal 2.22 / 4.12): Stock + Instrumentation ----
// Phase 4 capability table (generated by tools/gen_phase4_props.py).
// (prop, setter) rows the generator may emit for a class; the arg
// form comes from the Inspector table's kind for that prop.
static PHASE4_CAPS: &[(&str, &[(&str, &str)])] = &[
    ("InstAnalogGauge", &[("face-color", "set_face_color"), ("ink-color", "set_ink_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("maximum", "set_range"), ("minimum", "set_range"), ("needle-line-width", "set_needle_line_width"), ("value", "set_value")]),
    ("InstBarMeter", &[("amber-color", "set_amber_color"), ("face-color", "set_face_color"), ("green-color", "set_green_color"), ("ink-color", "set_ink_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("horizontal", "set_horizontal"), ("marker-line-width", "set_marker_line_width"), ("maximum", "set_range"), ("minimum", "set_range"), ("value", "set_value")]),
    ("InstBeacon", &[("beacon-color", "set_beacon_color"), ("dark-color", "set_dark_color"), ("hover-color", "set_hover_color"), ("white-color", "set_white_color"), ("brightness", "set_brightness"), ("flash-rate", "set_flash_rate"), ("on", "set_on"), ("phase", "set_phase")]),
    ("InstBezel", &[("ink-color", "set_ink_color"), ("panel-color", "set_panel_color"), ("screw-color", "set_screw_color"), ("screw-ring-color", "set_screw_ring_color"), ("white-color", "set_white_color")]),
    ("InstCircuitBreaker", &[("amber-color", "set_amber_color"), ("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("green-color", "set_green_color"), ("panel-color", "set_panel_color"), ("plate-color", "set_plate_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("lever-line-width", "set_lever_line_width")]),
    ("InstControlPanel", &[("amber-color", "set_amber_color"), ("face-color", "set_face_color"), ("ink-color", "set_ink_color"), ("panel-color", "set_panel_color"), ("screw-color", "set_screw_color"), ("screw-ring-color", "set_screw_ring_color"), ("white-color", "set_white_color"), ("grid-cols", "set_grid_cols"), ("grid-rows", "set_grid_rows")]),
    ("InstDigitalReadout", &[("amber-color", "set_amber_color"), ("dark-color", "set_dark_color"), ("ink-color", "set_ink_color"), ("segment-off-color", "set_segment_off_color"), ("segment-on-color", "set_segment_on_color"), ("white-color", "set_white_color"), ("maximum", "set_range"), ("minimum", "set_range"), ("value", "set_value")]),
    ("InstEmergencyStop", &[("amber-color", "set_amber_color"), ("dark-color", "set_dark_color"), ("red-color", "set_red_color"), ("redlit-color", "set_redlit_color"), ("surround-color", "set_surround_color"), ("white-color", "set_white_color"), ("on", "set_on")]),
    ("InstFlowMeter", &[("face-color", "set_face_color"), ("ink-color", "set_ink_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("maximum", "set_range"), ("minimum", "set_range"), ("value", "set_value")]),
    ("InstHorizontalTankLevel", &[("amber-color", "set_amber_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("hover-color", "set_hover_color"), ("ink-color", "set_ink_color"), ("pale-color", "set_pale_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("alarm-hi", "set_alarm_hi"), ("alarm-hi-hi", "set_alarm_hi_hi"), ("alarm-lo", "set_alarm_lo"), ("alarm-lo-lo", "set_alarm_lo_lo"), ("level", "set_level")]),
    ("InstKeySwitch", &[("amber-color", "set_amber_color"), ("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("panel-color", "set_panel_color"), ("plate-color", "set_plate_color"), ("white-color", "set_white_color"), ("key-in", "set_key_in"), ("pointer-line-width", "set_pointer_line_width"), ("positions", "set_positions")]),
    ("InstLampTestButton", &[("bezel-color", "set_bezel_color"), ("face-color", "set_face_color"), ("face-down-color", "set_face_down_color"), ("hover-color", "set_hover_color"), ("white-color", "set_white_color")]),
    ("InstLedBlue", &[("dark-color", "set_dark_color"), ("hover-color", "set_hover_color"), ("lead-color", "set_lead_color"), ("lens-color", "set_lens_color"), ("white-color", "set_white_color"), ("brightness", "set_brightness"), ("on", "set_on")]),
    ("InstLedDigits1", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("decimal-places", "set_decimal_places"), ("value", "set_value")]),
    ("InstLedDigits2", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("decimal-places", "set_decimal_places"), ("value", "set_value")]),
    ("InstLedDigits3", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("decimal-places", "set_decimal_places"), ("value", "set_value")]),
    ("InstLedDigits4", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("decimal-places", "set_decimal_places"), ("value", "set_value")]),
    ("InstLedDigits5", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("decimal-places", "set_decimal_places"), ("value", "set_value")]),
    ("InstLedDigits6", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("decimal-places", "set_decimal_places"), ("value", "set_value")]),
    ("InstLedGreen", &[("dark-color", "set_dark_color"), ("hover-color", "set_hover_color"), ("lead-color", "set_lead_color"), ("lens-color", "set_lens_color"), ("white-color", "set_white_color"), ("brightness", "set_brightness"), ("on", "set_on")]),
    ("InstLedRed", &[("dark-color", "set_dark_color"), ("hover-color", "set_hover_color"), ("lead-color", "set_lead_color"), ("lens-color", "set_lens_color"), ("white-color", "set_white_color"), ("brightness", "set_brightness"), ("on", "set_on")]),
    ("InstLevelColumnGauge", &[("amber-color", "set_amber_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("hover-color", "set_hover_color"), ("ink-color", "set_ink_color"), ("pale-color", "set_pale_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("alarm-hi", "set_alarm_hi"), ("alarm-hi-hi", "set_alarm_hi_hi"), ("alarm-lo", "set_alarm_lo"), ("alarm-lo-lo", "set_alarm_lo_lo"), ("level", "set_level")]),
    ("InstLevelTransmitter", &[("amber-color", "set_amber_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("hover-color", "set_hover_color"), ("ink-color", "set_ink_color"), ("pale-color", "set_pale_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("alarm-hi", "set_alarm_hi"), ("alarm-hi-hi", "set_alarm_hi_hi"), ("alarm-lo", "set_alarm_lo"), ("alarm-lo-lo", "set_alarm_lo_lo"), ("level", "set_level")]),
    ("InstManometer", &[("blue-color", "set_blue_color"), ("face-color", "set_face_color"), ("ink-color", "set_ink_color"), ("white-color", "set_white_color"), ("maximum", "set_range"), ("minimum", "set_range"), ("value", "set_value")]),
    ("InstNameplate", &[("amber-color", "set_amber_color"), ("dark-color", "set_dark_color"), ("engraved-color", "set_engraved_color"), ("grey-color", "set_grey_color"), ("screw-color", "set_screw_color"), ("screw-ring-color", "set_screw_ring_color"), ("white-color", "set_white_color")]),
    ("InstNeedleEdgewise", &[("bezel-color", "set_bezel_color"), ("face-color", "set_face_color"), ("needle-color", "set_needle_color"), ("panel-color", "set_panel_color"), ("red-color", "set_red_color"), ("tick-color", "set_tick_color"), ("maximum", "set_range"), ("minimum", "set_range"), ("value", "set_value")]),
    ("InstNeedleKnifeEdge", &[("bezel-color", "set_bezel_color"), ("face-color", "set_face_color"), ("mirror-color", "set_mirror_color"), ("needle-color", "set_needle_color"), ("panel-color", "set_panel_color"), ("red-color", "set_red_color"), ("tick-color", "set_tick_color"), ("maximum", "set_range"), ("minimum", "set_range"), ("value", "set_value")]),
    ("InstNeedleTapered", &[("bezel-color", "set_bezel_color"), ("face-color", "set_face_color"), ("needle-color", "set_needle_color"), ("panel-color", "set_panel_color"), ("red-color", "set_red_color"), ("tick-color", "set_tick_color"), ("maximum", "set_range"), ("minimum", "set_range"), ("value", "set_value")]),
    ("InstNeedleVu", &[("bezel-color", "set_bezel_color"), ("face-color", "set_face_color"), ("needle-color", "set_needle_color"), ("panel-color", "set_panel_color"), ("red-color", "set_red_color"), ("tick-color", "set_tick_color"), ("maximum", "set_range"), ("minimum", "set_range"), ("value", "set_value")]),
    ("InstOpenChannelLevel", &[("amber-color", "set_amber_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("hover-color", "set_hover_color"), ("ink-color", "set_ink_color"), ("pale-color", "set_pale_color"), ("red-color", "set_red_color"), ("surface-color", "set_surface_color"), ("white-color", "set_white_color"), ("alarm-hi", "set_alarm_hi"), ("alarm-hi-hi", "set_alarm_hi_hi"), ("alarm-lo", "set_alarm_lo"), ("alarm-lo-lo", "set_alarm_lo_lo"), ("level", "set_level")]),
    ("InstPanelLampAmber", &[("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("hover-color", "set_hover_color"), ("lens-color", "set_lens_color"), ("ring-color", "set_ring_color"), ("white-color", "set_white_color"), ("brightness", "set_brightness"), ("on", "set_on")]),
    ("InstPanelLampBlue", &[("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("hover-color", "set_hover_color"), ("lens-color", "set_lens_color"), ("ring-color", "set_ring_color"), ("white-color", "set_white_color"), ("brightness", "set_brightness"), ("on", "set_on")]),
    ("InstPanelLampGreen", &[("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("hover-color", "set_hover_color"), ("lens-color", "set_lens_color"), ("ring-color", "set_ring_color"), ("white-color", "set_white_color"), ("brightness", "set_brightness"), ("on", "set_on")]),
    ("InstPanelLampRed", &[("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("hover-color", "set_hover_color"), ("lens-color", "set_lens_color"), ("ring-color", "set_ring_color"), ("white-color", "set_white_color"), ("brightness", "set_brightness"), ("on", "set_on")]),
    ("InstPanelLampWhite", &[("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("hover-color", "set_hover_color"), ("lens-color", "set_lens_color"), ("ring-color", "set_ring_color"), ("white-color", "set_white_color"), ("brightness", "set_brightness"), ("on", "set_on")]),
    ("InstPanelPlate", &[("amber-color", "set_amber_color"), ("ink-color", "set_ink_color"), ("panel-color", "set_panel_color"), ("screw-color", "set_screw_color"), ("screw-ring-color", "set_screw_ring_color"), ("white-color", "set_white_color")]),
    ("InstPressureGauge", &[("face-color", "set_face_color"), ("ink-color", "set_ink_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("maximum", "set_range"), ("minimum", "set_range"), ("needle-line-width", "set_needle_line_width"), ("value", "set_value")]),
    ("InstPushButton", &[("amber-color", "set_amber_color"), ("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("green-color", "set_green_color"), ("greenlit-color", "set_greenlit_color"), ("red-color", "set_red_color"), ("redlit-color", "set_redlit_color"), ("white-color", "set_white_color"), ("on", "set_on")]),
    ("InstPushButtonLatching", &[("amber-color", "set_amber_color"), ("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("green-color", "set_green_color"), ("greenlit-color", "set_greenlit_color"), ("redlit-color", "set_redlit_color"), ("white-color", "set_white_color"), ("on", "set_on")]),
    ("InstRgbStatusLed", &[("blue-channel-color", "set_blue_channel_color"), ("dark-color", "set_dark_color"), ("green-channel-color", "set_green_channel_color"), ("hover-color", "set_hover_color"), ("red-channel-color", "set_red_channel_color"), ("swatch-outline-color", "set_swatch_outline_color"), ("white-color", "set_white_color"), ("all-on", "set_all"), ("blue-on", "set_blue"), ("brightness", "set_brightness"), ("green-on", "set_green"), ("red-on", "set_red")]),
    ("InstRockerSwitch", &[("amber-color", "set_amber_color"), ("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("dimred-color", "set_dimred_color"), ("green-color", "set_green_color"), ("panel-color", "set_panel_color"), ("rocker-color", "set_rocker_color"), ("white-color", "set_white_color"), ("on", "set_on")]),
    ("InstRockerSwitchDouble", &[("amber-color", "set_amber_color"), ("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("green-color", "set_green_color"), ("red-color", "set_red_color"), ("rocker-color", "set_rocker_color"), ("white-color", "set_white_color"), ("position", "set_position")]),
    ("InstRockerSwitchIlluminated", &[("amber-color", "set_amber_color"), ("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("dimred-color", "set_dimred_color"), ("green-color", "set_green_color"), ("greenlit-color", "set_greenlit_color"), ("red-color", "set_red_color"), ("rocker-color", "set_rocker_color"), ("white-color", "set_white_color"), ("on", "set_on")]),
    ("InstRotarySelector", &[("amber-color", "set_amber_color"), ("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("panel-color", "set_panel_color"), ("plate-color", "set_plate_color"), ("white-color", "set_white_color"), ("pointer-line-width", "set_pointer_line_width"), ("position", "set_position"), ("positions", "set_positions")]),
    ("InstSeg14Display1", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSeg14Display2", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSeg14Display3", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSeg14Display4", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSeg14Display5", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSeg14Display6", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSeg16Display1", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSeg16Display2", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSeg16Display3", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSeg16Display4", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSeg16Display5", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSeg16Display6", &[("bezel-color", "set_bezel_color"), ("dim-color", "set_dim_color"), ("label-color", "set_label_color"), ("lit-color", "set_lit_color"), ("value", "set_value")]),
    ("InstSightGlassLevel", &[("amber-color", "set_amber_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("hover-color", "set_hover_color"), ("ink-color", "set_ink_color"), ("pale-color", "set_pale_color"), ("red-color", "set_red_color"), ("steel-color", "set_steel_color"), ("white-color", "set_white_color"), ("alarm-hi", "set_alarm_hi"), ("alarm-hi-hi", "set_alarm_hi_hi"), ("alarm-lo", "set_alarm_lo"), ("alarm-lo-lo", "set_alarm_lo_lo"), ("level", "set_level")]),
    ("InstSlideSwitch", &[("amber-color", "set_amber_color"), ("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("green-color", "set_green_color"), ("panel-color", "set_panel_color"), ("rocker-color", "set_rocker_color"), ("white-color", "set_white_color"), ("on", "set_on")]),
    ("InstSphericalTankLevel", &[("amber-color", "set_amber_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("hover-color", "set_hover_color"), ("ink-color", "set_ink_color"), ("pale-color", "set_pale_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("alarm-hi", "set_alarm_hi"), ("alarm-hi-hi", "set_alarm_hi_hi"), ("alarm-lo", "set_alarm_lo"), ("alarm-lo-lo", "set_alarm_lo_lo"), ("level", "set_level")]),
    ("InstStackLight", &[("amber-color", "set_amber_color"), ("dark-color", "set_dark_color"), ("green-color", "set_green_color"), ("hover-color", "set_hover_color"), ("red-color", "set_red_color"), ("tier-outline-color", "set_tier_outline_color"), ("white-color", "set_white_color"), ("all-on", "set_all"), ("amber-brightness", "set_amber_brightness"), ("amber-on", "set_amber"), ("green-brightness", "set_green_brightness"), ("green-on", "set_green"), ("red-brightness", "set_red_brightness"), ("red-on", "set_red")]),
    ("InstTankLevelAlarms", &[("amber-color", "set_amber_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("hover-color", "set_hover_color"), ("ink-color", "set_ink_color"), ("pale-color", "set_pale_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("alarm-hi", "set_alarm_hi"), ("alarm-hi-hi", "set_alarm_hi_hi"), ("alarm-lo", "set_alarm_lo"), ("alarm-lo-lo", "set_alarm_lo_lo"), ("level", "set_level")]),
    ("InstTemperatureGauge", &[("face-color", "set_face_color"), ("ink-color", "set_ink_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("maximum", "set_range"), ("minimum", "set_range"), ("needle-line-width", "set_needle_line_width"), ("value", "set_value")]),
    ("InstToggleSwitch", &[("amber-color", "set_amber_color"), ("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("greenlit-color", "set_greenlit_color"), ("panel-color", "set_panel_color"), ("plate-color", "set_plate_color"), ("redlit-color", "set_redlit_color"), ("white-color", "set_white_color"), ("lever-line-width", "set_lever_line_width"), ("on", "set_on")]),
    ("InstToggleSwitchIlluminated", &[("amber-color", "set_amber_color"), ("bezel-color", "set_bezel_color"), ("dark-color", "set_dark_color"), ("dimred-color", "set_dimred_color"), ("greenlit-color", "set_greenlit_color"), ("panel-color", "set_panel_color"), ("plate-color", "set_plate_color"), ("white-color", "set_white_color"), ("lever-line-width", "set_lever_line_width"), ("on", "set_on")]),
    ("InstVerticalTankLevel", &[("amber-color", "set_amber_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("hover-color", "set_hover_color"), ("ink-color", "set_ink_color"), ("pale-color", "set_pale_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("alarm-hi", "set_alarm_hi"), ("alarm-hi-hi", "set_alarm_hi_hi"), ("alarm-lo", "set_alarm_lo"), ("alarm-lo-lo", "set_alarm_lo_lo"), ("level", "set_level")]),
    ("InstVuMeter", &[("face-color", "set_face_color"), ("ink-color", "set_ink_color"), ("red-color", "set_red_color"), ("white-color", "set_white_color"), ("maximum", "set_range"), ("minimum", "set_range"), ("needle-line-width", "set_needle_line_width"), ("value", "set_value")]),
    ("StockAccumulationDistribution", &[("line-color", "set_line_color"), ("symbol", "set_symbol"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockAreaChart", &[("axis-color", "set_axis_color"), ("down-color", "set_down_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("line-color", "set_line_color"), ("up-color", "set_up_color"), ("auto-y", "set_auto_y"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width"), ("view-count", "set_view_count"), ("view-first", "set_view_first"), ("y-max", "set_y_range"), ("y-min", "set_y_range")]),
    ("StockArrow", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("grid-color", "set_grid_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width")]),
    ("StockBaselineChart", &[("axis-color", "set_axis_color"), ("baseline-color", "set_baseline_color"), ("down-color", "set_down_color"), ("down-fill-color", "set_down_fill_color"), ("grid-color", "set_grid_color"), ("line-color", "set_line_color"), ("up-color", "set_up_color"), ("up-fill-color", "set_up_fill_color"), ("auto-y", "set_auto_y"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("baseline", "set_baseline"), ("line-width", "set_line_width"), ("view-count", "set_view_count"), ("view-first", "set_view_first"), ("y-max", "set_y_range"), ("y-min", "set_y_range")]),
    ("StockBrush", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("grid-color", "set_grid_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width")]),
    ("StockCandlestickChart", &[("axis-color", "set_axis_color"), ("down-color", "set_down_color"), ("grid-color", "set_grid_color"), ("up-color", "set_up_color"), ("auto-y", "set_auto_y"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("view-count", "set_view_count"), ("view-first", "set_view_first"), ("y-max", "set_y_range"), ("y-min", "set_y_range")]),
    ("StockCorrelationView", &[("axis-color", "set_axis_color"), ("corr-color", "set_corr_color"), ("grid-color", "set_grid_color"), ("scatter-color", "set_scatter_color"), ("zero-line-color", "set_zero_line_color"), ("view-count", "set_view_count"), ("view-first", "set_view_first"), ("window", "set_window")]),
    ("StockEllipse", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width")]),
    ("StockFibExtension", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("grid-color", "set_grid_color"), ("level-color", "set_level_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w")]),
    ("StockFibRetracement", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("grid-color", "set_grid_color"), ("level-color", "set_level_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w")]),
    ("StockHeikinAshi", &[("axis-color", "set_axis_color"), ("down-color", "set_down_color"), ("grid-color", "set_grid_color"), ("up-color", "set_up_color"), ("auto-y", "set_auto_y"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("view-count", "set_view_count"), ("view-first", "set_view_first"), ("y-max", "set_y_range"), ("y-min", "set_y_range")]),
    ("StockHollowCandles", &[("axis-color", "set_axis_color"), ("down-color", "set_down_color"), ("grid-color", "set_grid_color"), ("up-color", "set_up_color"), ("auto-y", "set_auto_y"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("view-count", "set_view_count"), ("view-first", "set_view_first"), ("y-max", "set_y_range"), ("y-min", "set_y_range")]),
    ("StockHorizontalLine", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("grid-color", "set_grid_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width")]),
    ("StockIndexedComparison", &[("base-line-color", "set_base_line_color"), ("base-value", "set_base_value"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockLineChart", &[("axis-color", "set_axis_color"), ("down-color", "set_down_color"), ("grid-color", "set_grid_color"), ("line-color", "set_line_color"), ("up-color", "set_up_color"), ("auto-y", "set_auto_y"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width"), ("view-count", "set_view_count"), ("view-first", "set_view_first"), ("y-max", "set_y_range"), ("y-min", "set_y_range")]),
    ("StockMeasureTool", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("grid-color", "set_grid_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width")]),
    ("StockMoneyFlowChart", &[("down-color", "set_down_color"), ("up-color", "set_up_color"), ("zero-line-color", "set_zero_line_color"), ("symbol", "set_symbol"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockMultiSymbolChart", &[("axis-color", "set_axis_color"), ("grid-color", "set_grid_color"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockOBVChart", &[("line-color", "set_line_color"), ("symbol", "set_symbol"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockOHLCBarChart", &[("axis-color", "set_axis_color"), ("down-color", "set_down_color"), ("grid-color", "set_grid_color"), ("up-color", "set_up_color"), ("auto-y", "set_auto_y"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("view-count", "set_view_count"), ("view-first", "set_view_first"), ("y-max", "set_y_range"), ("y-min", "set_y_range")]),
    ("StockOverlayChart", &[("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockParallelChannel", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("grid-color", "set_grid_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width")]),
    ("StockPitchfork", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("grid-color", "set_grid_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width")]),
    ("StockPriceLabel", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("grid-color", "set_grid_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w")]),
    ("StockRatioChart", &[("line-color", "set_line_color"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockRectangle", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width")]),
    ("StockRelativePerformance", &[("zero-line-color", "set_zero_line_color"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockRenko", &[("axis-color", "set_axis_color"), ("down-color", "set_down_color"), ("grid-color", "set_grid_color"), ("up-color", "set_up_color"), ("auto-y", "set_auto_y"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("brick-size", "set_brick_size"), ("view-count", "set_view_count"), ("view-first", "set_view_first"), ("y-max", "set_y_range"), ("y-min", "set_y_range")]),
    ("StockSectorComparison", &[("labels", "set_labels_text"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockSpreadChart", &[("line-color", "set_line_color"), ("zero-line-color", "set_zero_line_color"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockTextAnnotation", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("fill-color", "set_fill_color"), ("grid-color", "set_grid_color"), ("text-color", "set_text_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("annotation-text", "set_annotation_text"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w")]),
    ("StockTrendline", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("grid-color", "set_grid_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width")]),
    ("StockVWAP", &[("line-color", "set_line_color"), ("vwap-color", "set_vwap_color"), ("symbol", "set_symbol"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockVerticalLine", &[("axis-color", "set_axis_color"), ("candle-down-color", "set_candle_down_color"), ("candle-up-color", "set_candle_up_color"), ("color", "set_color"), ("grid-color", "set_grid_color"), ("anchor-1-bar", "set_anchors"), ("anchor-1-price", "set_anchors"), ("anchor-2-bar", "set_anchors"), ("anchor-2-price", "set_anchors"), ("anchor-3-bar", "set_anchors"), ("anchor-3-price", "set_anchors"), ("axis-height", "set_axis_h"), ("axis-width", "set_axis_w"), ("line-width", "set_line_width")]),
    ("StockVolumeBars", &[("down-color", "set_down_color"), ("grid-color", "set_grid_color"), ("line-color", "set_line_color"), ("up-color", "set_up_color"), ("symbol", "set_symbol"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockVolumeCandles", &[("down-color", "set_down_color"), ("up-color", "set_up_color"), ("symbol", "set_symbol"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
    ("StockVolumeProfile", &[("line-color", "set_line_color"), ("poc-color", "set_poc_color"), ("bins", "set_bins"), ("symbol", "set_symbol"), ("view-count", "set_view_count"), ("view-first", "set_view_first")]),
];

// Phase 4: classes with set_bg_color(Srgb) (generated by
// tools/gen_phase4_props.py). The common "background"
// prop is emitted through set_bg_color for these.
static PHASE4_BG_COLOR: &[&str] = &[
    "InstLedDigits1",
    "InstLedDigits2",
    "InstLedDigits3",
    "InstLedDigits4",
    "InstLedDigits5",
    "InstLedDigits6",
    "InstSeg14Display1",
    "InstSeg14Display2",
    "InstSeg14Display3",
    "InstSeg14Display4",
    "InstSeg14Display5",
    "InstSeg14Display6",
    "InstSeg16Display1",
    "InstSeg16Display2",
    "InstSeg16Display3",
    "InstSeg16Display4",
    "InstSeg16Display5",
    "InstSeg16Display6",
    "StockAccumulationDistribution",
    "StockAreaChart",
    "StockArrow",
    "StockBaselineChart",
    "StockBrush",
    "StockCandlestickChart",
    "StockCorrelationView",
    "StockEllipse",
    "StockFibExtension",
    "StockFibRetracement",
    "StockHeikinAshi",
    "StockHollowCandles",
    "StockHorizontalLine",
    "StockIndexedComparison",
    "StockLineChart",
    "StockMeasureTool",
    "StockMoneyFlowChart",
    "StockMultiSymbolChart",
    "StockOBVChart",
    "StockOHLCBarChart",
    "StockOverlayChart",
    "StockParallelChannel",
    "StockPitchfork",
    "StockPriceLabel",
    "StockRatioChart",
    "StockRectangle",
    "StockRelativePerformance",
    "StockRenko",
    "StockSectorComparison",
    "StockSpreadChart",
    "StockTextAnnotation",
    "StockTrendline",
    "StockVWAP",
    "StockVerticalLine",
    "StockVolumeBars",
    "StockVolumeCandles",
    "StockVolumeProfile",
];

/// Resolve the XFrame class name for a Phase 4 lookup: the StockChart
/// palette key maps to its class; direct class names pass through.
fn phase4_class(kind: &str) -> &str {
    if kind == "StockChart" {
        "StockCandlestickChart"
    } else {
        kind
    }
}

fn emit_widget_props(o: &mut String, w: &Widget, m: &XFrameMap, var: &str, kind: &str) {
    let t = kind;
    let has = |n: &str| w.props.get(n).is_some_and(|v| !v.is_empty());

    // Text / label first: the designer seeds label-ish props with the
    // widget name, so set_text(label) reproduces what the designer shows.
    if t == "Frame" || t == "GroupBox" || t == "Panel" {
        if has("label") {
            o.push_str(&format!(
                "    {var}.w.set_label(\"{}\");\n",
                esc_c(&prop_or(w, "label", ""))
            ));
        }
        if w.props.contains_key("label-xalign") {
            o.push_str(&format!(
                "    {var}.w.set_label_xalign({});\n",
                fmt_double(&prop_or(w, "label-xalign", "0"))
            ));
        }
        if w.props.contains_key("inset") {
            o.push_str(&format!(
                "    {var}.w.set_inset({});\n",
                prop_int(w, "inset", 8)
            ));
        }
        if w.props.contains_key("top-inset") {
            o.push_str(&format!(
                "    {var}.w.set_top_inset({});\n",
                prop_int(w, "top-inset", 14)
            ));
        }
    } else if t == "StatusBar" {
        if has("text") {
            o.push_str(&format!(
                "    {var}.w.set_text(\"{}\");\n",
                esc_c(&prop_or(w, "text", ""))
            ));
        }
        if has("panels") {
            o.push_str(&format!(
                "    {var}.w.set_items(\"{}\");\n",
                esc_c(&prop_or(w, "panels", ""))
            ));
        }
        if w.props.contains_key("size-grip") {
            o.push_str(&format!(
                "    {var}.w.set_size_grip({});\n",
                if prop_bool(w, "size-grip", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
    } else if has("label") {
        o.push_str(&format!(
            "    {var}.w.set_text(\"{}\");\n",
            esc_c(&prop_or(w, "label", ""))
        ));
    } else if has("text") {
        o.push_str(&format!(
            "    {var}.w.set_text(\"{}\");\n",
            esc_c(&prop_or(w, "text", ""))
        ));
    }

    if t == "Label" {
        if w.props.contains_key("xalign") {
            o.push_str(&format!(
                "    {var}.w.set_xalign({});\n",
                fmt_double(&prop_or(w, "xalign", "0.5"))
            ));
        }
        if w.props.contains_key("yalign") {
            o.push_str(&format!(
                "    {var}.w.set_yalign({});\n",
                fmt_double(&prop_or(w, "yalign", "0.5"))
            ));
        }
        if w.props.contains_key("wrap") {
            o.push_str(&format!(
                "    {var}.w.set_wrap({});\n",
                if prop_bool(w, "wrap", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("selectable") {
            o.push_str(&format!(
                "    {var}.w.set_selectable({});\n",
                if prop_bool(w, "selectable", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("transparent") {
            o.push_str(&format!(
                "    {var}.w.set_transparent({});\n",
                if prop_bool(w, "transparent", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("show-accel-char") && !prop_bool(w, "show-accel-char", true) {
            o.push_str(&format!("    {var}.w.set_show_accel_char(false);\n"));
        }
    } else if t == "Button" {
        if prop_bool(w, "default", false) {
            o.push_str(&format!("    {var}.w.set_default(true);\n"));
        }
        if prop_bool(w, "cancel", false) {
            o.push_str(&format!("    {var}.w.set_cancel(true);\n"));
        }
        if w.props.contains_key("kind") && prop_int(w, "kind", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_kind({});\n",
                prop_int(w, "kind", 0)
            ));
        }
        if w.props.contains_key("modal-result") && prop_int(w, "modal-result", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_modal_result({});\n",
                prop_int(w, "modal-result", 0)
            ));
        }
        if w.props.contains_key("layout") && prop_int(w, "layout", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_layout({});\n",
                prop_int(w, "layout", 0)
            ));
        }
    } else if t == "Entry" {
        if has("placeholder-text") {
            o.push_str(&format!(
                "    {var}.w.set_placeholder_text(\"{}\");\n",
                esc_c(&prop_or(w, "placeholder-text", ""))
            ));
        }
        if w.props.contains_key("max-length") {
            o.push_str(&format!(
                "    {var}.w.set_max_length({});\n",
                prop_int(w, "max-length", 0)
            ));
        }
        if w.props.contains_key("editable") {
            o.push_str(&format!(
                "    {var}.w.set_editable({});\n",
                if prop_bool(w, "editable", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        // Password: the new prop wins when present; a legacy
        // visibility=false means the same thing.
        let pw = if w.props.contains_key("password") {
            prop_bool(w, "password", false)
        } else {
            w.props.contains_key("visibility") && !prop_bool(w, "visibility", true)
        };
        if pw {
            o.push_str(&format!("    {var}.w.set_password(true);\n"));
        }
        if prop_bool(w, "show-password", false) {
            o.push_str(&format!("    {var}.w.set_show_password(true);\n"));
        }
        if w.props.contains_key("alignment") && prop_int(w, "alignment", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_alignment({});\n",
                prop_int(w, "alignment", 0)
            ));
        }
        if w.props.contains_key("char-case") && prop_int(w, "char-case", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_char_case({});\n",
                prop_int(w, "char-case", 0)
            ));
        }
        if prop_bool(w, "numbers-only", false) {
            o.push_str(&format!("    {var}.w.set_numbers_only(true);\n"));
        }
        if prop_bool(w, "hide-selection", false) {
            o.push_str(&format!("    {var}.w.set_hide_selection(true);\n"));
        }
        if prop_bool(w, "auto-select", false) {
            o.push_str(&format!("    {var}.w.set_auto_select(true);\n"));
        }
    } else if t == "Checkbutton" {
        if prop_bool(w, "allow-grayed", false) {
            o.push_str(&format!("    {var}.w.set_allow_grayed(true);\n"));
        }
        if w.props.contains_key("active") {
            o.push_str(&format!(
                "    {var}.w.set_active({});\n",
                if prop_bool(w, "active", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("inconsistent") {
            o.push_str(&format!(
                "    {var}.w.set_inconsistent({});\n",
                if prop_bool(w, "inconsistent", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("alignment") && prop_int(w, "alignment", 0) != 0 {
            o.push_str(&format!("    {var}.w.set_alignment(1);\n"));
        }
        if has("value-checked") {
            o.push_str(&format!(
                "    {var}.w.set_value_checked(\"{}\");\n",
                esc_c(&prop_or(w, "value-checked", ""))
            ));
        }
        if has("value-unchecked") {
            o.push_str(&format!(
                "    {var}.w.set_value_unchecked(\"{}\");\n",
                esc_c(&prop_or(w, "value-unchecked", ""))
            ));
        }
    } else if t == "ToggleButton" {
        if w.props.contains_key("active") {
            o.push_str(&format!(
                "    {var}.w.set_active({});\n",
                if prop_bool(w, "active", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("group-index") && prop_int(w, "group-index", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_group_index({});\n",
                prop_int(w, "group-index", 0)
            ));
        }
        if w.props.contains_key("allow-all-up") {
            o.push_str(&format!(
                "    {var}.w.set_allow_all_up({});\n",
                if prop_bool(w, "allow-all-up", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("flat") {
            o.push_str(&format!(
                "    {var}.w.set_flat({});\n",
                if prop_bool(w, "flat", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
    } else if t == "Radiobutton" {
        let grp = prop_int(w, "group", 0);
        if grp != 0 {
            o.push_str(&format!("    {var}.w.set_group_id({grp});\n"));
            o.push_str(&format!("    {var}.w.set_group(&radio_group_{grp});\n"));
        }
        if w.props.contains_key("active") {
            o.push_str(&format!(
                "    {var}.w.set_active({});\n",
                if prop_bool(w, "active", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
    } else if t == "Combobox" {
        if has("items") {
            for item in split_on('|', &prop_or(w, "items", "")) {
                o.push_str(&format!("    {var}.w.append_text(\"{}\");\n", esc_c(&item)));
            }
        }
        if w.props.contains_key("active") {
            o.push_str(&format!(
                "    {var}.w.set_active({});\n",
                prop_int(w, "active", 0)
            ));
        }
        if w.props.contains_key("style") && prop_int(w, "style", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_style({});\n",
                prop_int(w, "style", 0)
            ));
        }
        if w.props.contains_key("drop-down-count") && prop_int(w, "drop-down-count", 8) != 8 {
            o.push_str(&format!(
                "    {var}.w.set_drop_down_count({});\n",
                prop_int(w, "drop-down-count", 8)
            ));
        }
        if w.props.contains_key("drop-down-width") && prop_int(w, "drop-down-width", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_drop_down_width({});\n",
                prop_int(w, "drop-down-width", 0)
            ));
        }
        if prop_bool(w, "sorted", false) {
            o.push_str(&format!("    {var}.w.set_sorted(true);\n"));
        }
        if prop_bool(w, "read-only", false) {
            o.push_str(&format!("    {var}.w.set_read_only(true);\n"));
        }
        if w.props.contains_key("max-length") && prop_int(w, "max-length", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_max_length({});\n",
                prop_int(w, "max-length", 0)
            ));
        }
        if prop_bool(w, "auto-complete", false) {
            o.push_str(&format!("    {var}.w.set_auto_complete(true);\n"));
        }
        if w.props.contains_key("char-case") && prop_int(w, "char-case", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_char_case({});\n",
                prop_int(w, "char-case", 0)
            ));
        }
    } else if t == "Listbox" {
        if has("items") {
            for item in split_on('|', &prop_or(w, "items", "")) {
                o.push_str(&format!("    {var}.w.add_row(\"{}\");\n", esc_c(&item)));
            }
        }
        if w.props.contains_key("selection-mode") && prop_int(w, "selection-mode", 1) == 3 {
            o.push_str(&format!("    {var}.w.set_multi_select(true);\n"));
        }
        if w.props.contains_key("item-index") && prop_int(w, "item-index", -1) >= 0 {
            o.push_str(&format!(
                "    {var}.w.set_selected_row({});\n",
                prop_int(w, "item-index", -1)
            ));
        }
        if prop_bool(w, "sorted", false) {
            o.push_str(&format!("    {var}.w.set_sorted(true);\n"));
        }
        if w.props.contains_key("item-height") && prop_int(w, "item-height", 0) > 0 {
            o.push_str(&format!(
                "    {var}.w.set_row_height({});\n",
                prop_int(w, "item-height", 0)
            ));
        }
    } else if t == "CheckListBox" {
        if has("items") {
            for item in split_on('|', &prop_or(w, "items", "")) {
                o.push_str(&format!("    {var}.w.add_item(\"{}\");\n", esc_c(&item)));
            }
        }
        if prop_bool(w, "sorted", false) {
            o.push_str(&format!("    {var}.w.set_sorted(true);\n"));
        }
        if has("checked-items") {
            o.push_str(&format!(
                "    {var}.w.set_checked_items(\"{}\");\n",
                esc_c(&prop_or(w, "checked-items", ""))
            ));
        }
        if w.props.contains_key("item-index") && prop_int(w, "item-index", -1) >= 0 {
            o.push_str(&format!(
                "    {var}.w.set_selected_row({});\n",
                prop_int(w, "item-index", -1)
            ));
        }
        if w.props.contains_key("item-height") && prop_int(w, "item-height", 0) > 0 {
            o.push_str(&format!(
                "    {var}.w.set_row_height({});\n",
                prop_int(w, "item-height", 0)
            ));
        }
    } else if t == "Menubutton" {
        if w.props.contains_key("direction") && prop_int(w, "direction", 1) != 1 {
            o.push_str(&format!(
                "    {var}.w.set_direction({});\n",
                prop_int(w, "direction", 1)
            ));
        }
    } else if t == "Scale" {
        if w.props.contains_key("minimum") || w.props.contains_key("maximum") {
            o.push_str(&format!(
                "    {var}.w.set_range({}, {});\n",
                fmt_double(&prop_or(w, "minimum", "0")),
                fmt_double(&prop_or(w, "maximum", "100"))
            ));
        }
        if w.props.contains_key("value") {
            o.push_str(&format!(
                "    {var}.w.set_value({});\n",
                fmt_double(&prop_or(w, "value", "0"))
            ));
        }
        if w.props.contains_key("draw-value") {
            o.push_str(&format!(
                "    {var}.w.set_draw_value({});\n",
                if prop_bool(w, "draw-value", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("page-step")
            && prop_or(w, "page-step", "10").parse::<f64>().unwrap_or(10.0) != 10.0
        {
            o.push_str(&format!(
                "    {var}.w.set_page_step({});\n",
                fmt_double(&prop_or(w, "page-step", "10"))
            ));
        }
        emit_scale_marks(
            o,
            w,
            var,
            prop_or(w, "minimum", "0").parse::<f64>().unwrap_or(0.0),
            prop_or(w, "maximum", "100").parse::<f64>().unwrap_or(100.0),
        );
        if prop_bool(w, "show-sel-range", false) {
            o.push_str(&format!("    {var}.w.set_show_sel_range(true);\n"));
        }
        if w.props.contains_key("sel-start")
            && prop_or(w, "sel-start", "0").parse::<f64>().unwrap_or(0.0) != 0.0
        {
            o.push_str(&format!(
                "    {var}.w.set_sel_start({});\n",
                fmt_double(&prop_or(w, "sel-start", "0"))
            ));
        }
        if w.props.contains_key("sel-end")
            && prop_or(w, "sel-end", "0").parse::<f64>().unwrap_or(0.0) != 0.0
        {
            o.push_str(&format!(
                "    {var}.w.set_sel_end({});\n",
                fmt_double(&prop_or(w, "sel-end", "0"))
            ));
        }
    } else if t == "Scrollbar" {
        if w.props.contains_key("lower")
            && prop_or(w, "lower", "0").parse::<f64>().unwrap_or(0.0) != 0.0
        {
            o.push_str(&format!(
                "    {var}.w.set_lower({});\n",
                fmt_double(&prop_or(w, "lower", "0"))
            ));
        }
        if w.props.contains_key("upper") {
            o.push_str(&format!(
                "    {var}.w.set_upper({});\n",
                fmt_double(&prop_or(w, "upper", "100"))
            ));
        }
        if w.props.contains_key("page-size") {
            o.push_str(&format!(
                "    {var}.w.set_page_size({});\n",
                fmt_double(&prop_or(w, "page-size", "10"))
            ));
        }
        if w.props.contains_key("step-increment") {
            o.push_str(&format!(
                "    {var}.w.set_step({});\n",
                fmt_double(&prop_or(w, "step-increment", "1"))
            ));
        }
        if w.props.contains_key("page-increment")
            && prop_or(w, "page-increment", "10").parse::<f64>().unwrap_or(10.0) != 10.0
        {
            o.push_str(&format!(
                "    {var}.w.set_page_increment({});\n",
                fmt_double(&prop_or(w, "page-increment", "10"))
            ));
        }
        if w.props.contains_key("value") {
            o.push_str(&format!(
                "    {var}.w.set_value({});\n",
                fmt_double(&prop_or(w, "value", "0"))
            ));
        }
        if w.props.contains_key("orientation") && prop_int(w, "orientation", 0) != 0 {
            o.push_str(&format!("    {var}.w.set_orientation_vertical(true);\n"));
        }
        if w.props.contains_key("large-change")
            && prop_or(w, "large-change", "10").parse::<f64>().unwrap_or(10.0) != 10.0
        {
            o.push_str(&format!(
                "    {var}.w.set_page_increment({});\n",
                fmt_double(&prop_or(w, "large-change", "10"))
            ));
        }
    } else if t == "Text" {
        if w.props.contains_key("editable") {
            o.push_str(&format!(
                "    {var}.w.set_editable({});\n",
                if prop_bool(w, "editable", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("wrap-mode") {
            o.push_str(&format!(
                "    {var}.w.set_wrap_mode({});\n",
                if prop_int(w, "wrap-mode", 0) != 0 {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("cursor-visible") && !prop_bool(w, "cursor-visible", true) {
            o.push_str(&format!("    {var}.w.set_cursor_visible(false);\n"));
        }
        if w.props.contains_key("max-length") && prop_int(w, "max-length", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_max_length({});\n",
                prop_int(w, "max-length", 0)
            ));
        }
        if w.props.contains_key("scroll-bars") && prop_int(w, "scroll-bars", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_scroll_bars({});\n",
                prop_int(w, "scroll-bars", 0)
            ));
        }
        if w.props.contains_key("want-tabs") && !prop_bool(w, "want-tabs", true) {
            o.push_str(&format!("    {var}.w.set_want_tabs(false);\n"));
        }
        if w.props.contains_key("want-returns") && !prop_bool(w, "want-returns", true) {
            o.push_str(&format!("    {var}.w.set_want_returns(false);\n"));
        }
        if prop_bool(w, "hide-selection", false) {
            o.push_str(&format!("    {var}.w.set_hide_selection(true);\n"));
        }
        if w.props.contains_key("alignment") && prop_int(w, "alignment", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_alignment({});\n",
                prop_int(w, "alignment", 0)
            ));
        }
    } else if t == "Memo" {
        if w.props.contains_key("editable") {
            o.push_str(&format!(
                "    {var}.w.set_editable({});\n",
                if prop_bool(w, "editable", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("cursor-visible") && !prop_bool(w, "cursor-visible", true) {
            o.push_str(&format!("    {var}.w.set_cursor_visible(false);\n"));
        }
        if w.props.contains_key("max-length") && prop_int(w, "max-length", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_max_length({});\n",
                prop_int(w, "max-length", 0)
            ));
        }
        if w.props.contains_key("scroll-bars") && prop_int(w, "scroll-bars", 3) != 3 {
            o.push_str(&format!(
                "    {var}.w.set_scroll_bars({});\n",
                prop_int(w, "scroll-bars", 3)
            ));
        }
        if w.props.contains_key("want-tabs") && !prop_bool(w, "want-tabs", true) {
            o.push_str(&format!("    {var}.w.set_want_tabs(false);\n"));
        }
        if w.props.contains_key("want-returns") && !prop_bool(w, "want-returns", true) {
            o.push_str(&format!("    {var}.w.set_want_returns(false);\n"));
        }
        if prop_bool(w, "hide-selection", false) {
            o.push_str(&format!("    {var}.w.set_hide_selection(true);\n"));
        }
        if w.props.contains_key("alignment") && prop_int(w, "alignment", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_alignment({});\n",
                prop_int(w, "alignment", 0)
            ));
        }
        if w.props.contains_key("wrap-mode") {
            o.push_str(&format!(
                "    {var}.w.set_wordwrap({});\n",
                if prop_int(w, "wrap-mode", 0) != 0 {
                    "true"
                } else {
                    "false"
                }
            ));
        }
    } else if t == "Notebook" {
        if has("pages") {
            for page in split_on('|', &prop_or(w, "pages", "")) {
                o.push_str(&format!("    {var}.w.append_page(\"{}\");\n", esc_c(&page)));
            }
        }
        if w.props.contains_key("page") {
            o.push_str(&format!(
                "    {var}.w.set_current_page({});\n",
                prop_int(w, "page", 0)
            ));
        }
        if w.props.contains_key("tab-height") {
            o.push_str(&format!(
                "    {var}.w.set_tab_height({});\n",
                prop_int(w, "tab-height", 26)
            ));
        }
        if w.props.contains_key("tab-position") {
            o.push_str(&format!(
                "    {var}.w.set_tab_position({});\n",
                prop_int(w, "tab-position", 0)
            ));
        }
        if w.props.contains_key("tab-width") && prop_int(w, "tab-width", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_tab_width({});\n",
                prop_int(w, "tab-width", 0)
            ));
        }
    } else if t == "Splitter" {
        if w.props.contains_key("position") {
            o.push_str(&format!(
                "    {var}.w.set_position({});\n",
                prop_int(w, "position", 100)
            ));
        }
        if w.props.contains_key("orientation") {
            o.push_str(&format!(
                "    {var}.w.set_orientation({});\n",
                prop_int(w, "orientation", 0)
            ));
        }
        if w.props.contains_key("min-size") && prop_int(w, "min-size", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_min_size({});\n",
                prop_int(w, "min-size", 0)
            ));
        }
        if w.props.contains_key("resize-style") {
            o.push_str(&format!(
                "    {var}.w.set_resize_style({});\n",
                prop_int(w, "resize-style", 0)
            ));
        }
        if w.props.contains_key("auto-snap") {
            o.push_str(&format!(
                "    {var}.w.set_auto_snap({});\n",
                if prop_bool(w, "auto-snap", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
    } else if t == "ToolBar" {
        if has("items") {
            o.push_str(&format!(
                "    {var}.w.set_items(\"{}\");\n",
                esc_c(&prop_or(w, "items", ""))
            ));
        }
        if w.props.contains_key("show-captions") {
            o.push_str(&format!(
                "    {var}.w.set_show_captions({});\n",
                if prop_bool(w, "show-captions", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("flat") {
            o.push_str(&format!(
                "    {var}.w.set_flat({});\n",
                if prop_bool(w, "flat", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("button-width") && prop_int(w, "button-width", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_button_width({});\n",
                prop_int(w, "button-width", 0)
            ));
        }
        if w.props.contains_key("button-height") && prop_int(w, "button-height", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_button_height({});\n",
                prop_int(w, "button-height", 0)
            ));
        }
    } else if t == "MenuBar" {
        if has("menus") {
            o.push_str(&format!(
                "    {var}.w.set_items(\"{}\");\n",
                esc_c(&prop_or(w, "menus", ""))
            ));
        }
    } else if t == "SpinEdit" {
        let lo = prop_int(w, "minimum", 0);
        let hi = prop_int(w, "maximum", 100);
        if w.props.contains_key("minimum") || w.props.contains_key("maximum") {
            o.push_str(&format!(
                "    {var}.w.set_range({}, {});\n",
                fmt_double(&lo.to_string()),
                fmt_double(&hi.to_string())
            ));
        }
        if w.props.contains_key("step") {
            o.push_str(&format!(
                "    {var}.w.set_increments({}, 10.0);\n",
                fmt_double(&prop_or(w, "step", "1"))
            ));
        }
        if w.props.contains_key("value") {
            o.push_str(&format!(
                "    {var}.w.set_value({});\n",
                fmt_double(&prop_or(w, "value", "0"))
            ));
        }
        if w.props.contains_key("digits") {
            o.push_str(&format!(
                "    {var}.w.set_digits({});\n",
                prop_int(w, "digits", 0)
            ));
        }
        if w.props.contains_key("wrap") {
            o.push_str(&format!(
                "    {var}.w.set_wrap({});\n",
                if prop_bool(w, "wrap", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("editor-enabled") {
            o.push_str(&format!(
                "    {var}.w.set_editable({});\n",
                if prop_bool(w, "editor-enabled", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
    } else if t == "TrackBar" {
        let lo = prop_int(w, "minimum", 0);
        let hi = prop_int(w, "maximum", 100);
        if w.props.contains_key("minimum") || w.props.contains_key("maximum") {
            o.push_str(&format!(
                "    {var}.w.set_range({}, {});\n",
                fmt_double(&lo.to_string()),
                fmt_double(&hi.to_string())
            ));
        }
        if w.props.contains_key("step") {
            o.push_str(&format!(
                "    {var}.w.set_step({});\n",
                fmt_double(&prop_or(w, "step", "1"))
            ));
        }
        if w.props.contains_key("value") {
            o.push_str(&format!(
                "    {var}.w.set_value({});\n",
                fmt_double(&prop_or(w, "value", "0"))
            ));
        }
        if w.props.contains_key("draw-value") {
            o.push_str(&format!(
                "    {var}.w.set_draw_value({});\n",
                if prop_bool(w, "draw-value", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("orientation") {
            o.push_str(&format!(
                "    {var}.w.set_orientation_vertical({});\n",
                if prop_int(w, "orientation", 0) != 0 {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("page-step")
            && prop_or(w, "page-step", "10").parse::<f64>().unwrap_or(10.0) != 10.0
        {
            o.push_str(&format!(
                "    {var}.w.set_page_step({});\n",
                fmt_double(&prop_or(w, "page-step", "10"))
            ));
        }
        emit_scale_marks(
            o,
            w,
            var,
            prop_int(w, "minimum", 0) as f64,
            prop_int(w, "maximum", 100) as f64,
        );
        if prop_bool(w, "show-sel-range", false) {
            o.push_str(&format!("    {var}.w.set_show_sel_range(true);\n"));
        }
        if w.props.contains_key("sel-start")
            && prop_or(w, "sel-start", "0").parse::<f64>().unwrap_or(0.0) != 0.0
        {
            o.push_str(&format!(
                "    {var}.w.set_sel_start({});\n",
                fmt_double(&prop_or(w, "sel-start", "0"))
            ));
        }
        if w.props.contains_key("sel-end")
            && prop_or(w, "sel-end", "0").parse::<f64>().unwrap_or(0.0) != 0.0
        {
            o.push_str(&format!(
                "    {var}.w.set_sel_end({});\n",
                fmt_double(&prop_or(w, "sel-end", "0"))
            ));
        }
    } else if t == "ProgressBar" {
        if w.props.contains_key("minimum") {
            o.push_str(&format!(
                "    {var}.w.set_min({});\n",
                fmt_double(&prop_or(w, "minimum", "0"))
            ));
        }
        if w.props.contains_key("maximum") {
            o.push_str(&format!(
                "    {var}.w.set_max({});\n",
                fmt_double(&prop_or(w, "maximum", "100"))
            ));
        }
        if w.props.contains_key("position") {
            o.push_str(&format!(
                "    {var}.w.set_position({});\n",
                fmt_double(&prop_or(w, "position", "45"))
            ));
        } else if w.props.contains_key("fraction") {
            o.push_str(&format!(
                "    {var}.w.set_fraction({});\n",
                fmt_double(&prop_or(w, "fraction", "0"))
            ));
        }
        if w.props.contains_key("step")
            && prop_or(w, "step", "1").parse::<f64>().unwrap_or(1.0) != 1.0
        {
            o.push_str(&format!(
                "    {var}.w.set_step({});\n",
                fmt_double(&prop_or(w, "step", "1"))
            ));
        }
        if w.props.contains_key("show-text") {
            o.push_str(&format!(
                "    {var}.w.set_show_text({});\n",
                if prop_bool(w, "show-text", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("pulsing") {
            o.push_str(&format!(
                "    {var}.w.set_pulsing({});\n",
                if prop_bool(w, "pulsing", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("inverted") {
            o.push_str(&format!(
                "    {var}.w.set_inverted({});\n",
                if prop_bool(w, "inverted", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        let bar = prop_rgb_args(w, "bar-color");
        if !bar.is_empty() {
            emit_color_call(o, var, "set_bar_color_rgb", false, &bar);
        }
        let trough = prop_rgb_args(w, "trough-color");
        if !trough.is_empty() {
            emit_color_call(o, var, "set_trough_color_rgb", false, &trough);
        }
    } else if t == "DateTimePicker" {
        if has("date") {
            let date = prop_or(w, "date", "");
            let parts: Vec<&str> = date.split('-').collect();
            if parts.len() == 3 {
                if let (Ok(y), Ok(mo), Ok(d)) = (
                    parts[0].parse::<i32>(),
                    parts[1].parse::<i32>(),
                    parts[2].parse::<i32>(),
                ) {
                    o.push_str(&format!("    {var}.w.set_date({y}, {mo}, {d});\n"));
                }
            }
        }
        if w.props.contains_key("show-heading") {
            o.push_str(&format!(
                "    {var}.w.set_show_heading({});\n",
                if prop_bool(w, "show-heading", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("show-day-names") {
            o.push_str(&format!(
                "    {var}.w.set_show_day_names({});\n",
                if prop_bool(w, "show-day-names", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("show-week-numbers") {
            o.push_str(&format!(
                "    {var}.w.set_show_week_numbers({});\n",
                if prop_bool(w, "show-week-numbers", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        let gc = prop_rgb_args(w, "grid-color");
        if !gc.is_empty() {
            emit_color_call(o, var, "set_grid_color_rgb", false, &gc);
        }
        let sf = prop_rgb_args(w, "selected-fill-color");
        if !sf.is_empty() {
            emit_color_call(o, var, "set_selected_fill_color_rgb", false, &sf);
        }
        let st = prop_rgb_args(w, "selected-text-color");
        if !st.is_empty() {
            emit_color_call(o, var, "set_selected_text_color_rgb", false, &st);
        }
        let tc = prop_rgb_args(w, "today-color");
        if !tc.is_empty() {
            emit_color_call(o, var, "set_today_color_rgb", false, &tc);
        }
        let dc = prop_rgb_args(w, "dim-text-color");
        if !dc.is_empty() {
            emit_color_call(o, var, "set_dim_text_color_rgb", false, &dc);
        }
        let wc = prop_rgb_args(w, "weekends-color");
        if !wc.is_empty() {
            emit_color_call(o, var, "set_weekends_color_rgb", false, &wc);
        }
        let xc = prop_rgb_args(w, "disabled-color");
        if !xc.is_empty() {
            emit_color_call(o, var, "set_disabled_color_rgb", false, &xc);
        }
    } else if t == "ColorBox" {
        let rgb = prop_rgb_args(w, "color");
        if !rgb.is_empty() {
            emit_color_call(o, var, "set_color_rgb", false, &rgb);
        }
        if w.props.contains_key("style") {
            o.push_str(&format!(
                "    {var}.w.set_style({});\n",
                prop_int(w, "style", 0)
            ));
        }
        let dcrgb = prop_rgb_args(w, "default-color");
        if !dcrgb.is_empty() {
            emit_color_call(o, var, "set_default_color_rgb", false, &dcrgb);
        }
        let ncrgb = prop_rgb_args(w, "none-color");
        if !ncrgb.is_empty() {
            emit_color_call(o, var, "set_none_color_rgb", false, &ncrgb);
        }
    } else if t == "ListView" {
        if has("items") {
            for row in split_on(';', &prop_or(w, "items", "")) {
                o.push_str(&format!("    {var}.w.add_item(\"{}\");\n", esc_c(&row)));
            }
        }
        if w.props.contains_key("item-index") && prop_int(w, "item-index", -1) >= 0 {
            o.push_str(&format!(
                "    {var}.w.set_selected_row({});\n",
                prop_int(w, "item-index", -1)
            ));
        }
        if w.props.contains_key("item-height") && prop_int(w, "item-height", 0) > 0 {
            o.push_str(&format!(
                "    {var}.w.set_row_height({});\n",
                prop_int(w, "item-height", 0)
            ));
        }
        if w.props.contains_key("view-style") {
            o.push_str(&format!(
                "    {var}.w.set_view_style({});\n",
                prop_int(w, "view-style", 0)
            ));
        }
        if w.props.contains_key("grid-lines") {
            o.push_str(&format!(
                "    {var}.w.set_grid_lines({});\n",
                if prop_bool(w, "grid-lines", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("row-select") {
            o.push_str(&format!(
                "    {var}.w.set_row_select({});\n",
                if prop_bool(w, "row-select", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("multi-select") {
            o.push_str(&format!(
                "    {var}.w.set_multi_select({});\n",
                if prop_bool(w, "multi-select", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("sort-type") {
            o.push_str(&format!(
                "    {var}.w.set_sort_type({});\n",
                prop_int(w, "sort-type", 0)
            ));
        }
    } else if t == "TreeView" {
        if has("items") {
            let mut roots: Vec<String> = Vec::new();
            for path in split_on(';', &prop_or(w, "items", "")) {
                let segs = split_on('/', &path);
                if !segs.is_empty() {
                    roots.push(tree_node_expr(&segs, 0));
                }
            }
            o.push_str(&format!("    {var}.w.set_roots({{"));
            let mut first = true;
            for r in &roots {
                if !first {
                    o.push_str(", ");
                }
                first = false;
                o.push_str(r);
            }
            o.push_str("});\n");
        }
        if w.props.contains_key("item-index") && prop_int(w, "item-index", -1) >= 0 {
            o.push_str(&format!(
                "    {var}.w.set_selected_row({});\n",
                prop_int(w, "item-index", -1)
            ));
        }
        if w.props.contains_key("item-height") && prop_int(w, "item-height", 0) > 0 {
            o.push_str(&format!(
                "    {var}.w.set_row_height({});\n",
                prop_int(w, "item-height", 0)
            ));
        }
        if w.props.contains_key("header-height") {
            o.push_str(&format!(
                "    {var}.w.set_header_height({});\n",
                prop_int(w, "header-height", 22)
            ));
        }
        if w.props.contains_key("headers-visible") {
            o.push_str(&format!(
                "    {var}.w.set_headers_visible({});\n",
                if prop_bool(w, "headers-visible", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("grid-lines") {
            o.push_str(&format!(
                "    {var}.w.set_grid_lines({});\n",
                if prop_bool(w, "grid-lines", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("row-select") {
            o.push_str(&format!(
                "    {var}.w.set_row_select({});\n",
                if prop_bool(w, "row-select", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("multi-select") {
            o.push_str(&format!(
                "    {var}.w.set_multi_select({});\n",
                if prop_bool(w, "multi-select", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("sort-type") {
            o.push_str(&format!(
                "    {var}.w.set_sort_type({});\n",
                prop_int(w, "sort-type", 0)
            ));
        }
        if w.props.contains_key("indent") {
            o.push_str(&format!(
                "    {var}.w.set_indent({});\n",
                prop_int(w, "indent", 16)
            ));
        }
        if w.props.contains_key("show-buttons") {
            o.push_str(&format!(
                "    {var}.w.set_show_buttons({});\n",
                if prop_bool(w, "show-buttons", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("show-lines") {
            o.push_str(&format!(
                "    {var}.w.set_show_lines({});\n",
                if prop_bool(w, "show-lines", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("show-root") {
            o.push_str(&format!(
                "    {var}.w.set_show_root({});\n",
                if prop_bool(w, "show-root", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
    } else if t == "Spreadsheet" || t == "StringGrid" {
        let cols = prop_int(w, "columns", 4);
        let rows = prop_int(w, "rows", 5);
        if w.props.contains_key("columns") || w.props.contains_key("rows") {
            o.push_str(&format!("    {var}.w.set_size({cols}, {rows});\n"));
        }
        if w.props.contains_key("fixed-cols") && prop_int(w, "fixed-cols", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_frozen_cols({});\n",
                prop_int(w, "fixed-cols", 0)
            ));
        }
        if w.props.contains_key("fixed-rows") && prop_int(w, "fixed-rows", 0) != 0 {
            o.push_str(&format!(
                "    {var}.w.set_frozen_rows({});\n",
                prop_int(w, "fixed-rows", 0)
            ));
        }
        if w.props.contains_key("default-col-width") {
            o.push_str(&format!(
                "    {var}.w.set_default_col_width({});\n",
                prop_int(w, "default-col-width", 84)
            ));
        }
        if w.props.contains_key("default-row-height") {
            o.push_str(&format!(
                "    {var}.w.set_row_height({});\n",
                prop_int(w, "default-row-height", 20)
            ));
        }
        if w.props.contains_key("grid-line-width") {
            o.push_str(&format!(
                "    {var}.w.set_grid_line_width({});\n",
                prop_int(w, "grid-line-width", 1)
            ));
        }
    } else if t == "Toplevel" {
        if has("title") {
            o.push_str(&format!(
                "    {var}.w.set_title(\"{}\");\n",
                esc_c(&prop_or(w, "title", ""))
            ));
        } else {
            o.push_str(&format!("    {var}.w.set_title(\"{}\");\n", esc_c(&w.name)));
        }
        if w.props.contains_key("resizable") {
            o.push_str(&format!(
                "    {var}.w.set_resizable({});\n",
                if prop_bool(w, "resizable", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("border-style") {
            o.push_str(&format!(
                "    {var}.w.set_border_style({});\n",
                prop_int(w, "border-style", 0)
            ));
        }
        if has("icon") {
            o.push_str(&format!(
                "    // NOTE: icon \"{}\" is not loaded by the generated app.\n",
                esc_c(&prop_or(w, "icon", ""))
            ));
        }
        if w.props.contains_key("position") {
            o.push_str(&format!(
                "    {var}.w.set_position({});\n",
                prop_int(w, "position", 0)
            ));
        }
        if w.props.contains_key("window-state") {
            o.push_str(&format!(
                "    {var}.w.set_window_state({});\n",
                prop_int(w, "window-state", 0)
            ));
        }
    } else if t == "Image" {
        if has("file") {
            o.push_str(&format!(
                "    {var}.w.set_filename(\"{}\");\n",
                esc_c(&prop_or(w, "file", ""))
            ));
        }
        if w.props.contains_key("pixel-size") {
            o.push_str(&format!(
                "    {var}.w.set_pixel_size({});\n",
                prop_int(w, "pixel-size", -1)
            ));
        }
        if w.props.contains_key("stretch") {
            o.push_str(&format!(
                "    {var}.w.set_stretch({});\n",
                if prop_bool(w, "stretch", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("proportional") {
            o.push_str(&format!(
                "    {var}.w.set_proportional({});\n",
                if prop_bool(w, "proportional", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("center") {
            o.push_str(&format!(
                "    {var}.w.set_center({});\n",
                if prop_bool(w, "center", true) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
        if w.props.contains_key("transparent") {
            o.push_str(&format!(
                "    {var}.w.set_transparent({});\n",
                if prop_bool(w, "transparent", false) {
                    "true"
                } else {
                    "false"
                }
            ));
        }
    } else if t == "StockChart" {
        // A fresh StockCandlestickChart plots no data: XGraph starts with
        // an empty series list (there is no seeded preview series in the
        // Rust widget). Load OHLCV CSV text at runtime
        // (`ChartWidget::populate_from_csv` / `Widget::load_csv_data`,
        // see docs/stock-charts-csv.md). The old GTK chart's
        // CSV/indicator/drawing engine has no counterpart in the XFrame
        // widget API, so the design data is recorded here for hand-wiring
        // instead of silently dropped.
        // up/down colours are emitted by the generic Phase 4 loop below.
        if has("data-file")
            || has("indicators")
            || has("drawings")
            || has("compare-files")
            || w.props.contains_key("scale-mode")
        {
            o.push_str("    // NOTE: StockChart design data not representable through the StockCandlestickChart API:\n");
            if has("data-file") {
                o.push_str(&format!(
                    "    //   data-file: \"{}\"\n",
                    esc_c(&prop_or(w, "data-file", ""))
                ));
            }
            if has("indicators") {
                o.push_str(&format!(
                    "    //   indicators: \"{}\"\n",
                    esc_c(&prop_or(w, "indicators", ""))
                ));
            }
            if has("drawings") {
                o.push_str(&format!(
                    "    //   drawings: \"{}\"\n",
                    esc_c(&prop_or(w, "drawings", ""))
                ));
            }
            if has("compare-files") {
                o.push_str(&format!(
                    "    //   compare-files: \"{}\"\n",
                    esc_c(&prop_or(w, "compare-files", ""))
                ));
            }
            if w.props.contains_key("scale-mode") {
                o.push_str(&format!(
                    "    //   scale-mode: {} (0 = price, 1 = percent)\n",
                    prop_or(w, "scale-mode", "0")
                ));
            }
        }
    } else if t == "Shape" {
        if w.props.contains_key("shape") {
            o.push_str(&format!(
                "    {var}.w.set_shape({});\n",
                prop_int(w, "shape", 0)
            ));
        }
        let sfill = prop_rgb_args(w, "fill-color");
        if !sfill.is_empty() {
            emit_color_call(o, var, "set_fill_color", true, &sfill);
        }
        let spen = prop_rgb_args(w, "pen-color");
        if !spen.is_empty() {
            emit_color_call(o, var, "set_pen_color", true, &spen);
        }
        if w.props.contains_key("pen-width") {
            o.push_str(&format!(
                "    {var}.w.set_pen_width({});\n",
                prop_int(w, "pen-width", 2)
            ));
        }
    } else if t == "Canvas" {
        o.push_str("    // NOTE: Canvas has no XFrame counterpart; drawn as a plain area.\n");
    } else if t == "Plot" {
        o.push_str(&format!(
            "    // NOTE: Plot line colour \"{}\" is not representable through the XGraph API.\n",
            esc_c(&prop_or(w, "line-color", ""))
        ));
    }

    // Phase 4: Stock/Instrumentation generic emission. One call per
    // Inspector-table prop the widget actually has, gated by the
    // capability table (so a prop is never emitted for a class whose
    // widget lacks the setter) and by the table kind (so "value" emits
    // set_value(double) for gauges and set_value("...") for Seg displays).
    {
        let cls = phase4_class(t);
        if let Some(caps) = PHASE4_CAPS
            .iter()
            .find(|(c, _)| *c == cls)
            .map(|(_, r)| *r)
        {
            // Pairs first: one setter takes two values, so both props
            // are emitted together from the model.
            if w.props.contains_key("minimum") || w.props.contains_key("maximum") {
                o.push_str(&format!(
                    "    {var}.w.set_range({}, {});\n",
                    fmt_double(&prop_or(w, "minimum", "0")),
                    fmt_double(&prop_or(w, "maximum", "100"))
                ));
            }
            if w.props.contains_key("y-min") || w.props.contains_key("y-max") {
                o.push_str(&format!(
                    "    {var}.w.set_y_range({}, {});\n",
                    fmt_double(&prop_or(w, "y-min", "0")),
                    fmt_double(&prop_or(w, "y-max", "1"))
                ));
            }
            // Anchors: all six components -> set_anchors3; otherwise
            // one set_anchor(i, bar, price) per anchor whose two
            // components are both present (never silently reset a
            // sibling anchor).
            let all6 = [
                "anchor-1-bar",
                "anchor-1-price",
                "anchor-2-bar",
                "anchor-2-price",
                "anchor-3-bar",
                "anchor-3-price",
            ]
            .iter()
            .all(|k| w.props.contains_key(*k));
            if all6 {
                o.push_str(&format!(
                    "    {var}.w.set_anchors3({}, {}, {}, {}, {}, {});\n",
                    prop_int(w, "anchor-1-bar", 0),
                    fmt_double(&prop_or(w, "anchor-1-price", "100")),
                    prop_int(w, "anchor-2-bar", 10),
                    fmt_double(&prop_or(w, "anchor-2-price", "100")),
                    prop_int(w, "anchor-3-bar", 20),
                    fmt_double(&prop_or(w, "anchor-3-price", "100"))
                ));
            } else {
                for i in 1..=3 {
                    let bar_key = format!("anchor-{i}-bar");
                    let price_key = format!("anchor-{i}-price");
                    if !w.props.contains_key(&bar_key) || !w.props.contains_key(&price_key) {
                        continue;
                    }
                    o.push_str(&format!(
                        "    {var}.w.set_anchor({}, {}, {});\n",
                        i - 1,
                        prop_int(w, &bar_key, (i - 1) * 10),
                        fmt_double(&prop_or(w, &price_key, "100"))
                    ));
                }
            }
            for (prop, setter) in caps {
                if *prop == "text" {
                    continue; // shared path above
                }
                if *prop == "minimum"
                    || *prop == "maximum"
                    || *prop == "y-min"
                    || *prop == "y-max"
                    || prop.starts_with("anchor-")
                {
                    continue; // pairs, emitted above
                }
                if !w.props.contains_key(*prop) {
                    continue;
                }
                let Some(d) = find_prop(cls, *prop) else {
                    continue;
                };
                match d.kind {
                    PropKind::Color => {
                        let rgb = prop_rgb_args(w, *prop);
                        if !rgb.is_empty() {
                            emit_color_call(o, var, setter, true, &rgb);
                        }
                    }
                    PropKind::Double => {
                        o.push_str(&format!(
                            "    {var}.w.{setter}({});\n",
                            fmt_double(&prop_or(w, *prop, d.def))
                        ));
                    }
                    PropKind::Int => {
                        o.push_str(&format!(
                            "    {var}.w.{setter}({});\n",
                            prop_int(w, *prop, d.def.parse::<i32>().unwrap_or(0))
                        ));
                    }
                    PropKind::Str => {
                        o.push_str(&format!(
                            "    {var}.w.{setter}(\"{}\");\n",
                            esc_c(&prop_or(w, *prop, d.def))
                        ));
                    }
                    // Bool (no Enum props in the Phase 4 tables).
                    _ => {
                        o.push_str(&format!(
                            "    {var}.w.{setter}({});\n",
                            if prop_bool(w, *prop, d.def == "true") {
                                "true"
                            } else {
                                "false"
                            }
                        ));
                    }
                }
            }
        }
    }

    // Common background / foreground: direct setter where the class has
    // one, otherwise the per-widget style clone (emitted above).
    if !m.fill.is_empty() {
        let rgb = prop_rgb_args(w, "background");
        if !rgb.is_empty() {
            emit_color_call(o, var, m.fill, m.fill_srgb, &rgb);
        }
    } else {
        // Phase 4: the map has no fill setter for Stock/Inst classes;
        // those with set_bg_color take the background through it.
        let rgb = prop_rgb_args(w, "background");
        if !rgb.is_empty() && PHASE4_BG_COLOR.contains(&phase4_class(t)) {
            emit_color_call(o, var, "set_bg_color", true, &rgb);
        }
    }
    if !m.text.is_empty() {
        let rgb = prop_rgb_args(w, "foreground");
        if !rgb.is_empty() {
            emit_color_call(o, var, m.text, m.text_srgb, &rgb);
        }
    }
    if style_for(w, m).needed {
        o.push_str(&format!("    {var}.w.set_style_name(\"{var}_style\");\n"));
    }
    // Phase 1 generic props: enabled/visible go through the IWidget
    // virtuals, so they compile for every class (a class without the
    // setter is a no-op). Only emitted when false (the default).
    if w.props.contains_key("enabled") && !prop_bool(w, "enabled", true) {
        o.push_str(&format!("    {var}.set_enabled(false);\n"));
    }
    if w.props.contains_key("visible") && !prop_bool(w, "visible", true) {
        o.push_str(&format!("    {var}.set_visible(false);\n"));
    }
    // Model-only props (stored in the place file, no XFrame setter):
    // recorded here, not silently dropped.
    let mut notes: Vec<String> = Vec::new();
    if has("hint") {
        notes.push(format!("hint=\"{}\"", esc_c(&prop_or(w, "hint", ""))));
    }
    if has("tooltip-text") {
        notes.push(format!(
            "tooltip-text=\"{}\"",
            esc_c(&prop_or(w, "tooltip-text", ""))
        ));
    }
    if prop_int(w, "tag", 0) != 0 {
        notes.push(format!("tag={}", prop_int(w, "tag", 0)));
    }
    if has("cursor") {
        notes.push(format!("cursor=\"{}\"", esc_c(&prop_or(w, "cursor", ""))));
    }
    if prop_int(w, "tab-order", 0) != 0 {
        notes.push(format!("tab-order={}", prop_int(w, "tab-order", 0)));
    }
    if w.props.contains_key("tab-stop") && !prop_bool(w, "tab-stop", true) {
        notes.push("tab-stop=false".to_string());
    }
    for mg in ["margin-left", "margin-top", "margin-right", "margin-bottom", "margin-around"] {
        if prop_int(w, mg, 0) != 0 {
            notes.push(format!("{mg}={}", prop_int(w, mg, 0)));
        }
    }
    if prop_bool(w, "show-hint", false) {
        notes.push("show-hint=true".to_string());
    }
    if prop_bool(w, "font-underline", false) {
        notes.push("font-underline=true".to_string());
    }
    if prop_bool(w, "font-strikeout", false) {
        notes.push("font-strikeout=true".to_string());
    }
    if has("glyph") {
        notes.push(format!("glyph=\"{}\"", esc_c(&prop_or(w, "glyph", ""))));
    }
    if has("focus-control") {
        notes.push(format!(
            "focus-control=\"{}\"",
            esc_c(&prop_or(w, "focus-control", ""))
        ));
    }
    if t == "ListView" && w.props.contains_key("headers-visible") && !prop_bool(w, "headers-visible", true) {
        notes.push("headers-visible=false (no ListView header API)".to_string());
    }
    if t == "StringGrid" && w.props.contains_key("headers-visible") && !prop_bool(w, "headers-visible", true) {
        notes.push("headers-visible=false (grid headers always shown)".to_string());
    }
    if t == "ToggleButton" && prop_int(w, "group-index", 0) != 0 {
        notes.push(format!(
            "group-index={} (no cross-widget group yet)",
            prop_int(w, "group-index", 0)
        ));
    }
    if w.props.contains_key("columns") && prop_int(w, "columns", 1) != 1 {
        notes.push(format!("columns={}", prop_int(w, "columns", 1)));
    }
    if prop_bool(w, "integral-height", false) {
        notes.push("integral-height=true".to_string());
    }
    if !notes.is_empty() {
        o.push_str(&format!(
            "    // NOTE (model-only, no XFrame setter): {}\n",
            notes.join(", ")
        ));
    }
}

// ------------------------------------------------------- event handlers
//
// A connected GTK signal becomes a stub handler plus a wiring line that
// assigns the mapped XFrame widget's std::function callback. The stub
// prints the same "EVENT <Widget> <signal>" trace the old generator's
// stubs printed, so behaviour stays observable. Signals with no XFrame
// callback on the class (e.g. row-activated) still get their stub —
// kept for hand-wiring — with a NOTE and no wiring line. Builtin draw
// events are skipped: the widget already draws itself.

fn stub_name(w: &Widget, signal: &str) -> String {
    format!("on_{}_{}", sanitize_ident(&w.name), sig_part(signal))
}

/// The XFrame callback member for (kind, signal), or "" when the class
/// has none. Returns (callback, lambda_params, pass_args).
fn event_callback(kind: &str, signal: &str) -> (&'static str, &'static str, &'static str) {
    match signal {
        "clicked" => ("on_click", "", ""),
        "toggled" => ("on_toggled", "bool", ""),
        "changed" => {
            if kind == "Memo" {
                ("on_change", "", "")
            } else if kind == "Spreadsheet" {
                ("on_cell_change", "int col, int row", "col, row")
            } else {
                ("on_changed", "", "")
            }
        }
        "activate" => ("on_activate", "", ""),
        "value-changed" => {
            if kind == "SpinEdit" {
                ("on_value_changed", "double", "")
            } else {
                ("on_value_changed", "", "")
            }
        }
        "row-selected" => ("on_row_selected", "int", ""),
        "switch-page" => ("on_page_changed", "int", ""),
        "day-selected" => ("on_day_selected", "", ""),
        "month-changed" => ("on_month_changed", "", ""),
        "color-set" => ("on_color_set", "Srgb", ""),
        "cursor-changed" => {
            // XSpreadsheet has no on_selection_changed; its selection
            // callback is on_select_cell(col, row).
            if kind == "Spreadsheet" || kind == "StringGrid" {
                ("on_select_cell", "int col, int row", "col, row")
            } else {
                ("on_selection_changed", "", "")
            }
        }
        "delete-event" => ("on_close", "", ""),
        // Raw events (Flag 10): wired through the Holder callbacks
        // (registry.h IWidget), not a per-class member.
        "button-press" => (
            "on_mouse_down",
            "int x, int y, unsigned button",
            "x, y, button",
        ),
        "button-release" => (
            "on_mouse_up",
            "int x, int y, unsigned button",
            "x, y, button",
        ),
        "motion" => ("on_mouse_move", "int x, int y", "x, y"),
        "key-press" => (
            "on_key_press",
            "unsigned long key, const char* text",
            "key, text",
        ),
        "double-click" => ("on_double_click", "", ""),
        _ => ("", "", ""),
    }
}

/// True when the signal is wired through a Holder callback (no ".w").
fn is_holder_event(signal: &str) -> bool {
    matches!(
        signal,
        "button-press" | "button-release" | "motion" | "key-press" | "double-click"
    )
}

/// Stub function definitions for one widget's connected signals.
fn emit_event_stubs(o: &mut String, w: &Widget) {
    for sig in &w.signals {
        let Some(d) = find_event(&w.widget_type, sig) else {
            continue;
        };
        if d.builtin {
            continue;
        }
        if d.kind == EventKind::ItemClicked {
            for item in split_on('|', &prop_or(w, "items", "New|Open|Save")) {
                let stub = format!("on_{}_clicked_{}", sanitize_ident(&w.name), id_part(&item));
                o.push_str(&format!(
                    "void {stub}() {{\n    std::printf(\"EVENT {} clicked {}\\n\");\n}}\n\n",
                    esc_c(&w.name),
                    esc_c(&item)
                ));
            }
            continue;
        }
        if d.kind == EventKind::ItemActivate {
            for menu in split_on('|', &prop_or(w, "menus", "File|Edit|Help")) {
                let stub = format!("on_{}_activate_{}", sanitize_ident(&w.name), id_part(&menu));
                o.push_str(&format!(
                    "void {stub}() {{\n    std::printf(\"EVENT {} activate {}\\n\");\n}}\n\n",
                    esc_c(&w.name),
                    esc_c(&menu)
                ));
            }
            continue;
        }
        let stub = stub_name(w, sig);
        // Stub parameters and trace tail per (kind, signal). The
        // Spreadsheet/StringGrid cell events carry (col, row); the raw
        // pointer/key events carry their coordinates or key.
        let kind = class_kind(&w.widget_type).unwrap_or(&w.widget_type);
        let (params, tail) = if (kind == "Spreadsheet" || kind == "StringGrid")
            && (sig == "changed" || sig == "cursor-changed")
        {
            ("int col, int row", " col=%d row=%d\\n\", col, row")
        } else if sig == "button-press" || sig == "button-release" {
            (
                "int x, int y, unsigned button",
                " x=%d y=%d button=%u\\n\", x, y, button",
            )
        } else if sig == "motion" {
            ("int x, int y", " x=%d y=%d\\n\", x, y")
        } else if sig == "key-press" {
            (
                "unsigned long key, const char* text",
                " key=%lu text=%s\\n\", key, text ? text : \"\"",
            )
        } else {
            ("", "\\n\"")
        };
        o.push_str(&format!(
            "void {stub}({params}) {{\n    std::printf(\"EVENT {} {}{tail});\n}}\n\n",
            esc_c(&w.name),
            esc_c(sig)
        ));
    }
}

/// Wiring lines for one widget's connected signals (after construction).
fn emit_event_wiring(o: &mut String, w: &Widget, var: &str, kind: &str) {
    for sig in &w.signals {
        let Some(d) = find_event(&w.widget_type, sig) else {
            continue;
        };
        if d.builtin {
            continue;
        }
        if d.kind == EventKind::ItemClicked {
            let items = split_on('|', &prop_or(w, "items", "New|Open|Save"));
            o.push_str(&format!(
                "    {var}.w.on_activate = [](int index) {{\n        switch (index) {{\n"
            ));
            for (i, item) in items.iter().enumerate() {
                o.push_str(&format!(
                    "            case {i}: on_{}_clicked_{}(); break;\n",
                    sanitize_ident(&w.name),
                    id_part(item)
                ));
            }
            o.push_str("            default: break;\n        }\n    };\n");
            continue;
        }
        if d.kind == EventKind::ItemActivate {
            let menus = split_on('|', &prop_or(w, "menus", "File|Edit|Help"));
            o.push_str(&format!(
                "    {var}.w.on_activate = [](int menu, int item) {{\n        (void)item;\n        switch (menu) {{\n"
            ));
            for (i, menu) in menus.iter().enumerate() {
                o.push_str(&format!(
                    "            case {i}: on_{}_activate_{}(); break;\n",
                    sanitize_ident(&w.name),
                    id_part(menu)
                ));
            }
            o.push_str("            default: break;\n        }\n    };\n");
            continue;
        }
        let (cb, params, args) = event_callback(kind, sig);
        if cb.is_empty() {
            o.push_str(&format!(
                "    // NOTE: no XFrame callback for \"{sig}\" on this widget; {} is kept for hand-wiring.\n",
                stub_name(w, sig)
            ));
            continue;
        }
        let stub = stub_name(w, sig);
        // Holder events live on the Holder itself (var), widget callbacks
        // on the wrapped widget (var.w).
        let target = if is_holder_event(sig) {
            format!("{var}.{cb}")
        } else {
            format!("{var}.w.{cb}")
        };
        o.push_str(&format!(
            "    {target} = []({params}) {{ {stub}({args}); }};\n"
        ));
    }
}

// ------------------------------------------------------- Phase 1 helpers
//
// Effective anchors for a widget (Flag 1): align maps to an anchor
// set (Top -> top+left+right, Bottom -> bottom+left+right, Left ->
// left+top+bottom, Right -> right+top+bottom, Client -> all four);
// align None (0) leaves the four anchor bools in charge. The
// Lazarus default is [akTop, akLeft].
struct Anchors {
    top: bool,
    left: bool,
    right: bool,
    bottom: bool,
}

fn effective_anchors(w: &Widget) -> Anchors {
    match prop_int(w, "align", 0) {
        1 => Anchors { top: true, left: true, right: true, bottom: false },
        2 => Anchors { top: false, left: true, right: true, bottom: true },
        3 => Anchors { top: true, left: true, right: false, bottom: true },
        4 => Anchors { top: true, left: false, right: true, bottom: true },
        5 => Anchors { top: true, left: true, right: true, bottom: true },
        _ => Anchors {
            top: prop_bool(w, "anchor-top", true),
            left: prop_bool(w, "anchor-left", true),
            right: prop_bool(w, "anchor-right", false),
            bottom: prop_bool(w, "anchor-bottom", false),
        },
    }
}

fn anchor_label(a: &Anchors) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if a.top {
        parts.push("top");
    }
    if a.left {
        parts.push("left");
    }
    if a.right {
        parts.push("right");
    }
    if a.bottom {
        parts.push("bottom");
    }
    if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(", ")
    }
}

// True when the widget has a per-widget font that differs from the
// default (fixed, 13, regular): the style then needs the font picker.
fn widget_font_custom(w: &Widget) -> bool {
    if !prop_or(w, "font-name", "").is_empty() {
        return true;
    }
    if w.props.contains_key("font-size") && prop_int(w, "font-size", 13) != 13 {
        return true;
    }
    if prop_bool(w, "font-bold", false) {
        return true;
    }
    if prop_bool(w, "font-italic", false) {
        return true;
    }
    false
}

// The font argument for a per-widget add_style_ex: the default XLFD
// literal, or a lightgui_pick_font(...) call when the widget has a
// custom font (Phase 1, Flag 2). Underline / strikeout have no X
// core-font rendering and do not make the font custom.
fn widget_font_expr(w: &Widget) -> String {
    if !widget_font_custom(w) {
        return "\"-misc-fixed-medium-r-normal--13-*\"".to_string();
    }
    format!(
        "lightgui_pick_font(display, \"{}\", {}, {}, {})",
        esc_c(&prop_or(w, "font-name", "")),
        prop_int(w, "font-size", 13),
        if prop_bool(w, "font-bold", false) { "true" } else { "false" },
        if prop_bool(w, "font-italic", false) { "true" } else { "false" },
    )
}

// Per-widget font picker, emitted into generated code when a widget
// has a custom font (Phase 1, Flag 2). Returns the first loadable
// XLFD for family/size/bold/italic (the same candidate chain as
// font_xlfd_for in the canvas core).
const LIGHTGUI_PICK_FONT: &str = r##"// Pick a loadable XLFD for a per-widget font (Phase 1, Flag 2):
// family/size/bold/italic, then oblique for italic, then plain, then
// fixed at the requested size, then the fixed 13 default.
// A wildcard pattern can match a two-byte font first (e.g. a JIS fixed
// font at size 16, which has no misc twin). XDrawString with 1-byte
// Latin text draws nothing with such a font, so every match is listed
// and the first SINGLE-BYTE font (min_byte1 == max_byte1 == 0) wins;
// its full XLFD name is returned, since the pattern itself would
// re-resolve to the two-byte font.
static std::string lightgui_pick_font(Display* display,
                                      const std::string& family, int size,
                                      bool bold, bool italic) {
    if (size < 6) size = 6;
    if (size > 72) size = 72;
    std::string fam = family;
    for (char& c : fam) c = (char)std::tolower((unsigned char)c);
    if (fam.empty()) fam = "fixed";
    std::string weight = bold ? "bold" : "medium";
    std::string slant = italic ? "i" : "r";
    std::string sz = std::to_string(size);
    std::vector<std::string> cands;
    if (!fam.empty() && fam[0] == '-') {
        cands.push_back(fam);
    } else {
        cands.push_back("-*-" + fam + "-" + weight + "-" + slant + "-normal--" + sz + "-*");
        if (italic) cands.push_back("-*-" + fam + "-" + weight + "-o-normal--" + sz + "-*");
        cands.push_back("-*-" + fam + "-medium-r-normal--" + sz + "-*");
    }
    cands.push_back("-*-fixed-" + weight + "-" + slant + "-normal--" + sz + "-*");
    if (italic) cands.push_back("-*-fixed-" + weight + "-o-normal--" + sz + "-*");
    cands.push_back("-*-fixed-medium-r-normal--" + sz + "-*");
    cands.push_back("-misc-fixed-medium-r-normal--13-*");
    for (const std::string& pat : cands) {
        int count = 0;
        char** list = XListFonts(display, pat.c_str(), 64, &count);
        if (!list) continue;
        for (int i = 0; i < count; ++i) {
            XFontStruct* f = XLoadQueryFont(display, list[i]);
            if (!f) continue;
            bool single_byte = (f->min_byte1 == 0 && f->max_byte1 == 0);
            XFreeFont(display, f);
            if (single_byte) {
                std::string hit = list[i];
                XFreeFontNames(list);
                return hit;
            }
        }
        XFreeFontNames(list);
    }
    return "-misc-fixed-medium-r-normal--13-*";
}
"##;

// AutoSize helper, emitted into generated code when a widget has
// autosize=true (Phase 1, Flag 11): resize to fit the caption/text,
// measured with the widget's resolved style font.
const APPLY_AUTOSIZE: &str = r##"// AutoSize (Phase 1, Flag 11): resize a widget to fit its caption/text.
static void apply_autosize(lg::IWidget* w, SStyle_Manager& styles,
                           const std::string& style_name, int x, int y,
                           int minw, int minh, int maxw, int maxh) {
    std::string text = w->get_text();
    if (text.empty()) return;
    SStyle st = styles.resolve(style_name);
    XFontStruct* f = st.font_;
    if (!f) return;
    size_t best_start = 0, best_len = 0, cur_start = 0;
    int lines = 1;
    for (size_t i = 0; i <= text.size(); ++i) {
        if (i == text.size() || text[i] == '\n') {
            size_t len = i - cur_start;
            if (len > best_len) { best_len = len; best_start = cur_start; }
            if (i != text.size()) { lines++; cur_start = i + 1; }
        }
    }
    int ww = XTextWidth(f, text.c_str() + best_start, (int)best_len) + 16;
    int hh = (f->ascent + f->descent) * lines + 8;
    if (minw > 0 && ww < minw) ww = minw;
    if (minh > 0 && hh < minh) hh = minh;
    if (maxw > 0 && ww > maxw) ww = maxw;
    if (maxh > 0 && hh > maxh) hh = maxh;
    if (ww < 24) ww = 24;
    if (hh < 16) hh = 16;
    w->set_bounds(x, y, ww, hh);
}
"##;

// ------------------------------------------------------- main.cpp emitter

fn emit_main_cpp(project: &Project, widgets: &[Widget]) -> String {
    let menus = parse_menus(&project.menubar);
    let menubar_h: i32 = if menus.is_empty() { 0 } else { 28 };
    let win_w = if project.win_width > 0 {
        project.win_width
    } else {
        800
    };
    let win_h = if project.win_height > 0 {
        project.win_height
    } else {
        600
    };

    // Resolve every widget to its XFrame class first; unmapped types
    // are skipped with a comment (generation still succeeds).
    let mut resolved: Vec<Resolved<'_>> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for w in widgets {
        match resolve(w) {
            Some(r) => resolved.push(r),
            None => skipped.push(format!("{} (type \"{}\")", w.name, w.widget_type)),
        }
    }

    // Phase 1: which generated-code helpers are needed. Computed over
    // the resolved widgets only, so an emitted helper is always used
    // (an unused static function would warn under -Wall -Wextra).
    let mut need_font_helper = false;
    let mut need_autosize_helper = false;
    let mut need_anchors = !menus.is_empty(); // the menubar spans the width
    for r in &resolved {
        if widget_font_custom(r.w) {
            need_font_helper = true;
        }
        if prop_bool(r.w, "autosize", false) {
            need_autosize_helper = true;
        }
        let a = effective_anchors(r.w);
        if a.right || a.bottom {
            need_anchors = true;
        }
    }

    let mut o = String::new();
    o.push_str("// Generated by LightGUI (C++/XFrame) — step 4, unified canvas.\n");
    o.push_str("// A plain X11/XFrame program: no GTK. Build with the generated\n");
    o.push_str("// CMakeLists.txt (cmake -S . -B build && cmake --build build)\n");
    o.push_str("// or the generated Makefile (make). Both need the XFrame widget\n");
    o.push_str("// sources; see LIGHTGUI_WIDGETS_DIR in CMakeLists.txt / Makefile.\n");
    o.push_str("//\n");
    o.push_str(&format!(
        "// The window is \"{}\" ({win_w}x{win_h}) with {} widget(s)",
        esc_c(&project.title),
        resolved.len()
    ));
    if !skipped.is_empty() {
        o.push_str("; skipped (no XFrame class):");
        for s in &skipped {
            o.push_str(&format!(" {s};"));
        }
    }
    o.push_str(".\n\n");
    o.push_str("#include \"common/registry.h\"\n\n");
    o.push_str("#include <X11/Xlib.h>\n");
    o.push_str("#include <X11/Xutil.h>\n\n");
    o.push_str("#include <cstdio>\n");
    o.push_str("#include <cstdlib>\n");
    // lightgui_pick_font uses std::tolower (only when a widget has a
    // custom font; otherwise the include would be unused).
    if need_font_helper {
        o.push_str("#include <cctype>\n");
    }
    o.push_str("#include <memory>\n");
    o.push_str("#include <string>\n");
    o.push_str("#include <vector>\n\n");
    // alloc_rgb is only emitted when the window background needs it;
    // otherwise it would warn as unused under -Wall -Wextra.
    let (bg_r, bg_g, bg_b) = parse_color(&project.background).unwrap_or((0, 0, 0));
    let has_bg = parse_color(&project.background).is_some();
    if has_bg {
        o.push_str("// Allocate an RGB colour on the default colormap.\n");
        o.push_str("static unsigned long alloc_rgb(Display* display, int screen,\n");
        o.push_str("                             int r, int g, int b) {\n");
        o.push_str("    XColor c;\n");
        o.push_str("    c.red = (unsigned short)(r << 8);\n");
        o.push_str("    c.green = (unsigned short)(g << 8);\n");
        o.push_str("    c.blue = (unsigned short)(b << 8);\n");
        o.push_str("    if (XAllocColor(display, DefaultColormap(display, screen), &c))\n");
        o.push_str("        return c.pixel;\n");
        o.push_str("    return WhitePixel(display, screen);\n");
        o.push_str("}\n\n");
    }

    // Event handler stubs (free functions; wired to the widgets below).
    for r in &resolved {
        emit_event_stubs(&mut o, r.w);
    }
    if !menus.is_empty() {
        for m in &menus {
            o.push_str(&format!(
                "void on_menubar_activate_{}() {{\n    std::printf(\"EVENT menubar {}\\n\");\n}}\n\n",
                id_part(&m.label),
                esc_c(&m.label)
            ));
        }
    }

    if need_font_helper {
        o.push_str(LIGHTGUI_PICK_FONT);
        o.push_str("\n");
    }
    if need_autosize_helper {
        o.push_str(APPLY_AUTOSIZE);
        o.push_str("\n");
    }

    o.push_str("int main() {\n");
    o.push_str("    Display* display = XOpenDisplay(nullptr);\n");
    o.push_str(
        "    if (!display) { std::fprintf(stderr, \"cannot open display\\n\"); return 1; }\n",
    );
    o.push_str("    int screen = DefaultScreen(display);\n");
    o.push_str("    Window root = RootWindow(display, screen);\n");
    // Phase 3 (§2.20): window position / border style / state from
    // the project. Defaults (0) emit the old fixed behaviour.
    if project.position != 0 {
        o.push_str(&format!(
            "    int win_x = (DisplayWidth(display, screen) - {win_w}) / 2;\n"
        ));
        o.push_str(&format!(
            "    int win_y = (DisplayHeight(display, screen) - {win_h}) / 2;\n"
        ));
    }
    if project.window_state == 2 {
        o.push_str("    int create_w = DisplayWidth(display, screen);\n");
        o.push_str("    int create_h = DisplayHeight(display, screen);\n");
    }
    if project.position != 0 {
        o.push_str("    Window window = XCreateSimpleWindow(display, root, win_x, win_y, ");
    } else {
        o.push_str("    Window window = XCreateSimpleWindow(display, root, 100, 100, ");
    }
    if project.window_state == 2 {
        o.push_str("create_w, create_h, 1, BlackPixel(display, screen), ");
    } else {
        o.push_str(&format!("{win_w}, {win_h}, 1, BlackPixel(display, screen), "));
    }
    if has_bg {
        o.push_str(&format!(
            "alloc_rgb(display, screen, {bg_r}, {bg_g}, {bg_b})"
        ));
    } else {
        o.push_str("WhitePixel(display, screen)");
    }
    o.push_str(");\n");
    o.push_str(&format!(
        "    XStoreName(display, window, \"{}\");\n",
        esc_c(&project.title)
    ));
    if project.border_style == 1 {
        o.push_str("    // Border style None: undecorated window.\n");
        o.push_str("    { XSetWindowAttributes attrs{}; attrs.override_redirect = True; XChangeWindowAttributes(display, window, CWOverrideRedirect, &attrs); }\n");
    }
    if project.border_style == 2 || project.border_style == 3 {
        o.push_str(&format!(
            "    // NOTE: border style {} (single/dialog) has no X11 equivalent here; the window manager draws the frame.\n",
            project.border_style
        ));
    }
    if project.window_state == 1 {
        o.push_str("    XIconifyWindow(display, window, screen);\n");
    }
    if project.window_state == 3 {
        o.push_str("    // Fullscreen: ask the window manager.\n");
        o.push_str("    { Atom wm_state = XInternAtom(display, \"_NET_WM_STATE\", False); Atom fs = XInternAtom(display, \"_NET_WM_STATE_FULLSCREEN\", False); XEvent ev{}; ev.type = ClientMessage; ev.xclient.window = window; ev.xclient.message_type = wm_state; ev.xclient.format = 32; ev.xclient.data.l[0] = 1; ev.xclient.data.l[1] = (long)fs; XSendEvent(display, root, False, SubstructureRedirectMask | SubstructureNotifyMask, &ev); }\n");
    }
    o.push_str("    XSelectInput(display, window, ExposureMask | KeyPressMask | StructureNotifyMask | ButtonPressMask | ButtonReleaseMask | PointerMotionMask);\n");
    o.push_str("    Atom delete_window = XInternAtom(display, \"WM_DELETE_WINDOW\", False);\n");
    o.push_str("    XSetWMProtocols(display, window, &delete_window, 1);\n");
    o.push_str("    XMapWindow(display, window);\n");
    o.push_str("    GC gc = DefaultGC(display, screen);\n");
    o.push_str("    SStyle_Manager styles(display, window, screen, gc);\n");
    o.push_str("    styles.add_style_ex(\"default\", Srgb{225, 225, 225}, Srgb{120, 120, 120}, Srgb{60, 60, 60}, Srgb{20, 20, 20}, 6, 1, \"-misc-fixed-medium-r-normal--13-*\");\n");
    o.push_str("    styles.add_style_ex(\"dark\", Srgb{45, 45, 48}, Srgb{20, 20, 22}, Srgb{200, 200, 200}, Srgb{240, 240, 240}, 6, 1, \"-misc-fixed-medium-r-normal--13-*\");\n");
    o.push_str("    styles.set_active_style_byName(\"default\");\n");
    emit_widget_styles(&mut o, widgets);

    // Project menu bar (if any): a GtkMenuBar across the top; placed
    // widgets shift down by its height, as in the old GTK window
    // (menu bar packed above the fixed area).
    if !menus.is_empty() {
        o.push_str(&format!(
            "    lg::Holder<GtkMenuBar> menubar(display, screen, window, gc, &styles, 0, 0, {win_w}, {menubar_h});\n"
        ));
        for m in &menus {
            o.push_str(&format!(
                "    menubar.w.add_item(\"{}\", {{",
                esc_c(&m.label)
            ));
            let mut first = true;
            for item in &m.items {
                if item == "-" {
                    continue; // separator: no XFrame equivalent
                }
                if !first {
                    o.push_str(", ");
                }
                first = false;
                o.push_str(&format!("\"{}\"", esc_c(item)));
            }
            o.push_str("});\n");
        }
        o.push_str("    menubar.w.on_activate = [](int menu, int item) {\n");
        o.push_str("        (void)item;\n");
        o.push_str("        switch (menu) {\n");
        for (i, m) in menus.iter().enumerate() {
            o.push_str(&format!(
                "            case {i}: on_menubar_activate_{}(); break;\n",
                id_part(&m.label)
            ));
        }
        o.push_str("            default: break;\n");
        o.push_str("        }\n");
        o.push_str("    };\n");
    }

    // RadioButton groups (Phase 2): one shared vector per group id;
    // each button in the group calls set_group on it, so turning one
    // on turns the others off (GtkRadioButton::set_active).
    {
        let mut groups: Vec<i32> = Vec::new();
        for r in &resolved {
            if r.kind == "Radiobutton" {
                let g = prop_int(r.w, "group", 0);
                if g != 0 && !groups.contains(&g) {
                    groups.push(g);
                }
            }
        }
        for g in &groups {
            o.push_str(&format!("    std::vector<GtkRadioButton*> radio_group_{g};\n"));
        }
    }

    // Widgets, in design order (later = on top for event dispatch).
    for r in &resolved {
        let w = r.w;
        o.push_str(&format!(
            "    lg::Holder<{}> {}(display, screen, window, gc, &styles, {}, {}, {}, {});\n",
            qualified_class(r.cls),
            r.var,
            w.x,
            w.y + menubar_h,
            w.width,
            w.height
        ));
        emit_widget_props(&mut o, w, &r.map, &r.var, &r.kind);
        emit_event_wiring(&mut o, w, &r.var, &r.kind);
        if prop_bool(w, "autosize", false) {
            let sty = if style_for(w, &r.map).needed {
                format!("{}_style", r.var)
            } else {
                String::new()
            };
            o.push_str(&format!(
                "    apply_autosize(&{}, styles, \"{}\", {}, {}, {}, {}, {}, {});\n",
                r.var,
                sty,
                w.x,
                w.y + menubar_h,
                prop_int(w, "min-width", 0),
                prop_int(w, "min-height", 0),
                prop_int(w, "max-width", 0),
                prop_int(w, "max-height", 0)
            ));
        }
    }

    o.push_str("    std::vector<lg::IWidget*> widgets = {");
    let mut first = true;
    if !menus.is_empty() {
        o.push_str(" &menubar");
        first = false;
    }
    for r in &resolved {
        if !first {
            o.push(',');
        }
        first = false;
        o.push_str(&format!(" &{}", r.var));
    }
    o.push_str(" };\n");
    if need_anchors {
        o.push_str("    // Anchors (Phase 1, Flag 1): minimal anchor layout. Each anchored widget is repositioned/resized from its design geometry when the window resizes; top+left alone is static and needs no code.\n");
        o.push_str("    auto apply_anchors = [&](int new_w, int new_h) {\n");
        // Silence -Wunused-parameter when the lambda body uses only
        // one of the two sizes (menubar-only designs use new_w alone;
        // bottom-only anchor sets use new_h alone).
        let mut uses_w = !menus.is_empty();
        let mut uses_h = false;
        for r in &resolved {
            let a = effective_anchors(r.w);
            if a.right {
                uses_w = true;
            }
            if a.bottom {
                uses_h = true;
            }
        }
        if !uses_w {
            o.push_str("        (void)new_w;\n");
        }
        if !uses_h {
            o.push_str("        (void)new_h;\n");
        }
        if !menus.is_empty() {
            o.push_str(&format!(
                "        menubar.set_bounds(0, 0, new_w, {});\n",
                menubar_h
            ));
        }
        for r in &resolved {
            let w = r.w;
            let a = effective_anchors(w);
            if !a.right && !a.bottom {
                continue;
            }
            let x = w.x;
            let y = w.y + menubar_h;
            let mut xs = x.to_string();
            let mut ys = y.to_string();
            let mut ws = w.width.to_string();
            let mut hs = w.height.to_string();
            if a.right && a.left {
                ws = format!("{ws} + (new_w - {win_w})");
            } else if a.right {
                xs = format!("{xs} + (new_w - {win_w})");
            }
            if a.bottom && a.top {
                hs = format!("{hs} + (new_h - {win_h})");
            } else if a.bottom {
                ys = format!("{ys} + (new_h - {win_h})");
            }
            o.push_str(&format!("        {{   // {}: anchors {}\n", r.var, anchor_label(&a)));
            o.push_str(&format!("            int _x = {xs};\n"));
            o.push_str(&format!("            int _y = {ys};\n"));
            o.push_str(&format!("            int _w = {ws};\n"));
            o.push_str(&format!("            int _h = {hs};\n"));
            if prop_int(w, "min-width", 0) > 0 {
                o.push_str(&format!(
                    "            if (_w < {}) _w = {};\n",
                    prop_int(w, "min-width", 0),
                    prop_int(w, "min-width", 0)
                ));
            }
            if prop_int(w, "max-width", 0) > 0 {
                o.push_str(&format!(
                    "            if (_w > {}) _w = {};\n",
                    prop_int(w, "max-width", 0),
                    prop_int(w, "max-width", 0)
                ));
            }
            if prop_int(w, "min-height", 0) > 0 {
                o.push_str(&format!(
                    "            if (_h < {}) _h = {};\n",
                    prop_int(w, "min-height", 0),
                    prop_int(w, "min-height", 0)
                ));
            }
            if prop_int(w, "max-height", 0) > 0 {
                o.push_str(&format!(
                    "            if (_h > {}) _h = {};\n",
                    prop_int(w, "max-height", 0),
                    prop_int(w, "max-height", 0)
                ));
            }
            o.push_str("            if (_w < 24) _w = 24;\n");
            o.push_str("            if (_h < 16) _h = 16;\n");
            o.push_str(&format!("            {}.set_bounds(_x, _y, _w, _h);\n", r.var));
            o.push_str("        }\n");
        }
        o.push_str("    };\n");
    }
    o.push_str("    auto redraw_all = [&]() {\n");
    o.push_str("        XClearWindow(display, window);\n");
    o.push_str("        for (lg::IWidget* wd : widgets) wd->draw();\n");
    o.push_str("        XFlush(display);\n");
    o.push_str("    };\n");
    o.push_str("    redraw_all();\n");
    o.push_str("    bool running = true;\n");
    o.push_str("    // Task 4: event routing. pressed_widget is the widget that\n");
    o.push_str("    // received the ButtonPress (release + drag motion go there);\n");
    o.push_str("    // focused_widget is the last widget clicked (keys go there).\n");
    o.push_str("    lg::IWidget* pressed_widget = nullptr;\n");
    o.push_str("    lg::IWidget* focused_widget = nullptr;\n");
    o.push_str("    while (running) {\n");
    o.push_str("        XEvent event;\n");
    o.push_str("        XNextEvent(display, &event);\n");
    o.push_str("        bool handled = false;\n");
    o.push_str("        switch (event.type) {\n");
    o.push_str("            case Expose:\n");
    o.push_str("                handled = true;\n");
    o.push_str("                break;\n");
    o.push_str("            case ButtonPress:\n");
    o.push_str("                // Topmost widget first (reverse design order).\n");
    o.push_str("                for (auto it = widgets.rbegin(); it != widgets.rend(); ++it) {\n");
    o.push_str("                    if ((*it)->contains(event.xbutton.x, event.xbutton.y)) {\n");
    o.push_str("                        handled = (*it)->on_button_press(event.xbutton.x, event.xbutton.y, event.xbutton.button);\n");
    o.push_str("                        if (handled) { pressed_widget = *it; focused_widget = *it; }\n");
    o.push_str("                        break;\n");
    o.push_str("                    }\n");
    o.push_str("                }\n");
    o.push_str("                break;\n");
    o.push_str("            case ButtonRelease:\n");
    o.push_str("                // Release goes to the widget that got the press,\n");
    o.push_str("                // even if the pointer moved off it.\n");
    o.push_str("                if (pressed_widget) {\n");
    o.push_str("                    handled = pressed_widget->on_button_release(event.xbutton.x, event.xbutton.y, event.xbutton.button);\n");
    o.push_str("                    pressed_widget = nullptr;\n");
    o.push_str("                }\n");
    o.push_str("                break;\n");
    o.push_str("            case MotionNotify:\n");
    o.push_str("                if (pressed_widget) {\n");
    o.push_str("                    // Drag: motion goes to the pressed widget.\n");
    o.push_str("                    handled = pressed_widget->on_motion(event.xmotion.x, event.xmotion.y);\n");
    o.push_str("                } else {\n");
    o.push_str("                    // Hover: topmost widget under the pointer.\n");
    o.push_str("                    for (auto it = widgets.rbegin(); it != widgets.rend(); ++it) {\n");
    o.push_str("                        if ((*it)->contains(event.xmotion.x, event.xmotion.y)) {\n");
    o.push_str("                            handled = (*it)->on_motion(event.xmotion.x, event.xmotion.y);\n");
    o.push_str("                            break;\n");
    o.push_str("                        }\n");
    o.push_str("                    }\n");
    o.push_str("                }\n");
    o.push_str("                break;\n");
    o.push_str("            case KeyPress: {\n");
    o.push_str("                char buffer[32];\n");
    o.push_str("                KeySym key = 0;\n");
    o.push_str("                int n = XLookupString(&event.xkey, buffer, (int)sizeof(buffer) - 1, &key, nullptr);\n");
    o.push_str("                buffer[n] = 0;\n");
    o.push_str("                if (focused_widget)\n");
    o.push_str("                    handled = focused_widget->on_key(key, buffer);\n");
    o.push_str("                break;\n");
    o.push_str("            }\n");
    o.push_str("            case ConfigureNotify:\n");
    if need_anchors {
        o.push_str("                apply_anchors(event.xconfigure.width, event.xconfigure.height);\n");
    }
    o.push_str("                handled = true;\n");
    o.push_str("                break;\n");
    o.push_str("            case ClientMessage:\n");
    o.push_str("                if ((Atom)event.xclient.data.l[0] == delete_window)\n");
    o.push_str("                    running = false;\n");
    o.push_str("                break;\n");
    o.push_str("            default:\n");
    o.push_str("                break;\n");
    o.push_str("        }\n");
    o.push_str("        if (handled) redraw_all();\n");
    o.push_str("    }\n");
    o.push_str("    XCloseDisplay(display);\n");
    o.push_str("    return 0;\n");
    o.push_str("}\n");
    o
}

// ------------------------------------------------------- build files

fn emit_cmake_lists(cls: &str) -> String {
    let mut o = String::new();
    o.push_str("# Generated by LightGUI (C++/XFrame).\n");
    o.push_str("# Build: cmake -S . -B build && cmake --build build\n");
    o.push_str("# The XFrame widget headers live in the installed location; point at\n");
    o.push_str("# them with -DLIGHTGUI_WIDGETS_DIR=<path> if they are not at the\n");
    o.push_str("# default below.\n");
    o.push_str("cmake_minimum_required(VERSION 3.20)\n");
    o.push_str(&format!("project({cls} CXX)\n"));
    o.push_str("set(CMAKE_CXX_STANDARD 17)\n");
    o.push_str("set(CMAKE_CXX_STANDARD_REQUIRED ON)\n");
    o.push_str("set(LIGHTGUI_WIDGETS_DIR \"/usr/local/include/lightgui\" CACHE PATH \"LightGUI XFrame widget sources (widgets/common/registry.h)\")\n");
    o.push_str("if(NOT EXISTS \"${LIGHTGUI_WIDGETS_DIR}/common/registry.h\")\n");
    o.push_str("  message(FATAL_ERROR \"XFrame widget sources not found at ${LIGHTGUI_WIDGETS_DIR} - pass -DLIGHTGUI_WIDGETS_DIR=<lightgui-repo>/widgets\")\n");
    o.push_str("endif()\n");
    o.push_str("find_package(X11 REQUIRED)\n");
    o.push_str("add_executable(app main.cpp)\n");
    o.push_str("target_include_directories(app PRIVATE ${LIGHTGUI_WIDGETS_DIR})\n");
    o.push_str("target_link_libraries(app PRIVATE X11::X11)\n");
    o
}

fn emit_makefile() -> String {
    let mut o = String::new();
    o.push_str("# Generated by LightGUI (C++/XFrame).\n");
    o.push_str("# Build: make [WIDGETS_DIR=<installed-headers>]\n");
    o.push_str("CXX ?= g++\n");
    o.push_str("CXXFLAGS ?= -O2 -Wall -std=c++17\n");
    o.push_str("WIDGETS_DIR ?= /usr/local/include/lightgui\n");
    o.push_str("X11FLAGS := $(shell pkg-config --cflags x11)\n");
    o.push_str("X11LIBS := $(shell pkg-config --libs x11)\n\n");
    o.push_str("app: main.cpp\n");
    o.push_str("\t$(CXX) $(CXXFLAGS) -I$(WIDGETS_DIR) $(X11FLAGS) -o $@ main.cpp $(X11LIBS)\n\n");
    o.push_str("clean:\n");
    o.push_str("\trm -f app\n\n");
    o.push_str(".PHONY: clean\n");
    o
}

fn emit_readme(project: &Project, widgets: &[Widget]) -> String {
    let mut o = String::new();
    o.push_str(&format!("# {}\n\n", project.title));
    o.push_str("Generated by LightGUI (C++/XFrame) — a plain X11/XFrame program, no GTK.\n\n");
    o.push_str("## Build\n\n");
    o.push_str("```sh\n");
    o.push_str("cmake -S . -B build && cmake --build build   # or: make\n");
    o.push_str("```\n\n");
    o.push_str("Both need the XFrame widget sources from the LightGUI repo\n");
    o.push_str("(`widgets/common/registry.h`). Default location is\n");
    o.push_str("`/usr/local/include/lightgui`; override with\n");
    o.push_str("`-DLIGHTGUI_WIDGETS_DIR=<path>` (CMake) or\n");
    o.push_str("`make WIDGETS_DIR=<path>`.\n\n");
    o.push_str("## Run\n\n");
    o.push_str("```sh\n");
    o.push_str("./build/app   # or: ./app\n");
    o.push_str("```\n\n");
    o.push_str("Close the window (or its close button) to quit.\n\n");
    o.push_str("## Contents\n\n");
    o.push_str("- `main.cpp` — the whole app: display/window setup, styles, one\n");
    o.push_str("  `lg::Holder<T>` per widget, property setup, event stubs, X event loop.\n");
    o.push_str("- `CMakeLists.txt`, `Makefile` — build it.\n\n");
    o.push_str("## Notes\n\n");
    o.push_str(&format!(
        "- Widgets: {} placed. Each is constructed\n",
        widgets.len()
    ));
    o.push_str("  as its XFrame class (e.g. `GtkButton`) with the geometry and\n");
    o.push_str("  properties from the design; colours and state use the widgets'\n");
    o.push_str("  getter/setter API where one exists, otherwise a per-widget\n");
    o.push_str("  style clone.\n");
    o.push_str("- A few designer props have no setter on the mapped XFrame class\n");
    o.push_str("  (e.g. `digits` on a scale, `inverted`, tooltip text) and are\n");
    o.push_str("  left out; visible losses (Shape, Canvas, Plot line colour,\n");
    o.push_str("  StockChart CSV/indicators) are noted in comments in `main.cpp`.\n");
    o.push_str("- Connected signals are wired to the widgets' `std::function`\n");
    o.push_str("  callbacks; each stub prints `EVENT <Widget> <signal>`.\n");
    o
}

// ---------------------------------------------------------------- driver

fn write_file(path: &Path, content: &str, r: &mut GenResult) -> bool {
    match std::fs::write(path, content) {
        Ok(()) => {
            r.files.push(path.to_string_lossy().into_owned());
            true
        }
        Err(e) => {
            r.error = format!("cannot write {}: {e}", path.display());
            false
        }
    }
}

pub fn generate_project(project: &Project, widgets: &[Widget], out_dir: &Path) -> GenResult {
    let mut r = GenResult {
        ok: false,
        error: String::new(),
        files: Vec::new(),
    };
    if let Err(e) = std::fs::create_dir_all(out_dir) {
        r.error = format!("cannot create {}: {e}", out_dir.display());
        return r;
    }
    let cls = sanitize_class(&project.class_name);
    if !write_file(
        &out_dir.join("main.cpp"),
        &emit_main_cpp(project, widgets),
        &mut r,
    ) {
        return r;
    }
    if !write_file(
        &out_dir.join("CMakeLists.txt"),
        &emit_cmake_lists(&cls),
        &mut r,
    ) {
        return r;
    }
    if !write_file(&out_dir.join("Makefile"), &emit_makefile(), &mut r) {
        return r;
    }
    if !write_file(
        &out_dir.join("README.md"),
        &emit_readme(project, widgets),
        &mut r,
    ) {
        return r;
    }
    r.ok = true;
    r
}

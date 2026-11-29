//! Code generator — port of `src/generator.cpp` (lightgui eb0b5fc).
//!
//! Every emitter here mirrors its C++ counterpart line-for-line in
//! output: string building follows the same order, the same indentation
//! (including the two unindented `Scale`/`Scrollbar` creation lines),
//! and the same helpers (`esc_c` octal escapes, `%g` doubles).

use crate::chart_template::chart_methods;
use crate::cmake::cmake_lists_text;
use lightgui_core::canonicalize::trim_c;
use lightgui_core::cnum::{atof_c, atoi_c, fmt_g};
use lightgui_core::events::{find_event, EventDef, EventKind};
use lightgui_core::model::{Project, Widget};
use lightgui_core::props::{find_prop, PropKind};
use std::collections::{BTreeMap, BTreeSet};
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

/// GTK constant name for an enum property value, or `""` if unmapped.
fn enum_const(prop: &str, v: i32) -> &'static str {
    let table: &[&str] = match prop {
        "relief" => &["GTK_RELIEF_NORMAL", "GTK_RELIEF_HALF", "GTK_RELIEF_NONE"],
        "shadow-type" => &[
            "GTK_SHADOW_NONE",
            "GTK_SHADOW_IN",
            "GTK_SHADOW_OUT",
            "GTK_SHADOW_ETCHED_IN",
            "GTK_SHADOW_ETCHED_OUT",
        ],
        "selection-mode" => &[
            "GTK_SELECTION_NONE",
            "GTK_SELECTION_SINGLE",
            "GTK_SELECTION_BROWSE",
            "GTK_SELECTION_MULTIPLE",
        ],
        "direction" => &[
            "GTK_ARROW_UP",
            "GTK_ARROW_DOWN",
            "GTK_ARROW_LEFT",
            "GTK_ARROW_RIGHT",
            "GTK_ARROW_NONE",
        ],
        "wrap-mode" => &[
            "GTK_WRAP_NONE",
            "GTK_WRAP_CHAR",
            "GTK_WRAP_WORD",
            "GTK_WRAP_WORD_CHAR",
        ],
        "orientation" => &["GTK_ORIENTATION_HORIZONTAL", "GTK_ORIENTATION_VERTICAL"],
        "toolbar-style" => &[
            "GTK_TOOLBAR_ICONS",
            "GTK_TOOLBAR_TEXT",
            "GTK_TOOLBAR_BOTH",
            "GTK_TOOLBAR_BOTH_HORIZ",
        ],
        _ => return "",
    };
    if v < 0 || (v as usize) >= table.len() {
        return "";
    }
    table[v as usize]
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

/// Split an indicators spec (`"SMA(20), MACD(12,26,9), RSI"`) into its
/// individual specs — commas inside parentheses don't split.
fn split_indicator_specs(spec: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    let bytes = spec.as_bytes();
    let mut i = 0usize;
    while i <= bytes.len() {
        if i == bytes.len() || (bytes[i] == b',' && depth == 0) {
            let one = trim_c(&spec[start..i]);
            if !one.is_empty() {
                out.push(one.to_string());
            }
            start = i + 1;
        } else if bytes[i] == b'(' {
            depth += 1;
        } else if bytes[i] == b')' {
            depth -= 1;
        }
        i += 1;
    }
    out
}

/// Split a compare-files spec (`"a.csv, b.csv"`) on commas.
fn split_compare_files(spec: &str) -> Vec<String> {
    split_on(',', spec)
}

/// Split a drawings spec (`"trend ...; hline ..."`) on semicolons.
fn split_drawings_specs(spec: &str) -> Vec<String> {
    split_on(';', spec)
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

// ---------------------------------------------------------------- menus

pub struct MenuDef {
    pub label: String,
    pub items: Vec<String>,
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

/// Identifier fragment from a menu label (`"Save As"` -> `"save_as"`).
fn menu_id_part(label: &str) -> String {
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

fn menu_item_id(m: &MenuDef, item: &str) -> String {
    format!("menu_{}_{}", menu_id_part(&m.label), menu_id_part(item))
}

// ------------------------------------------------------- mouse stub sets
// The Python generator's nine handlers per widget, in its order. In a
// widget class the handlers are unprefixed (Button_001::buttonPress1);
// in the window class the root set keeps the Root_001_ prefix.

const K_PRESS: [&str; 3] = ["buttonPress1", "buttonPress2", "buttonPress3"];
const K_DBL: [&str; 3] = ["dblbuttonPress1", "dblbuttonPress2", "dblbuttonPress3"];
const K_REL: [&str; 3] = ["buttonRelease1", "buttonRelease2", "buttonRelease3"];

struct StubNames {
    prefix: &'static str,
    press: &'static str,
    release: &'static str,
}

const K_WIDGET_STUBS: StubNames = StubNames {
    prefix: "",
    press: "on_press",
    release: "on_release",
};
const K_ROOT_STUBS: StubNames = StubNames {
    prefix: "Root_001_",
    press: "on_Root_001_press",
    release: "on_Root_001_release",
};

fn stub_decls(o: &mut String, n: &StubNames) {
    for h in K_PRESS {
        o.push_str(&format!(
            "    void {}{}(GdkEventButton* event);\n",
            n.prefix, h
        ));
    }
    for h in K_DBL {
        o.push_str(&format!(
            "    void {}{}(GdkEventButton* event);\n",
            n.prefix, h
        ));
    }
    for h in K_REL {
        o.push_str(&format!(
            "    void {}{}(GdkEventButton* event);\n",
            n.prefix, h
        ));
    }
    o.push_str(&format!(
        "    static gboolean {}(GtkWidget*, GdkEventButton*, gpointer self);\n",
        n.press
    ));
    o.push_str(&format!(
        "    static gboolean {}(GtkWidget*, GdkEventButton*, gpointer self);\n",
        n.release
    ));
}

fn stub_defs(o: &mut String, cls: &str, n: &StubNames) {
    for h in K_PRESS.iter().chain(K_DBL.iter()).chain(K_REL.iter()) {
        o.push_str(&format!(
            "\nvoid {cls}::{}{h}(GdkEventButton*) {{\n    // Code block here\n}}\n",
            n.prefix
        ));
    }
    o.push_str(&format!(
        "\ngboolean {cls}::{}(GtkWidget*, GdkEventButton* e, gpointer self) {{\n",
        n.press
    ));
    o.push_str(&format!("    auto* me = static_cast<{cls}*>(self);\n"));
    o.push_str("    if (e->type == GDK_2BUTTON_PRESS) {\n");
    o.push_str(&format!(
        "        if (e->button == 1) me->{}{}(e);\n",
        n.prefix, K_DBL[0]
    ));
    o.push_str(&format!(
        "        else if (e->button == 2) me->{}{}(e);\n",
        n.prefix, K_DBL[1]
    ));
    o.push_str(&format!(
        "        else if (e->button == 3) me->{}{}(e);\n",
        n.prefix, K_DBL[2]
    ));
    o.push_str("    } else {\n");
    o.push_str(&format!(
        "        if (e->button == 1) me->{}{}(e);\n",
        n.prefix, K_PRESS[0]
    ));
    o.push_str(&format!(
        "        else if (e->button == 2) me->{}{}(e);\n",
        n.prefix, K_PRESS[1]
    ));
    o.push_str(&format!(
        "        else if (e->button == 3) me->{}{}(e);\n",
        n.prefix, K_PRESS[2]
    ));
    o.push_str("    }\n    return FALSE;\n}\n");
    o.push_str(&format!(
        "\ngboolean {cls}::{}(GtkWidget*, GdkEventButton* e, gpointer self) {{\n",
        n.release
    ));
    o.push_str(&format!("    auto* me = static_cast<{cls}*>(self);\n"));
    o.push_str(&format!(
        "    if (e->button == 1) me->{}{}(e);\n",
        n.prefix, K_REL[0]
    ));
    o.push_str(&format!(
        "    else if (e->button == 2) me->{}{}(e);\n",
        n.prefix, K_REL[1]
    ));
    o.push_str(&format!(
        "    else if (e->button == 3) me->{}{}(e);\n",
        n.prefix, K_REL[2]
    ));
    o.push_str("    return FALSE;\n}\n");
}

/// Connect a widget's press/release dispatchers (the .bind() equivalent).
fn connect_mouse(cls: &str, target: &str, n: &StubNames, indent: usize) -> String {
    let p = " ".repeat(indent);
    let mut o = String::new();
    o.push_str(&format!(
        "{p}gtk_widget_add_events({target}, GDK_BUTTON_PRESS_MASK | GDK_BUTTON_RELEASE_MASK);\n"
    ));
    o.push_str(&format!(
        "{p}g_signal_connect({target}, \"button-press-event\",\n{p}                 G_CALLBACK(&{cls}::{}), this);\n",
        n.press
    ));
    o.push_str(&format!(
        "{p}g_signal_connect({target}, \"button-release-event\",\n{p}                 G_CALLBACK(&{cls}::{}), this);\n",
        n.release
    ));
    o
}

// ------------------------------------------------------- event handlers

/// The connected signals of one widget (`Widget.signals`, validated
/// against the event table, de-duplicated). Builtin events (Shape/Plot/
/// StockChart draw) are already wired by the generator and are left out
/// here so they are never connected twice.
fn connected_events(w: &Widget) -> Vec<&'static EventDef> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for s in &w.signals {
        let Some(d) = find_event(&w.widget_type, s) else {
            continue;
        };
        if d.builtin {
            continue;
        }
        if !seen.insert(s.clone()) {
            continue;
        }
        out.push(d);
    }
    out
}

/// Identifier fragments for per-item handlers (ToolBar tool buttons,
/// MenuBar top-level items) from the widget's items/menus property.
fn event_item_ids(w: &Widget) -> Vec<String> {
    let spec = if w.widget_type == "ToolBar" {
        w.prop_or("items", "New|Open|Save")
    } else if w.widget_type == "MenuBar" {
        w.prop_or("menus", "File|Edit|Help")
    } else {
        return Vec::new();
    };
    split_on('|', spec)
        .iter()
        .map(|name| menu_id_part(name))
        .collect()
}

fn event_connected(w: &Widget, signal: &str) -> bool {
    w.signals.iter().any(|s| s == signal)
}

/// One g_signal_connect line (4-space indent) for a plain event.
fn event_connect_line(w: &Widget, d: &EventDef, target: &str) -> String {
    let cb = format!("{}_cb", d.handler);
    match d.kind {
        EventKind::BufferChanged => format!(
            "    g_signal_connect(gtk_text_view_get_buffer(GTK_TEXT_VIEW({target})), \"{signal}\", G_CALLBACK(&{name}::{cb}), this);\n",
            signal = d.signal,
            name = w.name
        ),
        EventKind::Draw => format!(
            "    g_signal_connect({target}, \"{signal}\", G_CALLBACK(&{name}::{handler}), this);\n",
            signal = d.signal,
            name = w.name,
            handler = d.handler
        ),
        _ => format!(
            "    g_signal_connect({target}, \"{signal}\", G_CALLBACK(&{name}::{cb}), this);\n",
            signal = d.signal,
            name = w.name
        ),
    }
}

/// All g_signal_connect lines for a widget's connected events (the
/// per-item and per-cell kinds are emitted where the items/cells are
/// created instead).
fn event_connect_lines(w: &Widget, target: &str) -> String {
    let mut o = String::new();
    for d in connected_events(w) {
        if matches!(
            d.kind,
            EventKind::ItemClicked | EventKind::ItemActivate | EventKind::CellChanged
        ) {
            continue;
        }
        o.push_str(&event_connect_line(w, d, target));
    }
    o
}

/// Handler declarations for the widget class header.
fn event_handler_decls(o: &mut String, w: &Widget) {
    let evs = connected_events(w);
    if evs.is_empty() {
        return;
    }
    o.push_str("\n    // Event handlers (connected signals — see events.h)\n");
    for d in evs {
        match d.kind {
            EventKind::Simple | EventKind::BufferChanged | EventKind::CellChanged => {
                o.push_str(&format!("    void {}();\n", d.handler));
                o.push_str(&format!(
                    "    static void {}_cb(GtkWidget*, gpointer);\n",
                    d.handler
                ));
            }
            EventKind::SwitchPage => {
                o.push_str(&format!("    void {}(guint page);\n", d.handler));
                o.push_str(&format!(
                    "    static void {}_cb(GtkNotebook*, GtkWidget*, guint, gpointer);\n",
                    d.handler
                ));
            }
            EventKind::RowActivated => {
                o.push_str(&format!("    void {}(GtkTreePath* path);\n", d.handler));
                o.push_str(&format!(
                    "    static void {}_cb(GtkTreeView*, GtkTreePath*, GtkTreeViewColumn*, gpointer);\n",
                    d.handler
                ));
            }
            EventKind::RowSelected => {
                o.push_str(&format!("    void {}();\n", d.handler));
                o.push_str(&format!(
                    "    static void {}_cb(GtkListBox*, GtkListBoxRow*, gpointer);\n",
                    d.handler
                ));
            }
            EventKind::DeleteEvent => {
                o.push_str(&format!("    bool {}();\n", d.handler));
                o.push_str(&format!(
                    "    static gboolean {}_cb(GtkWidget*, GdkEvent*, gpointer);\n",
                    d.handler
                ));
            }
            EventKind::Draw => {
                o.push_str(&format!(
                    "    static gboolean {}(GtkWidget*, cairo_t*, gpointer);\n",
                    d.handler
                ));
            }
            EventKind::ItemClicked => {
                for id in event_item_ids(w) {
                    o.push_str(&format!("    void {}_{}();\n", d.handler, id));
                    o.push_str(&format!(
                        "    static void {}_{}_cb(GtkToolButton*, gpointer);\n",
                        d.handler, id
                    ));
                }
            }
            EventKind::ItemActivate => {
                for id in event_item_ids(w) {
                    o.push_str(&format!("    void {}_{}();\n", d.handler, id));
                    o.push_str(&format!(
                        "    static void {}_{}_cb(GtkMenuItem*, gpointer);\n",
                        d.handler, id
                    ));
                }
            }
        }
    }
}

/// The trace line a stub prints under LIGHTGUI_EVENT_TRACE (compiled
/// into generated apps only when the test harness defines the macro).
fn event_trace(w: &Widget, d: &EventDef, detail: &str) -> String {
    format!(
        "#ifdef LIGHTGUI_EVENT_TRACE\n    std::fprintf(stderr, \"EVENT {} {}{}\\n\");\n#endif\n",
        w.name, d.signal, detail
    )
}

/// Handler definitions for the widget class .cpp: the member stub the
/// user fills in, plus the static trampoline GTK calls.
fn event_handler_defs(o: &mut String, w: &Widget) {
    for d in connected_events(w) {
        let cb = format!("{}_cb", d.handler);
        match d.kind {
            EventKind::Simple | EventKind::BufferChanged | EventKind::CellChanged => {
                o.push_str(&format!(
                    "\nvoid {name}::{handler}() {{\n    // Code block here\n{trace}}}\n\nvoid {name}::{cb}(GtkWidget*, gpointer self) {{\n    auto* me = static_cast<{name}*>(self);\n    me->{handler}();\n}}\n",
                    name = w.name,
                    handler = d.handler,
                    trace = event_trace(w, d, ""),
                    cb = cb
                ));
            }
            EventKind::SwitchPage => {
                o.push_str(&format!(
                    "\nvoid {name}::{handler}(guint page) {{\n    // Code block here\n{trace}    (void)page;\n}}\n\nvoid {name}::{cb}(GtkNotebook*, GtkWidget*, guint page, gpointer self) {{\n    auto* me = static_cast<{name}*>(self);\n    me->{handler}(page);\n}}\n",
                    name = w.name,
                    handler = d.handler,
                    trace = event_trace(w, d, ""),
                    cb = cb
                ));
            }
            EventKind::RowActivated => {
                o.push_str(&format!(
                    "\nvoid {name}::{handler}(GtkTreePath* path) {{\n    // Code block here\n{trace}    (void)path;\n}}\n\nvoid {name}::{cb}(GtkTreeView*, GtkTreePath* path, GtkTreeViewColumn*, gpointer self) {{\n    auto* me = static_cast<{name}*>(self);\n    me->{handler}(path);\n}}\n",
                    name = w.name,
                    handler = d.handler,
                    trace = event_trace(w, d, ""),
                    cb = cb
                ));
            }
            EventKind::RowSelected => {
                o.push_str(&format!(
                    "\nvoid {name}::{handler}() {{\n    // Code block here\n{trace}}}\n\nvoid {name}::{cb}(GtkListBox*, GtkListBoxRow*, gpointer self) {{\n    auto* me = static_cast<{name}*>(self);\n    me->{handler}();\n}}\n",
                    name = w.name,
                    handler = d.handler,
                    trace = event_trace(w, d, ""),
                    cb = cb
                ));
            }
            EventKind::DeleteEvent => {
                o.push_str(&format!(
                    "\nbool {name}::{handler}() {{\n    // Code block here — return true to stop the window closing.\n{trace}    return false;\n}}\n\ngboolean {name}::{cb}(GtkWidget*, GdkEvent*, gpointer self) {{\n    auto* me = static_cast<{name}*>(self);\n    return me->{handler}() ? TRUE : FALSE;\n}}\n",
                    name = w.name,
                    handler = d.handler,
                    trace = event_trace(w, d, ""),
                    cb = cb
                ));
            }
            EventKind::Draw => {
                o.push_str(&format!(
                    "\ngboolean {name}::{handler}(GtkWidget*, cairo_t*, gpointer) {{\n    // Code block here — draw with cairo.\n{trace}    return FALSE;\n}}\n",
                    name = w.name,
                    handler = d.handler,
                    trace = event_trace(w, d, "")
                ));
            }
            EventKind::ItemClicked => {
                for id in event_item_ids(w) {
                    let h = format!("{}_{}", d.handler, id);
                    o.push_str(&format!(
                        "\nvoid {name}::{h}() {{\n    // Code block here\n{trace}}}\n\nvoid {name}::{h}_cb(GtkToolButton*, gpointer self) {{\n    auto* me = static_cast<{name}*>(self);\n    me->{h}();\n}}\n",
                        name = w.name,
                        trace = event_trace(w, d, &format!(" {id}")),
                        h = h
                    ));
                }
            }
            EventKind::ItemActivate => {
                for id in event_item_ids(w) {
                    let h = format!("{}_{}", d.handler, id);
                    o.push_str(&format!(
                        "\nvoid {name}::{h}() {{\n    // Code block here\n{trace}}}\n\nvoid {name}::{h}_cb(GtkMenuItem*, gpointer self) {{\n    auto* me = static_cast<{name}*>(self);\n    me->{h}();\n}}\n",
                        name = w.name,
                        trace = event_trace(w, d, &format!(" {id}")),
                        h = h
                    ));
                }
            }
        }
    }
}

/// g_object_set lines for a widget's stored properties, one per property
/// (one steppable line each). Skips colours (CSS) and per-type properties
/// consumed at creation time.
fn prop_lines(w: &Widget, target: &str, skip: &BTreeSet<&str>) -> String {
    let mut o = String::new();
    for (name, value) in &w.props {
        if name == "background"
            || name == "foreground"
            || name == "border-width"
            || name == "border-color"
            || name == "border-radius"
        {
            continue;
        }
        if skip.contains(name.as_str()) {
            continue;
        }
        let Some(def) = find_prop(&w.widget_type, name) else {
            continue;
        };
        if (w.widget_type == "Scale" || w.widget_type == "TrackBar") && name == "value" {
            o.push_str(&format!(
                "    gtk_range_set_value(GTK_RANGE({target}), {});\n",
                fmt_double(value)
            ));
            continue;
        }
        let v = match def.kind {
            PropKind::Str => format!("\"{}\"", esc_c(value)),
            PropKind::Bool => {
                if value == "true" {
                    "TRUE".to_string()
                } else {
                    "FALSE".to_string()
                }
            }
            PropKind::Int => value.clone(),
            PropKind::Double => fmt_double(value),
            PropKind::Enum => {
                let c = enum_const(name, atoi_c(value));
                if c.is_empty() {
                    value.clone()
                } else {
                    c.to_string()
                }
            }
            PropKind::Color => continue,
        };
        o.push_str(&format!(
            "    g_object_set({target}, \"{name}\", {v}, nullptr);\n"
        ));
    }
    o
}

/// A widget's own colours as a small CSS block on its style context.
fn colour_lines(w: &Widget, target: &str) -> String {
    let bg = w.props.get("background");
    let fg = w.props.get("foreground");
    let bw = w
        .props
        .get("border-width")
        .map(|s| s.as_str())
        .unwrap_or("0");
    let bc = w
        .props
        .get("border-color")
        .map(|s| s.as_str())
        .unwrap_or("");
    let br = w
        .props
        .get("border-radius")
        .map(|s| s.as_str())
        .unwrap_or("0");
    let bwidth: i32 = bw.parse().unwrap_or(0);
    let bradius: i32 = br.parse().unwrap_or(0);
    let has_border = (bwidth > 0 && !bc.is_empty()) || bradius > 0;
    if bg.is_none() && fg.is_none() && !has_border {
        return String::new();
    }
    let mut body = String::new();
    if let Some(bg) = bg {
        body.push_str(&format!("background: {bg}; "));
    }
    if let Some(fg) = fg {
        body.push_str(&format!("color: {fg}; "));
    }
    if bwidth > 0 && !bc.is_empty() {
        body.push_str(&format!("border: {bwidth}px solid {bc}; "));
    }
    if bradius > 0 {
        body.push_str(&format!("border-radius: {bradius}px; "));
    }
    let mut o = String::new();
    o.push_str("    GtkCssProvider* css = gtk_css_provider_new();\n");
    o.push_str(&format!(
        "    gtk_css_provider_load_from_data(css, \"* {{ {body}}}\", -1, nullptr);\n"
    ));
    o.push_str(&format!(
        "    gtk_style_context_add_provider(gtk_widget_get_style_context({target}),\n                                       GTK_STYLE_PROVIDER(css), GTK_STYLE_PROVIDER_PRIORITY_USER);\n"
    ));
    o
}

// ------------------------------------------------------- widget classes

/// `"YYYY-MM-DD"` -> (y, m, d), `None` on garbage (sscanf semantics:
/// `%d-%d-%d` must match in full, trailing junk after the day ignored).
fn scan_int(b: &[u8], i: &mut usize) -> Option<i32> {
    while *i < b.len() && b[*i].is_ascii_whitespace() {
        *i += 1;
    }
    let mut neg = false;
    if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') {
        neg = b[*i] == b'-';
        *i += 1;
    }
    let mut v: i64 = 0;
    let mut nd = 0usize;
    while *i < b.len() && b[*i].is_ascii_digit() {
        v = v.saturating_mul(10).saturating_add((b[*i] - b'0') as i64);
        *i += 1;
        nd += 1;
    }
    if nd == 0 {
        return None;
    }
    Some((if neg { -v } else { v }) as i32)
}

fn parse_ymd_gen(s: &str) -> Option<(i32, i32, i32)> {
    let b = s.as_bytes();
    let mut i = 0usize;
    let y = scan_int(b, &mut i)?;
    if i >= b.len() || b[i] != b'-' {
        return None;
    }
    i += 1;
    let m = scan_int(b, &mut i)?;
    if i >= b.len() || b[i] != b'-' {
        return None;
    }
    i += 1;
    let d = scan_int(b, &mut i)?;
    if y >= 1 && (1..=12).contains(&m) && (1..=31).contains(&d) {
        Some((y, m, d))
    } else {
        None
    }
}

/// Append one notebook page per `"Tab 1|Tab 2"` entry (label body + tab label).
fn emit_notebook_pages(w: &Widget, m: &str) -> String {
    let mut o = String::new();
    for page in split_on('|', w.prop_or("pages", "Tab 1|Tab 2|Tab 3")) {
        o.push_str(&format!(
            "    gtk_notebook_append_page(GTK_NOTEBOOK({m}), gtk_label_new(\"{}\"), gtk_label_new(\"{}\"));\n",
            esc_c(&page),
            esc_c(&page)
        ));
    }
    o
}

/// Append one tool button per `"New|Open|Save"` entry. When the ToolBar's
/// `"clicked"` event is connected, each button is kept in a local and wired
/// to its own on_<item>_clicked handler.
fn emit_toolbar_items(w: &Widget, m: &str) -> String {
    let mut o = String::new();
    let connect = event_connected(w, "clicked");
    for name in split_on('|', w.prop_or("items", "New|Open|Save")) {
        if connect {
            let id = menu_id_part(&name);
            o.push_str(&format!(
                "    GtkToolItem* tb_{id} = gtk_tool_button_new(nullptr, \"{}\");\n    gtk_toolbar_insert(GTK_TOOLBAR({m}), tb_{id}, -1);\n    g_signal_connect(tb_{id}, \"clicked\", G_CALLBACK(&{name}::on_clicked_{id}_cb), this);\n",
                esc_c(&name),
                name = w.name
            ));
        } else {
            o.push_str(&format!(
                "    gtk_toolbar_insert(GTK_TOOLBAR({m}), gtk_tool_button_new(nullptr, \"{}\"), -1);\n",
                esc_c(&name)
            ));
        }
    }
    o
}

/// Append one top-level item per `"File|Edit|Help"` entry. When the MenuBar's
/// `"activate"` event is connected, each item is kept in a local and wired
/// to its own on_<item>_activate handler.
fn emit_menubar_items(w: &Widget, m: &str) -> String {
    let mut o = String::new();
    let connect = event_connected(w, "activate");
    for name in split_on('|', w.prop_or("menus", "File|Edit|Help")) {
        if connect {
            let id = menu_id_part(&name);
            o.push_str(&format!(
                "    GtkWidget* mb_{id} = gtk_menu_item_new_with_label(\"{}\");\n    gtk_menu_shell_append(GTK_MENU_SHELL({m}), mb_{id});\n    g_signal_connect(mb_{id}, \"activate\", G_CALLBACK(&{name}::on_activate_{id}_cb), this);\n",
                esc_c(&name),
                name = w.name
            ));
        } else {
            o.push_str(&format!(
                "    gtk_menu_shell_append(GTK_MENU_SHELL({m}), gtk_menu_item_new_with_label(\"{}\"));\n",
                esc_c(&name)
            ));
        }
    }
    o
}

/// Build a ListView's ListStore + columns from its columns/items props.
/// Columns: `"Name|Value"`. Items: rows separated by `;`, cells by `,`.
fn emit_listview_setup(w: &Widget, m: &str) -> String {
    let mut cols = split_on('|', w.prop_or("columns", "Name|Value"));
    if cols.is_empty() {
        cols.push("Name".to_string());
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    for row in split_on(';', w.prop_or("items", "Row 1,Value 1;Row 2,Value 2")) {
        rows.push(split_on(',', &row));
    }
    let mut o = String::new();
    o.push_str(&format!(
        "    GtkListStore* store = gtk_list_store_new({}",
        cols.len()
    ));
    for _ in &cols {
        o.push_str(", G_TYPE_STRING");
    }
    o.push_str(");\n");
    for row in &rows {
        o.push_str(
            "    {\n        GtkTreeIter iter;\n        gtk_list_store_append(store, &iter);\n",
        );
        for (c, cell) in row.iter().enumerate().take(cols.len()) {
            o.push_str(&format!(
                "        gtk_list_store_set(store, &iter, {c}, \"{}\", -1);\n",
                esc_c(cell)
            ));
        }
        o.push_str("    }\n");
    }
    o.push_str(&format!(
        "    gtk_tree_view_set_model(GTK_TREE_VIEW({m}), GTK_TREE_MODEL(store));\n"
    ));
    for (c, col) in cols.iter().enumerate() {
        o.push_str(&format!(
            "    gtk_tree_view_append_column(GTK_TREE_VIEW({m}), gtk_tree_view_column_new_with_attributes(\"{}\", gtk_cell_renderer_text_new(), \"text\", {c}, nullptr));\n",
            esc_c(col)
        ));
    }
    o.push_str("    g_object_unref(store);\n");
    o
}

/// Build a TreeView's TreeStore from hierarchical `"Root/Child;Other"` items.
fn emit_treeview_setup(w: &Widget, m: &str) -> String {
    let paths = split_on(';', w.prop_or("items", "Root/Child 1;Root/Child 2;Other"));
    let mut o = String::new();
    o.push_str("    GtkTreeStore* store = gtk_tree_store_new(1, G_TYPE_STRING);\n");
    let mut iters: BTreeMap<String, String> = BTreeMap::new(); // path -> "&itN"
    let mut n = 0;
    for path in &paths {
        let parts = split_on('/', path);
        let mut prefix = String::new();
        let mut parent = "nullptr".to_string();
        for part in &parts {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(part);
            if let Some(found) = iters.get(&prefix) {
                parent = found.clone();
                continue;
            }
            let var = format!("it{n}");
            n += 1;
            o.push_str(&format!(
                "    GtkTreeIter {var};\n    gtk_tree_store_append(store, &{var}, {parent});\n    gtk_tree_store_set(store, &{var}, 0, \"{}\", -1);\n",
                esc_c(part)
            ));
            iters.insert(prefix.clone(), format!("&{var}"));
            parent = format!("&{var}");
        }
    }
    o.push_str(&format!(
        "    gtk_tree_view_set_model(GTK_TREE_VIEW({m}), GTK_TREE_MODEL(store));\n    gtk_tree_view_append_column(GTK_TREE_VIEW({m}), gtk_tree_view_column_new_with_attributes(\"Tree\", gtk_cell_renderer_text_new(), \"text\", 0, nullptr));\n    g_object_unref(store);\n"
    ));
    o
}

/// Build a StringGrid's ListStore: N text columns, R rows of `"RrCc"` cells.
fn emit_stringgrid_setup(w: &Widget, m: &str) -> String {
    let mut rows = atoi_c(w.prop_or("rows", "5"));
    let mut cols = atoi_c(w.prop_or("columns", "4"));
    if rows < 1 {
        rows = 1;
    }
    if cols < 1 {
        cols = 1;
    }
    let mut o = String::new();
    o.push_str(&format!(
        "    GtkListStore* store = gtk_list_store_new({cols}"
    ));
    for _ in 0..cols {
        o.push_str(", G_TYPE_STRING");
    }
    o.push_str(");\n");
    o.push_str(&format!(
        "    for (int r = 0; r < {rows}; ++r) {{\n        GtkTreeIter iter;\n        gtk_list_store_append(store, &iter);\n        for (int c = 0; c < {cols}; ++c) {{\n            char cell[32];\n            std::snprintf(cell, sizeof cell, \"R%dC%d\", r + 1, c + 1);\n            gtk_list_store_set(store, &iter, c, cell, -1);\n        }}\n    }}\n"
    ));
    o.push_str(&format!(
        "    gtk_tree_view_set_model(GTK_TREE_VIEW({m}), GTK_TREE_MODEL(store));\n"
    ));
    for c in 0..cols {
        o.push_str(&format!(
            "    gtk_tree_view_append_column(GTK_TREE_VIEW({m}), gtk_tree_view_column_new_with_attributes(\"Col {}\", gtk_cell_renderer_text_new(), \"text\", {c}, nullptr));\n",
            c + 1
        ));
    }
    o.push_str("    g_object_unref(store);\n");
    o
}

/// Draw handlers for the Shape and Plot widgets (member state; the on_draw
/// trampoline is a static member, like the StockChart's chart callbacks).
fn shape_plot_draw_methods(w: &Widget) -> String {
    let mut o = String::new();
    o.push_str(&format!(
        "\ngboolean {name}::on_draw(GtkWidget* w, cairo_t* cr,\n                              gpointer self) {{\n    auto* me = static_cast<{name}*>(self);\n#ifdef LIGHTGUI_EVENT_TRACE\n    std::fprintf(stderr, \"EVENT {name} draw\\n\");\n#endif\n    GtkAllocation a;\n    gtk_widget_get_allocation(w, &a);\n",
        name = w.name
    ));
    if w.widget_type == "Shape" {
        o.push_str(
            "    cairo_set_source_rgba(cr, me->fill_.red, me->fill_.green,\n                          me->fill_.blue, me->fill_.alpha);\n    double x = 6, y = 6, ww = std::max(1.0, a.width - 12.0),\n           hh = std::max(1.0, a.height - 12.0);\n    switch (me->shape_) {\n        case 1:\n            cairo_save(cr);\n            cairo_translate(cr, x + ww / 2, y + hh / 2);\n            cairo_scale(cr, ww / 2, hh / 2);\n            cairo_arc(cr, 0, 0, 1, 0, 2 * G_PI);\n            cairo_restore(cr);\n            cairo_fill(cr);\n            break;\n        case 2:\n            cairo_set_line_width(cr, 3);\n            cairo_move_to(cr, x, y + hh);\n            cairo_line_to(cr, x + ww, y);\n            cairo_stroke(cr);\n            break;\n        case 3:\n            cairo_move_to(cr, x + ww / 2, y);\n            cairo_line_to(cr, x + ww, y + hh);\n            cairo_line_to(cr, x, y + hh);\n            cairo_close_path(cr);\n            cairo_fill(cr);\n            break;\n        default:\n            cairo_rectangle(cr, x, y, ww, hh);\n            cairo_fill(cr);\n            break;\n    }\n",
        );
    } else {
        // Plot
        o.push_str(
            "    cairo_set_source_rgb(cr, 1, 1, 1);\n    cairo_paint(cr);\n    cairo_set_source_rgb(cr, 0.2, 0.2, 0.2);\n    cairo_select_font_face(cr, \"Sans\", CAIRO_FONT_SLANT_NORMAL,\n                           CAIRO_FONT_WEIGHT_BOLD);\n    cairo_set_font_size(cr, 12);\n    cairo_move_to(cr, 8, 16);\n    cairo_show_text(cr, me->title_.c_str());\n    cairo_set_source_rgba(cr, me->line_.red, me->line_.green,\n                          me->line_.blue, me->line_.alpha);\n    cairo_set_line_width(cr, 2);\n    double mid = a.height / 2.0 + 8,\n           amp = std::max(1.0, a.height / 2.0 - 24);\n    for (int px = 0; px < a.width; ++px) {\n        double t = (double)px / std::max(1, a.width) * 4 * G_PI;\n        double y = mid - std::sin(t) * amp;\n        if (px == 0) cairo_move_to(cr, px, y);\n        else cairo_line_to(cr, px, y);\n    }\n    cairo_stroke(cr);\n",
        );
    }
    o.push_str("    return FALSE;\n}\n");
    o
}

// ------------------------------------------------------- widget header/cpp

fn emit_widget_header(w: &Widget) -> String {
    let mut o = String::new();
    o.push_str("// Generated by LightGUI (C++/GTK) — standalone widget class.\n");
    o.push_str("#pragma once\n\n");
    o.push_str("#include <gtk/gtk.h>\n");
    if w.widget_type == "StockChart" {
        o.push_str("#include <string>\n#include <vector>\n#include <memory>\n\n");
        o.push_str("#include \"drawings.h\"\n#include \"indicators.h\"\n");
    }
    if w.widget_type == "Shape" || w.widget_type == "Plot" {
        o.push_str("#include <string>\n");
    }
    o.push_str(&format!("\nclass {name} {{\npublic:\n", name = w.name));
    if w.widget_type == "Toplevel" {
        o.push_str(&format!("    {name}();\n", name = w.name));
    } else {
        o.push_str(&format!(
            "    explicit {name}(GtkWidget* fixed);\n",
            name = w.name
        ));
    }
    o.push_str(&format!(
        "    ~{name}();\n    GtkWidget* widget() const {{ return widget_; }}\n",
        name = w.name
    ));
    if w.widget_type == "StockChart" {
        o.push_str(
            "\n    // One OHLC bar (Massive aggregates format).\n    struct Candle {\n        double open = 0, high = 0, low = 0, close = 0, volume = 0;\n        long long time = 0;  // window_start, ns\n    };\n    bool load_csv(const std::string& path);\n    void set_candles(const std::vector<Candle>& rows);\n    int candle_count() const { return (int)candles_.size(); }\n    // Indicator submodules (indicators.h): attach by name,\n    // e.g. add_indicator(\"SMA(20)\"). They draw on this\n    // chart's canvas; overlays share the price scale, pane\n    // indicators get their own strip below the candles.\n    bool add_indicator(const std::string& spec);\n    void clear_indicators();\n    // Value scale: 0 = price, 1 = percent change from the\n    // first visible bar's close (the axis relabels).\n    void set_scale_mode(int mode);\n    int scale_mode() const { return scale_mode_; }\n    // Comparative series: another ticker's CSV, aligned by\n    // timestamp and rebased onto this chart's first visible\n    // close, drawn as a coloured line (see the legend).\n    bool add_compare(const std::string& path);\n    int compare_count() const { return (int)compares_.size(); }\n    // Annotations (drawings.h): add by spec, e.g.\n    // add_drawing(\"trend 10 655.0 200 672.5 red\"). Anchors\n    // are data coordinates, so drawings survive resizes.\n    bool add_drawing(const std::string& spec);\n    void clear_drawings();\n    int drawing_count() const { return (int)drawings_.size(); }\n    // Mouse drawing tools: 0 none (drag pans), 1 trend, 2 hline,\n    // 3 vline, 4 rect, 5 ellipse, 6 arrow, 7 text, 8 fib,\n    // 9 freehand, 10 measure, 11 erase, 12 select/move.\n    // Keys T H V R L A X F D M E S pick a tool, Esc returns\n    // to pan, Delete removes the selected drawing. The mouse\n    // wheel zooms around the cursor in every mode.\n    void set_draw_tool(int tool);\n    int draw_tool() const { return tool_; }\n    void zoom_at(double factor, double frac);\n    void reset_view();\n    size_t visible_begin() const;\n    size_t visible_count() const;\n",
        );
    }
    o.push_str("\nprivate:\n    GtkWidget* widget_ = nullptr;\n");
    if w.widget_type == "Shape" {
        o.push_str(
            "    int shape_ = 0;\n    GdkRGBA fill_{0.21, 0.51, 0.89, 1.0};\n    static gboolean on_draw(GtkWidget*, cairo_t*, gpointer);\n",
        );
    }
    if w.widget_type == "Plot" {
        o.push_str(
            "    std::string title_;\n    GdkRGBA line_{0.86, 0.0, 0.0, 1.0};\n    static gboolean on_draw(GtkWidget*, cairo_t*, gpointer);\n",
        );
    }
    if w.widget_type == "StockChart" {
        o.push_str(
            "    std::vector<Candle> candles_;\n    std::vector<std::unique_ptr<fdi::Indicator>> indicators_;\n    GdkRGBA up_{0.0, 0.78, 0.0, 1.0};\n    GdkRGBA down_{0.86, 0.0, 0.0, 1.0};\n    int max_candles_ = 120;\n    struct Compare {\n        std::string name;\n        std::vector<Candle> rows;\n        GdkRGBA color{0, 0, 0, 1};\n    };\n    std::vector<Compare> compares_;\n    std::vector<fdw::Drawing> drawings_;\n    std::string ticker_;\n    int scale_mode_ = 0;\n    int tool_ = 0;\n    int selected_ = -1;\n    double view_begin_ = -1, view_count_ = 0;\n    bool panning_ = false;\n    double pan_x_ = 0, pan_begin_ = 0;\n    bool moving_ = false;\n    double last_bar_ = 0, last_price_ = 0;\n    bool sketching_ = false;\n    fdw::Drawing sketch_;\n    struct Layout {\n        double plot_x = 0, plot_y = 0, plot_w = 0;\n        double price_h = 0, pane_h = 0;\n        double axis_w = 56, axis_h = 18, pad = 4;\n        int panes = 0;\n        size_t begin = 0, count = 0;\n        double lo = 0, hi = 1, base = 0;\n    };\n    Layout layout(int width, int height) const;\n    fdw::Map current_map(const Layout& L) const;\n    double compare_close_at(const Compare& c, long long t) const;\n    double compare_base(const Compare& c, size_t begin,\n                        size_t count) const;\n    static gboolean on_draw(GtkWidget*, cairo_t*, gpointer self);\n    static gboolean on_chart_scroll(GtkWidget*, GdkEventScroll*, gpointer self);\n    static gboolean on_chart_press(GtkWidget*, GdkEventButton*, gpointer self);\n    static gboolean on_chart_motion(GtkWidget*, GdkEventMotion*, gpointer self);\n    static gboolean on_chart_release(GtkWidget*, GdkEventButton*, gpointer self);\n    static gboolean on_chart_key(GtkWidget*, GdkEventKey*, gpointer self);\n",
        );
    }
    o.push_str("    void util_error_print(const char* what);\n\n    // Mouse handlers\n");
    stub_decls(&mut o, &K_WIDGET_STUBS);
    event_handler_decls(&mut o, w);
    o.push_str("};\n");
    o
}

fn emit_widget_cpp(w: &Widget) -> String {
    let t = w.widget_type.as_str();
    let m = "widget_";
    let mut o = String::new();
    o.push_str("// Generated by LightGUI (C++/GTK) — standalone widget class.\n");
    o.push_str(&format!("#include \"{}.h\"\n\n", w.name));
    o.push_str("#include <cstdio>\n");
    if t == "StockChart" {
        o.push_str("#include <algorithm>\n#include <cmath>\n#include <cstdlib>\n#include <ctime>\n#include <fstream>\n");
        o.push_str("#include <limits>\n#include <sstream>\n#include <utility>\n#include <gdk/gdkkeysyms.h>\n");
    }
    if t == "Shape" || t == "Plot" {
        o.push_str("#include <algorithm>\n");
    }
    if t == "Plot" {
        o.push_str("#include <cmath>\n");
    }
    o.push('\n');

    if t == "Toplevel" {
        let mut title = w.prop_or("title", "").to_string();
        if title.is_empty() {
            title = w.name.clone();
        }
        let resizable = if w.prop_or("resizable", "true") == "true" {
            "TRUE"
        } else {
            "FALSE"
        };
        o.push_str(&format!(
            "{name}::{name}() {{\n    //region {name}\n    widget_ = gtk_window_new(GTK_WINDOW_TOPLEVEL);\n    if (!widget_) {{\n        util_error_print(\"{name} creation error\");\n        return;\n    }}\n    gtk_widget_set_name(widget_, \"{name}\");\n    gtk_window_set_title(GTK_WINDOW(widget_), \"{title}\");\n    gtk_window_set_default_size(GTK_WINDOW(widget_), {width}, {height});\n    gtk_window_set_resizable(GTK_WINDOW(widget_), {resizable});\n    GtkWidget* inner_fixed = gtk_fixed_new();\n    gtk_container_add(GTK_CONTAINER(widget_), inner_fixed);\n",
            name = w.name,
            title = esc_c(&title),
            width = w.width,
            height = w.height,
            resizable = resizable
        ));
        o.push_str(&colour_lines(w, m));
        o.push_str(&connect_mouse(&w.name, m, &K_WIDGET_STUBS, 4));
        o.push_str(&event_connect_lines(w, m));
        o.push_str("    //endregion\n}\n");
    } else {
        let mut place_target = m.to_string();
        let mut skip: BTreeSet<&str> = BTreeSet::new();
        let label = w.prop_or("label", &w.name).to_string();
        let mut creation: String;
        match t {
            "Button" => {
                creation = format!(
                    "    {m} = gtk_button_new_with_label(\"{}\");\n",
                    esc_c(&label)
                );
                skip = ["label"].into_iter().collect();
            }
            "Label" => {
                creation = format!("    {m} = gtk_label_new(\"{}\");\n", esc_c(&label));
                skip = ["label"].into_iter().collect();
            }
            "Entry" => creation = format!("    {m} = gtk_entry_new();\n"),
            "Checkbutton" => {
                creation = format!(
                    "    {m} = gtk_check_button_new_with_label(\"{}\");\n",
                    esc_c(&label)
                );
                skip = ["label"].into_iter().collect();
            }
            "Radiobutton" => {
                creation = format!(
                    "    {m} = gtk_radio_button_new_with_label(nullptr, \"{}\");\n",
                    esc_c(&label)
                );
                skip = ["label"].into_iter().collect();
            }
            "Frame" => {
                creation = format!("    {m} = gtk_frame_new(\"{}\");\n", esc_c(&label));
                skip = ["label"].into_iter().collect();
            }
            "Combobox" => {
                creation = format!("    {m} = gtk_combo_box_text_new();\n");
                skip = ["active", "items"].into_iter().collect();
            }
            "Menubutton" => {
                creation = format!("    {m} = gtk_menu_button_new();\n");
                skip = ["label"].into_iter().collect();
            }
            "GroupBox" => {
                creation = format!("    {m} = gtk_frame_new(\"{}\");\n", esc_c(&label));
                skip = ["label"].into_iter().collect();
            }
            "Panel" => {
                creation = format!("    {m} = gtk_frame_new(\"{}\");\n", esc_c(&label));
                skip = ["label"].into_iter().collect();
            }
            "Image" => {
                let file = w.prop_or("file", "");
                creation = format!(
                    "    {m} = gtk_image_new_from_icon_name(\"image-missing\", GTK_ICON_SIZE_DIALOG);\n"
                );
                if !file.is_empty() {
                    creation.push_str(&format!(
                        "    if (g_file_test(\"{}\", G_FILE_TEST_EXISTS))\n        gtk_image_set_from_file(GTK_IMAGE({m}), \"{}\");\n",
                        esc_c(file),
                        esc_c(file)
                    ));
                }
                skip = ["file"].into_iter().collect();
            }
            "Notebook" => {
                creation = format!("    {m} = gtk_notebook_new();\n");
                skip = ["pages"].into_iter().collect();
            }
            "StatusBar" => {
                creation = format!("    {m} = gtk_statusbar_new();\n");
                skip = ["text"].into_iter().collect();
            }
            "ToolBar" => {
                creation = format!("    {m} = gtk_toolbar_new();\n");
                skip = ["items"].into_iter().collect();
            }
            "MenuBar" => {
                creation = format!("    {m} = gtk_menu_bar_new();\n");
                skip = ["menus"].into_iter().collect();
            }
            "SpinEdit" => {
                creation = format!(
                    "    {m} = gtk_spin_button_new_with_range({}, {}, {});\n",
                    w.prop_or("minimum", "0"),
                    w.prop_or("maximum", "100"),
                    w.prop_or("step", "1")
                );
                skip = ["minimum", "maximum", "step"].into_iter().collect();
            }
            "TrackBar" => {
                let orient = if w.prop_or("orientation", "0") == "1" {
                    "GTK_ORIENTATION_VERTICAL"
                } else {
                    "GTK_ORIENTATION_HORIZONTAL"
                };
                creation = format!(
                    "    {m} = gtk_scale_new_with_range({orient}, {}, {}, {});\n",
                    w.prop_or("minimum", "0"),
                    w.prop_or("maximum", "100"),
                    w.prop_or("step", "1")
                );
                skip = ["minimum", "maximum", "step"].into_iter().collect();
            }
            "ProgressBar" => creation = format!("    {m} = gtk_progress_bar_new();\n"),
            "ColorBox" => {
                creation = format!("    {m} = gtk_color_button_new();\n");
                skip = ["color"].into_iter().collect();
            }
            "Splitter" => {
                let orient = if w.prop_or("orientation", "0") == "1" {
                    "GTK_ORIENTATION_VERTICAL"
                } else {
                    "GTK_ORIENTATION_HORIZONTAL"
                };
                creation = format!(
                    "    {m} = gtk_paned_new({orient});\n    gtk_paned_pack1(GTK_PANED({m}), gtk_label_new(\"Pane 1\"), TRUE, FALSE);\n    gtk_paned_pack2(GTK_PANED({m}), gtk_label_new(\"Pane 2\"), TRUE, FALSE);\n"
                );
            }
            // NOTE: the C++ generator emits these two creation lines
            // without the leading 4-space indent — reproduced here.
            "Scale" => {
                creation = format!(
                    "{m} = gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, 0, 100, 1);\n"
                );
            }
            "Scrollbar" => {
                creation = format!(
                    "{m} = gtk_scrollbar_new(GTK_ORIENTATION_HORIZONTAL,\n                            gtk_adjustment_new({}, {}, {}, {}, {}, {}));\n",
                    fmt_double(w.prop_or("value", "0")),
                    fmt_double(w.prop_or("lower", "0")),
                    fmt_double(w.prop_or("upper", "100")),
                    fmt_double(w.prop_or("step-increment", "1")),
                    fmt_double(w.prop_or("page-increment", "10")),
                    fmt_double(w.prop_or("page-size", "10")),
                );
                skip = [
                    "value",
                    "lower",
                    "upper",
                    "step-increment",
                    "page-increment",
                    "page-size",
                ]
                .into_iter()
                .collect();
            }
            "Shape" | "Plot" => {
                creation = format!(
                    "    GtkWidget* frame = gtk_frame_new(nullptr);\n    gtk_frame_set_shadow_type(GTK_FRAME(frame), GTK_SHADOW_IN);\n    {m} = gtk_drawing_area_new();\n    gtk_container_add(GTK_CONTAINER(frame), {m});\n"
                );
                place_target = "frame".to_string();
                skip = ["shape", "fill-color", "title", "line-color"]
                    .into_iter()
                    .collect();
            }
            "ScrollBox" => {
                creation = format!(
                    "    GtkWidget* sw = gtk_scrolled_window_new(nullptr, nullptr);\n    gtk_scrolled_window_set_shadow_type(GTK_SCROLLED_WINDOW(sw), GTK_SHADOW_IN);\n    {m} = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);\n    gtk_container_add(GTK_CONTAINER(sw), {m});\n    GtkWidget* scroll_label = gtk_label_new(\"{}\");\n    gtk_container_add(GTK_CONTAINER({m}), scroll_label);\n",
                    esc_c(&label)
                );
                place_target = "sw".to_string();
                skip = ["label"].into_iter().collect();
            }
            "DateTimePicker" => {
                creation = format!(
                    "    GtkWidget* box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);\n    {m} = gtk_calendar_new();\n    gtk_container_add(GTK_CONTAINER(box), {m});\n    GtkWidget* date_entry = gtk_entry_new();\n    gtk_entry_set_text(GTK_ENTRY(date_entry), \"{}\");\n    gtk_container_add(GTK_CONTAINER(box), date_entry);\n",
                    esc_c(w.prop_or("date", ""))
                );
                place_target = "box".to_string();
                skip = ["date"].into_iter().collect();
            }
            "Canvas" | "StockChart" | "Listbox" | "Text" | "Spreadsheet" | "Memo" | "ListView"
            | "TreeView" | "StringGrid" => {
                // Wrapper types: an outer container is placed on the canvas,
                // the member widget lives inside it.
                let outer_decl: String;
                if t == "Canvas" || t == "StockChart" {
                    outer_decl = "    GtkWidget* frame = gtk_frame_new(nullptr);\n    gtk_frame_set_shadow_type(GTK_FRAME(frame), GTK_SHADOW_IN);\n"
                        .to_string();
                    place_target = "frame".to_string();
                } else {
                    outer_decl = "    GtkWidget* sw = gtk_scrolled_window_new(nullptr, nullptr);\n    gtk_scrolled_window_set_shadow_type(GTK_SCROLLED_WINDOW(sw), GTK_SHADOW_IN);\n"
                        .to_string();
                    place_target = "sw".to_string();
                }
                let inner: &str = match t {
                    "Canvas" => "gtk_drawing_area_new()",
                    "StockChart" => {
                        skip = [
                            "data-file",
                            "up-color",
                            "down-color",
                            "max-candles",
                            "indicators",
                            "scale-mode",
                            "compare-files",
                            "drawings",
                        ]
                        .into_iter()
                        .collect();
                        "gtk_drawing_area_new()"
                    }
                    "Listbox" => {
                        skip = ["items"].into_iter().collect();
                        "gtk_list_box_new()"
                    }
                    "Text" => {
                        skip = ["text"].into_iter().collect();
                        "gtk_text_view_new()"
                    }
                    "Spreadsheet" => {
                        skip = ["rows", "columns"].into_iter().collect();
                        "gtk_grid_new()"
                    }
                    "Memo" => {
                        skip = ["text"].into_iter().collect();
                        "gtk_text_view_new()"
                    }
                    "ListView" => {
                        skip = ["columns", "items"].into_iter().collect();
                        "gtk_tree_view_new()"
                    }
                    "TreeView" => {
                        skip = ["items"].into_iter().collect();
                        "gtk_tree_view_new()"
                    }
                    _ => {
                        skip = ["rows", "columns"].into_iter().collect();
                        "gtk_tree_view_new()"
                    }
                };
                creation = format!(
                    "{outer_decl}    {m} = {inner};\n    gtk_container_add(GTK_CONTAINER({place_target}), {m});\n"
                );
            }
            _ => {
                creation = format!("    {m} = gtk_label_new(\"{}\");\n", esc_c(&w.name));
            }
        }

        o.push_str(&format!(
            "{name}::{name}(GtkWidget* fixed) {{\n    //region {name}\n",
            name = w.name
        ));
        o.push_str(&creation);
        o.push_str(&format!(
            "    if (!{m}) {{\n        util_error_print(\"{name} creation error\");\n        return;\n    }}\n    gtk_widget_set_name({m}, \"{name}\");\n",
            name = w.name
        ));

        // Creation-time extras that need the live widget.
        match t {
            "Combobox" => {
                for item in split_on('|', w.prop_or("items", "Item 1|Item 2|Item 3")) {
                    o.push_str(&format!(
                        "    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT({m}), \"{}\");\n",
                        esc_c(&item)
                    ));
                }
                o.push_str(&format!(
                    "    gtk_combo_box_set_active(GTK_COMBO_BOX({m}), {});\n",
                    w.prop_or("active", "0")
                ));
            }
            "Menubutton" => {
                o.push_str(&format!(
                    "    gtk_button_set_label(GTK_BUTTON({m}), \"{}\");\n",
                    esc_c(&label)
                ));
            }
            "Listbox" => {
                for item in split_on('|', w.prop_or("items", "Item 1|Item 2|Item 3")) {
                    o.push_str(&format!(
                        "    gtk_list_box_insert(GTK_LIST_BOX({m}), gtk_label_new(\"{}\"), -1);\n",
                        esc_c(&item)
                    ));
                }
            }
            "Text" => {
                let t = w.prop_or("text", "");
                let t = if t.is_empty() { w.name.as_str() } else { t };
                o.push_str(&format!(
                    "    gtk_text_buffer_set_text(gtk_text_view_get_buffer(GTK_TEXT_VIEW({m})), \"{}\", -1);\n",
                    esc_c(t)
                ));
            }
            "Spreadsheet" => {
                let mut rows = atoi_c(w.prop_or("rows", "5"));
                let mut cols = atoi_c(w.prop_or("columns", "4"));
                if rows < 1 {
                    rows = 1;
                }
                if cols < 1 {
                    cols = 1;
                }
                o.push_str(&format!(
                    "    gtk_grid_set_column_homogeneous(GTK_GRID({m}), TRUE);\n    for (int r = 0; r < {rows}; ++r)\n        for (int c = 0; c < {cols}; ++c) {{\n            GtkWidget* cell = gtk_entry_new();\n            gtk_entry_set_width_chars(GTK_ENTRY(cell), 8);\n            gtk_grid_attach(GTK_GRID({m}), cell, c, r, 1, 1);\n"
                ));
                if event_connected(w, "changed") {
                    o.push_str(&format!(
                        "            g_signal_connect(cell, \"changed\", G_CALLBACK(&{name}::on_cell_changed_cb), this);\n",
                        name = w.name
                    ));
                }
                o.push_str("        }\n");
            }
            "Memo" => {
                o.push_str(&format!(
                    "    gtk_text_buffer_set_text(gtk_text_view_get_buffer(GTK_TEXT_VIEW({m})), \"{}\", -1);\n",
                    esc_c(w.prop_or("text", ""))
                ));
            }
            "Notebook" => o.push_str(&emit_notebook_pages(w, m)),
            "StatusBar" => {
                o.push_str(&format!(
                    "    gtk_statusbar_push(GTK_STATUSBAR({m}), gtk_statusbar_get_context_id(GTK_STATUSBAR({m}), \"design\"), \"{}\");\n",
                    esc_c(w.prop_or("text", ""))
                ));
            }
            "ToolBar" => o.push_str(&emit_toolbar_items(w, m)),
            "MenuBar" => o.push_str(&emit_menubar_items(w, m)),
            "ListView" => o.push_str(&emit_listview_setup(w, m)),
            "TreeView" => o.push_str(&emit_treeview_setup(w, m)),
            "StringGrid" => o.push_str(&emit_stringgrid_setup(w, m)),
            "Shape" => {
                o.push_str(&format!(
                    "    shape_ = {};\n    gdk_rgba_parse(&fill_, \"{}\");\n    g_signal_connect({m}, \"draw\", G_CALLBACK(&{name}::on_draw), this);\n",
                    w.prop_or("shape", "0"),
                    esc_c(w.prop_or("fill-color", "rgb(53,132,228)")),
                    name = w.name
                ));
            }
            "Plot" => {
                o.push_str(&format!(
                    "    title_ = \"{}\";\n    gdk_rgba_parse(&line_, \"{}\");\n    g_signal_connect({m}, \"draw\", G_CALLBACK(&{name}::on_draw), this);\n",
                    esc_c(w.prop_or("title", "")),
                    esc_c(w.prop_or("line-color", "rgb(220,0,0)")),
                    name = w.name
                ));
            }
            "DateTimePicker" => {
                if let Some((y, mo, d)) = parse_ymd_gen(w.prop_or("date", "")) {
                    o.push_str(&format!(
                        "    gtk_calendar_select_month(GTK_CALENDAR({m}), {}, {});\n    gtk_calendar_select_day(GTK_CALENDAR({m}), {});\n",
                        mo - 1,
                        y,
                        d
                    ));
                }
            }
            "ColorBox" => {
                o.push_str(&format!(
                    "    {{\n        GdkRGBA rgba;\n        gdk_rgba_parse(&rgba, \"{}\");\n        gtk_color_chooser_set_rgba(GTK_COLOR_CHOOSER({m}), &rgba);\n    }}\n",
                    esc_c(w.prop_or("color", "rgb(53,132,228)"))
                ));
            }
            "StockChart" => {
                o.push_str(&format!(
                    "    gdk_rgba_parse(&up_, \"{}\");\n    gdk_rgba_parse(&down_, \"{}\");\n    max_candles_ = {};\n    g_signal_connect({m}, \"draw\", G_CALLBACK(&{name}::on_draw), this);\n",
                    esc_c(w.prop_or("up-color", "rgb(0,200,0)")),
                    esc_c(w.prop_or("down-color", "rgb(220,0,0)")),
                    w.prop_or("max-candles", "120"),
                    name = w.name
                ));
                let file = w.prop_or("data-file", "");
                if !file.is_empty() {
                    o.push_str(&format!("    load_csv(\"{}\");\n", esc_c(file)));
                }
                for spec in split_indicator_specs(w.prop_or("indicators", "")) {
                    o.push_str(&format!("    add_indicator(\"{}\");\n", esc_c(&spec)));
                }
                for cf in split_compare_files(w.prop_or("compare-files", "")) {
                    o.push_str(&format!("    add_compare(\"{}\");\n", esc_c(&cf)));
                }
                for ds in split_drawings_specs(w.prop_or("drawings", "")) {
                    o.push_str(&format!("    add_drawing(\"{}\");\n", esc_c(&ds)));
                }
                let scale_mode = atoi_c(w.prop_or("scale-mode", "0"));
                if scale_mode != 0 {
                    o.push_str(&format!("    set_scale_mode({scale_mode});\n"));
                }
                o.push_str(&format!(
                    "    gtk_widget_add_events({m}, GDK_SCROLL_MASK | GDK_BUTTON_PRESS_MASK |\n                            GDK_BUTTON_RELEASE_MASK | GDK_POINTER_MOTION_MASK |\n                            GDK_KEY_PRESS_MASK);\n    gtk_widget_set_can_focus({m}, TRUE);\n    g_signal_connect({m}, \"scroll-event\", G_CALLBACK(&{name}::on_chart_scroll), this);\n    g_signal_connect({m}, \"button-press-event\", G_CALLBACK(&{name}::on_chart_press), this);\n    g_signal_connect({m}, \"motion-notify-event\", G_CALLBACK(&{name}::on_chart_motion), this);\n    g_signal_connect({m}, \"button-release-event\", G_CALLBACK(&{name}::on_chart_release), this);\n    g_signal_connect({m}, \"key-press-event\", G_CALLBACK(&{name}::on_chart_key), this);\n",
                    name = w.name
                ));
            }
            _ => {}
        }

        o.push_str(&format!(
            "    gtk_fixed_put(GTK_FIXED(fixed), {place_target}, {}, {});\n    gtk_widget_set_size_request({place_target}, {}, {});\n",
            w.x, w.y, w.width, w.height
        ));
        o.push_str(&prop_lines(w, m, &skip));
        o.push_str(&colour_lines(w, m));
        o.push_str(&connect_mouse(&w.name, m, &K_WIDGET_STUBS, 4));
        o.push_str(&event_connect_lines(w, m));
        o.push_str("    //endregion\n}\n");
    }

    if w.widget_type == "StockChart" {
        o.push_str(&chart_methods(&w.name));
    }
    if w.widget_type == "Shape" || w.widget_type == "Plot" {
        o.push_str(&shape_plot_draw_methods(w));
    }

    o.push_str(&format!(
        "\n{name}::~{name}() {{}}\n\nvoid {name}::util_error_print(const char* what) {{\n    std::fprintf(stderr, \"%s\\n\", what);\n}}\n",
        name = w.name
    ));
    stub_defs(&mut o, &w.name, &K_WIDGET_STUBS);
    event_handler_defs(&mut o, w);
    o
}

// ------------------------------------------------------- window class

fn emit_window_header(cls: &str, widgets: &[Widget], menus: &[MenuDef]) -> String {
    let mut o = String::new();
    o.push_str("// Generated by LightGUI (C++/GTK) — all code, no .ui file.\n");
    o.push_str("// Every widget is a standalone class; this class instantiates\n");
    o.push_str("// them. Construction mirrors the Python lightgui generator.\n");
    o.push_str("#pragma once\n\n");
    o.push_str("#include <gtk/gtk.h>\n");
    o.push_str("#include <string>\n\n");
    for w in widgets {
        o.push_str(&format!("#include \"{}.h\"\n", w.name));
    }
    if !widgets.is_empty() {
        o.push('\n');
    }
    o.push_str(&format!(
        "class {cls} {{\npublic:\n    {cls}();\n    ~{cls}();\n    void show();\n    GtkWidget* window() const {{ return window_; }}\n\nprivate:\n    GtkWidget* window_ = nullptr;\n    GtkWidget* fixed_ = nullptr;\n"
    ));
    if !menus.is_empty() {
        o.push_str("    GtkWidget* menubar_ = nullptr;\n");
    }
    for w in widgets {
        o.push_str(&format!("    {name}* {name}_ = nullptr;\n", name = w.name));
    }
    for m in menus {
        for item in &m.items {
            if item != "-" {
                o.push_str(&format!(
                    "    GtkWidget* {}_ = nullptr;\n",
                    menu_item_id(m, item)
                ));
            }
        }
    }
    o.push_str("\n    void util_error_print(const char* what);\n");
    o.push_str("\n    // Mouse handlers — Root_001 (the main window)\n");
    stub_decls(&mut o, &K_ROOT_STUBS);
    if !menus.is_empty() {
        o.push_str("\n    // Menu handlers\n");
    }
    for m in menus {
        for item in &m.items {
            if item != "-" {
                o.push_str(&format!(
                    "    static void on_{}_activate(GtkMenuItem*, gpointer self);\n",
                    menu_item_id(m, item)
                ));
            }
        }
    }
    o.push_str("};\n");
    o
}

fn emit_menubar_code(cls: &str, menus: &[MenuDef]) -> String {
    let mut o = String::new();
    o.push_str("\n    //region menu bar\n    menubar_ = gtk_menu_bar_new();\n");
    for m in menus {
        let top = format!("menu_{}", menu_id_part(&m.label));
        o.push_str(&format!(
            "    {{\n        GtkWidget* {top} = gtk_menu_item_new_with_label(\"{}\");\n        GtkWidget* {top}_submenu = gtk_menu_new();\n",
            esc_c(&m.label)
        ));
        for item in &m.items {
            if item == "-" {
                o.push_str(&format!(
                    "        gtk_menu_shell_append(GTK_MENU_SHELL({top}_submenu), gtk_separator_menu_item_new());\n"
                ));
            } else {
                let id = menu_item_id(m, item);
                o.push_str(&format!(
                    "        {id}_ = gtk_menu_item_new_with_label(\"{}\");\n        g_signal_connect({id}_, \"activate\", G_CALLBACK(&{cls}::on_{id}_activate), this);\n        gtk_menu_shell_append(GTK_MENU_SHELL({top}_submenu), {id}_);\n",
                    esc_c(item)
                ));
            }
        }
        o.push_str(&format!(
            "        gtk_menu_item_set_submenu(GTK_MENU_ITEM({top}), {top}_submenu);\n        gtk_menu_shell_append(GTK_MENU_SHELL(menubar_), {top});\n    }}\n"
        ));
    }
    o.push_str("    gtk_box_pack_start(GTK_BOX(vbox), menubar_, FALSE, FALSE, 0);\n");
    o.push_str("    gtk_box_reorder_child(GTK_BOX(vbox), menubar_, 0);\n");
    o.push_str("    //endregion\n");
    o
}

fn emit_window_cpp(cls: &str, p: &Project, widgets: &[Widget], menus: &[MenuDef]) -> String {
    let mut o = String::new();
    o.push_str("// Generated by LightGUI (C++/GTK) — all code, no .ui file.\n");
    o.push_str(&format!("#include \"{cls}.h\"\n\n"));
    o.push_str("#include <cstdio>\n\n");
    o.push_str(&format!(
        "{cls}::{cls}() {{\n    //region root setup\n    window_ = gtk_window_new(GTK_WINDOW_TOPLEVEL);\n    gtk_widget_set_name(window_, \"main_window\");\n    gtk_window_set_title(GTK_WINDOW(window_), \"{title}\");\n    gtk_window_set_default_size(GTK_WINDOW(window_), {w}, {h});\n",
        title = esc_c(&p.title),
        w = p.win_width,
        h = p.win_height
    ));
    if !menus.is_empty() {
        o.push_str("    GtkWidget* vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);\n");
        o.push_str("    gtk_container_add(GTK_CONTAINER(window_), vbox);\n");
    }
    o.push_str("    fixed_ = gtk_fixed_new();\n");
    if !menus.is_empty() {
        o.push_str("    gtk_box_pack_start(GTK_BOX(vbox), fixed_, TRUE, TRUE, 0);\n");
    } else {
        o.push_str("    gtk_container_add(GTK_CONTAINER(window_), fixed_);\n");
    }
    o.push_str(&connect_mouse(cls, "window_", &K_ROOT_STUBS, 4));
    o.push_str("    g_signal_connect(window_, \"destroy\", G_CALLBACK(gtk_main_quit), nullptr);\n");
    o.push_str("    //endregion\n");
    if !menus.is_empty() {
        o.push_str(&emit_menubar_code(cls, menus));
    }
    for w in widgets {
        o.push_str(&format!(
            "\n    //region {name}\n    {name}_ = new {name}(",
            name = w.name
        ));
        if w.widget_type != "Toplevel" {
            o.push_str("fixed_");
        }
        o.push_str(");\n    //endregion\n");
    }
    if !p.background.is_empty() {
        o.push_str("\n    //region colours\n");
        o.push_str("    GtkCssProvider* css = gtk_css_provider_new();\n");
        o.push_str("    gtk_css_provider_load_from_data(css,\n");
        o.push_str(&format!(
            "        \"#main_window {{ background: {}; }}\\n\"\n        , -1, nullptr);\n",
            p.background
        ));
        o.push_str("    gtk_style_context_add_provider_for_screen(\n");
        o.push_str("        gdk_screen_get_default(), GTK_STYLE_PROVIDER(css),\n");
        o.push_str("        GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);\n");
        o.push_str("    //endregion\n");
    }
    o.push_str("}\n\n");
    o.push_str(&format!("{cls}::~{cls}() {{\n"));
    for w in widgets.iter().rev() {
        o.push_str(&format!("    delete {}_;\n", w.name));
    }
    o.push_str("}\n\n");
    o.push_str("void ");
    o.push_str(cls);
    o.push_str("::show() {\n    if (window_) gtk_widget_show_all(window_);\n}\n\n");
    o.push_str(&format!(
        "void {cls}::util_error_print(const char* what) {{\n    std::fprintf(stderr, \"%s\\n\", what);\n}}\n"
    ));
    stub_defs(&mut o, cls, &K_ROOT_STUBS);
    for m in menus {
        for item in &m.items {
            if item != "-" {
                let id = menu_item_id(m, item);
                o.push_str(&format!(
                    "\nvoid {cls}::on_{id}_activate(GtkMenuItem*, gpointer self) {{\n    auto* me = static_cast<{cls}*>(self);\n    (void)me;\n    // Code block here\n}}\n"
                ));
            }
        }
    }
    o
}

fn emit_main(cls: &str) -> String {
    let mut o = String::new();
    o.push_str("// Generated by LightGUI (C++/GTK).\n");
    o.push_str("#include <gtk/gtk.h>\n\n");
    o.push_str(&format!("#include \"{cls}.h\"\n\n"));
    o.push_str("int main(int argc, char** argv) {\n");
    o.push_str("    gtk_init(&argc, &argv);\n");
    o.push_str(&format!("    {cls} win;  // a = my_class()\n"));
    o.push_str("    win.show();\n");
    o.push_str("    gtk_main();  // root.mainloop()\n");
    o.push_str("    return 0;\n");
    o.push_str("}\n");
    o
}

// ---- CMake / Makefile ----

fn emit_cmake_lists(cls: &str, widgets: &[Widget]) -> String {
    let mut sources: Vec<String> = vec!["main.cpp".to_string(), format!("{cls}.cpp")];
    for w in widgets {
        sources.push(format!("{}.cpp", w.name));
    }
    cmake_lists_text(cls, &sources)
}

fn emit_makefile(cls: &str) -> String {
    let mut o = String::new();
    o.push_str("# Generated by LightGUI (C++/GTK). One class per widget:\n");
    o.push_str("# SRCS picks up every .cpp, so hand-added classes build too.\n");
    o.push_str("CXX ?= g++\n");
    o.push_str("CXXFLAGS ?= -O2 -Wall -std=c++17\n");
    o.push_str("SRCS := $(wildcard *.cpp)\n\n");
    o.push_str(&format!("app: $(SRCS) {cls}.h\n"));
    o.push_str("\t$(CXX) $(CXXFLAGS) -o $@ $(SRCS) $$(pkg-config --cflags --libs gtk+-3.0)\n\n");
    o.push_str("clean:\n");
    o.push_str("\trm -f app\n\n");
    o.push_str(".PHONY: clean\n");
    o
}

// ---------------------------------------------------------------- driver

fn write_file(path: &Path, content: &str, r: &mut GenResult) -> bool {
    match std::fs::write(path, content) {
        Ok(()) => {
            r.files.push(path.to_string_lossy().into_owned());
            true
        }
        Err(_) => {
            r.error = format!("cannot write {}", path.display());
            false
        }
    }
}

/// Writes the project into `out_dir` (created if needed).
/// Mirrors `generate_project()` in generator.h.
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
    let menus = parse_menus(&project.menubar);

    if !write_file(
        &out_dir.join(format!("{cls}.h")),
        &emit_window_header(&cls, widgets, &menus),
        &mut r,
    ) {
        return r;
    }
    if !write_file(
        &out_dir.join(format!("{cls}.cpp")),
        &emit_window_cpp(&cls, project, widgets, &menus),
        &mut r,
    ) {
        return r;
    }
    for w in widgets {
        if !write_file(
            &out_dir.join(format!("{}.h", w.name)),
            &emit_widget_header(w),
            &mut r,
        ) {
            return r;
        }
        if !write_file(
            &out_dir.join(format!("{}.cpp", w.name)),
            &emit_widget_cpp(w),
            &mut r,
        ) {
            return r;
        }
    }
    let has_chart = widgets.iter().any(|w| w.widget_type == "StockChart");
    if has_chart
        && !write_file(
            &out_dir.join("indicators.h"),
            include_str!("embedded/indicators.h"),
            &mut r,
        )
    {
        return r;
    }
    if has_chart
        && !write_file(
            &out_dir.join("drawings.h"),
            include_str!("embedded/drawings.h"),
            &mut r,
        )
    {
        return r;
    }
    if !write_file(&out_dir.join("main.cpp"), &emit_main(&cls), &mut r) {
        return r;
    }
    if !write_file(&out_dir.join("Makefile"), &emit_makefile(&cls), &mut r) {
        return r;
    }
    if !write_file(
        &out_dir.join("CMakeLists.txt"),
        &emit_cmake_lists(&cls, widgets),
        &mut r,
    ) {
        return r;
    }
    r.ok = true;
    r
}

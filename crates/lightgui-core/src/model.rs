//! Project model — port of `src/model.h` (lightgui eb0b5fc).
//!
//! The designed window as data: every placed widget has a name, a type,
//! absolute geometry (Tk `.place()` style), and a property map.

use std::collections::BTreeMap;

/// One placed widget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Widget {
    /// e.g. `"Button_001"`.
    pub name: String,
    /// XFrame class name, e.g. `"GtkButton"`. (Legacy GTK palette keys
    /// like `"Button"` are still understood by `class_kind` and by the
    /// generator, but the designer only ever stores class names.)
    pub widget_type: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// GTK properties, as canonical strings. Sorted (`BTreeMap`), like the
    /// C++ `std::map` — property emission order follows key order.
    pub props: BTreeMap<String, String>,
    /// Signals to stub in generated code.
    pub signals: Vec<String>,
}

impl Default for Widget {
    fn default() -> Self {
        Widget {
            name: String::new(),
            widget_type: String::new(),
            x: 0,
            y: 0,
            width: 100,
            height: 30,
            props: BTreeMap::new(),
            signals: Vec::new(),
        }
    }
}

impl Widget {
    pub fn new(name: &str, widget_type: &str, x: i32, y: i32) -> Widget {
        Widget {
            name: name.to_string(),
            widget_type: widget_type.to_string(),
            x,
            y,
            ..Widget::default()
        }
    }

    /// Look a stored property up, with a default when absent
    /// (mirrors the generator's `prop_or`).
    pub fn prop_or<'a>(&'a self, name: &str, dflt: &'a str) -> &'a str {
        self.props.get(name).map(String::as_str).unwrap_or(dflt)
    }
}

/// A designed window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub title: String,
    pub class_name: String,
    pub win_width: i32,
    pub win_height: i32,
    /// Window background colour, `""` = default.
    pub background: String,
    /// Menu bar spec, one menu per line: `"File: New | Open | - | Quit"`
    /// (`"-"` is a separator). Empty = no menu bar.
    pub menubar: String,
    /// Window border style (0 = default, 1 = none, 2 = single, 3 = dialog).
    pub border_style: i32,
    /// Window icon file (model-only: the generator emits it as a NOTE).
    pub icon: String,
    /// Window position (0 = default, 1 = center, 2 = screen center,
    /// 3 = main form center, 4 = designed).
    pub position: i32,
    /// Window state (0 = normal, 1 = minimized, 2 = maximized, 3 = fullscreen).
    pub window_state: i32,
    pub widgets: Vec<Widget>,
}

impl Default for Project {
    fn default() -> Self {
        Project {
            title: "Main Window".to_string(),
            class_name: "MyWindow".to_string(),
            win_width: 800,
            win_height: 600,
            background: String::new(),
            menubar: String::new(),
            border_style: 0,
            icon: String::new(),
            position: 0,
            window_state: 0,
            widgets: Vec::new(),
        }
    }
}

/// One row of the palette: type key, button label in the `.ui`, default
/// size, and whether this phase implements it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeInfo {
    pub key: &'static str,
    /// GtkBuilder id of the palette button.
    pub palette_id: &'static str,
    pub def_width: i32,
    pub def_height: i32,
    pub phase1: bool,
}

/// The 36 palette types, in the C++ `kTypes` order.
pub const KTYPES: &[TypeInfo] = &[
    TypeInfo {
        key: "Button",
        palette_id: "pal_button",
        def_width: 100,
        def_height: 30,
        phase1: true,
    },
    TypeInfo {
        key: "Label",
        palette_id: "pal_label",
        def_width: 100,
        def_height: 24,
        phase1: true,
    },
    TypeInfo {
        key: "Entry",
        palette_id: "pal_entry",
        def_width: 160,
        def_height: 28,
        phase1: true,
    },
    TypeInfo {
        key: "Checkbutton",
        palette_id: "pal_checkbutton",
        def_width: 120,
        def_height: 26,
        phase1: true,
    },
    TypeInfo {
        key: "ToggleButton",
        palette_id: "pal_togglebutton",
        def_width: 110,
        def_height: 30,
        phase1: true,
    },
    TypeInfo {
        key: "Radiobutton",
        palette_id: "pal_radiobutton",
        def_width: 120,
        def_height: 26,
        phase1: true,
    },
    TypeInfo {
        key: "Frame",
        palette_id: "pal_frame",
        def_width: 200,
        def_height: 120,
        phase1: true,
    },
    TypeInfo {
        key: "Combobox",
        palette_id: "pal_combobox",
        def_width: 160,
        def_height: 28,
        phase1: true,
    },
    TypeInfo {
        key: "Listbox",
        palette_id: "pal_listbox",
        def_width: 180,
        def_height: 110,
        phase1: true,
    },
    TypeInfo {
        key: "CheckListBox",
        palette_id: "pal_checklistbox",
        def_width: 180,
        def_height: 110,
        phase1: true,
    },
    TypeInfo {
        key: "Menubutton",
        palette_id: "pal_menubutton",
        def_width: 110,
        def_height: 30,
        phase1: true,
    },
    TypeInfo {
        key: "Canvas",
        palette_id: "pal_canvas",
        def_width: 200,
        def_height: 140,
        phase1: true,
    },
    TypeInfo {
        key: "Scale",
        palette_id: "pal_scale",
        def_width: 160,
        def_height: 28,
        phase1: true,
    },
    TypeInfo {
        key: "Scrollbar",
        palette_id: "pal_scrollbar",
        def_width: 160,
        def_height: 18,
        phase1: true,
    },
    TypeInfo {
        key: "Text",
        palette_id: "pal_text",
        def_width: 220,
        def_height: 120,
        phase1: true,
    },
    TypeInfo {
        key: "Toplevel",
        palette_id: "pal_toplevel",
        def_width: 300,
        def_height: 200,
        phase1: true,
    },
    TypeInfo {
        key: "Spreadsheet",
        palette_id: "pal_spreadsheet",
        def_width: 320,
        def_height: 180,
        phase1: true,
    },
    TypeInfo {
        key: "StockChart",
        palette_id: "pal_stockchart",
        def_width: 320,
        def_height: 200,
        phase1: true,
    },
    TypeInfo {
        key: "Memo",
        palette_id: "pal_memo",
        def_width: 220,
        def_height: 120,
        phase1: true,
    },
    TypeInfo {
        key: "GroupBox",
        palette_id: "pal_groupbox",
        def_width: 200,
        def_height: 120,
        phase1: true,
    },
    TypeInfo {
        key: "Panel",
        palette_id: "pal_panel",
        def_width: 200,
        def_height: 120,
        phase1: true,
    },
    TypeInfo {
        key: "Image",
        palette_id: "pal_image",
        def_width: 160,
        def_height: 120,
        phase1: true,
    },
    TypeInfo {
        key: "Shape",
        palette_id: "pal_shape",
        def_width: 160,
        def_height: 120,
        phase1: true,
    },
    TypeInfo {
        key: "Notebook",
        palette_id: "pal_notebook",
        def_width: 320,
        def_height: 200,
        phase1: true,
    },
    TypeInfo {
        key: "ScrollBox",
        palette_id: "pal_scrollbox",
        def_width: 240,
        def_height: 160,
        phase1: true,
    },
    TypeInfo {
        key: "Splitter",
        palette_id: "pal_splitter",
        def_width: 280,
        def_height: 160,
        phase1: true,
    },
    TypeInfo {
        key: "StatusBar",
        palette_id: "pal_statusbar",
        def_width: 320,
        def_height: 24,
        phase1: true,
    },
    TypeInfo {
        key: "ToolBar",
        palette_id: "pal_toolbar",
        def_width: 320,
        def_height: 36,
        phase1: true,
    },
    TypeInfo {
        key: "MenuBar",
        palette_id: "pal_menubar",
        def_width: 320,
        def_height: 28,
        phase1: true,
    },
    TypeInfo {
        key: "SpinEdit",
        palette_id: "pal_spinedit",
        def_width: 120,
        def_height: 28,
        phase1: true,
    },
    TypeInfo {
        key: "TrackBar",
        palette_id: "pal_trackbar",
        def_width: 160,
        def_height: 28,
        phase1: true,
    },
    TypeInfo {
        key: "ProgressBar",
        palette_id: "pal_progressbar",
        def_width: 200,
        def_height: 24,
        phase1: true,
    },
    TypeInfo {
        key: "DateTimePicker",
        palette_id: "pal_datetimepicker",
        def_width: 240,
        def_height: 200,
        phase1: true,
    },
    TypeInfo {
        key: "ColorBox",
        palette_id: "pal_colorbox",
        def_width: 120,
        def_height: 28,
        phase1: true,
    },
    TypeInfo {
        key: "ListView",
        palette_id: "pal_listview",
        def_width: 240,
        def_height: 140,
        phase1: true,
    },
    TypeInfo {
        key: "TreeView",
        palette_id: "pal_treeview",
        def_width: 240,
        def_height: 140,
        phase1: true,
    },
    TypeInfo {
        key: "StringGrid",
        palette_id: "pal_stringgrid",
        def_width: 280,
        def_height: 160,
        phase1: true,
    },
    TypeInfo {
        key: "Plot",
        palette_id: "pal_plot",
        def_width: 280,
        def_height: 180,
        phase1: true,
    },
];

/// Find a palette type by key, or `None` when unknown.
pub fn find_type(key: &str) -> Option<&'static TypeInfo> {
    KTYPES.iter().find(|t| t.key == key)
}

/// XFrame class name -> designer kind (reverse of the generator's
/// `kXFrameMap`: the C++ generator maps each GTK palette key to its
/// XFrame class; this maps the class back so the property/event tables
/// — still keyed by the palette kind — keep working for XFrame-only
/// designs, whose `widget_type` is the class name, e.g. `"GtkButton"`.
/// Three kinds share one class (`Frame`/`GroupBox`/`Panel` -> `GtkFrame`);
/// the reverse maps to `Frame` (same property table). `TrackBar` also
/// shares `GtkScale` with `Scale`; the reverse maps to `Scale`.
/// Classes with no palette-kind equivalent (`TButton`, `IndRSI`, ...)
/// return `None`: they get the generic XFrame property table.
pub fn class_kind(class: &str) -> Option<&'static str> {
    Some(match class {
        "GtkButton" => "Button",
        "GtkLabel" => "Label",
        "GtkEntry" => "Entry",
        "GtkCheckButton" => "Checkbutton",
        "GtkRadioButton" => "Radiobutton",
        "GtkFrame" => "Frame",
        "GtkComboBoxText" => "Combobox",
        "GtkListBox" => "Listbox",
        "GtkMenuButton" => "Menubutton",
        "GtkDrawingArea" => "Canvas",
        "GtkScale" => "Scale",
        "GtkScrollbar" => "Scrollbar",
        "GtkTextView" => "Text",
        "GtkWindow" => "Toplevel",
        "XSpreadsheet" => "Spreadsheet",
        "StockCandlestickChart" => "StockChart",
        "TMemo" => "Memo",
        "GtkNotebook" => "Notebook",
        "GtkScrolledWindow" => "ScrollBox",
        "GtkPaned" => "Splitter",
        "GtkStatusbar" => "StatusBar",
        "GtkToolbar" => "ToolBar",
        "GtkMenuBar" => "MenuBar",
        "GtkSpinButton" => "SpinEdit",
        "GtkProgressBar" => "ProgressBar",
        "GtkCalendar" => "DateTimePicker",
        "GtkColorButton" => "ColorBox",
        "GtkListView" => "ListView",
        "GtkTreeView" => "TreeView",
        "XGraph" => "Plot",
        "GtkImage" => "Image",
        "GtkToggleButton" => "ToggleButton",
        "TSpeedButton" => "ToggleButton",
        "GtkPasswordEntry" => "Entry",
        "GtkSearchEntry" => "Entry",
        "TCheckListBox" => "CheckListBox",
        "TShape" => "Shape",
        _ => return None,
    })
}

/// A plausible XFrame class name straight from an XFrame-only .fdj:
/// capitalised identifier, e.g. `GtkButton`, `StockLineChart`, `TMemo`,
/// `XGraph` (same rule as the C++ generator's `looks_like_class`).
pub fn looks_like_class(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_count_and_lookup() {
        assert_eq!(KTYPES.len(), 38);
        assert_eq!(find_type("Button").unwrap().def_width, 100);
        assert_eq!(find_type("StockChart").unwrap().def_height, 200);
        assert!(find_type("Nope").is_none());
        assert!(KTYPES.iter().all(|t| t.phase1));
    }

    #[test]
    fn class_kind_spot_checks() {
        assert_eq!(class_kind("GtkButton"), Some("Button"));
        assert_eq!(class_kind("GtkFrame"), Some("Frame"));
        assert_eq!(class_kind("StockCandlestickChart"), Some("StockChart"));
        assert_eq!(class_kind("TMemo"), Some("Memo"));
        assert_eq!(class_kind("XGraph"), Some("Plot"));
        assert_eq!(class_kind("IndRSI"), None);
        assert_eq!(class_kind("TButton"), None);
        assert_eq!(class_kind("Button"), None);
        assert!(looks_like_class("GtkButton"));
        assert!(looks_like_class("IndRSI"));
        // "Button" IS class-like (capitalised identifier); it just has
        // no class_kind mapping because it is a palette key, not a class.
        assert!(looks_like_class("Button"));
        assert!(!looks_like_class("button"));
        assert!(!looks_like_class(""));
        assert!(!looks_like_class("Gtk-Button"));
    }

    #[test]
    fn widget_defaults() {
        let w = Widget::default();
        assert_eq!((w.width, w.height), (100, 30));
        assert!(w.props.is_empty() && w.signals.is_empty());
    }
}

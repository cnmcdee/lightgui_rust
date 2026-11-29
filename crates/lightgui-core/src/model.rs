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
    /// Palette type key, e.g. `"Button"`.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_count_and_lookup() {
        assert_eq!(KTYPES.len(), 36);
        assert_eq!(find_type("Button").unwrap().def_width, 100);
        assert_eq!(find_type("StockChart").unwrap().def_height, 200);
        assert!(find_type("Nope").is_none());
        assert!(KTYPES.iter().all(|t| t.phase1));
    }

    #[test]
    fn widget_defaults() {
        let w = Widget::default();
        assert_eq!((w.width, w.height), (100, 30));
        assert!(w.props.is_empty() && w.signals.is_empty());
    }
}

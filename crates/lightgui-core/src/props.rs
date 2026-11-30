//! Property tables — port of `src/props.h` (lightgui eb0b5fc).
//!
//! Each palette type lists the properties the designer can edit; values
//! are stored in `Widget.props` as canonical strings.

/// Property value kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropKind {
    Str,
    Bool,
    Int,
    Double,
    Color,
    Enum,
}

/// One editable property.
#[derive(Clone, Copy, Debug)]
pub struct PropDef {
    /// GTK property name, or `background`/`foreground`.
    pub name: &'static str,
    pub kind: PropKind,
    /// Default value (canonical string), `""` = none.
    pub def: &'static str,
    /// Spin range for Int/Double (`hi > lo` means a range is carried).
    pub lo: f64,
    pub hi: f64,
    /// Enum: `"Label A|Label B|..."`.
    pub enum_labels: Option<&'static str>,
    /// Enum: value per label.
    pub enum_values: Option<&'static [i32]>,
}

// Enum value tables (GTK 3 constants, written out so this module stays
// independent of the GTK headers).
pub const RELIEF_VALUES: &[i32] = &[0, 1, 2]; // NORMAL, HALF, NONE
pub const SHADOW_VALUES: &[i32] = &[0, 1, 2, 3, 4]; // NONE, IN, OUT, ETCHED_IN, ETCHED_OUT
pub const SEL_MODE_VALUES: &[i32] = &[0, 1, 2, 3]; // NONE, SINGLE, BROWSE, MULTIPLE
pub const ARROW_VALUES: &[i32] = &[0, 1, 2, 3, 4]; // UP, DOWN, LEFT, RIGHT, NONE
pub const WRAP_VALUES: &[i32] = &[0, 1, 2, 3]; // NONE, CHAR, WORD, WORD_CHAR
pub const SCALE_MODE_VALUES: &[i32] = &[0, 1]; // PRICE, PERCENT
pub const ORIENTATION_VALUES: &[i32] = &[0, 1]; // HORIZONTAL, VERTICAL
pub const TOOLBAR_STYLE_VALUES: &[i32] = &[0, 1, 2, 3]; // ICONS, TEXT, BOTH, BOTH_HORIZ
pub const SHAPE_VALUES: &[i32] = &[0, 1, 2, 3]; // RECTANGLE, ELLIPSE, LINE, TRIANGLE
pub const ALIGN_VALUES: &[i32] = &[0, 1, 2, 3, 4, 5]; // NONE, TOP, BOTTOM, LEFT, RIGHT, CLIENT

use PropKind as K;

/// Properties every widget gets.
pub fn common_props() -> &'static [PropDef] {
    &[
        PropDef {
            name: "background",
            kind: K::Color,
            def: "",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "foreground",
            kind: K::Color,
            def: "",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "border-width",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 100.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "border-color",
            kind: K::Color,
            def: "",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "border-radius",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 1000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "tooltip-text",
            kind: K::Str,
            def: "",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "enabled",
            kind: K::Bool,
            def: "true",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "visible",
            kind: K::Bool,
            def: "true",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "font-name",
            kind: K::Str,
            def: "",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "font-size",
            kind: K::Int,
            def: "13",
            lo: 6.0,
            hi: 72.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "font-bold",
            kind: K::Bool,
            def: "false",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "font-italic",
            kind: K::Bool,
            def: "false",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "font-underline",
            kind: K::Bool,
            def: "false",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "font-strikeout",
            kind: K::Bool,
            def: "false",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "hint",
            kind: K::Str,
            def: "",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "show-hint",
            kind: K::Bool,
            def: "false",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "cursor",
            kind: K::Str,
            def: "",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "tab-order",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 100000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "tab-stop",
            kind: K::Bool,
            def: "true",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "min-width",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 100000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "min-height",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 100000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "max-width",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 100000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "max-height",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 100000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "margin-left",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 100000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "margin-top",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 100000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "margin-right",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 100000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "margin-bottom",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 100000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "margin-around",
            kind: K::Int,
            def: "0",
            lo: 0.0,
            hi: 100000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "autosize",
            kind: K::Bool,
            def: "false",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "tag",
            kind: K::Int,
            def: "0",
            lo: -1000000.0,
            hi: 1000000.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "anchor-top",
            kind: K::Bool,
            def: "true",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "anchor-left",
            kind: K::Bool,
            def: "true",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "anchor-right",
            kind: K::Bool,
            def: "false",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "anchor-bottom",
            kind: K::Bool,
            def: "false",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "align",
            kind: K::Enum,
            def: "0",
            lo: 0.0,
            hi: 0.0,
            enum_labels: Some("None|Top|Bottom|Left|Right|Client"),
            enum_values: Some(ALIGN_VALUES),
        },
    ]
}

/// Type-specific properties for an XFrame class with no palette-kind
/// equivalent (`IndRSI`, `TButton`, ...): every XFrame widget takes text
/// (`Widget::set_text` / C++ `set_text`), so the inspector offers it
/// and the generator emits it. Colours/border come from `common_props`.
pub const XFRAME_GENERIC_PROPS: &[PropDef] = &[PropDef {
    name: "text",
    kind: K::Str,
    def: "",
    lo: 0.0,
    hi: 0.0,
    enum_labels: None,
    enum_values: None,
}];

/// The per-type property table. A widget type is either a legacy GTK
/// palette key (`"Button"`) or an XFrame class name (`"GtkButton"`,
/// resolved through its palette kind); an unmapped class name gets the
/// generic XFrame table; anything else (and `Canvas`) has no
/// type-specific properties — common props only.
pub fn props_for(widget_type: &str) -> &'static [PropDef] {
    // XFrame class names resolve through their palette kind first, so
    // `GtkButton` gets the `Button` table.
    if let Some(kind) = crate::model::class_kind(widget_type) {
        if kind != widget_type {
            return props_for(kind);
        }
    }
    match widget_type {
        "Button" => &[
            PropDef {
                name: "label",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "relief",
                kind: K::Enum,
                def: "0",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("Normal|Half|None"),
                enum_values: Some(RELIEF_VALUES),
            },
            PropDef {
                name: "focus-on-click",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Label" => &[
            PropDef {
                name: "label",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "xalign",
                kind: K::Double,
                def: "0.5",
                lo: 0.0,
                hi: 1.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "selectable",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "wrap",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Entry" => &[
            PropDef {
                name: "text",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "placeholder-text",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "max-length",
                kind: K::Int,
                def: "0",
                lo: 0.0,
                hi: 100000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "width-chars",
                kind: K::Int,
                def: "-1",
                lo: -1.0,
                hi: 1000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "editable",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "password",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "show-password",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Checkbutton" => &[
            PropDef {
                name: "label",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "active",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "inconsistent",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Radiobutton" => &[
            PropDef {
                name: "label",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "active",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Frame" => &[
            PropDef {
                name: "label",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "shadow-type",
                kind: K::Enum,
                def: "3",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("None|In|Out|Etched in|Etched out"),
                enum_values: Some(SHADOW_VALUES),
            },
        ],
        "Combobox" => &[
        PropDef {
            name: "items",
            kind: K::Str,
            def: "Item 1|Item 2|Item 3",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "active",
            kind: K::Int,
            def: "0",
            lo: -1.0,
            hi: 1000.0,
            enum_labels: None,
            enum_values: None,
        }],
        "Listbox" => &[
        PropDef {
            name: "items",
            kind: K::Str,
            def: "Item 1|Item 2|Item 3",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        },
        PropDef {
            name: "selection-mode",
            kind: K::Enum,
            def: "1",
            lo: 0.0,
            hi: 0.0,
            enum_labels: Some("None|Single|Browse|Multiple"),
            enum_values: Some(SEL_MODE_VALUES),
        }],
        "Menubutton" => &[
            PropDef {
                name: "label",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "direction",
                kind: K::Enum,
                def: "1",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("Up|Down|Left|Right|None"),
                enum_values: Some(ARROW_VALUES),
            },
        ],
        "Scale" => &[
            PropDef {
                name: "value",
                kind: K::Double,
                def: "0",
                lo: 0.0,
                hi: 100.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "digits",
                kind: K::Int,
                def: "1",
                lo: -1.0,
                hi: 10.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "draw-value",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "inverted",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Scrollbar" => &[
            PropDef {
                name: "value",
                kind: K::Double,
                def: "0",
                lo: 0.0,
                hi: 100.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "inverted",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "lower",
                kind: K::Double,
                def: "0",
                lo: -1000000.0,
                hi: 1000000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "upper",
                kind: K::Double,
                def: "100",
                lo: -1000000.0,
                hi: 1000000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "step-increment",
                kind: K::Double,
                def: "1",
                lo: 0.0,
                hi: 1000000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "page-increment",
                kind: K::Double,
                def: "10",
                lo: 0.0,
                hi: 1000000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "page-size",
                kind: K::Double,
                def: "10",
                lo: 0.0,
                hi: 1000000.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Text" => &[
            PropDef {
                name: "text",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "editable",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "cursor-visible",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "wrap-mode",
                kind: K::Enum,
                def: "0",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("None|Char|Word|Word-char"),
                enum_values: Some(WRAP_VALUES),
            },
        ],
        "Memo" => &[
            PropDef {
                name: "text",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "editable",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "cursor-visible",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "wrap-mode",
                kind: K::Enum,
                def: "0",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("None|Char|Word|Word-char"),
                enum_values: Some(WRAP_VALUES),
            },
        ],
        "GroupBox" => &[
            PropDef {
                name: "label",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "shadow-type",
                kind: K::Enum,
                def: "3",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("None|In|Out|Etched in|Etched out"),
                enum_values: Some(SHADOW_VALUES),
            },
        ],
        "Panel" => &[
            PropDef {
                name: "label",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "shadow-type",
                kind: K::Enum,
                def: "3",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("None|In|Out|Etched in|Etched out"),
                enum_values: Some(SHADOW_VALUES),
            },
        ],
        "Image" => &[
            PropDef {
                name: "file",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "pixel-size",
                kind: K::Int,
                def: "-1",
                lo: -1.0,
                hi: 512.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Shape" => &[
            PropDef {
                name: "shape",
                kind: K::Enum,
                def: "0",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("Rectangle|Ellipse|Line|Triangle"),
                enum_values: Some(SHAPE_VALUES),
            },
            PropDef {
                name: "fill-color",
                kind: K::Color,
                def: "rgb(53,132,228)",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Notebook" => &[
            PropDef {
                name: "pages",
                kind: K::Str,
                def: "Tab 1|Tab 2|Tab 3",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "page",
                kind: K::Int,
                def: "0",
                lo: 0.0,
                hi: 100.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "ScrollBox" => &[PropDef {
            name: "label",
            kind: K::Str,
            def: "",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        }],
        "Splitter" => &[
            PropDef {
                name: "position",
                kind: K::Int,
                def: "100",
                lo: 0.0,
                hi: 10000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "orientation",
                kind: K::Enum,
                def: "0",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("Horizontal|Vertical"),
                enum_values: Some(ORIENTATION_VALUES),
            },
        ],
        "StatusBar" => &[PropDef {
            name: "text",
            kind: K::Str,
            def: "",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        }],
        "ToolBar" => &[
            PropDef {
                name: "items",
                kind: K::Str,
                def: "New|Open|Save",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "toolbar-style",
                kind: K::Enum,
                def: "2",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("Icons|Text|Both|Both horizontal"),
                enum_values: Some(TOOLBAR_STYLE_VALUES),
            },
        ],
        "MenuBar" => &[PropDef {
            name: "menus",
            kind: K::Str,
            def: "File|Edit|Help",
            lo: 0.0,
            hi: 0.0,
            enum_labels: None,
            enum_values: None,
        }],
        "SpinEdit" => &[
            PropDef {
                name: "minimum",
                kind: K::Int,
                def: "0",
                lo: -1000000.0,
                hi: 1000000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "maximum",
                kind: K::Int,
                def: "100",
                lo: -1000000.0,
                hi: 1000000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "step",
                kind: K::Int,
                def: "1",
                lo: 1.0,
                hi: 1000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "value",
                kind: K::Double,
                def: "0",
                lo: -1000000.0,
                hi: 1000000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "digits",
                kind: K::Int,
                def: "0",
                lo: 0.0,
                hi: 10.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "numeric",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "wrap",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "TrackBar" => &[
            PropDef {
                name: "minimum",
                kind: K::Int,
                def: "0",
                lo: -1000000.0,
                hi: 1000000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "maximum",
                kind: K::Int,
                def: "100",
                lo: -1000000.0,
                hi: 1000000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "step",
                kind: K::Int,
                def: "1",
                lo: 1.0,
                hi: 1000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "value",
                kind: K::Double,
                def: "0",
                lo: 0.0,
                hi: 100.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "digits",
                kind: K::Int,
                def: "1",
                lo: 0.0,
                hi: 10.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "draw-value",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "inverted",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "orientation",
                kind: K::Enum,
                def: "0",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("Horizontal|Vertical"),
                enum_values: Some(ORIENTATION_VALUES),
            },
        ],
        "ProgressBar" => &[
            PropDef {
                name: "fraction",
                kind: K::Double,
                def: "0",
                lo: 0.0,
                hi: 1.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "show-text",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "text",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "DateTimePicker" => &[
            PropDef {
                name: "date",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "show-heading",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "show-day-names",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "ColorBox" => &[
            PropDef {
                name: "color",
                kind: K::Color,
                def: "rgb(53,132,228)",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "use-alpha",
                kind: K::Bool,
                def: "false",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "title",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "ListView" => &[
            PropDef {
                name: "columns",
                kind: K::Str,
                def: "Name|Value",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "items",
                kind: K::Str,
                def: "Row 1,Value 1;Row 2,Value 2",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "headers-visible",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "TreeView" => &[
            PropDef {
                name: "items",
                kind: K::Str,
                def: "Root/Child 1;Root/Child 2;Other",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "headers-visible",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "StringGrid" => &[
            PropDef {
                name: "rows",
                kind: K::Int,
                def: "5",
                lo: 1.0,
                hi: 50.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "columns",
                kind: K::Int,
                def: "4",
                lo: 1.0,
                hi: 26.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "headers-visible",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Plot" => &[
            PropDef {
                name: "title",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "line-color",
                kind: K::Color,
                def: "rgb(220,0,0)",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Toplevel" => &[
            PropDef {
                name: "title",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "resizable",
                kind: K::Bool,
                def: "true",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "Spreadsheet" => &[
            PropDef {
                name: "rows",
                kind: K::Int,
                def: "5",
                lo: 1.0,
                hi: 50.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "columns",
                kind: K::Int,
                def: "4",
                lo: 1.0,
                hi: 26.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        "StockChart" => &[
            PropDef {
                name: "data-file",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "up-color",
                kind: K::Color,
                def: "rgb(0,200,0)",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "down-color",
                kind: K::Color,
                def: "rgb(220,0,0)",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "max-candles",
                kind: K::Int,
                def: "120",
                lo: 1.0,
                hi: 5000.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "indicators",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "scale-mode",
                kind: K::Enum,
                def: "0",
                lo: 0.0,
                hi: 0.0,
                enum_labels: Some("Price|Percent"),
                enum_values: Some(SCALE_MODE_VALUES),
            },
            PropDef {
                name: "compare-files",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
            PropDef {
                name: "drawings",
                kind: K::Str,
                def: "",
                lo: 0.0,
                hi: 0.0,
                enum_labels: None,
                enum_values: None,
            },
        ],
        // Canvas is an explicitly empty table (a plain drawing area);
        // it must not pick up the generic class table below.
        "Canvas" => &[],
        _ => {
            if crate::model::looks_like_class(widget_type) {
                XFRAME_GENERIC_PROPS
            } else {
                &[]
            }
        }
    }
}

/// Find a property definition for a widget type (type table, then common).
pub fn find_prop(widget_type: &str, name: &str) -> Option<&'static PropDef> {
    props_for(widget_type)
        .iter()
        .find(|d| d.name == name)
        .or_else(|| common_props().iter().find(|d| d.name == name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::KTYPES;

    #[test]
    fn every_type_has_a_table_entry() {
        // Every palette type is listed exactly once in props_for (possibly
        // empty for Canvas); unknown types return the empty table.
        for t in KTYPES {
            let _ = props_for(t.key);
        }
        assert!(props_for("Canvas").is_empty());
        assert!(props_for("nope").is_empty());
    }

    #[test]
    fn xframe_class_names_resolve() {
        assert_eq!(props_for("GtkButton").len(), props_for("Button").len());
        assert!(find_prop("GtkLabel", "xalign").is_some());
        assert!(find_prop("GtkComboBoxText", "items").is_some());
        assert!(find_prop("StockCandlestickChart", "data-file").is_some());
        // Unmapped class: generic text prop only.
        assert_eq!(props_for("IndRSI").len(), 1);
        assert_eq!(props_for("IndRSI")[0].name, "text");
        assert!(find_prop("IndRSI", "text").is_some());
        assert!(find_prop("IndRSI", "label").is_none());
        assert!(props_for("nope").is_empty());
    }

    #[test]
    fn spot_tables() {
        assert_eq!(props_for("Button").len(), 3);
        assert_eq!(props_for("SpinEdit").len(), 7);
        assert_eq!(props_for("StockChart").len(), 8);
        let xalign = find_prop("Label", "xalign").unwrap();
        assert_eq!(xalign.kind, PropKind::Double);
        assert_eq!((xalign.lo, xalign.hi), (0.0, 1.0));
        // Common props resolve through find_prop for every type.
        assert_eq!(
            find_prop("Button", "tooltip-text").unwrap().kind,
            PropKind::Str
        );
        assert!(find_prop("Button", "nope").is_none());
    }
}

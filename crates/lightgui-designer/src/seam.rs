//! Layout → LightGUI seam — port of `widgets/tools/layout_to_lightgui.py`
//! (lightgui eb0b5fc).
//!
//! The XFrame layout window saves placed widgets as one line each:
//! `<XFrameName> <x> <y> <width> <height>`. This converter maps each
//! XFrame widget to the closest LightGUI (GTK) designer type and builds
//! a `.fdj` project the designer opens with File → Open. It is
//! geometry + type mapping only: dialogs, choosers, menus and other
//! XFrame-only widgets have no GTK counterpart and are reported, never
//! silently forced into a wrong type. The `approx` flag marks
//! nearest-match mappings (not the same widget, but the nearest GTK
//! equivalent).
//!
//! Exit-code contract of the Python original, preserved here as the
//! `ConvertResult` shape: a result with zero mapped widgets is the
//! "nothing mapped" case (Python exit 2).

use lightgui_core::model::{Project, Widget};
use std::collections::BTreeMap;

/// One parsed layout line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutEntry {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Designer type -> XFrame names. Names marked `approx` below are
/// closest-match mappings, not the same widget. Transcribed from
/// `layout_to_lightgui.py` GROUPS/APPROX (lightgui eb0b5fc).
pub const GROUPS: &[(&str, &[&str])] = &[
    (
        "Button",
        &["GtkButton", "TButton", "TBitBtn", "TSpeedButton"],
    ),
    (
        "Label",
        &[
            "GtkLabel",
            "GtkAccelLabel",
            "GtkInscription",
            "TLabel",
            "TStaticText",
            "GtkEditableLabel",
        ],
    ),
    (
        "Entry",
        &[
            "GtkEntry",
            "GtkPasswordEntry",
            "GtkSearchEntry",
            "TEdit",
            "TMaskEdit",
            "TLabeledEdit",
            "TEditButton",
            "TFileNameEdit",
            "TDirectoryEdit",
            "GtkEntryCompletion",
        ],
    ),
    (
        "Checkbutton",
        &[
            "GtkCheckButton",
            "GtkCheckMenuItem",
            "GtkToggleButton",
            "TCheckBox",
            "TToggleBox",
            "GtkSwitch",
            "GtkToggleToolButton",
        ],
    ),
    ("Radiobutton", &["GtkRadioButton", "TRadioButton"]),
    ("Frame", &["GtkFrame", "GtkAspectFrame", "TFrame"]),
    (
        "GroupBox",
        &["TGroupBox", "GtkExpander", "TCheckGroup", "TRadioGroup"],
    ),
    (
        "Panel",
        &[
            "TPanel",
            "GtkBox",
            "GtkCenterBox",
            "GtkButtonBox",
            "GtkFlowBox",
            "GtkGrid",
            "TFlowPanel",
            "GtkFixed",
            "GtkLayout",
            "GtkOverlay",
            "GtkViewport",
            "GtkEventBox",
        ],
    ),
    (
        "Combobox",
        &[
            "GtkComboBox",
            "GtkComboBoxText",
            "GtkDropDown",
            "TComboBox",
            "TComboBoxEx",
            "TCheckComboBox",
            "TFilterComboBox",
        ],
    ),
    (
        "Listbox",
        &["GtkListBox", "TListBox", "TCheckListBox", "TFileListBox"],
    ),
    (
        "ListView",
        &[
            "GtkListView",
            "TListView",
            "GtkColumnView",
            "GtkIconView",
            "GtkGridView",
            "TShellListView",
            "TColorListBox",
        ],
    ),
    ("TreeView", &["GtkTreeView", "TTreeView", "TShellTreeView"]),
    (
        "Menubutton",
        &["GtkMenuButton", "GtkModelButton", "GtkLinkButton"],
    ),
    ("MenuBar", &["GtkMenuBar", "TMainMenu"]),
    (
        "ToolBar",
        &[
            "GtkToolbar",
            "TToolBar",
            "TControlBar",
            "TCoolBar",
            "GtkHeaderBar",
            "GtkActionBar",
        ],
    ),
    ("Canvas", &["GtkDrawingArea", "TPaintBox", "GtkGLArea"]),
    ("Scale", &["GtkScale", "GtkScaleButton"]),
    ("TrackBar", &["TTrackBar"]),
    (
        "SpinEdit",
        &[
            "GtkSpinButton",
            "TSpinEdit",
            "TFloatSpinEdit",
            "TCalcEdit",
            "TUpDown",
        ],
    ),
    ("Scrollbar", &["GtkScrollbar", "TScrollBar"]),
    ("Memo", &["GtkTextView", "TMemo"]),
    (
        "Notebook",
        &[
            "GtkNotebook",
            "TNotebook",
            "TPageControl",
            "GtkStack",
            "GtkStackSwitcher",
            "TTabControl",
        ],
    ),
    ("ScrollBox", &["GtkScrolledWindow", "TScrollBox"]),
    ("Splitter", &["GtkPaned", "TPairSplitter", "TSplitter"]),
    ("StatusBar", &["GtkStatusbar", "TStatusBar"]),
    (
        "ProgressBar",
        &[
            "GtkProgressBar",
            "GtkLevelBar",
            "TProgressBar",
            "GtkSpinner",
        ],
    ),
    (
        "DateTimePicker",
        &[
            "GtkCalendar",
            "TCalendar",
            "TDateEdit",
            "TDateTimePicker",
            "TTimeEdit",
        ],
    ),
    ("ColorBox", &["GtkColorButton", "TColorBox", "TColorButton"]),
    ("Image", &["GtkImage", "GtkPicture", "TImage", "TImageList"]),
    (
        "StringGrid",
        &["TStringGrid", "TDrawGrid", "TValueListEditor"],
    ),
    ("Spreadsheet", &["XSpreadsheet"]),
    ("Plot", &["XGraph"]),
    ("Toplevel", &["GtkWindow", "GtkApplicationWindow", "TForm"]),
    ("Shape", &["TShape", "TBevel", "TArrow", "GtkSeparator"]),
];

/// Names whose mapping is a nearest-match approximation, not the same
/// widget. Transcribed from `layout_to_lightgui.py` APPROX.
pub const APPROX: &[&str] = &[
    "GtkEditableLabel",
    "GtkEntryCompletion",
    "GtkSwitch",
    "GtkToggleToolButton",
    "GtkExpander",
    "TCheckGroup",
    "TRadioGroup",
    "GtkOverlay",
    "GtkViewport",
    "GtkEventBox",
    "TColorListBox",
    "GtkLinkButton",
    "GtkHeaderBar",
    "GtkActionBar",
    "GtkGLArea",
    "GtkScaleButton",
    "TCalcEdit",
    "TUpDown",
    "GtkStack",
    "GtkStackSwitcher",
    "TTabControl",
    "GtkSpinner",
    "GtkCalendar",
    "TCalendar",
    "TDateEdit",
    "TTimeEdit",
    "TImageList",
    "TDrawGrid",
    "TValueListEditor",
    "GtkWindow",
    "GtkApplicationWindow",
    "TForm",
    "TBevel",
    "TArrow",
    "GtkSeparator",
];

/// Map an XFrame widget name to `(designer type, approximate?)`.
pub fn mapping(name: &str) -> Option<(&'static str, bool)> {
    for (dtype, names) in GROUPS {
        if names.contains(&name) {
            return Some((*dtype, APPROX.contains(&name)));
        }
    }
    None
}

/// Number of XFrame names the mapping covers.
pub fn mapping_len() -> usize {
    GROUPS.iter().map(|(_, names)| names.len()).sum()
}

/// Parse layout text. Returns `(entries, errors)`; blank lines and `#`
/// comments are skipped, malformed lines warn (are reported) but do not
/// abort the parse — same contract as the Python original.
pub fn parse_layout(text: &str) -> (Vec<LayoutEntry>, Vec<String>) {
    let mut entries = Vec::new();
    let mut errors = Vec::new();
    for (lineno, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 5 {
            errors.push(format!(
                "line {}: expected 5 fields, got {}: {line:?}",
                lineno + 1,
                parts.len()
            ));
            continue;
        }
        let nums: Option<Vec<i32>> = parts[1..5].iter().map(|p| p.parse().ok()).collect();
        let Some(nums) = nums else {
            errors.push(format!(
                "line {}: non-integer geometry: {line:?}",
                lineno + 1
            ));
            continue;
        };
        entries.push(LayoutEntry {
            name: parts[0].to_string(),
            x: nums[0],
            y: nums[1],
            w: nums[2].max(1),
            h: nums[3].max(1),
        });
    }
    (entries, errors)
}

/// Result of converting a parsed layout into a designer project.
#[derive(Clone, Debug)]
pub struct ConvertResult {
    pub project: Project,
    /// XFrame names that mapped, in layout order.
    pub mapped: Vec<String>,
    /// XFrame names with no designer equivalent (skipped, not forced).
    pub unmapped: Vec<String>,
    /// `(xframe name, designer type)` approximate mappings used.
    pub approx: Vec<(String, String)>,
}

/// Convert parsed layout entries into a `.fdj` project. Window size
/// grows to fit the placed widgets (min 800x600), as in the Python
/// original. The `label` property keeps the XFrame origin visible in
/// the designer and in generated code.
pub fn convert(entries: &[LayoutEntry], class_name: &str, title: &str) -> ConvertResult {
    let mut counters: BTreeMap<&str, usize> = BTreeMap::new();
    let mut widgets: Vec<Widget> = Vec::new();
    let mut mapped = Vec::new();
    let mut unmapped = Vec::new();
    let mut approx = Vec::new();
    let (mut max_right, mut max_bottom) = (0i32, 0i32);
    for e in entries {
        let Some((dtype, is_approx)) = mapping(&e.name) else {
            unmapped.push(e.name.clone());
            continue;
        };
        let n = counters.entry(dtype).or_insert(0);
        *n += 1;
        let mut props = BTreeMap::new();
        props.insert("label".to_string(), e.name.clone());
        widgets.push(Widget {
            name: format!("{dtype}_{n:03}"),
            widget_type: dtype.to_string(),
            x: e.x,
            y: e.y,
            width: e.w,
            height: e.h,
            props,
            signals: Vec::new(),
        });
        mapped.push(e.name.clone());
        if is_approx {
            approx.push((e.name.clone(), dtype.to_string()));
        }
        max_right = max_right.max(e.x + e.w);
        max_bottom = max_bottom.max(e.y + e.h);
    }
    ConvertResult {
        project: Project {
            title: title.to_string(),
            class_name: class_name.to_string(),
            win_width: 800.max(max_right + 20),
            win_height: 600.max(max_bottom + 20),
            background: String::new(),
            menubar: String::new(),
            widgets,
        },
        mapped,
        unmapped,
        approx,
    }
}

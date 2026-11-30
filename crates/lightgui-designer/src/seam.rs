//! Layout → LightGUI seam — the XFrame-only successor of the port of
//! `widgets/tools/layout_to_lightgui.py` (lightgui eb0b5fc).
//!
//! The XFrame layout window saves placed widgets as one line each:
//! `<XFrameName> <x> <y> <width> <height>`. This converter builds a
//! `.fdj` project the designer opens with File → Open. It is geometry
//! and identity mapping only: the layout entry name IS the `.fdj` widget
//! type (the XFrame class name), so every name in the 547-widget
//! registry maps to itself. Names outside the registry have no
//! designer equivalent and are reported in `unmapped`, never silently
//! forced into a wrong type. `approx` is always empty — there are no
//! nearest-match mappings any more (the old GTK table is deleted).
//!
//! Exit-code contract of the Python original, preserved here as the
//! `ConvertResult` shape: a result with zero mapped widgets is the
//! "nothing mapped" case (Python exit 2).

use crate::palette::registry_names;
use lightgui_core::model::{Project, Widget};
use std::collections::{BTreeMap, HashSet};

/// One parsed layout line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutEntry {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Number of XFrame names the seam maps: every name in the registry,
/// 547. Direct identity mapping — no table.
pub fn mapping_len() -> usize {
    registry_names().len()
}

/// Parse layout text. Returns `(entries, errors)`; blank lines and `#`
/// comments are skipped, malformed lines warn (are reported) but do not
/// abort the parse — same contract as the Python original.
pub fn parse_layout(text: &str) -> (Vec<LayoutEntry>, Vec<String>) {
    let mut entries = Vec::new();
    let mut errors = Vec::new();
    for (lineno, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("#") {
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
    /// Names outside the registry (skipped, not forced).
    pub unmapped: Vec<String>,
    /// `(xframe name, designer type)` approximate mappings used.
    /// Always empty now — identity mapping has no approximations.
    pub approx: Vec<(String, String)>,
}

/// Convert parsed layout entries into a `.fdj` project. Window size
/// grows to fit the placed widgets (min 800x600), as in the Python
/// original. The `label` property keeps the XFrame origin visible in
/// the designer and in generated code.
pub fn convert(entries: &[LayoutEntry], class_name: &str, title: &str) -> ConvertResult {
    let registry: HashSet<String> = registry_names().into_iter().collect();
    let mut counters: BTreeMap<String, usize> = BTreeMap::new();
    let mut widgets: Vec<Widget> = Vec::new();
    let mut mapped = Vec::new();
    let mut unmapped = Vec::new();
    let (mut max_right, mut max_bottom) = (0i32, 0i32);
    for e in entries {
        if !registry.contains(&e.name) {
            unmapped.push(e.name.clone());
            continue;
        }
        let n = counters.entry(e.name.clone()).or_insert(0);
        *n += 1;
        let mut props = BTreeMap::new();
        props.insert("label".to_string(), e.name.clone());
        widgets.push(Widget {
            name: format!("{}_{n:03}", e.name),
            widget_type: e.name.clone(),
            x: e.x,
            y: e.y,
            width: e.w,
            height: e.h,
            props,
            signals: Vec::new(),
        });
        mapped.push(e.name.clone());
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
            border_style: 0,
            icon: String::new(),
            position: 0,
            window_state: 0,
            widgets,
        },
        mapped,
        unmapped,
        approx: Vec::new(),
    }
}

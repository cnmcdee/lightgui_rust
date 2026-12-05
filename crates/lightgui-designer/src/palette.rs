//! XFrame-only palette data — read from the workspace `data/`
//! extracts (generated from lightgui eb0b5fc; do not edit by hand).
//!
//! * `data/palette.json`: the frozen extract still carries the old
//!   36 LightGUI types alongside the 562 XFrame widgets in 11
//!   sections; the designer reads the XFrame part only — the GTK
//!   palette is gone (see `palette_counts`).
//! * `data/registry.json`: the 562 XFrame widgets with family, section,
//!   default size and header path.

/// The embedded palette extract (verbatim from `data/palette.json`).
pub const PALETTE_JSON: &str = include_str!("../../../data/palette.json");

/// The embedded registry extract (verbatim from `data/registry.json`).
pub const REGISTRY_JSON: &str = include_str!("../../../data/registry.json");

/// One XFrame palette entry: name, section, index into the registry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XFrameEntry {
    pub name: String,
    pub section: String,
    pub registry_index: i32,
}

/// One palette section header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteSection {
    pub name: String,
    pub count: usize,
}

fn parse_palette() -> serde_json::Value {
    serde_json::from_str(PALETTE_JSON).expect("embedded data/palette.json must parse")
}

fn parse_registry() -> serde_json::Value {
    serde_json::from_str(REGISTRY_JSON).expect("embedded data/registry.json must parse")
}

/// (lightgui_count, xframe_count, total) as the designer sees the
/// palette: XFrame-only, so the LightGUI count is always 0 and the
/// total is the XFrame count (562). The extract still carries the old
/// 36 LightGUI entries, but nothing in the designer reads them.
pub fn palette_counts() -> (usize, usize, usize) {
    let xf = xframe_entries().len();
    (0, xf, xf)
}

/// The 11 palette sections, in order, with their entry counts.
pub fn palette_sections() -> Vec<PaletteSection> {
    let v = parse_palette();
    v["sections"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|s| PaletteSection {
                    name: s["name"].as_str().unwrap_or("").to_string(),
                    count: s["count"].as_u64().unwrap_or(0) as usize,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// All 562 XFrame palette entries, in palette order.
pub fn xframe_entries() -> Vec<XFrameEntry> {
    let v = parse_palette();
    v["xframe"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|e| XFrameEntry {
                    name: e["name"].as_str().unwrap_or("").to_string(),
                    section: e["section"].as_str().unwrap_or("").to_string(),
                    registry_index: e["registry_index"].as_i64().unwrap_or(-1) as i32,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// All 562 registry widget names, in registry order.
pub fn registry_names() -> Vec<String> {
    let v = parse_registry();
    v["widgets"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|w| w["name"].as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Family counts from the registry (`Gtk` 102 / `T` 90 / `Ind` 250 /
/// `Stock` 37 / `Inst` 66 / `X` 2).
pub fn registry_families() -> Vec<(String, usize)> {
    let v = parse_registry();
    v["families"]
        .as_object()
        .map(|obj| {
            obj.iter()
                .map(|(k, n)| (k.clone(), n.as_u64().unwrap_or(0) as usize))
                .collect()
        })
        .unwrap_or_default()
}

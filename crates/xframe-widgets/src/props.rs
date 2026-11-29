//! Property kinds, values and tables — port of `src/props.h` /
//! `src/model.h` as extracted in `data/props.json` (6 kinds, 9 enum
//! tables, 3 common props, 35 types with prop tables). The generated
//! tables live in [`props_gen`]; this module is the hand-written API
//! over them.

/// A property's kind (data/props.json `prop_kinds`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropKind {
    Str,
    Bool,
    Int,
    Double,
    Color,
    Enum,
}

impl PropKind {
    pub fn name(&self) -> &'static str {
        match self {
            PropKind::Str => "Str",
            PropKind::Bool => "Bool",
            PropKind::Int => "Int",
            PropKind::Double => "Double",
            PropKind::Color => "Color",
            PropKind::Enum => "Enum",
        }
    }
}

/// One property definition (a row of a type's prop table).
#[derive(Debug, Clone, Copy)]
pub struct PropDef {
    pub name: &'static str,
    pub kind: PropKind,
    /// Default value, as written in the JSON ("" when none).
    pub default: &'static str,
    /// Numeric range, when the JSON gives `lo` / `hi`.
    pub lo: Option<f64>,
    pub hi: Option<f64>,
    /// Enum value table name (`kReliefValues`, ...), for Enum props.
    pub enum_table: Option<&'static str>,
    /// Enum labels, when the JSON gives them.
    pub enum_labels: Option<&'static [&'static str]>,
    /// Enum values, when the JSON gives them.
    pub enum_values: Option<&'static [i32]>,
}

impl PropDef {
    pub const fn new(name: &'static str, kind: PropKind, default: &'static str) -> PropDef {
        PropDef {
            name,
            kind,
            default,
            lo: None,
            hi: None,
            enum_table: None,
            enum_labels: None,
            enum_values: None,
        }
    }

    /// The enum value for a label, if this is an Enum prop with labels.
    pub fn enum_value(&self, label: &str) -> Option<i32> {
        let labels = self.enum_labels?;
        let values = self.enum_values?;
        labels
            .iter()
            .position(|l| *l == label)
            .and_then(|i| values.get(i).copied())
    }
}

/// A property value.
#[derive(Debug, Clone, PartialEq)]
pub enum PropValue {
    Str(String),
    Bool(bool),
    Int(i64),
    Double(f64),
    /// An `0xRRGGBB` colour.
    Color(u32),
    /// An enum value (integer).
    Enum(i32),
}

impl PropValue {
    /// Parse a value from its JSON default string, by kind.
    pub fn from_default(kind: PropKind, default: &str) -> PropValue {
        match kind {
            PropKind::Str => PropValue::Str(default.to_string()),
            PropKind::Bool => PropValue::Bool(default == "true"),
            PropKind::Int => PropValue::Int(default.parse().unwrap_or(0)),
            PropKind::Double => PropValue::Double(default.parse().unwrap_or(0.0)),
            PropKind::Color => PropValue::Color(
                u32::from_str_radix(default.trim_start_matches('#'), 16).unwrap_or(0),
            ),
            PropKind::Enum => PropValue::Enum(default.parse().unwrap_or(0)),
        }
    }
}

/// The 9 enum value tables: (table name, values, labels).
pub fn enum_tables() -> &'static [(&'static str, &'static [i32], &'static [&'static str])] {
    crate::props_gen::ENUM_TABLES
}

/// Look an enum table up by name.
pub fn enum_table(name: &str) -> Option<(&'static [i32], &'static [&'static str])> {
    crate::props_gen::ENUM_TABLES
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, v, l)| (*v, *l))
}

/// Properties every widget has (background / foreground / tooltip-text).
pub fn common_props() -> &'static [PropDef] {
    crate::props_gen::COMMON_PROPS
}

/// A type's property table, by the type name used in data/props.json
/// (`"Button"`, `"Scale"`, `"Spreadsheet"`, ...). Empty for types
/// without a table (Canvas).
pub fn props_for(type_name: &str) -> &'static [PropDef] {
    crate::props_gen::props_for(type_name)
}

/// Find one property of a type by name.
pub fn prop_for(type_name: &str, prop_name: &str) -> Option<&'static PropDef> {
    props_for(type_name).iter().find(|p| p.name == prop_name)
}

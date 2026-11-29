//! The widget registry — the public API over the generated table in
//! [`registry_gen`] (547 widgets, driven by `data/registry.json`).
//!
//! [`create`] builds any widget by name at its registry default size;
//! [`find`] looks a registry row up by exact name.

pub use crate::registry_gen::{create, find, RegistryEntry, REGISTRY};
pub use crate::widget::Archetype;

/// All 547 registry names, in registry order.
pub fn names() -> Vec<&'static str> {
    REGISTRY.iter().map(|e| e.name).collect()
}

/// How many widgets each archetype covers.
pub fn count_by_archetype(arch: Archetype) -> usize {
    REGISTRY.iter().filter(|e| e.archetype == arch).count()
}

/// The registry rows for one family (`"Gtk"`, `"Ind"`, `"Inst"`,
/// `"Stock"`, `"T"`, `"X"`).
pub fn by_family(family: &str) -> Vec<&'static RegistryEntry> {
    REGISTRY.iter().filter(|e| e.family == family).collect()
}

/// The registry rows for one section (`"Buttons"`, `"Stock Market"`, ...).
pub fn by_section(section: &str) -> Vec<&'static RegistryEntry> {
    REGISTRY.iter().filter(|e| e.section == section).collect()
}

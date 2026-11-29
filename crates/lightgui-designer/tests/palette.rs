//! Palette data tests — no display needed. The live 583/583 drive
//! through the real buttons runs under Xvfb via the binary itself
//! (`LIGHTGUI_PALETTE_SELFTEST=<log>`); see README.md.

use lightgui_designer::palette::{
    palette_counts, palette_sections, registry_families, registry_names, xframe_entries,
};
use lightgui_designer::seam::mapping_len;

#[test]
fn palette_counts_are_583() {
    let (lg, xf, total) = palette_counts();
    assert_eq!((lg, xf, total), (36, 547, 583));
}

#[test]
fn palette_sections_sum_to_547() {
    let sections = palette_sections();
    assert_eq!(sections.len(), 11);
    assert_eq!(
        sections.iter().map(|s| s.count).sum::<usize>(),
        547,
        "section counts sum to 547"
    );
    let entries = xframe_entries();
    assert_eq!(entries.len(), 547);
    for s in &sections {
        assert_eq!(
            entries.iter().filter(|e| e.section == s.name).count(),
            s.count,
            "section {} has its entries",
            s.name
        );
    }
    // Palette order is section order, not registry order — but every
    // entry's registry_index must point at its own name in the
    // registry, and the two lists must hold the same set of names.
    let names = registry_names();
    for e in &entries {
        assert_eq!(
            names[e.registry_index as usize], e.name,
            "registry_index of {} points at its name",
            e.name
        );
    }
    let mut from_palette: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    let mut from_registry: Vec<&str> = names.iter().map(String::as_str).collect();
    from_palette.sort_unstable();
    from_registry.sort_unstable();
    assert_eq!(
        from_palette, from_registry,
        "palette and registry hold the same 547 names"
    );
}

#[test]
fn registry_families_match_brief() {
    let fams: std::collections::HashMap<String, usize> = registry_families().into_iter().collect();
    assert_eq!(fams["Gtk"], 102);
    assert_eq!(fams["T"], 90);
    assert_eq!(fams["Ind"], 250);
    assert_eq!(fams["Stock"], 37);
    assert_eq!(fams["Inst"], 66);
    assert_eq!(fams["X"], 2);
}

#[test]
fn seam_mapping_covers_a_subset_of_registry() {
    // Every mapped name must be a real registry widget; the mapping is
    // a subset (indicators etc. have no GTK equivalent).
    let names: std::collections::HashSet<String> = registry_names().into_iter().collect();
    assert!(mapping_len() < 547);
    assert!(mapping_len() > 100);
    for (dtype, xs) in lightgui_designer::seam::GROUPS {
        assert!(
            lightgui_core::model::KTYPES.iter().any(|t| t.key == *dtype),
            "seam target {dtype} is a real designer type"
        );
        for n in *xs {
            assert!(names.contains(*n), "mapped name {n} is in the registry");
        }
    }
}

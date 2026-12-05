//! Widget registry: 562 widgets in 11 sections, 6 families.
//! Generated at build time from data/registry.json + data/palette.json.

/// One registry entry. `default_w`/`default_h` are the palette default
/// sizes (C++ `kWidgetDefaultW/H`); the demo geometry derives from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WidgetMeta {
    pub index: usize,
    pub name: &'static str,
    pub family: &'static str,
    pub section_index: usize,
    pub default_w: u16,
    pub default_h: u16,
}

include!(concat!(env!("OUT_DIR"), "/registry_data.rs"));

impl WidgetMeta {
    pub fn section_name(&self) -> &'static str {
        SECTION_NAMES[self.section_index]
    }
    pub fn section_color(&self) -> (u8, u8, u8) {
        SECTION_COLORS[self.section_index]
    }
}

/// Linear scan, like C++ `lg::index_of`. Returns `None` if absent.
pub fn index_of(name: &str) -> Option<usize> {
    WIDGETS.iter().position(|w| w.name == name)
}

pub fn by_name(name: &str) -> Option<&'static WidgetMeta> {
    index_of(name).map(|i| &WIDGETS[i])
}

pub fn widgets_in_section(section_index: usize) -> impl Iterator<Item = &'static WidgetMeta> {
    WIDGETS
        .iter()
        .filter(move |w| w.section_index == section_index)
}

/// Demo placement: the C++ demo mains used ad-hoc rects per widget
/// (40,40,340,200 for most, 20,20,720,480 for dialogs/charts,
/// 20,20,760,520 for indicators). The Rust demo instead uses the
/// registry default size, clamped to fit the 800x600 demo window.
/// This is a deliberate, documented simplification; the test runner
/// uses this same function, so demo and runner always agree.
pub fn demo_geometry(meta: &WidgetMeta) -> (i16, i16, u16, u16) {
    (40, 40, meta.default_w.min(720), meta.default_h.min(520))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_match_plan() {
        assert_eq!(WIDGET_COUNT, 562);
        assert_eq!(SECTION_COUNT, 11);
        assert_eq!(PALETTE_TOTAL, 598);
        assert_eq!(LIGHTGUI_PALETTE_COUNT, 36);
        assert_eq!(XFRAME_PALETTE_COUNT, 562);
        assert_eq!(SECTION_COUNTS.iter().sum::<usize>(), 562);
        assert_eq!(
            FAMILY_COUNTS,
            [
                ("Gtk", 102),
                ("T", 90),
                ("Ind", 250),
                ("Stock", 37),
                ("Inst", 66),
                ("X", 17)
            ]
        );
        assert_eq!(FAMILY_COUNTS.iter().map(|(_, n)| n).sum::<usize>(), 562);
    }

    #[test]
    fn names_sorted_and_unique() {
        let mut names: Vec<&str> = WIDGETS.iter().map(|w| w.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 562);
        assert_eq!(WIDGETS[0].name, "GtkAboutDialog");
        assert!(WIDGETS
            .iter()
            .map(|w| w.name)
            .collect::<Vec<_>>()
            .is_sorted());
    }

    #[test]
    fn lookup_and_sections() {
        assert_eq!(index_of("GtkButton"), Some(10));
        assert_eq!(index_of("NoSuchWidget"), None);
        let b = by_name("GtkButton").unwrap();
        assert_eq!(b.family, "Gtk");
        assert_eq!(b.section_name(), "Buttons");
        assert_eq!(widgets_in_section(9).count(), 287);
        assert_eq!(widgets_in_section(10).count(), 66);
        for w in WIDGETS.iter() {
            assert!(w.section_index < SECTION_COUNT);
            assert!(w.default_w > 0 && w.default_h > 0);
            let (x, y, dw, dh) = demo_geometry(w);
            assert_eq!((x, y), (40, 40));
            assert!(dw <= 720 && dh <= 520);
        }
    }
}

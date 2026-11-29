//! Event kinds and per-type GTK signals — port of `src/events.h` /
//! `src/model.h` as extracted in `data/events.json` (10 kinds, 27 types
//! with signals). The generated tables live in [`events_gen`]; this
//! module is the hand-written API over them.

/// The 10 event kinds (data/events.json `event_kinds`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventKind {
    /// `void on_x();` — plain trampoline.
    Simple,
    /// Notebook `"switch-page"`: `void on_x(guint page)`.
    SwitchPage,
    /// Tree `"row-activated"`: `void on_x(GtkTreePath* path)`.
    RowActivated,
    /// ListBox `"row-selected"`.
    RowSelected,
    /// TextView buffer changed.
    BufferChanged,
    /// Window close: `bool on_x()` (delete-event).
    DeleteEvent,
    /// `static gboolean on_draw(GtkWidget*, cairo_t*, gpointer)`.
    Draw,
    /// ToolBar: one `void on_<item>_clicked()` per tool button.
    ItemClicked,
    /// MenuBar: one `void on_<item>_activate()` per menu item.
    ItemActivate,
    /// Spreadsheet: cell text changed.
    CellChanged,
}

impl EventKind {
    /// All 10 kinds, in data/events.json order.
    pub const ALL: [EventKind; 10] = [
        EventKind::Simple,
        EventKind::SwitchPage,
        EventKind::RowActivated,
        EventKind::RowSelected,
        EventKind::BufferChanged,
        EventKind::DeleteEvent,
        EventKind::Draw,
        EventKind::ItemClicked,
        EventKind::ItemActivate,
        EventKind::CellChanged,
    ];

    /// The kind's name, as in data/events.json.
    pub fn name(&self) -> &'static str {
        match self {
            EventKind::Simple => "Simple",
            EventKind::SwitchPage => "SwitchPage",
            EventKind::RowActivated => "RowActivated",
            EventKind::RowSelected => "RowSelected",
            EventKind::BufferChanged => "BufferChanged",
            EventKind::DeleteEvent => "DeleteEvent",
            EventKind::Draw => "Draw",
            EventKind::ItemClicked => "ItemClicked",
            EventKind::ItemActivate => "ItemActivate",
            EventKind::CellChanged => "CellChanged",
        }
    }

    /// Parse a kind name (exact, case-sensitive).
    pub fn from_name(name: &str) -> Option<EventKind> {
        EventKind::ALL.iter().find(|k| k.name() == name).copied()
    }
}

/// One GTK signal a widget type exposes (data/events.json `types`).
#[derive(Debug, Clone, Copy)]
pub struct SignalDef {
    /// GTK signal name, e.g. `"clicked"`.
    pub signal: &'static str,
    /// Handler name, e.g. `"on_clicked"`.
    pub handler: &'static str,
    /// Human label, e.g. `"Clicked"`.
    pub label: &'static str,
    pub kind: EventKind,
    /// `true` when the handler is built into the widget (draw handlers).
    pub builtin: bool,
}

/// The signals a widget type exposes, by the type name used in
/// data/events.json (`"Button"`, `"Scale"`, `"Spreadsheet"`, ...).
/// Empty when the type has no widget-specific signal.
pub fn signals_for(type_name: &str) -> &'static [SignalDef] {
    crate::events_gen::signals_for(type_name)
}

/// Types with no widget-specific signal, and why.
pub fn types_without_events() -> &'static [(&'static str, &'static str)] {
    crate::events_gen::TYPES_WITHOUT_EVENTS
}

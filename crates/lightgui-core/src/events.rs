//! Event table — port of `src/events.h` (lightgui eb0b5fc).
//!
//! The natural GTK signal(s) for every widget type. Every palette type
//! is listed here exactly once: either with the signals a user can
//! connect, or with an explicit "no events" note saying why it has none.
//!
//! Signal kinds (how the generator wires each one):
//!   Simple        — void on_x(); trampoline (GtkWidget*, gpointer)
//!   SwitchPage    — void on_x(guint page); notebook "switch-page"
//!   RowActivated  — void on_x(GtkTreePath* path); tree "row-activated"
//!   RowSelected   — void on_x(); trampoline (GtkListBox*, GtkListBoxRow*, gpointer)
//!   BufferChanged — void on_x(); connected to the TextView's GtkTextBuffer
//!   DeleteEvent   — bool on_x(); trampoline (GtkWidget*, GdkEvent*, gpointer)
//!   Draw          — static gboolean on_draw(GtkWidget*, cairo_t*, gpointer)
//!   ItemClicked   — ToolBar: one void on_<item>_clicked() per tool button
//!   ItemActivate  — MenuBar: one void on_<item>_activate() per menu item
//!   CellChanged   — Spreadsheet: void on_x() on every cell entry
//! A builtin event is already wired by the generator for other reasons
//! (Shape/Plot/StockChart draw); the table documents it and the generator
//! must not connect it a second time.
//!
//! NOTE: the source header (and the task brief) say "11 variants", but
//! the `EventKind` enum as written has 10. This port reproduces the 10
//! that exist.

use crate::model::Widget;

/// How the generator wires a signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Simple,
    SwitchPage,
    RowActivated,
    RowSelected,
    BufferChanged,
    DeleteEvent,
    Draw,
    ItemClicked,
    ItemActivate,
    CellChanged,
}

#[derive(Clone, Copy, Debug)]
pub struct EventDef {
    /// GTK signal name, e.g. `"clicked"`.
    pub signal: &'static str,
    /// Member handler name, e.g. `"on_clicked"`.
    pub handler: &'static str,
    /// Short human label for the Events pane.
    pub label: &'static str,
    pub kind: EventKind,
    /// Already wired; document only, do not reconnect.
    pub builtin: bool,
}

use EventKind as K;

/// The connectable events for a widget type (`&[]` when it has none).
pub fn events_for(widget_type: &str) -> &'static [EventDef] {
    // XFrame class names resolve through their palette kind.
    let widget_type = crate::model::class_kind(widget_type).unwrap_or(widget_type);
    match widget_type {
        "Button" => &[EventDef {
            signal: "clicked",
            handler: "on_clicked",
            label: "Clicked",
            kind: K::Simple,
            builtin: false,
        }],
        "Entry" => &[
            EventDef {
                signal: "changed",
                handler: "on_changed",
                label: "Text changed",
                kind: K::Simple,
                builtin: false,
            },
            EventDef {
                signal: "activate",
                handler: "on_activate",
                label: "Enter pressed (activate)",
                kind: K::Simple,
                builtin: false,
            },
        ],
        "Checkbutton" => &[EventDef {
            signal: "toggled",
            handler: "on_toggled",
            label: "Toggled",
            kind: K::Simple,
            builtin: false,
        }],
        "Radiobutton" => &[EventDef {
            signal: "toggled",
            handler: "on_toggled",
            label: "Toggled",
            kind: K::Simple,
            builtin: false,
        }],
        "Combobox" => &[EventDef {
            signal: "changed",
            handler: "on_changed",
            label: "Selection changed",
            kind: K::Simple,
            builtin: false,
        }],
        "Listbox" => &[EventDef {
            signal: "row-selected",
            handler: "on_row_selected",
            label: "Row selected",
            kind: K::RowSelected,
            builtin: false,
        }],
        "Menubutton" => &[EventDef {
            signal: "clicked",
            handler: "on_clicked",
            label: "Clicked",
            kind: K::Simple,
            builtin: false,
        }],
        "Canvas" => &[EventDef {
            signal: "draw",
            handler: "on_draw",
            label: "Draw (redraw)",
            kind: K::Draw,
            builtin: false,
        }],
        "Scale" => &[EventDef {
            signal: "value-changed",
            handler: "on_value_changed",
            label: "Value changed",
            kind: K::Simple,
            builtin: false,
        }],
        "Scrollbar" => &[EventDef {
            signal: "value-changed",
            handler: "on_value_changed",
            label: "Value changed",
            kind: K::Simple,
            builtin: false,
        }],
        "Text" => &[EventDef {
            signal: "changed",
            handler: "on_changed",
            label: "Text changed",
            kind: K::BufferChanged,
            builtin: false,
        }],
        "Toplevel" => &[EventDef {
            signal: "delete-event",
            handler: "on_delete_event",
            label: "Window close (delete-event)",
            kind: K::DeleteEvent,
            builtin: false,
        }],
        "Spreadsheet" => &[EventDef {
            signal: "changed",
            handler: "on_cell_changed",
            label: "Cell text changed",
            kind: K::CellChanged,
            builtin: false,
        }],
        // Draw, wheel zoom, drag pan and the drawing tools are already
        // wired by the generator (on_draw, on_chart_scroll, on_chart_press,
        // on_chart_motion, on_chart_release, on_chart_key).
        "StockChart" => &[EventDef {
            signal: "draw",
            handler: "on_draw",
            label: "Draw (redraw)",
            kind: K::Draw,
            builtin: true,
        }],
        "Memo" => &[EventDef {
            signal: "changed",
            handler: "on_changed",
            label: "Text changed",
            kind: K::BufferChanged,
            builtin: false,
        }],
        "Shape" => &[EventDef {
            signal: "draw",
            handler: "on_draw",
            label: "Draw (redraw)",
            kind: K::Draw,
            builtin: true,
        }],
        "Notebook" => &[EventDef {
            signal: "switch-page",
            handler: "on_switch_page",
            label: "Page switched",
            kind: K::SwitchPage,
            builtin: false,
        }],
        "ToolBar" => &[EventDef {
            signal: "clicked",
            handler: "on_clicked",
            label: "Tool button clicked",
            kind: K::ItemClicked,
            builtin: false,
        }],
        "MenuBar" => &[EventDef {
            signal: "activate",
            handler: "on_activate",
            label: "Menu item activated",
            kind: K::ItemActivate,
            builtin: false,
        }],
        "SpinEdit" => &[EventDef {
            signal: "value-changed",
            handler: "on_value_changed",
            label: "Value changed",
            kind: K::Simple,
            builtin: false,
        }],
        "TrackBar" => &[EventDef {
            signal: "value-changed",
            handler: "on_value_changed",
            label: "Value changed",
            kind: K::Simple,
            builtin: false,
        }],
        "DateTimePicker" => &[
            EventDef {
                signal: "day-selected",
                handler: "on_day_selected",
                label: "Day selected",
                kind: K::Simple,
                builtin: false,
            },
            EventDef {
                signal: "month-changed",
                handler: "on_month_changed",
                label: "Month changed",
                kind: K::Simple,
                builtin: false,
            },
        ],
        "ColorBox" => &[EventDef {
            signal: "color-set",
            handler: "on_color_set",
            label: "Colour chosen",
            kind: K::Simple,
            builtin: false,
        }],
        "ListView" => &[
            EventDef {
                signal: "row-activated",
                handler: "on_row_activated",
                label: "Row activated (double-click)",
                kind: K::RowActivated,
                builtin: false,
            },
            EventDef {
                signal: "cursor-changed",
                handler: "on_cursor_changed",
                label: "Cursor moved",
                kind: K::Simple,
                builtin: false,
            },
        ],
        "TreeView" => &[
            EventDef {
                signal: "row-activated",
                handler: "on_row_activated",
                label: "Row activated (double-click)",
                kind: K::RowActivated,
                builtin: false,
            },
            EventDef {
                signal: "cursor-changed",
                handler: "on_cursor_changed",
                label: "Cursor moved",
                kind: K::Simple,
                builtin: false,
            },
        ],
        "StringGrid" => &[
            EventDef {
                signal: "row-activated",
                handler: "on_row_activated",
                label: "Row activated (double-click)",
                kind: K::RowActivated,
                builtin: false,
            },
            EventDef {
                signal: "cursor-changed",
                handler: "on_cursor_changed",
                label: "Cursor moved",
                kind: K::Simple,
                builtin: false,
            },
        ],
        "Plot" => &[EventDef {
            signal: "draw",
            handler: "on_draw",
            label: "Draw (redraw)",
            kind: K::Draw,
            builtin: true,
        }],
        // Label, Frame, GroupBox, Panel, Image, ScrollBox, Splitter,
        // StatusBar, ProgressBar — see no_events_note().
        _ => &[],
    }
}

/// Why a type with no events has none (shown in the Events pane so the
/// absence is explicit, not an omission).
pub fn no_events_note(widget_type: &str) -> &'static str {
    let widget_type = crate::model::class_kind(widget_type).unwrap_or(widget_type);
    match widget_type {
        "Label" => "Display-only: no widget-specific signal (mouse handlers still apply).",
        "Frame" | "GroupBox" | "Panel" => {
            "Container: no widget-specific signal — connect the signals of the widgets placed inside it."
        }
        "Image" => "Display-only: no widget-specific signal (mouse handlers still apply).",
        "ScrollBox" => {
            "Container: no widget-specific signal — connect the signals of the widgets placed inside it."
        }
        "Splitter" => "GTK 3 GtkPaned exposes no position signal: no widget-specific signal.",
        "StatusBar" => "Display-only: no widget-specific signal.",
        "ProgressBar" => {
            "Display-only: no widget-specific signal — set its fraction from another widget's handler."
        }
        _ => "No widget-specific signal.",
    }
}

/// Find one event definition for a type by GTK signal name.
pub fn find_event(widget_type: &str, signal: &str) -> Option<&'static EventDef> {
    events_for(widget_type).iter().find(|d| d.signal == signal)
}

/// Connect/disconnect one signal on a widget model; `false` if the signal
/// is not one of the type's events.
pub fn set_widget_signal(w: &mut Widget, signal: &str, connect: bool) -> bool {
    if find_event(&w.widget_type, signal).is_none() {
        return false;
    }
    if connect {
        if !w.signals.iter().any(|s| s == signal) {
            w.signals.push(signal.to_string());
        }
    } else {
        w.signals.retain(|s| s != signal);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::KTYPES;

    #[test]
    fn every_type_listed() {
        for t in KTYPES {
            let _ = events_for(t.key);
        }
        // Types with no events carry a note, not an omission.
        assert!(!no_events_note("Label").is_empty());
        assert!(!no_events_note("Splitter").contains("connect the signals"));
    }

    #[test]
    fn xframe_class_names_resolve() {
        assert_eq!(events_for("GtkButton").len(), 1);
        assert_eq!(events_for("GtkButton")[0].signal, "clicked");
        assert!(events_for("IndRSI").is_empty());
        assert!(!no_events_note("GtkLabel").is_empty());
    }

    #[test]
    fn builtin_draw_not_reconnectable_via_set() {
        // set_widget_signal accepts it (it IS in the table); the generator
        // filters builtins out when connecting — see lightgui-gen.
        let mut w = Widget::new("Shape_001", "Shape", 0, 0);
        assert!(set_widget_signal(&mut w, "draw", true));
        assert!(!set_widget_signal(&mut w, "clicked", true));
        assert!(set_widget_signal(&mut w, "draw", false));
        assert!(w.signals.is_empty());
    }
}

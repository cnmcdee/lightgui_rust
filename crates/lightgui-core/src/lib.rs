//! `lightgui-core` — the LightGUI designer model as data.
//!
//! Port of `src/model.h`, `src/props.h`, `src/events.h` and
//! `src/project_io.cpp` from lightgui (HEAD `eb0b5fc`), plus
//! `canonicalize()` from `src/main.cpp` and the C numeric helpers it
//! relies on (`%g` formatting, `strtod`/`atoi`).
//!
//! Pure data + validation: no GTK windows are created here. (Colour
//! canonicalization does use `gdk::RGBA`'s parser, the same parser the
//! C++ code calls — parsing needs no display.)

pub mod canonicalize;
pub mod cnum;
pub mod events;
pub mod model;
pub mod project_io;
pub mod props;

pub use canonicalize::canonicalize;
pub use events::{
    events_for, find_event, no_events_note, raw_events_for, set_widget_signal, EventDef,
    EventKind,
};
pub use model::{class_kind, find_type, looks_like_class, Project, TypeInfo, Widget, KTYPES};
pub use project_io::{load_from_str, load_project_file, save_project_file, save_to_string};
pub use props::{common_props, find_prop, props_for, PropDef, PropKind};

//! `xframe-widgets` — the Widget trait + state machine + one
//! implementation per archetype for all 562 lightgui widgets.
//!
//! The 562 widgets in `data/registry.json` (lightgui `eb0b5fc`) are
//! built from 15 archetypes ([`widget::Archetype`]), not 562 hand
//! files: the registry ([`registry`]) maps each widget to an archetype
//! + a `kind` string the archetype uses to specialise its draw and
//! behaviour. The two outliers have their own modules: [`graph`]
//! (`XGraph`) and [`spreadsheet`] (`XSpreadsheet`). Indicator widgets
//! ([`indicators`]) hold one `fdi` definition from
//! `xframe-indicators` and draw it as a chart.
//!
//! The icons are the C repo's 547 `.ico` files, copied as-is under
//! `assets/icons/` (see `assets/PROVENANCE.md`); [`icons`] decodes
//! them (port of `widgets/common/ico.h`).
//!
//! Property and event tables ([`props`], [`events`]) are generated
//! from `data/props.json` / `data/events.json` by
//! `generator/gen_data.py`.

pub mod archetypes;
pub mod csv;
pub mod events;
pub mod events_gen;
pub mod graph;
pub mod icons;
pub mod indicators;
pub mod monitor;
pub mod props;
pub mod props_gen;
pub mod registry;
pub mod registry_gen;
pub mod spreadsheet;
pub mod state;
pub mod widget;

pub use archetypes::{
    ButtonWidget, ChartWidget, ContainerWidget, DialogWidget, DisplayWidget, EntryWidget,
    IndicatorWidget, InstrumentWidget, LabelWidget, ListSelWidget, RangeWidget, ToggleWidget,
};
pub use graph::{GraphSeries, PlotView, SeriesKind, XGraph, XGraphBar};
pub use monitor::{
    check_target, fmt_bytes, fmt_uptime, MonitorButtonState, MonitorStatus, MonitorTarget,
    MonitorWidget, ProcRow, Segment, Series,
};
pub use csv::{bars_from_rows, date_to_epoch_nanos, parse_ohlcv_csv, OhlcvRow};
pub use registry::{by_family, by_section, count_by_archetype, create, find, names, RegistryEntry, REGISTRY};
pub use spreadsheet::{Cell, XSpreadsheet};
pub use state::{button, Key, Rect, WidgetState};
pub use widget::{button_press, button_release_click, draw_button_body, key_activates, Archetype, Widget};

//! Shared support for the XFrame half of the LightGUI Rust port.
//!
//! * `registry` — the 547-widget registry + 583-entry palette counts,
//!   code-generated at build time from `data/registry.json` and
//!   `data/palette.json` (mirrors C++ `widgets/common/registry.h`).
//! * `ico` — minimal BMP-format ICO decoder (mirrors `widgets/common/ico.h`).
//! * `ipc` — palette<->layout file IPC (mirrors `widgets/common/ipc.h`).
//! * `style` — the shared style manager (mirrors `widgets/core/xframe_core.h`
//!   `SStyle_Manager`, default + dark styles).
//! * `widget` — the `Widget` trait (mirrors C++ `IWidget`) plus a
//!   TEMPORARY stub implementation. See the module docs: the real widget
//!   implementations live in the `xframe-widgets` crate (sibling agent);
//!   this stub exists only so `xframe-demo` / `xframe-palette` /
//!   `xframe-layout` do not block on it.
//! * `x11` — small x11rb helpers (window creation, colours, fonts, text,
//!   screenshots, window lookup, WM_DELETE).

pub mod ico;
pub mod ipc;
pub mod registry;
pub mod style;
pub mod widget;
pub mod x11;

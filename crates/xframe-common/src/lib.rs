//! Shared support for the XFrame half of the LightGUI Rust port.
//!
//! * `registry` — the 562-widget registry + 598-entry palette counts,
//!   code-generated at build time from `data/registry.json` and
//!   `data/palette.json` (mirrors C++ `widgets/common/registry.h`).
//! * `ico` — minimal BMP-format ICO decoder (mirrors `widgets/common/ico.h`).
//! * `ipc` — palette<->layout file IPC (mirrors `widgets/common/ipc.h`).
//! * `style` — the shared style manager (mirrors `widgets/core/xframe_core.h`
//!   `SStyle_Manager`, default + dark styles).
//! * `target` — [`CtxTarget`], the `xframe_core::DrawTarget` adapter over
//!   [`DrawCtx`], so the real widgets (`xframe-widgets`) draw into the
//!   demo / palette / layout windows. The `Widget` trait itself lives in
//!   `xframe-widgets` (one trait, not two: the temporary stub trait that
//!   used to live here was deleted when the real widgets landed).
//! * `x11` — small x11rb helpers (window creation, colours, fonts, text,
//!   screenshots, window lookup, WM_DELETE).

pub mod ico;
pub mod ipc;
pub mod registry;
pub mod style;
pub mod target;
pub mod x11;

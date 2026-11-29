//! XFrame draw core — port of `widgets/core/xframe_core.h` (lightgui
//! `eb0b5fc`, 988 lines).
//!
//! The C++ core is written against raw Xlib (`Display*` / `Window` / `GC`).
//! The Rust port keeps the same geometry and semantics but draws through a
//! [`DrawTarget`] trait, so the same code renders into:
//!
//! * [`Canvas`] — an in-memory `Vec<u32>` framebuffer (headless, tested),
//!   mirroring the C++ `Canvas` class (minus the `XPutImage` half, which
//!   lives in [`x11::X11Target::put_image`]);
//! * [`x11::X11Target`] — a live x11rb connection + drawable + GC.
//!
//! Fidelity notes (deviations from the C++ original, all deliberate):
//!
//! * Colours are `u32` `0xRRGGBB` pixels in pure code. The C++ manager
//!   allocates them with `XAllocColor` against the server colormap; on a
//!   live target use [`x11::X11Target::alloc_color`] to resolve an [`Srgb`]
//!   through the server instead of [`StyleManager::get_color_srgb`].
//! * Fonts: the C++ manager loads an `XFontStruct` at `add_style` time and
//!   returns `-1` when no font (not even `fixed`/`helvetica`) loads. The
//!   Rust [`Style`] only records the requested font name plus optional
//!   [`FontMetrics`]; [`StyleManager::add_style`] always succeeds in pure
//!   code. Call [`x11::X11Target::load_font`] to fill metrics from the
//!   server with the same fallback chain, or set metrics by hand. Text
//!   measurement without metrics falls back to 8 px/char, exactly as the
//!   C++ `text_width` does when `font_` is null, and the `draw_text_*`
//!   helpers no-op without metrics, exactly as the C++ versions do when
//!   `font_` is null.
//! * The C++ `SStyle_Manager` destructor deliberately does NOT free fonts
//!   (see the Nov 26 2026 comment in the header: demos close the display
//!   first). Rust has no such hazard: [`Style`] owns no X resource, and
//!   [`StyleManager::delete_style`] just drops the entry.

pub mod canvas;
pub mod draw;
pub mod font;
pub mod style;
pub mod x11;

pub use canvas::Canvas;
pub use draw::DrawTarget;
pub use font::{FontMetrics, FontSource, NullFontSource};
pub use style::{Srgb, Style, StyleManager};

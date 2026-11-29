//! Live X11 target — `DrawTarget` over an x11rb connection.
//!
//! This is the half of the C++ core that needs a server: `Display*` /
//! `Window` / `GC` become an x11rb `RustConnection`, a `Drawable` and a
//! `Gcontext`. Colour allocation (`XAllocColor`) and font loading
//! (`XLoadQueryFont` + fallbacks) live here; the pure state lives in
//! [`crate::StyleManager`].
//!
//! Nothing in this module is exercised by the unit tests (no X server in
//! `cargo test`); it is compiled and type-checked, and the demo/layout
//! agents drive it against a real display.

use x11rb::connection::Connection;
use x11rb::errors::{ConnectionError, ReplyError};
use x11rb::protocol::xproto::{
    Arc, ChangeGCAux, ConnectionExt, Drawable, Font, Gcontext, ImageFormat, Rectangle, Segment,
};
use x11rb::rust_connection::RustConnection;

use crate::draw::DrawTarget;
use crate::font::{FontMetrics, FontSource};
use crate::{Canvas, Srgb};

/// Map a `Cookie::reply()` error onto a `ConnectionError`.
fn reply_err(e: ReplyError) -> ConnectionError {
    match e {
        ReplyError::ConnectionError(e) => e,
        ReplyError::X11Error(_) => ConnectionError::UnknownError,
    }
}

/// A live X11 drawing target: connection + drawable + GC.
pub struct X11Target {
    conn: RustConnection,
    drawable: Drawable,
    gc: Gcontext,
    foreground: u32,
    line_width: u32,
    font: Option<Font>,
    font_metrics: Option<FontMetrics>,
    font_id: u32,
}

impl X11Target {
    /// Connect to the default display and wrap an existing drawable + GC.
    /// The caller owns window/GC creation (see the demo/layout crates).
    pub fn new(conn: RustConnection, drawable: Drawable, gc: Gcontext) -> X11Target {
        X11Target {
            conn,
            drawable,
            gc,
            foreground: 0,
            line_width: 1,
            font: None,
            font_metrics: None,
            font_id: 0,
        }
    }

    /// Open a connection to the default X display.
    pub fn connect() -> Result<(RustConnection, usize), x11rb::errors::ConnectError> {
        x11rb::connect(None)
    }

    /// C++ `SStyle_Manager::get_color_Srgb` via the server: `XAllocColor`
    /// on the default colormap of the connection's first screen.
    pub fn alloc_color(&self, color: Srgb) -> Result<u32, x11rb::errors::ConnectionError> {
        let setup = self.conn.setup();
        let screen = &setup.roots[0];
        let cookie = self.conn.alloc_color(
            screen.default_colormap,
            (color.r.clamp(0, 255) as u16) << 8,
            (color.g.clamp(0, 255) as u16) << 8,
            (color.b.clamp(0, 255) as u16) << 8,
        )?;
        Ok(cookie.reply().map_err(reply_err)?.pixel)
    }

    /// C++ `XLoadQueryFont` + the `fixed` / `helvetica` fallback chain.
    /// On success installs the font on the GC and returns its metrics.
    pub fn load_font(&mut self, name: &str) -> Option<FontMetrics> {
        for candidate in [name, "fixed", "helvetica"] {
            if candidate.is_empty() {
                continue;
            }
            let fid = self.conn.generate_id().ok()?;
            if self.conn.open_font(fid, candidate.as_bytes()).is_err() {
                continue;
            }
            let Ok(reply) = self
                .conn
                .query_font(fid)
                .and_then(|c| c.reply().map_err(reply_err))
            else {
                continue;
            };
            let metrics = FontMetrics {
                ascent: reply.font_ascent as i32,
                descent: reply.font_descent as i32,
                char_width: reply.max_bounds.character_width as i32,
            };
            let _ = self.conn.change_gc(self.gc, &ChangeGCAux::new().font(fid));
            self.font = Some(fid);
            self.font_metrics = Some(metrics);
            self.font_id = fid;
            return Some(metrics);
        }
        None
    }

    /// C++ `Canvas::present` for a [`Canvas`]: `XPutImage` + `XFlush`.
    pub fn put_image(
        &self,
        canvas: &Canvas,
        dst_x: i32,
        dst_y: i32,
    ) -> Result<(), x11rb::errors::ConnectionError> {
        let w = canvas.get_width();
        let h = canvas.get_height();
        let mut bytes = Vec::with_capacity((w * h * 4) as usize);
        for px in canvas.data() {
            bytes.extend_from_slice(&px.to_ne_bytes());
        }
        self.conn.put_image(
            ImageFormat::Z_PIXMAP,
            self.drawable,
            self.gc,
            w as u16,
            h as u16,
            dst_x as i16,
            dst_y as i16,
            0,
            24,
            &bytes,
        )?;
        self.conn.flush()
    }

    /// Flush pending requests (`XFlush`).
    pub fn flush(&self) -> Result<(), x11rb::errors::ConnectionError> {
        self.conn.flush()
    }

    /// Borrow the underlying connection.
    pub fn connection(&self) -> &RustConnection {
        &self.conn
    }

    fn sync_gc(&self) {
        let aux = ChangeGCAux::new()
            .foreground(self.foreground)
            .line_width(self.line_width);
        let _ = self.conn.change_gc(self.gc, &aux);
    }
}

impl FontSource for X11Target {
    fn load_font(&mut self, name: &str) -> Option<FontMetrics> {
        X11Target::load_font(self, name)
    }
}

impl DrawTarget for X11Target {
    fn set_foreground(&mut self, pixel: u32) {
        self.foreground = pixel;
        self.sync_gc();
    }

    fn set_line_width(&mut self, width: u32) {
        self.line_width = width.max(1);
        self.sync_gc();
    }

    fn set_font(&mut self, metrics: FontMetrics) {
        // The GC font is a server resource; metrics alone cannot install
        // one. Record metrics for measurement; a named font must be loaded
        // via `load_font` (which installs it on the GC).
        self.font_metrics = Some(metrics);
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let _ = self.conn.poly_fill_rectangle(
            self.drawable,
            self.gc,
            &[Rectangle {
                x: x as i16,
                y: y as i16,
                width: w as u16,
                height: h as u16,
            }],
        );
    }

    fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        if w < 0 || h < 0 {
            return;
        }
        let _ = self.conn.poly_rectangle(
            self.drawable,
            self.gc,
            &[Rectangle {
                x: x as i16,
                y: y as i16,
                width: w as u16,
                height: h as u16,
            }],
        );
    }

    fn fill_arc(&mut self, x: i32, y: i32, w: i32, h: i32, angle1: i32, angle2: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let _ = self.conn.poly_fill_arc(
            self.drawable,
            self.gc,
            &[Arc {
                x: x as i16,
                y: y as i16,
                width: w as u16,
                height: h as u16,
                angle1: angle1 as i16,
                angle2: angle2 as i16,
            }],
        );
    }

    fn draw_arc(&mut self, x: i32, y: i32, w: i32, h: i32, angle1: i32, angle2: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let _ = self.conn.poly_arc(
            self.drawable,
            self.gc,
            &[Arc {
                x: x as i16,
                y: y as i16,
                width: w as u16,
                height: h as u16,
                angle1: angle1 as i16,
                angle2: angle2 as i16,
            }],
        );
    }

    fn draw_line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        let _ = self.conn.poly_segment(
            self.drawable,
            self.gc,
            &[Segment {
                x1: x1 as i16,
                y1: y1 as i16,
                x2: x2 as i16,
                y2: y2 as i16,
            }],
        );
    }

    fn draw_string(&mut self, x: i32, y: i32, text: &str) {
        if self.font.is_none() || text.is_empty() {
            return;
        }
        // PolyText8, not ImageText8: ImageText8 paints the text extent
        // with the GC *background* colour, and this GC's background
        // defaults to pixel 1 (near-black), so every string rendered as
        // a solid black bar with the glyphs invisible inside it. (Same
        // fix as `xframe_common::DrawCtx::draw_text`; the demo, palette
        // and layout all draw widget text through here.)
        // PolyText8 items: per element, a length byte (1..=254), a
        // DELTA byte (horizontal shift in pixels, 0 here), then that
        // many string bytes; 255 introduces a font change. The delta
        // byte is mandatory: without it the server eats the first
        // character as the delta. Chunk long strings so no element
        // exceeds 254 bytes.
        let bytes = text.as_bytes();
        let mut items: Vec<u8> = Vec::with_capacity(bytes.len() * 2 + bytes.len() / 254 + 1);
        for chunk in bytes.chunks(254) {
            items.push(chunk.len() as u8);
            items.push(0);
            items.extend_from_slice(chunk);
        }
        let _ = self
            .conn
            .poly_text8(self.drawable, self.gc, x as i16, y as i16, &items);
    }

    fn text_width(&self, text: &str) -> i32 {
        match self.font_metrics {
            Some(m) => text.chars().count() as i32 * m.char_width,
            None => text.chars().count() as i32 * 8,
        }
    }

    fn font_metrics(&self) -> Option<FontMetrics> {
        self.font_metrics
    }
}

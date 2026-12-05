//! `DrawTarget` adapter over [`DrawCtx`].
//!
//! The real widgets (`xframe-widgets`) draw through
//! `xframe_core::DrawTarget`, while the demo / palette / layout binaries
//! own their window through `xframe_common::DrawCtx`. This adapter bridges
//! the two: a widget's `draw(&mut target, &mut styles)` renders into the
//! binary's `DrawCtx` window.
//!
//! Text goes through [`DrawCtx::draw_text`], i.e. PolyText8 — the
//! black-bars fix stays intact (ImageText8 would paint every label as a
//! solid black bar; see that method's docs).
//!
//! Colour note: `DrawTarget` colours are `0xRRGGBB` pixels, while
//! `DrawCtx` resolves RGB triples through the server colormap. The
//! adapter unpacks the pixel and lets `DrawCtx` allocate it (cached
//! per triple), so both sides agree on the colour.

use x11rb::protocol::xproto::{ChangeGCAux, ConnectionExt};
use xframe_core::draw::DrawTarget;
use xframe_core::font::{FontMetrics, FontSource};

use crate::x11::DrawCtx;

/// A [`DrawTarget`] that draws into a [`DrawCtx`] window.
pub struct CtxTarget<'a> {
    ctx: &'a DrawCtx<'a>,
    fg: u32,
    line_width: u32,
    font_metrics: Option<FontMetrics>,
}

impl<'a> CtxTarget<'a> {
    pub fn new(ctx: &'a DrawCtx<'a>) -> Self {
        CtxTarget {
            ctx,
            fg: 0,
            line_width: 1,
            font_metrics: None,
        }
    }

    fn rgb(&self) -> (u8, u8, u8) {
        (
            ((self.fg >> 16) & 0xff) as u8,
            ((self.fg >> 8) & 0xff) as u8,
            (self.fg & 0xff) as u8,
        )
    }

    /// The `DrawCtx` underneath, for the binary's own (non-widget) drawing.
    pub fn ctx(&self) -> &'a DrawCtx<'a> {
        self.ctx
    }
}

impl DrawTarget for CtxTarget<'_> {
    fn set_foreground(&mut self, pixel: u32) {
        self.fg = pixel;
    }

    fn set_line_width(&mut self, width: u32) {
        self.line_width = width.max(1);
    }

    fn set_font(&mut self, metrics: FontMetrics) {
        self.font_metrics = Some(metrics);
        // Rebind the regular font: a scaled draw may have left a
        // different font in the GC.
        self.ctx.bind_font();
    }

    fn set_scaled_font(&mut self, px: i32, bold: bool) -> bool {
        match self.ctx.bind_scaled_font(px, bold) {
            Some(metrics) => {
                self.font_metrics = Some(metrics);
                true
            }
            None => false,
        }
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let (r, g, b) = self.rgb();
        self.ctx
            .fill_rect(x as i16, y as i16, w as u16, h as u16, r, g, b);
    }

    fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        if w < 0 || h < 0 {
            return;
        }
        let (r, g, b) = self.rgb();
        self.ctx.set_line_width(self.line_width);
        self.ctx
            .draw_rect(x as i16, y as i16, w as u16, h as u16, r, g, b);
        self.ctx.set_line_width(1);
    }

    fn fill_arc(&mut self, x: i32, y: i32, w: i32, h: i32, angle1: i32, angle2: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let (r, g, b) = self.rgb();
        self.ctx.fill_arc(
            x as i16, y as i16, w as u16, h as u16, angle1, angle2, r, g, b,
        );
    }

    fn draw_arc(&mut self, x: i32, y: i32, w: i32, h: i32, angle1: i32, angle2: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let (r, g, b) = self.rgb();
        self.ctx.set_line_width(self.line_width);
        self.ctx.draw_arc(
            x as i16, y as i16, w as u16, h as u16, angle1, angle2, r, g, b,
        );
        self.ctx.set_line_width(1);
    }

    fn draw_line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        let (r, g, b) = self.rgb();
        self.ctx.set_line_width(self.line_width);
        self.ctx
            .draw_line(x1 as i16, y1 as i16, x2 as i16, y2 as i16, r, g, b);
        self.ctx.set_line_width(1);
    }

    fn draw_string(&mut self, x: i32, y: i32, text: &str) {
        if text.is_empty() {
            return;
        }
        let (r, g, b) = self.rgb();
        self.ctx.draw_text(x as i16, y as i16, text, r, g, b);
    }

    fn text_width(&self, text: &str) -> i32 {
        self.ctx.text_width(text)
    }

    fn font_metrics(&self) -> Option<FontMetrics> {
        self.font_metrics
    }

    fn put_image(&mut self, x: i32, y: i32, w: i32, h: i32, pixels: &[u32]) {
        if w <= 0 || h <= 0 {
            return;
        }
        // `DrawCtx::put_rgba` blits in one `PutImage`; the default
        // per-pixel fill would cost a round-trip per pixel.
        let mut rgba = Vec::with_capacity((w * h * 4).max(0) as usize);
        for px in pixels.iter().take((w * h).max(0) as usize) {
            rgba.push(((px >> 16) & 0xff) as u8);
            rgba.push(((px >> 8) & 0xff) as u8);
            rgba.push((px & 0xff) as u8);
            rgba.push(0xff);
        }
        self.ctx
            .put_rgba(x as i16, y as i16, &rgba, w as u16, h as u16);
    }
}

impl FontSource for CtxTarget<'_> {
    /// Open `name` on the server, bind it into the GC (so `draw_text`
    /// renders with it) and return its metrics. `None` when the font
    /// does not exist; the caller (`StyleManager::resolve_font`) then
    /// tries its `fixed` / `helvetica` fallbacks.
    fn load_font(&mut self, name: &str) -> Option<FontMetrics> {
        let fid = self.ctx.x.open_font(&[name]).ok()?;
        let reply = self.ctx.x.conn.query_font(fid).ok()?.reply().ok()?;
        let _ = self
            .ctx
            .x
            .conn
            .change_gc(self.ctx.gc, &ChangeGCAux::new().font(fid));
        let metrics = FontMetrics {
            ascent: reply.font_ascent as i32,
            descent: reply.font_descent as i32,
            char_width: reply.max_bounds.character_width as i32,
        };
        self.font_metrics = Some(metrics);
        Some(metrics)
    }
}

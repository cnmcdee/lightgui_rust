//! `Canvas` — port of the `Canvas` class in `widgets/core/xframe_core.h`
//! (Part 1 region canvas).
//!
//! An in-memory `0xRRGGBB` framebuffer with the C++ methods: `resize`,
//! `clear`, `setPixel` / `getPixel`, `fillRect`, `drawGradient`, and a
//! [`DrawTarget`] implementation so the `xf` draw helpers render into it
//! headlessly. The C++ `present()` (`XPutImage` + `XFlush`) needs a live
//! display; the Rust equivalent is
//! [`crate::x11::X11Target::put_image`].

use crate::draw::DrawTarget;
use crate::font::FontMetrics;

/// In-memory framebuffer. Pixels are `0xRRGGBB`.
#[derive(Debug, Clone)]
pub struct Canvas {
    width: i32,
    height: i32,
    pixels: Vec<u32>,
    foreground: u32,
    line_width: u32,
    font: Option<FontMetrics>,
}

impl Canvas {
    /// C++ `Canvas(display, window, gc, width, height)` — the display side
    /// is omitted; the buffer starts cleared to `0x202020`, as in C++.
    pub fn new(width: i32, height: i32) -> Canvas {
        let mut c = Canvas {
            width: 1,
            height: 1,
            pixels: vec![0x202020],
            foreground: 0,
            line_width: 1,
            font: None,
        };
        c.resize(width, height);
        c
    }

    /// C++ `resize`: clamps to at least 1x1, reallocates, clears to
    /// `0x202020`.
    pub fn resize(&mut self, new_width: i32, new_height: i32) {
        self.width = new_width.max(1);
        self.height = new_height.max(1);
        self.pixels = vec![0x202020; (self.width * self.height) as usize];
    }

    pub fn get_width(&self) -> i32 {
        self.width
    }

    pub fn get_height(&self) -> i32 {
        self.height
    }

    /// C++ `data()`: direct access to the raw framebuffer.
    pub fn data(&self) -> &[u32] {
        &self.pixels
    }

    /// C++ `data()` (mutable).
    pub fn data_mut(&mut self) -> &mut [u32] {
        &mut self.pixels
    }

    /// C++ `clear(rgb)`.
    pub fn clear(&mut self, rgb: u32) {
        self.pixels.fill(rgb);
    }

    /// C++ `setPixel`: silently clipped outside the canvas.
    pub fn set_pixel(&mut self, x: i32, y: i32, rgb: u32) {
        if x < 0 || x >= self.width || y < 0 || y >= self.height {
            return;
        }
        self.pixels[(y * self.width + x) as usize] = rgb;
    }

    /// C++ `getPixel`: 0 outside the canvas.
    pub fn get_pixel(&self, x: i32, y: i32) -> u32 {
        if x < 0 || x >= self.width || y < 0 || y >= self.height {
            return 0;
        }
        self.pixels[(y * self.width + x) as usize]
    }

    /// C++ `fillRect(x, y, w, h, rgb)`, clipped to the canvas.
    pub fn fill_rect_rgb(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.width);
        let y1 = (y + h).min(self.height);
        for py in y0..y1 {
            for px in x0..x1 {
                self.set_pixel(px, py, rgb);
            }
        }
    }

    /// C++ `drawGradient`: red ramps with x, green with y, blue fixed 100.
    pub fn draw_gradient(&mut self) {
        for y in 0..self.height {
            for x in 0..self.width {
                let red = (255.0 * x as f64 / (self.width - 1).max(1) as f64) as u8;
                let green = (255.0 * y as f64 / (self.height - 1).max(1) as f64) as u8;
                let blue: u8 = 100;
                let color = ((red as u32) << 16) | ((green as u32) << 8) | (blue as u32);
                self.set_pixel(x, y, color);
            }
        }
    }

    /// Count pixels equal to `rgb` (test helper).
    pub fn count_pixels(&self, rgb: u32) -> usize {
        self.pixels.iter().filter(|&&p| p == rgb).count()
    }

    fn in_ellipse_sector(&self, px: i32, py: i32, x: i32, y: i32, w: i32, h: i32, a1: i32, a2: i32) -> bool {
        if w <= 0 || h <= 0 {
            return false;
        }
        // Centre + normalised ellipse test.
        let cx = x as f64 + w as f64 / 2.0;
        let cy = y as f64 + h as f64 / 2.0;
        let rx = w as f64 / 2.0;
        let ry = h as f64 / 2.0;
        let dx = (px as f64 + 0.5 - cx) / rx;
        let dy = (py as f64 + 0.5 - cy) / ry;
        if dx * dx + dy * dy > 1.0 {
            return false;
        }
        // Angle in X convention: 0 = 3 o'clock, increasing counter-clockwise
        // in math coords; screen y is down, so negate dy.
        let mut ang = (-dy).atan2(dx).to_degrees();
        if ang < 0.0 {
            ang += 360.0;
        }
        let start = (a1 as f64) / 64.0;
        let end = start + (a2 as f64) / 64.0;
        if a2 >= 360 * 64 {
            return true;
        }
        if end <= 360.0 {
            ang >= start && ang < end
        } else {
            ang >= start || ang < end - 360.0
        }
    }
}

impl DrawTarget for Canvas {
    fn set_foreground(&mut self, pixel: u32) {
        self.foreground = pixel;
    }

    fn set_line_width(&mut self, width: u32) {
        self.line_width = width.max(1);
    }

    fn set_font(&mut self, metrics: FontMetrics) {
        self.font = Some(metrics);
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        // Fill with the current foreground (C++ uses the GC foreground).
        let fg = self.foreground;
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.width);
        let y1 = (y + h).min(self.height);
        for py in y0..y1 {
            for px in x0..x1 {
                self.pixels[(py * self.width + px) as usize] = fg;
            }
        }
    }

    fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        // Outline, honouring line width by stroking repeated rects.
        let lw = self.line_width as i32;
        for k in 0..lw {
            let (x, y, w, h) = (x + k, y + k, w - 2 * k, h - 2 * k);
            if w < 0 || h < 0 {
                break;
            }
            for px in x..=x + w {
                self.set_pixel(px, y, self.foreground);
                self.set_pixel(px, y + h, self.foreground);
            }
            for py in y..=y + h {
                self.set_pixel(x, py, self.foreground);
                self.set_pixel(x + w, py, self.foreground);
            }
        }
    }

    fn fill_arc(&mut self, x: i32, y: i32, w: i32, h: i32, angle1: i32, angle2: i32) {
        let fg = self.foreground;
        for py in y..y + h {
            for px in x..x + w {
                if self.in_ellipse_sector(px, py, x, y, w, h, angle1, angle2) {
                    self.set_pixel(px, py, fg);
                }
            }
        }
    }

    fn draw_arc(&mut self, x: i32, y: i32, w: i32, h: i32, angle1: i32, angle2: i32) {
        // Sample the arc densely and plot foreground pixels.
        let steps = ((angle2 as f64) / 64.0).max(1.0) as i32 * 2 + 8;
        let cx = x as f64 + w as f64 / 2.0;
        let cy = y as f64 + h as f64 / 2.0;
        let rx = w as f64 / 2.0;
        let ry = h as f64 / 2.0;
        for s in 0..=steps {
            let deg = (angle1 as f64) / 64.0 + (angle2 as f64) / 64.0 * (s as f64 / steps as f64);
            let rad = deg.to_radians();
            let px = (cx + rx * rad.cos()).round() as i32;
            let py = (cy - ry * rad.sin()).round() as i32;
            self.set_pixel(px, py, self.foreground);
        }
    }

    fn draw_line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        // Bresenham, with line-width expansion perpendicular to the run.
        let dx = (x2 - x1).abs();
        let dy = -(y2 - y1).abs();
        let sx = if x1 < x2 { 1 } else { -1 };
        let sy = if y1 < y2 { 1 } else { -1 };
        let mut err = dx + dy;
        let (mut x, mut y) = (x1, y1);
        let lw = self.line_width as i32;
        loop {
            for k in 0..lw {
                // Thicken vertically for mostly-horizontal lines, else
                // horizontally; matches the C++ 1px default exactly.
                if dx >= -dy {
                    self.set_pixel(x, y + k, self.foreground);
                } else {
                    self.set_pixel(x + k, y, self.foreground);
                }
            }
            if x == x2 && y == y2 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    fn draw_string(&mut self, _x: i32, _y: i32, _text: &str) {
        // A headless framebuffer has no font rasteriser. Text geometry
        // (positions/widths) is covered by the `draw_text_*` maths tests;
        // mark the call by painting nothing. Real text goes through
        // `X11Target`, which uses the server font.
    }

    fn text_width(&self, text: &str) -> i32 {
        match self.font {
            Some(m) => text.chars().count() as i32 * m.char_width,
            None => text.chars().count() as i32 * 8,
        }
    }

    fn font_metrics(&self) -> Option<FontMetrics> {
        self.font
    }
}

//! Small x11rb helpers shared by the demo, palette, layout and test
//! runner: connecting, windows, colours, core fonts, text, screenshots,
//! window lookup by title, and WM_DELETE_WINDOW.

use std::cell::RefCell;
use std::collections::HashMap;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::COPY_FROM_PARENT;
use xframe_core::font::FontMetrics;

pub type Conn = RustConnection;

/// An RGB screenshot, decoded from a ZPixmap GetImage reply.
#[derive(Debug, Clone)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Row-major RGB triples.
    pub rgb: Vec<u8>,
}

impl Image {
    pub fn pixel(&self, x: u32, y: u32) -> (u8, u8, u8) {
        let i = ((y * self.width + x) * 3) as usize;
        (self.rgb[i], self.rgb[i + 1], self.rgb[i + 2])
    }
    /// Luminance histogram (ITU-R 601-2, same weights as PIL's "L").
    fn luminance(&self, x: u32, y: u32) -> u32 {
        let (r, g, b) = self.pixel(x, y);
        (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000
    }
    /// Pixels whose luminance differs from the modal luminance by > 10.
    /// Mirrors the Python runner's `nonbg_count`.
    pub fn nonbg_count(&self) -> (usize, usize, f64) {
        let mut hist = [0usize; 256];
        let mut lum = Vec::with_capacity((self.width * self.height) as usize);
        for y in 0..self.height {
            for x in 0..self.width {
                let l = self.luminance(x, y);
                hist[l as usize] += 1;
                lum.push(l);
            }
        }
        let modal = hist
            .iter()
            .enumerate()
            .max_by_key(|(_, c)| *c)
            .map(|(v, _)| v)
            .unwrap_or(0);
        let total = lum.len();
        let diff = lum
            .iter()
            .filter(|l| (**l as i32 - modal as i32).abs() > 10)
            .count();
        let modal_pct = if total > 0 {
            100.0 * hist[modal] as f64 / total as f64
        } else {
            0.0
        };
        (diff, total, modal_pct)
    }
    /// Distinct RGB colours, capped at 1_000_000 like the Python runner.
    pub fn distinct_count(&self) -> usize {
        let mut set = std::collections::HashSet::new();
        for y in 0..self.height {
            for x in 0..self.width {
                let (r, g, b) = self.pixel(x, y);
                set.insert(((r as u32) << 16) | ((g as u32) << 8) | b as u32);
                if set.len() >= 1_000_000 {
                    return set.len();
                }
            }
        }
        set.len()
    }
    /// Pixels whose per-channel-absolute-difference luminance exceeds 30.
    /// Mirrors the Python runner's `diff_count` (ImageChops.difference -> "L").
    pub fn diff_count(&self, other: &Image) -> usize {
        if self.width != other.width || self.height != other.height {
            return usize::MAX;
        }
        let mut n = 0;
        for y in 0..self.height {
            for x in 0..self.width {
                let (r1, g1, b1) = self.pixel(x, y);
                let (r2, g2, b2) = other.pixel(x, y);
                let d = ((r1 as i32 - r2 as i32).abs() * 299
                    + (g1 as i32 - g2 as i32).abs() * 587
                    + (b1 as i32 - b2 as i32).abs() * 114)
                    / 1000;
                if d > 30 {
                    n += 1;
                }
            }
        }
        n
    }
    /// Pixels with any channel below 250 — the layout's CHECKDRAW metric.
    pub fn count_nonwhite(&self) -> usize {
        let mut n = 0;
        for y in 0..self.height {
            for x in 0..self.width {
                let (r, g, b) = self.pixel(x, y);
                if r < 250 || g < 250 || b < 250 {
                    n += 1;
                }
            }
        }
        n
    }
}

pub struct X11 {
    pub conn: Conn,
    pub screen_num: usize,
    pub wm_delete: Atom,
    pub wm_protocols: Atom,
    pub net_active: Atom,
}

impl X11 {
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        let (conn, screen_num) = x11rb::connect(None)?;
        let wm_delete = conn.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
        let wm_protocols = conn.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
        let net_active = conn
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")?
            .reply()?
            .atom;
        Ok(X11 {
            conn,
            screen_num,
            wm_delete,
            wm_protocols,
            net_active,
        })
    }

    pub fn screen(&self) -> &Screen {
        &self.conn.setup().roots[self.screen_num]
    }

    pub fn root(&self) -> Window {
        self.screen().root
    }

    pub fn root_depth(&self) -> u8 {
        self.screen().root_depth
    }

    /// True when the server sends image data least-significant-byte first
    /// (x86 Xvfb). Decides the BGRX vs XRGB byte order for GetImage/PutImage.
    pub fn image_lsb_first(&self) -> bool {
        self.conn.setup().image_byte_order == ImageOrder::LSB_FIRST
    }

    pub fn alloc_color(&self, r: u8, g: u8, b: u8) -> Result<u32, Box<dyn std::error::Error>> {
        let reply = self
            .conn
            .alloc_color(
                self.screen().default_colormap,
                (r as u16) * 257,
                (g as u16) * 257,
                (b as u16) * 257,
            )?
            .reply()?;
        Ok(reply.pixel)
    }

    /// Open the first available core font from the candidate list.
    pub fn open_font(&self, names: &[&str]) -> Result<Font, Box<dyn std::error::Error>> {
        let mut last_err: Option<Box<dyn std::error::Error>> = None;
        for name in names {
            let fid = self.conn.generate_id()?;
            match self.conn.open_font(fid, name.as_bytes()) {
                Ok(cookie) => match cookie.check() {
                    Ok(()) => return Ok(fid),
                    Err(e) => last_err = Some(Box::new(e)),
                },
                Err(e) => last_err = Some(Box::new(e)),
            }
        }
        Err(last_err.unwrap_or_else(|| "no font".into()))
    }

    /// List the font names matching an XLFD pattern (up to max_names).
    pub fn list_fonts(&self, pattern: &str, max_names: u16) -> Vec<String> {
        match self.conn.list_fonts(max_names, pattern.as_bytes()) {
            Ok(cookie) => match cookie.reply() {
                Ok(r) => r.names.iter().map(|n| String::from_utf8_lossy(&n.name).into_owned()).collect(),
                Err(_) => Vec::new(),
            },
            Err(_) => Vec::new(),
        }
    }

    /// True when the named font is single-byte, i.e. it renders 1-byte
    /// Latin text with XDrawString. Two-byte fonts (JIS, GB, KSC) have
    /// max_byte1 > 0 and draw nothing for Latin text.
    pub fn font_is_single_byte(&self, name: &str) -> bool {
        let Ok(fid) = self.conn.generate_id() else {
            return false;
        };
        let Ok(cookie) = self.conn.open_font(fid, name.as_bytes()) else {
            return false;
        };
        if cookie.check().is_err() {
            return false;
        }
        let single = match self.conn.query_font(fid) {
            Ok(c) => match c.reply() {
                Ok(r) => r.min_byte1 == 0 && r.max_byte1 == 0,
                Err(_) => false,
            },
            Err(_) => false,
        };
        let _ = self.conn.close_font(fid);
        single
    }

    pub fn font_ascent_descent(&self, font: Font) -> (i16, i16) {
        match self.conn.query_font(font) {
            Ok(c) => match c.reply() {
                Ok(r) => (r.font_ascent, r.font_descent),
                Err(_) => (11, 3),
            },
            Err(_) => (11, 3),
        }
    }

    pub fn text_width(&self, font: Font, text: &str) -> i32 {
        let chars: Vec<Char2b> = text
            .bytes()
            .map(|b| Char2b { byte1: 0, byte2: b })
            .collect();
        match self.conn.query_text_extents(font, &chars) {
            Ok(c) => match c.reply() {
                Ok(r) => r.overall_width,
                Err(_) => (text.len() as i32) * 8,
            },
            Err(_) => (text.len() as i32) * 8,
        }
    }

    /// Create a simple top-level window with a title, WM_DELETE_WINDOW
    /// protocol and the given event mask. Returns `(window, gc)`.
    pub fn create_window(
        &self,
        x: i16,
        y: i16,
        w: u16,
        h: u16,
        title: &str,
        event_mask: EventMask,
    ) -> Result<(Window, Gcontext), Box<dyn std::error::Error>> {
        let win = self.conn.generate_id()?;
        let screen = self.screen();
        let aux = CreateWindowAux::new()
            .event_mask(event_mask)
            .background_pixel(screen.white_pixel);
        self.conn.create_window(
            0,
            win,
            screen.root,
            x,
            y,
            w,
            h,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &aux,
        )?;
        self.conn.change_property(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            8,
            title.len() as u32,
            title.as_bytes(),
        )?;
        self.conn.change_property(
            PropMode::REPLACE,
            win,
            self.wm_protocols,
            AtomEnum::ATOM,
            32,
            1,
            &self.wm_delete.to_ne_bytes(),
        )?;
        self.conn.map_window(win)?;
        let gc = self.conn.generate_id()?;
        self.conn.create_gc(gc, win, &CreateGCAux::new())?;
        self.conn.flush()?;
        Ok((win, gc))
    }

    pub fn set_window_title(
        &self,
        win: Window,
        title: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.conn.change_property(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            8,
            title.len() as u32,
            title.as_bytes(),
        )?;
        self.conn.flush()?;
        Ok(())
    }

    /// Bring a window to the front and give it keyboard focus, the
    /// EWMH way: restack above its siblings, ask the WM to activate
    /// it (`_NET_ACTIVE_WINDOW`, source = application), and set the
    /// input focus. Kept as a utility for windows that must come to
    /// the front on demand (the standalone layout that used it is
    /// deleted; the canvas lives inside the designer now).
    pub fn activate_window(&self, win: Window) -> Result<(), Box<dyn std::error::Error>> {
        self.conn
            .configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))?;
        let event = ClientMessageEvent {
            response_type: CLIENT_MESSAGE_EVENT,
            format: 32,
            sequence: 0,
            window: win,
            type_: self.net_active,
            data: ClientMessageData::from([1, x11rb::CURRENT_TIME, 0, 0, 0]),
        };
        self.conn.send_event(
            false,
            self.root(),
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )?;
        self.conn
            .set_input_focus(InputFocus::PARENT, win, x11rb::CURRENT_TIME)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Lock a window's width to `width` while leaving its height free:
    /// `WM_NORMAL_HINTS` with `PMinSize | PMaxSize`, `min_width ==
    /// max_width == width`, and a height range of 0..=32767 (effectively
    /// unconstrained). A WM that honours size hints then refuses
    /// horizontal resizes but still allows vertical ones.
    pub fn set_fixed_width(
        &self,
        win: Window,
        width: u16,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // XSizeHints, 18 longs: flags, x, y, width, height,
        // min_width, min_height, max_width, max_height, width_inc,
        // height_inc, min_aspect (num, den), max_aspect (num, den),
        // base_width, base_height, win_gravity.
        // PMinSize = 1 << 4, PMaxSize = 1 << 5.
        let hints: [u32; 18] = [
            0x30, // flags: PMinSize | PMaxSize
            0, 0, 0, 0, // x, y, width, height: unused
            u32::from(width), 0, // min_width, min_height
            u32::from(width), 32767, // max_width, max_height
            0, 0, // width_inc, height_inc
            0, 0, 0, 0, // min/max aspect: unused
            0, 0, // base_width, base_height
            0, // win_gravity
        ];
        let mut data = Vec::with_capacity(hints.len() * 4);
        for v in hints {
            data.extend_from_slice(&v.to_ne_bytes());
        }
        self.conn.change_property(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NORMAL_HINTS,
            AtomEnum::WM_SIZE_HINTS,
            32,
            hints.len() as u32,
            &data,
        )?;
        self.conn.flush()?;
        Ok(())
    }

    pub fn window_title(&self, win: Window) -> Option<String> {
        let reply = self
            .conn
            .get_property(false, win, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 1024)
            .ok()?
            .reply()
            .ok()?;
        if reply.value.is_empty() {
            return None;
        }
        Some(String::from_utf8_lossy(&reply.value).into_owned())
    }

    fn find_by_title_rec(&self, win: Window, title: &str, depth: u32) -> Option<Window> {
        if depth > 8 {
            return None;
        }
        if self.window_title(win).as_deref() == Some(title) {
            return Some(win);
        }
        let reply = self.conn.query_tree(win).ok()?.reply().ok()?;
        for child in reply.children {
            if let Some(found) = self.find_by_title_rec(child, title, depth + 1) {
                return Some(found);
            }
        }
        None
    }

    /// Depth-first search from the root for a window with this WM_NAME.
    pub fn find_window_by_title(&self, title: &str) -> Option<Window> {
        let root = self.root();
        self.find_by_title_rec(root, title, 0)
    }

    /// Absolute (root-relative) geometry of a window.
    /// NOTE: the window ORIGIN (0,0) is translated, not the
    /// parent-relative position — passing g.x/g.y would double-count
    /// the window position (a previous bug: clicks landed +100,+100 off
    /// for a window at (100,100), so small widgets missed every click).
    pub fn window_abs_geometry(&self, win: Window) -> Option<(i16, i16, u16, u16)> {
        let g = self.conn.get_geometry(win).ok()?.reply().ok()?;
        let t = self
            .conn
            .translate_coordinates(win, self.root(), 0, 0)
            .ok()?
            .reply()
            .ok()?;
        Some((t.dst_x, t.dst_y, g.width, g.height))
    }

    /// Port of test-driver/send_delete.c: send WM_DELETE_WINDOW.
    pub fn send_wm_delete(&self, win: Window) -> Result<(), Box<dyn std::error::Error>> {
        let event = ClientMessageEvent {
            response_type: CLIENT_MESSAGE_EVENT,
            format: 32,
            sequence: 0,
            window: win,
            type_: self.wm_protocols,
            data: ClientMessageData::from([self.wm_delete, x11rb::CURRENT_TIME, 0, 0, 0]),
        };
        self.conn
            .send_event(false, win, EventMask::NO_EVENT, event)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Screenshot of a drawable as RGB. Handles 24-bit depth (4 bytes/px).
    pub fn get_image_rgb(
        &self,
        drawable: Drawable,
        x: i16,
        y: i16,
        w: u16,
        h: u16,
    ) -> Result<Image, Box<dyn std::error::Error>> {
        let reply = self
            .conn
            .get_image(ImageFormat::Z_PIXMAP, drawable, x, y, w, h, u32::MAX)?
            .reply()?;
        let lsb = self.image_lsb_first();
        let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
        match reply.depth {
            24 | 32 => {
                for px in reply.data.as_chunks::<4>().0 {
                    if lsb {
                        rgb.push(px[2]);
                        rgb.push(px[1]);
                        rgb.push(px[0]);
                    } else {
                        rgb.push(px[1]);
                        rgb.push(px[2]);
                        rgb.push(px[3]);
                    }
                }
            }
            _ => {
                return Err(format!("unsupported GetImage depth {}", reply.depth).into());
            }
        }
        Ok(Image {
            width: w as u32,
            height: h as u32,
            rgb,
        })
    }

    /// Upload RGBA pixels as a ZPixmap image (icons). Depth 24/32 only.
    #[allow(clippy::too_many_arguments)]
    pub fn put_rgba(
        &self,
        drawable: Drawable,
        gc: Gcontext,
        dst_x: i16,
        dst_y: i16,
        rgba: &[u8],
        w: u16,
        h: u16,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let lsb = self.image_lsb_first();
        let mut data = Vec::with_capacity((w as usize) * (h as usize) * 4);
        for px in rgba.as_chunks::<4>().0 {
            if lsb {
                data.push(px[2]);
                data.push(px[1]);
                data.push(px[0]);
                data.push(0);
            } else {
                data.push(0);
                data.push(px[0]);
                data.push(px[1]);
                data.push(px[2]);
            }
        }
        self.conn.put_image(
            ImageFormat::Z_PIXMAP,
            drawable,
            gc,
            w,
            h,
            dst_x,
            dst_y,
            0,
            self.root_depth(),
            &data,
        )?;
        Ok(())
    }

    /// Keysym for a keycode (first keysym of the mapping), like XLookupString.
    pub fn keysym_for_keycode(&self, keycode: u8) -> u32 {
        match self.conn.get_keyboard_mapping(keycode, 1) {
            Ok(c) => match c.reply() {
                Ok(r) => r.keysyms.first().copied().unwrap_or(0),
                Err(_) => 0,
            },
            Err(_) => 0,
        }
    }
}

/// A drawing context bound to one window + GC + core font, with a
/// colour cache. Widgets draw through this, never through raw x11rb.
pub struct DrawCtx<'a> {
    pub x: &'a X11,
    pub drawable: Window,
    pub gc: Gcontext,
    pub font: Font,
    colors: RefCell<HashMap<(u8, u8, u8), u32>>,
    /// Scaled fonts opened by `bind_scaled_font`, keyed by
    /// (pixel size, bold). Process-lifetime, like the C++ cache.
    scaled_fonts: RefCell<HashMap<(i32, bool), (Font, FontMetrics)>>,
    /// The font currently bound into the GC (starts as `font`).
    /// `text_width` measures with this font, so it stays correct
    /// after a scaled draw.
    current_font: RefCell<Font>,
}

impl<'a> DrawCtx<'a> {
    pub fn new(x: &'a X11, drawable: Window, gc: Gcontext, font: Font) -> Self {
        DrawCtx {
            x,
            drawable,
            gc,
            font,
            colors: RefCell::new(HashMap::new()),
            scaled_fonts: RefCell::new(HashMap::new()),
            current_font: RefCell::new(font),
        }
    }

    pub fn color(&self, r: u8, g: u8, b: u8) -> u32 {
        if let Some(&px) = self.colors.borrow().get(&(r, g, b)) {
            return px;
        }
        let px = self.x.alloc_color(r, g, b).unwrap_or(0);
        self.colors.borrow_mut().insert((r, g, b), px);
        px
    }

    fn set_fg(&self, r: u8, g: u8, b: u8) {
        let px = self.color(r, g, b);
        let _ = self
            .x
            .conn
            .change_gc(self.gc, &ChangeGCAux::new().foreground(px));
    }

    pub fn clear(&self, r: u8, g: u8, b: u8, w: u16, h: u16) {
        self.fill_rect(0, 0, w, h, r, g, b);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn fill_rect(&self, x: i16, y: i16, w: u16, h: u16, r: u8, g: u8, b: u8) {
        if w == 0 || h == 0 {
            return;
        }
        self.set_fg(r, g, b);
        let _ = self.x.conn.poly_fill_rectangle(
            self.drawable,
            self.gc,
            &[Rectangle {
                x,
                y,
                width: w,
                height: h,
            }],
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_rect(&self, x: i16, y: i16, w: u16, h: u16, r: u8, g: u8, b: u8) {
        if w == 0 || h == 0 {
            return;
        }
        self.set_fg(r, g, b);
        let _ = self.x.conn.poly_rectangle(
            self.drawable,
            self.gc,
            &[Rectangle {
                x,
                y,
                width: w,
                height: h,
            }],
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_line(&self, x1: i16, y1: i16, x2: i16, y2: i16, r: u8, g: u8, b: u8) {
        self.set_fg(r, g, b);
        let _ = self
            .x
            .conn
            .poly_segment(self.drawable, self.gc, &[Segment { x1, y1, x2, y2 }]);
    }

    /// Set the GC line width for subsequent outline draws
    /// (`DrawTarget::set_line_width` on the adapter).
    pub fn set_line_width(&self, width: u32) {
        let _ = self
            .x
            .conn
            .change_gc(self.gc, &ChangeGCAux::new().line_width(width.max(1)));
    }

    /// Fill an elliptical arc sector (angles in 64ths of a degree,
    /// as in Xlib). Used by the `DrawTarget` adapter for the polished
    /// rounded-rect bodies the real widgets draw.
    #[allow(clippy::too_many_arguments)]
    pub fn fill_arc(
        &self,
        x: i16,
        y: i16,
        w: u16,
        h: u16,
        angle1: i32,
        angle2: i32,
        r: u8,
        g: u8,
        b: u8,
    ) {
        if w == 0 || h == 0 {
            return;
        }
        self.set_fg(r, g, b);
        let _ = self.x.conn.poly_fill_arc(
            self.drawable,
            self.gc,
            &[Arc {
                x,
                y,
                width: w,
                height: h,
                angle1: angle1 as i16,
                angle2: angle2 as i16,
            }],
        );
    }

    /// Draw an elliptical arc outline (angles in 64ths of a degree).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_arc(
        &self,
        x: i16,
        y: i16,
        w: u16,
        h: u16,
        angle1: i32,
        angle2: i32,
        r: u8,
        g: u8,
        b: u8,
    ) {
        if w == 0 || h == 0 {
            return;
        }
        self.set_fg(r, g, b);
        let _ = self.x.conn.poly_arc(
            self.drawable,
            self.gc,
            &[Arc {
                x,
                y,
                width: w,
                height: h,
                angle1: angle1 as i16,
                angle2: angle2 as i16,
            }],
        );
    }

    pub fn draw_point(&self, x: i16, y: i16, r: u8, g: u8, b: u8) {
        self.set_fg(r, g, b);
        let _ =
            self.x
                .conn
                .poly_point(CoordMode::ORIGIN, self.drawable, self.gc, &[Point { x, y }]);
    }

    /// Draw many points in one request (canvas grid dots).
    pub fn draw_points(&self, pts: &[(i16, i16)], r: u8, g: u8, b: u8) {
        if pts.is_empty() {
            return;
        }
        self.set_fg(r, g, b);
        let points: Vec<Point> = pts.iter().map(|(x, y)| Point { x: *x, y: *y }).collect();
        let _ = self
            .x
            .conn
            .poly_point(CoordMode::ORIGIN, self.drawable, self.gc, &points);
    }

    pub fn text_width(&self, text: &str) -> i32 {
        self.x.text_width(*self.current_font.borrow(), text)
    }

    /// Draw text with the GC font; the GC font must be set by the caller
    /// (see `bind_font`). Uses PolyText8, not ImageText8: ImageText8
    /// paints the text extent with the GC *background* colour, and this
    /// GC's background defaults to pixel 1 (near-black), so every string
    /// rendered as a solid black bar with the glyphs invisible inside
    /// it (palette names, headers, demo labels). PolyText8 draws only
    /// the glyphs in the foreground colour, like C++ XDrawString.
    pub fn draw_text(&self, x: i16, y: i16, text: &str, r: u8, g: u8, b: u8) {
        if text.is_empty() {
            return;
        }
        self.set_fg(r, g, b);
        // PolyText8 items: per element, a length byte (1..=254), a
        // DELTA byte (horizontal shift in pixels, 0 here), then that
        // many string bytes; 255 introduces a font change. The delta
        // byte is mandatory: without it the server eats the first
        // character as the delta and reads past the end of short
        // strings (BadLength drops longer ones entirely) — the first
        // version of this function omitted it and every label lost its
        // first character.
        // Chunk long strings so no element exceeds 254 bytes.
        let bytes = text.as_bytes();
        let mut items: Vec<u8> = Vec::with_capacity(bytes.len() * 2 + bytes.len() / 254 + 1);
        for chunk in bytes.chunks(254) {
            items.push(chunk.len() as u8);
            items.push(0);
            items.extend_from_slice(chunk);
        }
        let _ = self.x.conn.poly_text8(self.drawable, self.gc, x, y, &items);
    }

    /// Bind the core font into this GC (needed for `poly_text8`).
    pub fn bind_font(&self) {
        let _ = self
            .x
            .conn
            .change_gc(self.gc, &ChangeGCAux::new().font(self.font));
        *self.current_font.borrow_mut() = self.font;
    }

    /// Bind a scaled font (`px` pixels, bold when `bold`) into the GC
    /// and return its metrics. The misc-fixed XLFD is scalable, so the
    /// requested size loads exactly; bitmap fallbacks (the only sizes
    /// the server has: bold 13/14/15/18/20, medium 13/18/20) and
    /// `fixed` cover a server without the scalable face. Results are
    /// cached per (px, bold). `None` when nothing loads, in which case
    /// the previously bound font stays active.
    pub fn bind_scaled_font(&self, px: i32, bold: bool) -> Option<FontMetrics> {
        if let Some(&(font, metrics)) =
            self.scaled_fonts.borrow().get(&(px, bold))
        {
            let _ = self
                .x
                .conn
                .change_gc(self.gc, &ChangeGCAux::new().font(font));
            *self.current_font.borrow_mut() = font;
            return Some(metrics);
        }
        let weight = if bold { "bold" } else { "medium" };
        let mut candidates: Vec<String> = vec![format!(
            "-misc-fixed-{weight}-r-normal--{px}-*-75-75-c-*-iso8859-1"
        )];
        let bitmaps: &[i32] = if bold {
            &[18, 20, 15, 14, 13]
        } else {
            &[20, 18, 13]
        };
        for size in bitmaps {
            candidates.push(format!(
                "-misc-fixed-{weight}-r-normal--{size}-120-100-100-c-60-iso8859-1"
            ));
        }
        candidates.push("fixed".to_string());
        for name in &candidates {
            let Ok(fid) = self.x.conn.generate_id() else {
                continue;
            };
            let Ok(cookie) = self.x.conn.open_font(fid, name.as_bytes()) else {
                continue;
            };
            if cookie.check().is_err() {
                continue;
            }
            let Ok(reply) = self.x.conn.query_font(fid) else {
                continue;
            };
            let Ok(reply) = reply.reply() else {
                continue;
            };
            let metrics = FontMetrics {
                ascent: reply.font_ascent as i32,
                descent: reply.font_descent as i32,
                char_width: reply.max_bounds.character_width as i32,
            };
            let _ = self
                .x
                .conn
                .change_gc(self.gc, &ChangeGCAux::new().font(fid));
            self.scaled_fonts
                .borrow_mut()
                .insert((px, bold), (fid, metrics));
            *self.current_font.borrow_mut() = fid;
            return Some(metrics);
        }
        None
    }

    pub fn put_rgba(&self, dst_x: i16, dst_y: i16, rgba: &[u8], w: u16, h: u16) {
        let _ = self
            .x
            .put_rgba(self.drawable, self.gc, dst_x, dst_y, rgba, w, h);
    }

    pub fn flush(&self) {
        let _ = self.x.conn.flush();
    }
}

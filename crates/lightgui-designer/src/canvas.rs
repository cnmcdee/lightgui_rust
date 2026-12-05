//! XFrame-native canvas: the designer canvas is a `GtkDrawingArea`
//! (double-buffered FALSE) whose GDK-managed X window is drawn on with
//! x11rb by the pure-X11 core below — a port of `xframe_canvas_core.cpp`
//! (lightgui f2effa0), itself ported from the standalone layout
//! (`widgets/layout/main_layout.cpp`). No GtkSocket, no foreign window:
//! the socket design killed the whole app with an untrapped
//! XInputExtension BadWindow error on toplevel close, so the canvas is a
//! normal GDK-managed window.
//!
//! The placed widgets are the real XFrame widgets
//! (`xframe_widgets::create`, all 562 registry names), drawn through
//! `CtxTarget` exactly like the standalone layout drew them. GTK signals
//! on the DrawingArea (draw, button-press/release, motion, key-press)
//! drive the core; the core never polls X itself (GDK owns the event
//! queue on its own connection — the core draws through a second x11rb
//! connection to the same display, which is fine for drawing).
//!
//! Interaction (same constants as the C core): 16px handles with an 8px
//! hit pad, 450ms double-click (checked before drag), 8px drag
//! threshold — a double-click jiggles, so sub-8px motion must not move
//! the widget out from under the second press.

use crate::codeview::refresh_code_view;
use crate::inspector::refresh_props;
use crate::state::{App, Placed, Shared};
use gtk::prelude::*;
use lightgui_core::model::{Project, Widget as ModelWidget};
use lightgui_core::{common_props, find_prop, props_for};
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use xframe_common::registry;
use xframe_common::style::FONT_DEFAULT;
use xframe_common::target::CtxTarget;
use xframe_common::x11::{DrawCtx, X11};
use xframe_core::{Srgb, StyleManager};

/// Handles are drawn 16px; the hit test pads them by 8px on every side
/// (a 32x32 grab target).
const HANDLE_SIZE: i32 = 13;
const HANDLE_HIT_PAD: i32 = 8;
/// Drag threshold: ignore sub-8px jitter so a double-click does not
/// shift the widget out from under the second press.
const DRAG_THRESHOLD: i32 = 8;
/// Double-click rule: two presses within 450ms on the same widget.
const DBLCLICK_MS: u128 = 450;
const MIN_W: i32 = 24;
const MIN_H: i32 = 16;

// ------------------------------------------------------------ backend

/// The X11 side of the embedded canvas (mirrors the C++
/// `XFrameCanvasCore` fields). Owned by `App`; the `DrawCtx` is built
/// fresh for each redraw from these fields.
pub struct CanvasBackend {
    pub ready: bool,
    pub x11: Option<Rc<X11>>,
    pub xid: u32,
    pub gc: u32,
    pub sel_gc: u32,
    pub font: u32,
    pub styles: StyleManager,
    /// Open X font ids by XLFD name, so a per-widget font is opened
    /// once (at style refresh) and rebound into the GC on every redraw
    /// without reopening it.
    pub font_ids: HashMap<String, u32>,
    /// Registry index of the widget the palette selected for placement
    /// (-1 = none). In-process now — no selection file.
    pub sel_type: i32,
    pub sel_name: String,
    /// Canvas clear colour (project background, else the UI theme).
    pub bg_rgb: (u8, u8, u8),
    pub win_w: i32,
    pub win_h: i32,
    pub handles_on: bool,
    pub dragging: bool,
    pub handle_drag: bool,
    pub drag_handle: i32,
    pub grab_dx: i32,
    pub grab_dy: i32,
    pub press_x: i32,
    pub press_y: i32,
    pub drag_active: bool,
    pub drag_start_x: i32,
    pub drag_start_y: i32,
    pub last_press_ms: u128,
    pub last_press_id: i64,
    pub t0: Instant,
}

/// `default` / `dark` styles, exactly as registered by every C++ demo
/// main (`add_style_ex`, C++ arg order fill/outline/line/text/radius/
/// linewidth/font — the Rust `add_style_ex` takes the same order).
fn register_styles(styles: &mut StyleManager) {
    styles.add_style_ex(
        "default",
        Srgb::new(225, 225, 225),
        Srgb::new(120, 120, 120),
        Srgb::new(60, 60, 60),
        Srgb::new(20, 20, 20),
        6,
        1,
        FONT_DEFAULT,
    );
    styles.add_style_ex(
        "dark",
        Srgb::new(45, 45, 48),
        Srgb::new(20, 20, 22),
        Srgb::new(200, 200, 200),
        Srgb::new(240, 240, 240),
        6,
        1,
        FONT_DEFAULT,
    );
}

pub fn canvas_backend() -> CanvasBackend {
    let mut styles = StyleManager::new();
    register_styles(&mut styles);
    styles.set_active_style_by_name("default");
    CanvasBackend {
        ready: false,
        x11: None,
        xid: 0,
        gc: 0,
        sel_gc: 0,
        font: 0,
        styles,
        font_ids: HashMap::new(),
        sel_type: -1,
        sel_name: String::new(),
        bg_rgb: (255, 255, 255),
        win_w: 800,
        win_h: 600,
        handles_on: false,
        dragging: false,
        handle_drag: false,
        drag_handle: -1,
        grab_dx: 0,
        grab_dy: 0,
        press_x: 0,
        press_y: 0,
        drag_active: false,
        drag_start_x: 0,
        drag_start_y: 0,
        last_press_ms: 0,
        last_press_id: -1,
        t0: Instant::now(),
    }
}

/// XLFD candidate chain for a per-widget font (mirror of the C++
/// `font_xlfd_for` chain): family/size/weight/slant, oblique fallback
/// for italic, style dropped, then `fixed` at the requested size.
/// A full XLFD in `family` is used verbatim first.
fn font_candidates(family: &str, size: i32, bold: bool, italic: bool) -> Vec<String> {
    let fam = family.trim().to_ascii_lowercase();
    let weight = if bold { "bold" } else { "medium" };
    let slant = if italic { "i" } else { "r" };
    let mut out = Vec::new();
    let base: &str = if fam.starts_with('-') {
        out.push(family.trim().to_string());
        "fixed"
    } else if fam.is_empty() {
        "fixed"
    } else {
        fam.as_str()
    };
    out.push(format!("-*-{base}-{weight}-{slant}-normal--{size}-*"));
    if italic {
        out.push(format!("-*-{base}-{weight}-o-normal--{size}-*"));
    }
    if base != "fixed" {
        out.push(format!("-*-{base}-medium-r-normal--{size}-*"));
        out.push(format!("-*-fixed-{weight}-{slant}-normal--{size}-*"));
        if italic {
            out.push(format!("-*-fixed-{weight}-o-normal--{size}-*"));
        }
    }
    out.push(format!("-*-fixed-medium-r-normal--{size}-*"));
    out
}

/// Clamp a size to an item's min/max constraint props (0 = unset) and
/// the 24x16 core minimums.
fn clamp_size(item: &Placed, w: i32, h: i32) -> (i32, i32) {
    let p = |name: &str| -> i32 {
        item.model
            .props
            .get(name)
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0)
    };
    let (mut w, mut h) = (
        w.max(p("min-width")).max(MIN_W),
        h.max(p("min-height")).max(MIN_H),
    );
    if p("max-width") > 0 {
        w = w.min(p("max-width"));
    }
    if p("max-height") > 0 {
        h = h.min(p("max-height"));
    }
    (w, h)
}

/// Clamp an item's current size to its constraints (called when a
/// min/max prop changes). Redraws only when the size actually changes.
fn clamp_item_to_constraints(app: &Shared, id: u64) {
    let mut a = app.borrow_mut();
    let Some(i) = a.find_index(id) else {
        return;
    };
    let (w, h) = clamp_size(&a.items[i], a.items[i].model.width, a.items[i].model.height);
    if w != a.items[i].model.width || h != a.items[i].model.height {
        let (x, y) = (a.items[i].model.x, a.items[i].model.y);
        a.items[i].model.width = w;
        a.items[i].model.height = h;
        a.items[i].wdg.set_bounds(x, y, w, h);
        write_state(&a);
        drop(a);
        redraw_canvas(app);
    }
}

/// Resize a widget to fit its caption/text (Phase 1 AutoSize): width =
/// longest line + 16, height = (ascent+descent) * lines + 8, clamped
/// to the constraints and the 24x16 core minimums. No-op when the
/// widget has no text.
fn apply_autosize(app: &Shared, id: u64) {
    let mut a = app.borrow_mut();
    let Some(i) = a.find_index(id) else {
        return;
    };
    let text = a.items[i].wdg.text().to_string();
    if text.is_empty() {
        return;
    }
    let style_name = a.items[i].style_name.clone();
    let style = a.backend.styles.resolve(&style_name);
    let lines: Vec<&str> = text.split('\n').collect();
    let (ascent, descent) = match style.font_metrics {
        Some(m) => (m.ascent, m.descent),
        None => (11, 3),
    };
    let mut w = 0i32;
    for line in &lines {
        w = w.max(style.text_width(line));
    }
    w += 16;
    let h = (ascent + descent) * lines.len() as i32 + 8;
    let (w, h) = clamp_size(&a.items[i], w, h);
    let (x, y) = (a.items[i].model.x, a.items[i].model.y);
    a.items[i].model.width = w;
    a.items[i].model.height = h;
    a.items[i].wdg.set_bounds(x, y, w, h);
    write_state(&a);
    drop(a);
    redraw_canvas(app);
}

// ------------------------------------------------------------ colours

/// Parse a designer colour: `"#rrggbb"`, `"#rgb"`, `"rgb(r,g,b)"`, or a
/// basic colour name. Loaded .fdj files may carry any form; the designer
/// canonicalises Color props to `rgb(...)`. Port of the C++ generator
/// `parse_color`.
pub fn parse_color(v: &str) -> Option<(i32, i32, i32)> {
    let s = v.trim();
    if s.is_empty() {
        return None;
    }
    let low = s.to_ascii_lowercase();
    let named: Option<(i32, i32, i32)> = match low.as_str() {
        "black" => Some((0, 0, 0)),
        "white" => Some((255, 255, 255)),
        "red" => Some((255, 0, 0)),
        "green" => Some((0, 128, 0)),
        "blue" => Some((0, 0, 255)),
        "yellow" => Some((255, 255, 0)),
        "cyan" => Some((0, 255, 255)),
        "magenta" => Some((255, 0, 255)),
        "gray" | "grey" => Some((128, 128, 128)),
        "orange" => Some((255, 165, 0)),
        "purple" => Some((128, 0, 128)),
        _ => None,
    };
    if let Some(c) = named {
        return Some(c);
    }
    if let Some(h) = s.strip_prefix("#") {
        if !h.is_ascii() {
            return None;
        }
        let h = if h.len() == 3 {
            let b = h.as_bytes();
            format!(
                "{}{}{}{}{}{}",
                b[0] as char, b[0] as char, b[1] as char, b[1] as char, b[2] as char, b[2] as char
            )
        } else {
            h.to_string()
        };
        if h.len() != 6 {
            return None;
        }
        let r = i32::from_str_radix(&h[0..2], 16).ok()?;
        let g = i32::from_str_radix(&h[2..4], 16).ok()?;
        let b = i32::from_str_radix(&h[4..6], 16).ok()?;
        return Some((r, g, b));
    }
    if low.starts_with("rgb(") && s.ends_with(")") {
        let inner = &s[4..s.len() - 1];
        let parts: Vec<&str> = inner.split(",").collect();
        if parts.len() < 3 {
            return None;
        }
        let r = parts[0].trim().parse::<i32>().ok()?;
        let g = parts[1].trim().parse::<i32>().ok()?;
        let b = parts[2].trim().parse::<i32>().ok()?;
        let clamp = |v: i32| v.clamp(0, 255);
        return Some((clamp(r), clamp(g), clamp(b)));
    }
    None
}

// ------------------------------------------------------------ state file

/// Where the canvas rewrites its placed-widget state after every
/// mutation (mirrors the C core `xframe_core_state_path`).
pub fn canvas_state_path() -> std::path::PathBuf {
    std::env::var("LIGHTGUI_XFRAME_STATE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("/tmp/lightgui-xframe-canvas-state.txt"))
}

fn write_state(a: &App) {
    let mut text = String::new();
    for p in &a.items {
        text.push_str(&format!(
            "{} {} {} {} {} {} selected={} handles={} border={} {} {}\n",
            p.id,
            p.model.widget_type,
            p.model.x,
            p.model.y,
            p.model.width,
            p.model.height,
            if Some(p.id) == a.selected { 1 } else { 0 },
            if a.backend.handles_on && Some(p.id) == a.selected {
                1
            } else {
                0
            },
            p.border_width,
            if p.border_color.is_empty() {
                "-".to_string()
            } else {
                p.border_color.clone()
            },
            p.border_radius,
        ));
    }
    let _ = std::fs::write(canvas_state_path(), text);
}

// ------------------------------------------------------------ handles

/// Centre of a handle: corners sit on the widget corners, edge handles
/// on the edge midpoints.
fn handle_center(x: i32, y: i32, w: i32, h: i32, hi: usize) -> (i32, i32) {
    let cx = x + w / 2;
    let cy = y + h / 2;
    let xs = [x, cx, x + w, x + w, x + w, cx, x, x];
    let ys = [y, y, y, cy, y + h, y + h, y + h, cy];
    (xs[hi], ys[hi])
}

fn handle_rect(x: i32, y: i32, w: i32, h: i32, hi: usize) -> (i32, i32) {
    let (cx, cy) = handle_center(x, y, w, h, hi);
    (cx - HANDLE_SIZE / 2, cy - HANDLE_SIZE / 2)
}

fn handle_at(a: &App, mx: i32, my: i32) -> Option<usize> {
    if !a.backend.handles_on {
        return None;
    }
    let sel = a.selected?;
    let p = a.items.iter().find(|it| it.id == sel)?;
    for hi in 0..8 {
        let (hx, hy) = handle_rect(p.model.x, p.model.y, p.model.width, p.model.height, hi);
        if mx >= hx - HANDLE_HIT_PAD
            && mx <= hx + HANDLE_SIZE + HANDLE_HIT_PAD
            && my >= hy - HANDLE_HIT_PAD
            && my <= hy + HANDLE_SIZE + HANDLE_HIT_PAD
        {
            return Some(hi);
        }
    }
    None
}

fn apply_handle_drag(p: &mut Placed, hi: usize, dx: i32, dy: i32) {
    let (mut x, mut y, mut w, mut h) = (p.model.x, p.model.y, p.model.width, p.model.height);
    match hi {
        0 => {
            x += dx;
            y += dy;
            w -= dx;
            h -= dy;
        }
        1 => {
            y += dy;
            h -= dy;
        }
        2 => {
            y += dy;
            w += dx;
            h -= dy;
        }
        3 => {
            w += dx;
        }
        4 => {
            w += dx;
            h += dy;
        }
        5 => {
            h += dy;
        }
        6 => {
            x += dx;
            w -= dx;
            h += dy;
        }
        _ => {
            x += dx;
            w -= dx;
        }
    }
    if w < MIN_W {
        w = MIN_W;
    }
    if h < MIN_H {
        h = MIN_H;
    }
    if x < 0 {
        x = 0;
    }
    if y < 0 {
        y = 0;
    }
    p.model.x = x;
    p.model.y = y;
    p.model.width = w;
    p.model.height = h;
    p.wdg.set_bounds(x, y, w, h);
}

// ------------------------------------------------------------ X11 setup

extern "C" {
    fn gdk_x11_window_get_xid(window: *mut std::ffi::c_void) -> u64;
}

/// The DrawingArea X window id, via GDK (the area is a normal
/// GDK-managed window — this only reads its id, it creates nothing).
fn drawing_area_xid(area: &gtk::DrawingArea) -> Option<u32> {
    let w = area.window()?;
    let xid = unsafe { gdk_x11_window_get_xid(w.as_ptr() as *mut _) };
    if xid == 0 {
        None
    } else {
        Some(xid as u32)
    }
}

/// Realize hook: the area now has an X window, so the core can attach.
/// Runs once (guarded by `ready`).
pub fn realize_canvas(app: &Shared) {
    let xid = {
        let a = app.borrow();
        if a.backend.ready {
            return;
        }
        match drawing_area_xid(&a.canvas_area) {
            Some(x) => x,
            None => {
                eprintln!("xframe-canvas: area has no XID");
                return;
            }
        }
    };
    let x11 = match X11::connect() {
        Ok(x) => Rc::new(x),
        Err(e) => {
            eprintln!("xframe-canvas: X11 connect failed: {e}");
            return;
        }
    };
    let gc = match x11.conn.generate_id() {
        Ok(id) => id,
        Err(_) => return,
    };
    let _ = x11.conn.create_gc(gc, xid, &CreateGCAux::new());
    let sel_gc = match x11.conn.generate_id() {
        Ok(id) => id,
        Err(_) => return,
    };
    let _ = x11.conn.create_gc(
        sel_gc,
        xid,
        &CreateGCAux::new().line_style(LineStyle::ON_OFF_DASH),
    );
    let font = match x11.open_font(&[FONT_DEFAULT, "fixed"]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("xframe-canvas: no font: {e}");
            0
        }
    };
    {
        let mut a = app.borrow_mut();
        a.backend.x11 = Some(x11.clone());
        a.backend.xid = xid;
        a.backend.gc = gc;
        a.backend.sel_gc = sel_gc;
        a.backend.font = font;
        a.backend.ready = true;
        let (w, h) = (
            a.canvas_area.allocated_width(),
            a.canvas_area.allocated_height(),
        );
        if w > 0 {
            a.backend.win_w = w;
        }
        if h > 0 {
            a.backend.win_h = h;
        }
    }
    // Resolve the style fonts through the live target (without this,
    // draw_text draws no text — same as the standalone layout).
    {
        let mut a = app.borrow_mut();
        let x11 = a.backend.x11.clone().unwrap();
        let ctx = DrawCtx::new(&x11, xid, gc, font);
        ctx.bind_font();
        let mut target = CtxTarget::new(&ctx);
        if !a.backend.styles.resolve_font("default", &mut target)
            && !a.backend.styles.resolve_font("dark", &mut target)
        {
            eprintln!("xframe-canvas: warning: no font resolved, labels will be blank");
        }
    }
    redraw_canvas(app);
}

/// Redraw the whole canvas: background, dotted grid, every placed
/// widget, then the selection outline + handles. No-op until realized.
pub fn redraw_canvas(app: &Shared) {
    let mut a = app.borrow_mut();
    if !a.backend.ready {
        return;
    }
    let Some(x11) = a.backend.x11.clone() else {
        return;
    };
    let (xid, gc, sel_gc, win_w, win_h, bg) = (
        a.backend.xid,
        a.backend.gc,
        a.backend.sel_gc,
        a.backend.win_w,
        a.backend.win_h,
        a.backend.bg_rgb,
    );
    let font = a.backend.font;
    let ctx = DrawCtx::new(&x11, xid, gc, font);
    ctx.bind_font();
    ctx.clear(bg.0, bg.1, bg.2, win_w as u16, win_h as u16);
    let mut pts = Vec::new();
    let mut gx = 24;
    while gx < win_w {
        let mut gy = 24;
        while gy < win_h {
            pts.push((gx as i16, gy as i16));
            gy += 24;
        }
        gx += 24;
    }
    ctx.draw_points(&pts, 225, 225, 228);
    {
        let mut target = CtxTarget::new(&ctx);
        let a = &mut *a;
        let (items, backend) = (&a.items, &mut a.backend);
        let styles = &mut backend.styles;
        for p in items.iter() {
            if !p.style_name.is_empty() {
                // Resolve the per-widget style's font (fills its metrics
                // on first use and binds the GC font) and rebind it on
                // later redraws, when resolve_font returns early on the
                // cached metrics. Without this a widget with a custom
                // background/border draws no label text at all.
                let font_name = styles.resolve(&p.style_name).font_name;
                styles.resolve_font(&p.style_name, &mut target);
                if !font_name.is_empty() {
                    let fid = match backend.font_ids.get(&font_name) {
                        Some(fid) => Some(*fid),
                        None => match x11.open_font(&[font_name.as_str(), "fixed", "helvetica"]) {
                            Ok(fid) => {
                                backend.font_ids.insert(font_name.clone(), fid);
                                Some(fid)
                            }
                            Err(_) => None,
                        },
                    };
                    if let Some(fid) = fid {
                        let _ = x11.conn.change_gc(gc, &ChangeGCAux::new().font(fid));
                    }
                }
            }
            p.wdg.draw(&mut target, styles);
        }
    }
    // Restore the default canvas font for the selection outline.
    ctx.bind_font();
    if let Some(sel) = a.selected {
        if let Some(p) = a.items.iter().find(|it| it.id == sel) {
            let (px, py, pw, ph) = (p.model.x, p.model.y, p.model.width, p.model.height);
            let handles_on = a.backend.handles_on;
            let _ = x11.conn.change_gc(
                sel_gc,
                &ChangeGCAux::new().foreground(ctx.color(37, 99, 235)),
            );
            let _ = x11.conn.poly_rectangle(
                xid,
                sel_gc,
                &[Rectangle {
                    x: (px - 2) as i16,
                    y: (py - 2) as i16,
                    width: (pw + 4) as u16,
                    height: (ph + 4) as u16,
                }],
            );
            if handles_on {
                for hi in 0..8 {
                    let (hx, hy) = handle_rect(px, py, pw, ph, hi);
                    ctx.fill_rect(
                        hx as i16,
                        hy as i16,
                        HANDLE_SIZE as u16,
                        HANDLE_SIZE as u16,
                        255,
                        127,
                        0,
                    );
                    ctx.draw_rect(
                        hx as i16,
                        hy as i16,
                        (HANDLE_SIZE - 1) as u16,
                        (HANDLE_SIZE - 1) as u16,
                        0,
                        0,
                        0,
                    );
                }
            }
        }
    }
    ctx.flush();
}

/// Resize the canvas area (and the core) to the project window size.
pub fn set_canvas_size(app: &Shared, w: i32, h: i32) {
    let (w, h) = (w.max(50), h.max(50));
    {
        let mut a = app.borrow_mut();
        a.canvas_area.set_size_request(w, h);
        a.backend.win_w = w;
        a.backend.win_h = h;
    }
    redraw_canvas(app);
}

/// Set the canvas clear colour from a CSS colour string (`""` = the
/// current UI theme background). Does not touch the project.
pub fn set_canvas_background(app: &Shared, raw: &str) {
    let css = if raw.is_empty() {
        lightgui_support::theme::theme_current().background
    } else {
        raw.to_string()
    };
    if let Some((r, g, b)) = parse_color(&css) {
        app.borrow_mut().backend.bg_rgb = (r as u8, g as u8, b as u8);
    }
    redraw_canvas(app);
}

// ------------------------------------------------------------ input

/// Button press on the canvas. Ports `xframe_core_button_press`:
/// handle grab first, then the double-click check (before drag), then
/// select + arm a drag; an empty click clears the selection and places
/// the pending palette widget, if any.
pub fn canvas_button_press(app: &Shared, x: i32, y: i32, button: u32) {
    if button != 1 {
        return;
    }
    // Bind the hit first: the temporary Ref from app.borrow() lives
    // for the whole if-let statement, so a borrow_mut() inside its
    // body would panic ("RefCell already borrowed") — and a panic in
    // a GTK signal trampoline cannot unwind, aborting the designer.
    let hi = handle_at(&app.borrow(), x, y);
    if let Some(hi) = hi {
        let mut a = app.borrow_mut();
        a.backend.handle_drag = true;
        a.backend.drag_handle = hi as i32;
        a.backend.drag_start_x = x;
        a.backend.drag_start_y = y;
        return;
    }
    // Topmost placed widget containing the point.
    let hit = {
        let a = app.borrow();
        a.items
            .iter()
            .rev()
            .find(|p| {
                x >= p.model.x
                    && x <= p.model.x + p.model.width
                    && y >= p.model.y
                    && y <= p.model.y + p.model.height
            })
            .map(|p| p.id)
    };
    let t = app.borrow().backend.t0.elapsed().as_millis();
    if let Some(id) = hit {
        // Double-click rule: two presses within 450ms on the same
        // widget show the handles, regardless of a small jiggle
        // between them — the first press may drag the widget a few px;
        // the widget follows the pointer (grab offset is fixed), so the
        // second press still lands on it. Checked BEFORE drag starts.
        let dbl = {
            let a = app.borrow();
            id as i64 == a.backend.last_press_id && t - a.backend.last_press_ms < DBLCLICK_MS
        };
        {
            let mut a = app.borrow_mut();
            a.backend.last_press_ms = t;
            a.backend.last_press_id = id as i64;
            if dbl {
                a.selected = Some(id);
                a.backend.handles_on = true;
                write_state(&a);
            } else {
                a.selected = Some(id);
                a.backend.handles_on = false;
                a.backend.dragging = true;
                a.backend.drag_active = false;
                a.backend.press_x = x;
                a.backend.press_y = y;
                if let Some(i) = a.find_index(id) {
                    a.backend.grab_dx = x - a.items[i].model.x;
                    a.backend.grab_dy = y - a.items[i].model.y;
                }
                write_state(&a);
            }
        }
        redraw_canvas(app);
        refresh_props(app);
        return;
    }
    // Empty click: clear selection/handles; place the pending palette
    // widget centred on the click, if one is pending.
    let place = {
        let mut a = app.borrow_mut();
        a.backend.last_press_ms = t;
        a.backend.last_press_id = -1;
        if a.backend.handles_on || a.selected.is_some() {
            a.backend.handles_on = false;
            a.selected = None;
            write_state(&a);
        }
        if a.backend.sel_type >= 0 {
            let idx = a.backend.sel_type as usize;
            registry::WIDGETS.get(idx).map(|m| {
                (
                    m.name.to_string(),
                    x - m.default_w as i32 / 2,
                    y - m.default_h as i32 / 2,
                    m.default_w as i32,
                    m.default_h as i32,
                )
            })
        } else {
            None
        }
    };
    if let Some((name, px, py, w, h)) = place {
        place_widget(app, &name, px, py, w, h);
        // Single-placement: placing one widget disarms placement mode,
        // so the next click does not place another fresh widget.
        // Select a widget in the palette again to place another.
        {
            let mut a = app.borrow_mut();
            a.backend.sel_type = -1;
            a.backend.sel_name.clear();
        }
        // Lazarus-style sync: the code view shows the placed widget
        // at once, without pressing Generate.
        refresh_code_view(app);
    }
    redraw_canvas(app);
    refresh_props(app);
}

/// Button release on the canvas. Ports `xframe_core_button_release`.
pub fn canvas_button_release(app: &Shared, x: i32, y: i32, _button: u32) {
    let (was_drag, sel) = {
        let mut a = app.borrow_mut();
        let was = a.backend.handle_drag || a.backend.dragging;
        a.backend.dragging = false;
        a.backend.handle_drag = false;
        a.backend.drag_handle = -1;
        (was, a.selected)
    };
    if was_drag {
        {
            let a = app.borrow();
            write_state(&a);
        }
        redraw_canvas(app);
        refresh_props(app);
    }
    // Forward release to the selected widget (click states).
    if let Some(id) = sel {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.on_button_release(x, y, 1);
        }
    }
}

/// Pointer motion on the canvas. Ports `xframe_core_motion`: handle
/// drag, then move drag (gated by the 8px threshold), else hover.
pub fn canvas_motion(app: &Shared, x: i32, y: i32) {
    let dragging = {
        let a = app.borrow();
        a.backend.handle_drag || a.backend.dragging
    };
    if dragging {
        let moved = {
            let mut a = app.borrow_mut();
            if a.backend.handle_drag {
                let sel = a.selected;
                let mut moved = false;
                if let Some(sel) = sel {
                    let (dx, dy) = (x - a.backend.drag_start_x, y - a.backend.drag_start_y);
                    a.backend.drag_start_x = x;
                    a.backend.drag_start_y = y;
                    let hi = a.backend.drag_handle as usize;
                    if let Some(i) = a.find_index(sel) {
                        apply_handle_drag(&mut a.items[i], hi, dx, dy);
                        write_state(&a);
                        moved = true;
                    }
                }
                moved
            } else {
                let sel = a.selected;
                let mut moved = false;
                if let Some(sel) = sel {
                    if !a.backend.drag_active {
                        if (x - a.backend.press_x).abs() <= DRAG_THRESHOLD
                            && (y - a.backend.press_y).abs() <= DRAG_THRESHOLD
                        {
                            return;
                        }
                        a.backend.drag_active = true;
                    }
                    let (gx, gy) = (a.backend.grab_dx, a.backend.grab_dy);
                    if let Some(i) = a.find_index(sel) {
                        let (nx, ny) = ((x - gx).max(0), (y - gy).max(0));
                        let (nw, nh) = (a.items[i].model.width, a.items[i].model.height);
                        a.items[i].model.x = nx;
                        a.items[i].model.y = ny;
                        a.items[i].wdg.set_bounds(nx, ny, nw, nh);
                        write_state(&a);
                        moved = true;
                    }
                }
                moved
            }
        };
        if moved {
            redraw_canvas(app);
        }
        return;
    }
    // Forward motion to the hovered widget (hover states). No redraw
    // here, mirroring the C core.
    let mut a = app.borrow_mut();
    for p in a.items.iter_mut() {
        if p.wdg.contains(x, y) {
            p.wdg.on_motion(x, y);
        }
    }
}

/// Key press on the canvas: Delete/BackSpace/Escape only. Returns true
/// when handled (every other key must propagate to the main window).
pub fn canvas_key(app: &Shared, key: gdk::keys::Key) -> bool {
    if key == gdk::keys::constants::Delete || key == gdk::keys::constants::BackSpace {
        let sel = app.borrow().selected;
        if let Some(id) = sel {
            delete_item(app, id);
            return true;
        }
        return false;
    }
    if key == gdk::keys::constants::Escape {
        let (had, cancelled_placement) = {
            let mut a = app.borrow_mut();
            let cancelled_placement = a.backend.sel_type >= 0;
            let had = a.backend.handles_on || a.selected.is_some()
                || cancelled_placement;
            a.backend.handles_on = false;
            a.selected = None;
            // Escape also cancels an armed placement (same as clicking
            // the selected palette entry again).
            a.backend.sel_type = -1;
            a.backend.sel_name.clear();
            if had {
                write_state(&a);
            }
            (had, cancelled_placement)
        };
        if had {
            redraw_canvas(app);
            refresh_props(app);
        }
        if cancelled_placement {
            app.borrow().status("Placement cancelled");
        }
        return had;
    }
    false
}

// ------------------------------------------------------------ item ops

/// Create one widget at explicit geometry. Returns the new item id, or
/// `None` when the registry name has no creatable widget.
pub fn create_item(
    app: &Shared,
    meta: &registry::WidgetMeta,
    name: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> Option<u64> {
    let mut wdg = xframe_widgets::create(meta.name)?;
    wdg.set_bounds(x, y, w, h);
    wdg.set_text(&name);
    let id = {
        let mut a = app.borrow_mut();
        let id = a.next_id;
        a.next_id += 1;
        id
    };
    {
        let mut a = app.borrow_mut();
        a.items.push(Placed {
            id,
            model: ModelWidget {
                name,
                widget_type: meta.name.to_string(),
                x,
                y,
                width: w,
                height: h,
                props: BTreeMap::new(),
                signals: Vec::new(),
            },
            wdg,
            style_name: String::new(),
            border_width: 0,
            border_color: String::new(),
            border_radius: 0,
        });
    }
    Some(id)
}

/// Seed the model property defaults for a new widget: the label/text
/// props show the widget name, every other default comes from the
/// property table. Mirrors the old `add_widget` seeding.
fn seed_defaults(app: &Shared, id: u64, class_name: &str) {
    let defs: Vec<lightgui_core::props::PropDef> = props_for(class_name)
        .iter()
        .copied()
        .chain(common_props().iter().copied())
        .collect();
    let name = {
        let a = app.borrow();
        a.find_index(id)
            .map(|i| a.items[i].model.name.clone())
            .unwrap_or_default()
    };
    for def in defs {
        if def.name == "label" || def.name == "text" {
            let _ = set_prop(app, id, def.name, &name);
        } else if !def.def.is_empty() {
            let value = def.def.to_string();
            let _ = set_prop(app, id, def.name, &value);
        }
    }
}

/// Place one widget of the given registry class at explicit geometry
/// (canvas-click placement): create, seed, select, status.
fn place_widget(app: &Shared, class_name: &str, x: i32, y: i32, w: i32, h: i32) {
    let Some(meta) = registry::by_name(class_name) else {
        return;
    };
    let name = {
        let mut a = app.borrow_mut();
        a.next_name(class_name)
    };
    let Some(id) = create_item(app, meta, name.clone(), x, y, w, h) else {
        return;
    };
    seed_defaults(app, id, class_name);
    select_item(app, Some(id));
    let n = app.borrow().items.len();
    app.borrow()
        .status(&format!("{name} placed — {n} widget(s) on canvas"));
}

/// Add a widget of the given registry class to the canvas at the
/// cascade offset (self-test / programmatic placement). The palette
/// buttons do not call this any more: they arm a pending placement and
/// the canvas click places it.
pub fn add_widget(app: &Shared, type_key: &str) -> Option<u64> {
    let meta = registry::by_name(type_key)?;
    let (name, off) = {
        let mut a = app.borrow_mut();
        let off = 20 + (a.cascade % 8) * 24;
        a.cascade += 1;
        (a.next_name(type_key), off)
    };
    let id = create_item(
        app,
        meta,
        name.clone(),
        off,
        off,
        meta.default_w as i32,
        meta.default_h as i32,
    )?;
    seed_defaults(app, id, type_key);
    select_item(app, Some(id));
    let n = app.borrow().items.len();
    app.borrow()
        .status(&format!("{name} placed — {n} widget(s) on canvas"));
    Some(id)
}

/// Recreate one widget from a loaded project: same name and geometry,
/// with every stored property re-validated through `set_prop` as it is
/// applied. Unknown types — including every legacy GTK palette key —
/// are dropped, not migrated: .fdj is XFrame-only now.
pub fn add_widget_loaded(app: &Shared, m: &ModelWidget) -> Option<u64> {
    let meta = registry::by_name(&m.widget_type)?;
    let id = create_item(app, meta, m.name.clone(), m.x, m.y, m.width, m.height)?;
    let props_copy = m.props.clone();
    {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].model = m.clone();
            a.items[i].model.props.clear();
        }
    }
    if find_prop(&m.widget_type, "label").is_some() && !props_copy.contains_key("label") {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i]
                .model
                .props
                .insert("label".to_string(), m.name.clone());
        }
    }
    for (k, v) in &props_copy {
        if set_prop(app, id, k, v).is_err() {
            // Keep the stored value in the model even when it fails
            // validation, so a save round-trips the project unchanged.
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].model.props.insert(k.clone(), v.clone());
            }
        }
    }
    Some(id)
}

/// Remove every widget from the canvas.
pub fn clear_canvas(app: &Shared) {
    {
        let mut a = app.borrow_mut();
        a.items.clear();
        a.counters.clear();
        a.cascade = 0;
        a.selected = None;
        a.backend.handles_on = false;
        a.backend.dragging = false;
        a.backend.handle_drag = false;
        write_state(&a);
    }
    redraw_canvas(app);
    refresh_props(app);
}

/// After a load, name counters must continue past the loaded names so
/// new widgets do not collide. Mirrors C++ `recompute_counters()`.
pub fn recompute_counters(app: &Shared) {
    let pairs: Vec<(String, i32)> = {
        let a = app.borrow();
        a.items
            .iter()
            .filter_map(|it| {
                let n = &it.model.name;
                let us = n.rfind("_")?;
                let num = &n[us + 1..];
                if num.is_empty() || !num.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                Some((n[..us].to_string(), num.parse().unwrap_or(0)))
            })
            .collect()
    };
    let mut a = app.borrow_mut();
    a.counters.clear();
    for (ty, v) in pairs {
        let e = a.counters.entry(ty).or_insert(0);
        if v > *e {
            *e = v;
        }
    }
}

/// Replace the whole canvas + window state with a loaded project.
pub fn load_into_canvas(app: &Shared, p: &Project) {
    clear_canvas(app);
    {
        let mut a = app.borrow_mut();
        a.project.title = p.title.clone();
        a.project.class_name = p.class_name.clone();
        a.project.background = p.background.clone();
        a.project.menubar = p.menubar.clone();
        a.project.win_width = p.win_width;
        a.project.win_height = p.win_height;
    }
    set_canvas_size(app, p.win_width, p.win_height);
    set_canvas_background(app, &p.background.clone());
    let mut skipped = 0;
    for w in &p.widgets {
        if add_widget_loaded(app, w).is_none() {
            skipped += 1;
        }
    }
    recompute_counters(app);
    select_item(app, None);
    let n = app.borrow().items.len();
    app.borrow().status(&format!(
        "Loaded {n} widget(s){}",
        if skipped > 0 {
            format!(" — {skipped} skipped (GTK widgets are dropped — XFrame-only)")
        } else {
            String::new()
        }
    ));
}

pub fn move_item(app: &Shared, id: u64, x: i32, y: i32) {
    {
        let mut a = app.borrow_mut();
        let Some(i) = a.find_index(id) else {
            return;
        };
        let (w, h) = (a.items[i].model.width, a.items[i].model.height);
        a.items[i].model.x = x;
        a.items[i].model.y = y;
        a.items[i].wdg.set_bounds(x, y, w, h);
        write_state(&a);
    }
    redraw_canvas(app);
}

pub fn resize_item(app: &Shared, id: u64, w: i32, h: i32) {
    {
        let mut a = app.borrow_mut();
        let Some(i) = a.find_index(id) else {
            return;
        };
        let (w, h) = clamp_size(&a.items[i], w, h);
        let (x, y) = (a.items[i].model.x, a.items[i].model.y);
        a.items[i].model.width = w;
        a.items[i].model.height = h;
        a.items[i].wdg.set_bounds(x, y, w, h);
        write_state(&a);
    }
    redraw_canvas(app);
}

/// Select an item (or nothing): redraw + inspector refresh. Handles
/// always turn off here — they are only armed by a double-click.
pub fn select_item(app: &Shared, sel: Option<u64>) {
    {
        let mut a = app.borrow_mut();
        a.selected = sel;
        a.backend.handles_on = false;
        write_state(&a);
    }
    redraw_canvas(app);
    refresh_props(app);
}

pub fn delete_item(app: &Shared, id: u64) {
    let name = {
        let mut a = app.borrow_mut();
        let Some(i) = a.find_index(id) else {
            return;
        };
        let name = a.items[i].model.name.clone();
        a.items.remove(i);
        if a.selected == Some(id) {
            a.selected = None;
            a.backend.handles_on = false;
        }
        write_state(&a);
        name
    };
    app.borrow().status(&format!("Deleted {name}"));
    redraw_canvas(app);
    refresh_props(app);
}

// ------------------------------------------------------------ properties

/// Rebuild the per-widget style clone from its background/foreground/
/// border props — the same mechanism as the generator per-widget styles:
/// a style named `w<id>_style` cloned from the default, with the border
/// colour as its line colour, radius and linewidth from the border
/// props. Called on every background/foreground/border change.
fn refresh_item_style(app: &Shared, id: u64) {
    let (bg, fg, bw, bc, br, font_name, font_size, font_bold, font_italic) = {
        let a = app.borrow();
        let Some(i) = a.find_index(id) else {
            return;
        };
        let get = |name: &str| {
            a.items[i]
                .model
                .props
                .get(name)
                .cloned()
                .unwrap_or_default()
        };
        (
            get("background"),
            get("foreground"),
            get("border-width"),
            get("border-color"),
            get("border-radius"),
            get("font-name"),
            get("font-size").parse::<i32>().unwrap_or(13),
            get("font-bold") == "true",
            get("font-italic") == "true",
        )
    };
    let has_bg = parse_color(&bg).is_some();
    let has_fg = parse_color(&fg).is_some();
    let has_bc = parse_color(&bc).is_some();
    let bw_i: i32 = bw.parse().unwrap_or(0);
    let br_i: i32 = br.parse().unwrap_or(0);
    let font_custom =
        !font_name.is_empty() || font_size != 13 || font_bold || font_italic;
    let needed = has_bg || has_fg || bw_i > 0 || br_i > 0 || has_bc || font_custom;
    let mut a = app.borrow_mut();
    let Some(i) = a.find_index(id) else {
        return;
    };
    let style_name = format!("w{id}_style");
    if !needed {
        if !a.items[i].style_name.is_empty() {
            let old = a.items[i].style_name.clone();
            a.items[i].wdg.set_style_name("");
            a.items[i].style_name = String::new();
            a.backend.styles.delete_style(&old);
        }
        a.items[i].border_width = 0;
        a.items[i].border_color = String::new();
        a.items[i].border_radius = 0;
        drop(a);
        redraw_canvas(app);
        return;
    }
    let (mut fr, mut fg2, mut fb) = (225, 225, 225);
    if let Some((r, g, b)) = parse_color(&bg) {
        fr = r;
        fg2 = g;
        fb = b;
    }
    let (mut tr, mut tg, mut tb) = (20, 20, 20);
    if let Some((r, g, b)) = parse_color(&fg) {
        tr = r;
        tg = g;
        tb = b;
    }
    let (mut lr, mut lg, mut lb) = (60, 60, 60);
    if let Some((r, g, b)) = parse_color(&bc) {
        lr = r;
        lg = g;
        lb = b;
    }
    let radius = if br_i > 0 { br_i } else { 6 };
    let linewidth = if bw_i > 0 { bw_i } else { 1 };
    // Pick the first loadable XLFD from the candidate chain (probing
    // here, at refresh time) and cache its font id for redraws. A
    // wildcard pattern can match a two-byte font first (e.g. a JIS
    // fixed font at size 16, which has no misc twin); XDrawString
    // with 1-byte Latin text draws nothing with such a font, so every
    // match is listed and the first single-byte one wins.
    let font_xlfd = {
        let cands = font_candidates(&font_name, font_size, font_bold, font_italic);
        let mut picked = FONT_DEFAULT.to_string();
        if let Some(x11) = a.backend.x11.clone() {
            'pick: for c in &cands {
                for name in x11.list_fonts(c, 64) {
                    if x11.font_is_single_byte(&name) {
                        if let Ok(fid) = x11.open_font(&[name.as_str()]) {
                            a.backend.font_ids.insert(name.clone(), fid);
                            picked = name;
                            break 'pick;
                        }
                    }
                }
            }
        } else if let Some(first) = cands.into_iter().next() {
            picked = first;
        }
        picked
    };
    a.backend.styles.delete_style(&style_name);
    a.backend.styles.add_style_ex(
        &style_name,
        Srgb::new(fr, fg2, fb),
        Srgb::new(120, 120, 120),
        Srgb::new(lr, lg, lb),
        Srgb::new(tr, tg, tb),
        radius,
        linewidth,
        &font_xlfd,
    );
    a.items[i].wdg.set_style_name(&style_name);
    a.items[i].style_name = style_name;
    a.items[i].border_width = bw_i;
    a.items[i].border_color = bc;
    a.items[i].border_radius = br_i;
    drop(a);
    redraw_canvas(app);
}

/// Apply one validated property value to the live widget. Properties
/// with no live effect (layout-only, or consumed by the generator)
/// stay model-only — the generator still emits them.
/// Recompute a Scale/TrackBar's tick marks from the model
/// (tick-marks mode, frequency, minimum, maximum) and push them
/// through set_marks. Mirrors C++ refresh_scale_marks.
fn refresh_range_marks(app: &Shared, id: u64) {
    let mut a = app.borrow_mut();
    let Some(i) = a.find_index(id) else {
        return;
    };
    let props = &a.items[i].model.props;
    let mode: i32 = props
        .get("tick-marks")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let freq: i32 = props
        .get("frequency")
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let mn: f64 = props
        .get("minimum")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    let mx: f64 = props
        .get("maximum")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100.0);
    let mut marks: Vec<f64> = Vec::new();
    if mode != 0 && freq > 0 && mx > mn {
        let mut v = mn;
        while v <= mx {
            marks.push(v);
            v += freq as f64;
        }
        if marks.is_empty() || marks[marks.len() - 1] != mx {
            marks.push(mx);
        }
    }
    a.items[i].wdg.set_marks(&marks);
}

pub fn apply_prop(app: &Shared, id: u64, name: &str, value: &str) {
    if name == "background"
        || name == "foreground"
        || name == "border-width"
        || name == "border-color"
        || name == "border-radius"
        || name == "font-name"
        || name == "font-size"
        || name == "font-bold"
        || name == "font-italic"
    {
        refresh_item_style(app, id);
        let autosize = {
            let a = app.borrow();
            a.find_index(id).is_some_and(|i| {
                a.items[i].model.props.get("autosize").map(|v| v.as_str()) == Some("true")
            })
        };
        if autosize {
            apply_autosize(app, id);
        }
        return;
    }
    let (wtype, mname) = {
        let a = app.borrow();
        let Some(i) = a.find_index(id) else {
            return;
        };
        (
            a.items[i].model.widget_type.clone(),
            a.items[i].model.name.clone(),
        )
    };
    if name == "label" || name == "text" {
        // Text/Memo: empty text falls back to the widget name.
        let kind = lightgui_core::class_kind(&wtype).unwrap_or("");
        let text = if value.is_empty() && (kind == "Text" || kind == "Memo") {
            mname.as_str()
        } else {
            value
        };
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_text(text);
        }
        drop(a);
        let autosize = {
            let a = app.borrow();
            a.find_index(id).is_some_and(|i| {
                a.items[i].model.props.get("autosize").map(|v| v.as_str()) == Some("true")
            })
        };
        if autosize {
            apply_autosize(app, id);
        } else {
            redraw_canvas(app);
        }
        return;
    }
    // --- Phase 4 (§2.22 Stock/Instrumentation) ---
    // Props from a Stock/Inst widget's own table are applied through the
    // widget's named dispatch. This runs before the generic branches so
    // chart "grid-color" does not hit the calendar branch below and Seg
    // "value" (a string) does not hit the f64 branch. Pairs are read
    // from the model and applied together. Props the archetype does not
    // implement stay model-only (set_prop already stored them, and the
    // generator emits them).
    if (wtype.starts_with("Stock") || wtype.starts_with("Inst"))
        && lightgui_core::props_for(&wtype)
            .iter()
            .any(|d| d.name == name)
        && name != "minimum"
        && name != "maximum"
        && name != "position"
        && !(name == "value"
            && lightgui_core::find_prop(&wtype, "value")
                .is_some_and(|d| d.kind == lightgui_core::PropKind::Double))
    {
        // Pairs first.
        if name == "y-min" || name == "y-max" {
            let (ymin, ymax) = {
                let a = app.borrow();
                let Some(i) = a.find_index(id) else {
                    return;
                };
                let get = |n: &str, dflt: f64| {
                    a.items[i]
                        .model
                        .props
                        .get(n)
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(dflt)
                };
                (get("y-min", 0.0), get("y-max", 1.0))
            };
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_y_range(ymin, ymax);
            }
            drop(a);
            redraw_canvas(app);
            return;
        }
        if let Some(rest) = name.strip_prefix("anchor-") {
            // anchor-N-bar / anchor-N-price (N = 1..=3).
            if let Some(n) = rest.chars().next().and_then(|c| c.to_digit(10)) {
                if (1..=3).contains(&n) {
                    let (bar, price) = {
                        let a = app.borrow();
                        let Some(i) = a.find_index(id) else {
                            return;
                        };
                        let get = |sfx: &str, dflt: f64| {
                            a.items[i]
                                .model
                                .props
                                .get(&format!("anchor-{n}-{sfx}"))
                                .and_then(|v| v.parse::<f64>().ok())
                                .unwrap_or(dflt)
                        };
                        (get("bar", 0.0), get("price", 100.0))
                    };
                    let mut a = app.borrow_mut();
                    if let Some(i) = a.find_index(id) {
                        a.items[i].wdg.set_anchor((n - 1) as usize, bar, price);
                    }
                    drop(a);
                    redraw_canvas(app);
                    return;
                }
            }
        }
        if name == "grid-rows" || name == "grid-cols" {
            let (cols, rows) = {
                let a = app.borrow();
                let Some(i) = a.find_index(id) else {
                    return;
                };
                let get = |n: &str, dflt: i32| {
                    a.items[i]
                        .model
                        .props
                        .get(n)
                        .and_then(|v| v.parse::<i32>().ok())
                        .unwrap_or(dflt)
                };
                (get("grid-cols", 2), get("grid-rows", 3))
            };
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_grid_size(cols, rows);
            }
            drop(a);
            redraw_canvas(app);
            return;
        }
        // Singletons, by the table kind.
        if name == "value" {
            // Str-kind value (Seg displays): the f64 branch below would
            // parse it as 0.0.
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_value_str(value);
            }
            drop(a);
            redraw_canvas(app);
            return;
        }
        let kind = lightgui_core::find_prop(&wtype, name).map(|d| d.kind);
        match kind {
            Some(lightgui_core::PropKind::Color) => {
                if let Some((r, g, b)) = parse_color(value) {
                    let mut a = app.borrow_mut();
                    if let Some(i) = a.find_index(id) {
                        a.items[i]
                            .wdg
                            .set_named_color(name, Srgb::new(r, g, b));
                    }
                    drop(a);
                }
            }
            Some(lightgui_core::PropKind::Double) => {
                let v = value.parse::<f64>().unwrap_or(0.0);
                let mut a = app.borrow_mut();
                if let Some(i) = a.find_index(id) {
                    a.items[i].wdg.set_named_double(name, v);
                }
                drop(a);
            }
            Some(lightgui_core::PropKind::Int) => {
                let v = value.parse::<i32>().unwrap_or(0);
                let mut a = app.borrow_mut();
                if let Some(i) = a.find_index(id) {
                    a.items[i].wdg.set_named_int(name, v);
                }
                drop(a);
            }
            Some(lightgui_core::PropKind::Bool) => {
                let mut a = app.borrow_mut();
                if let Some(i) = a.find_index(id) {
                    a.items[i].wdg.set_named_bool(name, value == "true");
                }
                drop(a);
            }
            Some(lightgui_core::PropKind::Str) => {
                let mut a = app.borrow_mut();
                if let Some(i) = a.find_index(id) {
                    a.items[i].wdg.set_named_string(name, value);
                }
                drop(a);
            }
            _ => {}
        }
        redraw_canvas(app);
        return;
    }
    if name == "value" {
        let v = value.parse::<f64>().unwrap_or(0.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_value(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "active" {
        let kind = lightgui_core::class_kind(&wtype).unwrap_or("");
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            if kind == "Combobox" {
                if let Ok(idx) = value.parse::<i32>() {
                    if idx >= 0 {
                        a.items[i].wdg.select(idx as usize);
                        let text = a.items[i].wdg.text().to_string();
                        a.items[i].model.props.insert("text".to_string(), text);
                    }
                }
            } else {
                a.items[i].wdg.set_checked(value == "true");
            }
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "enabled" || name == "sensitive" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_enabled(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "visible" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_visible(value != "false");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "items" {
        let items: Vec<String> = value.split('|').map(|s| s.to_string()).collect();
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_items(&items);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "lower" || name == "upper" {
        let v = value.parse::<f64>().unwrap_or(0.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            let (mn, mx) = (a.items[i].wdg.min(), a.items[i].wdg.max());
            if name == "lower" {
                a.items[i].wdg.set_range(v, mx);
            } else {
                a.items[i].wdg.set_range(mn, v);
            }
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "page-increment" {
        let v = value.parse::<f64>().unwrap_or(10.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_page_increment(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "page-size" {
        let v = value.parse::<f64>().unwrap_or(25.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_page_size(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "step-increment" {
        let v = value.parse::<f64>().unwrap_or(1.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_step(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "password" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_password(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "show-password" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_show_password(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "direction" {
        let v = value.parse::<i32>().unwrap_or(1);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_direction(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "cursor-visible" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_cursor_visible(value != "false");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "selection-mode" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_multi_select(value == "3");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "min-width" || name == "min-height" || name == "max-width" || name == "max-height" {
        clamp_item_to_constraints(app, id);
        return;
    }
    if name == "autosize" {
        if value == "true" {
            apply_autosize(app, id);
        } else {
            redraw_canvas(app);
        }
        return;
    }
    if name == "default" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_default(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "cancel" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_cancel(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "kind" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_kind(v);
            // Keep the model label + modal-result in sync with the
            // kind (Button set_kind applies the kind's caption).
            let text = a.items[i].wdg.text().to_string();
            a.items[i].model.props.insert("label".to_string(), text);
            let results = [0, 1, 2, 6, 7, 8, 9, 4, 5, 3];
            if (1..=9).contains(&v) {
                a.items[i]
                    .model
                    .props
                    .insert("modal-result".to_string(), results[v as usize].to_string());
            }
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "modal-result" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_modal_result(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "layout" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_layout(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "yalign" {
        let v = value.parse::<f64>().unwrap_or(0.5);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_yalign(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "transparent" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_transparent(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "show-accel-char" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_show_accel_char(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "alignment" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_alignment(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "char-case" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_char_case(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "numbers-only" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_numbers_only(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "hide-selection" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_hide_selection(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "auto-select" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_auto_select(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "allow-grayed" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_allow_grayed(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "value-checked" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_value_checked(value);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "value-unchecked" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_value_unchecked(value);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "group" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_group_id(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "style" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_style(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "drop-down-count" {
        let v = value.parse::<i32>().unwrap_or(8);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_drop_down_count(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "drop-down-width" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_drop_down_width(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "sorted" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_sorted(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "read-only" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_read_only(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "max-length" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_max_length(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "auto-complete" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_auto_complete(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "item-index" {
        let v = value.parse::<i32>().unwrap_or(-1);
        if v >= 0 {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_selected_row(v);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "item-height" {
        let v = value.parse::<i32>().unwrap_or(0);
        if v > 0 {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_row_height(v);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "integral-height" {
        if value == "true" {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                let ih: i32 = a.items[i]
                    .model
                    .props
                    .get("item-height")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let kind =
                    lightgui_core::class_kind(&a.items[i].model.widget_type).unwrap_or("");
                let rh = if ih > 0 {
                    ih
                } else if kind == "CheckListBox" {
                    18
                } else {
                    24
                };
                let h = a.items[i].model.height;
                let rows = ((h - 4) / rh).max(1);
                let nh = rows * rh + 4;
                let (x, y, w) = (
                    a.items[i].model.x,
                    a.items[i].model.y,
                    a.items[i].model.width,
                );
                a.items[i].model.height = nh;
                a.items[i].wdg.set_bounds(x, y, w, nh);
                write_state(&a);
            }
            drop(a);
        }
        redraw_canvas(app);
        return;
    }
    if name == "minimum" || name == "maximum" {
        let v = value.parse::<f64>().unwrap_or(0.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            let (mn, mx) = (a.items[i].wdg.min(), a.items[i].wdg.max());
            if name == "minimum" {
                a.items[i].wdg.set_range(v, mx);
            } else {
                a.items[i].wdg.set_range(mn, v);
            }
        }
        drop(a);
        refresh_range_marks(app, id);
        redraw_canvas(app);
        return;
    }
    if name == "page-step" {
        let v = value.parse::<f64>().unwrap_or(10.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_page_step(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "tick-marks" || name == "frequency" {
        refresh_range_marks(app, id);
        redraw_canvas(app);
        return;
    }
    if name == "show-sel-range" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_show_sel_range(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "sel-start" {
        let v = value.parse::<f64>().unwrap_or(0.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_sel_start(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "sel-end" {
        let v = value.parse::<f64>().unwrap_or(0.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_sel_end(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "orientation" {
        let kind = lightgui_core::class_kind(&wtype).unwrap_or("");
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            if kind == "Splitter" {
                a.items[i].wdg.set_orientation(value.parse::<i32>().unwrap_or(0));
            } else {
                a.items[i].wdg.set_orientation_vertical(value != "0");
            }
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "large-change" {
        let v = value.parse::<f64>().unwrap_or(10.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_page_increment(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "scroll-bars" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_scroll_bars(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "want-tabs" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_want_tabs(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "want-returns" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_want_returns(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "checked-items" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_checked_items(value);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "inconsistent" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_inconsistent(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    // --- Phase 3 (§2.11-§2.22) ---
    if name == "step" {
        let v = value.parse::<f64>().unwrap_or(1.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_step(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "fraction" {
        let v = value.parse::<f64>().unwrap_or(0.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_fraction(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "digits" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_digits(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "show-text" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_show_text(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "pulsing" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_pulsing(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "inverted" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_inverted(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "bar-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_bar_color_rgb(r as u8, g as u8, b as u8);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "trough-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_trough_color_rgb(r as u8, g as u8, b as u8);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "editor-enabled" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_editable(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "label-xalign" {
        let v = value.parse::<f64>().unwrap_or(0.0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_xalign(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "inset" {
        let v = value.parse::<i32>().unwrap_or(8);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_inset(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "top-inset" {
        let v = value.parse::<i32>().unwrap_or(14);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_top_inset(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "stretch" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_stretch(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "proportional" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_proportional(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "center" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_center(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "pixel-size" {
        let v = value.parse::<i32>().unwrap_or(-1);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_pixel_size(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "file" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_filename(value);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "show-week-numbers" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_show_week_numbers(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "date" {
        let parts: Vec<&str> = value.split('-').collect();
        if parts.len() == 3 {
            if let (Ok(y), Ok(m), Ok(d)) = (
                parts[0].parse::<i32>(),
                parts[1].parse::<i32>(),
                parts[2].parse::<i32>(),
            ) {
                let mut a = app.borrow_mut();
                if let Some(i) = a.find_index(id) {
                    a.items[i].wdg.set_date(y, m, d);
                }
                drop(a);
                redraw_canvas(app);
            }
        }
        return;
    }
    if name == "grid-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_grid_color_rgb(r as u8, g as u8, b as u8);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "selected-fill-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_selected_fill_color_rgb(r as u8, g as u8, b as u8);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "selected-text-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_selected_text_color_rgb(r as u8, g as u8, b as u8);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "today-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_today_color_rgb(r as u8, g as u8, b as u8);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "dim-text-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_dim_text_color_rgb(r as u8, g as u8, b as u8);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "weekends-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_weekends_color_rgb(r as u8, g as u8, b as u8);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "disabled-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_disabled_color_rgb(r as u8, g as u8, b as u8);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "default-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_default_color_rgb(r as u8, g as u8, b as u8);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "none-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_none_color_rgb(r as u8, g as u8, b as u8);
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "view-style" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_view_style(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "grid-lines" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_grid_lines(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "row-select" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_row_select(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "multi-select" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_multi_select(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "sort-type" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_sort_type(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "header-height" {
        let v = value.parse::<i32>().unwrap_or(22);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_header_height(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "headers-visible" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_headers_visible(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "indent" {
        let v = value.parse::<i32>().unwrap_or(16);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_indent(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "show-buttons" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_show_buttons(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "show-lines" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_show_lines(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "show-root" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_show_root(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "tab-height" {
        let v = value.parse::<i32>().unwrap_or(26);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_tab_height(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "tab-position" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_tab_position(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "tab-width" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_tab_width(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "page" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_current_page(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "pages" || name == "panels" || name == "menus" {
        let items: Vec<String> = value.split('|').map(|s| s.to_string()).collect();
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_items(&items);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "group-index" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_group_index(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "allow-all-up" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_allow_all_up(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "flat" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_flat(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "min-size" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_min_size(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "resize-style" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_resize_style(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "auto-snap" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_auto_snap(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "position" {
        let kind = lightgui_core::class_kind(&wtype).unwrap_or("");
        if kind == "Splitter" {
            let v = value.parse::<i32>().unwrap_or(100);
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_position_int(v);
            }
            drop(a);
        } else {
            let v = value.parse::<f64>().unwrap_or(0.0);
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_position(v);
            }
            drop(a);
        }
        redraw_canvas(app);
        return;
    }
    if name == "size-grip" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_size_grip(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "show-captions" {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_show_captions(value == "true");
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "button-width" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_button_width(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "button-height" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_button_height(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "shape" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_shape(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "fill-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_fill_color(Srgb::new(r, g, b));
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "pen-color" {
        if let Some((r, g, b)) = parse_color(value) {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].wdg.set_pen_color(Srgb::new(r, g, b));
            }
            drop(a);
            redraw_canvas(app);
        }
        return;
    }
    if name == "pen-width" {
        let v = value.parse::<i32>().unwrap_or(2);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_pen_width(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "rows" || name == "columns" {
        let (cols, rows) = {
            let a = app.borrow();
            let Some(i) = a.find_index(id) else {
                return;
            };
            let c = a.items[i]
                .model
                .props
                .get("columns")
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(4);
            let r = a.items[i]
                .model
                .props
                .get("rows")
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(5);
            (c, r)
        };
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_grid_size(cols, rows);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "fixed-cols" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_frozen_cols(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "fixed-rows" {
        let v = value.parse::<i32>().unwrap_or(0);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_frozen_rows(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "default-col-width" {
        let v = value.parse::<i32>().unwrap_or(84);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_default_col_width(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "default-row-height" {
        let v = value.parse::<i32>().unwrap_or(20);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_row_height(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    if name == "grid-line-width" {
        let v = value.parse::<i32>().unwrap_or(1);
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].wdg.set_grid_line_width(v);
        }
        drop(a);
        redraw_canvas(app);
        return;
    }
    // StockChart data-file, Shape/Plot draw params, anchors, align,
    // tab order, cursor, tag, margins, hints and font underline /
    // strikeout are model-only at design time; the generator emits
    // them. No live change, no redraw.
}

/// Validate + store + apply one property. Mirrors C++ `set_prop()`.
pub fn set_prop(app: &Shared, id: u64, name: &str, value: &str) -> Result<(), String> {
    let wtype = {
        let a = app.borrow();
        let Some(i) = a.find_index(id) else {
            return Err("no such widget".to_string());
        };
        a.items[i].model.widget_type.clone()
    };
    let def = find_prop(&wtype, name)
        .or_else(|| common_props().iter().find(|d| d.name == name))
        .copied()
        .ok_or_else(|| format!("unknown property {name} for {wtype}"))?;
    let canon = lightgui_core::canonicalize(&def, value)
        .ok_or_else(|| format!("invalid value {value:?} for property {name}"))?;
    {
        let mut a = app.borrow_mut();
        let Some(i) = a.find_index(id) else {
            return Err("no such widget".to_string());
        };
        a.items[i]
            .model
            .props
            .insert(name.to_string(), canon.clone());
    }
    apply_prop(app, id, name, &canon);
    Ok(())
}

//! xframe-palette — the LightGUI selector palette on x11rb.
//!
//! A faithful port of `widgets/palette/main_palette.cpp`: a 380x880
//! window listing all 562 registry widgets grouped into 11 sections
//! with headers (click to collapse/expand), each entry showing its
//! 16x16 `.ico` icon + name. The window is 380 px wide and fixed that
//! way (WM_NORMAL_HINTS min == max width); its height stays freely
//! resizable. Clicking an entry selects it: the entry
//! is highlighted and the selection is written to the shared selection
//! file (`ipc::write_selection`) so the layout window can place it.
//!
//! Modes:
//!   xframe-palette            interactive palette
//!   xframe-palette --selftest select every entry in turn through the
//!                             same select_entry() path a mouse click
//!                             uses, log SELECT lines, exit 0
//!
//! Deviations from the C++ version (documented, not silent):
//! * No X clip rectangle: rows half-scrolled under the top bar are
//!   skipped whole instead of clipped mid-row.
//! * Icons are decoded to RGBA and uploaded with PutImage on every
//!   draw (the C++ version caches XImages); same pixels, no cache.

use std::process::ExitCode;
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use xframe_common::ipc;
use xframe_common::registry::{self, SECTION_COUNT, WIDGET_COUNT};
use xframe_common::style::FONT_DEFAULT;
use xframe_common::x11::{DrawCtx, X11};

const WIN_W: u16 = 380;
const WIN_H: u16 = 880;
const K_TOP_BAR: i32 = 30;
const K_HEADER_H: i32 = 26;
const K_ENTRY_H: i32 = 22;

const KEY_UP: u32 = 0xff52;
const KEY_DOWN: u32 = 0xff54;
const KEY_PAGE_UP: u32 = 0xff55;
const KEY_PAGE_DOWN: u32 = 0xff56;
const KEY_HOME: u32 = 0xff50;
const KEY_END: u32 = 0xff57;
const KEY_ESCAPE: u32 = 0xff1b;

#[derive(Clone, Copy)]
struct Row {
    is_header: bool,
    section: usize,
    widget: i32, // widget index, -1 for headers
    y: i32,
    h: i32,
}

struct Palette<'a> {
    x: &'a X11,
    win: Window,
    ctx: DrawCtx<'a>,
    collapsed: [bool; SECTION_COUNT],
    selected: Option<usize>,
    scroll_y: i32,
    icons: Vec<Option<(Vec<u8>, u32, u32)>>,
    rows: Vec<Row>,
    content_h: i32,
    win_w: i32,
    win_h: i32,
}

impl<'a> Palette<'a> {
    fn rebuild_rows(&mut self) {
        self.rows.clear();
        let mut y = K_TOP_BAR;
        for s in 0..SECTION_COUNT {
            self.rows.push(Row {
                is_header: true,
                section: s,
                widget: -1,
                y,
                h: K_HEADER_H,
            });
            y += K_HEADER_H;
            if self.collapsed[s] {
                continue;
            }
            for w in registry::widgets_in_section(s) {
                self.rows.push(Row {
                    is_header: false,
                    section: s,
                    widget: w.index as i32,
                    y,
                    h: K_ENTRY_H,
                });
                y += K_ENTRY_H;
            }
        }
        self.content_h = y;
        let max_scroll = (self.content_h - self.win_h).max(0);
        self.scroll_y = self.scroll_y.clamp(0, max_scroll);
    }

    fn select_entry(&mut self, idx: usize) {
        if idx >= WIDGET_COUNT {
            return;
        }
        self.selected = Some(idx);
        let name = registry::WIDGETS[idx].name;
        if let Err(e) = ipc::write_selection(name, idx) {
            eprintln!("palette: cannot write selection: {}", e);
        }
        let title = format!("LightGUI Palette - selected: {}", name);
        let _ = self.x.set_window_title(self.win, &title);
    }

    fn draw_triangle(&mut self, x: i16, y: i16, open: bool) {
        let c = (255u8, 255u8, 255u8);
        if open {
            for i in 0..5 {
                self.ctx
                    .draw_line(x + i, y + i, x + 8 - i, y + i, c.0, c.1, c.2);
            }
        } else {
            for i in 0..5 {
                self.ctx
                    .draw_line(x + i, y, x + i, y + 8 - i, c.0, c.1, c.2);
            }
        }
    }

    fn draw_all(&mut self) {
        let (win_w, win_h) = (self.win_w, self.win_h);
        self.ctx.clear(255, 255, 255, win_w as u16, win_h as u16);
        // Top bar.
        self.ctx
            .fill_rect(0, 0, win_w as u16, K_TOP_BAR as u16, 238, 238, 240);
        let top = format!(
            "LightGUI Palette - {} widgets, {} sections",
            WIDGET_COUNT, SECTION_COUNT
        );
        self.ctx.draw_text(10, 20, &top, 0, 0, 0);
        for k in 0..self.rows.len() {
            let r = self.rows[k];
            let y = r.y - self.scroll_y;
            if y + r.h < K_TOP_BAR || y > win_h {
                continue;
            }
            if r.is_header {
                let s = r.section;
                let acc = registry::SECTION_COLORS[s];
                self.ctx
                    .fill_rect(0, y as i16, win_w as u16, r.h as u16, acc.0, acc.1, acc.2);
                let open = !self.collapsed[s];
                self.draw_triangle(10, (y + 9) as i16, open);
                let count = registry::SECTION_COUNTS[s];
                let buf = format!("{}  ({})", registry::SECTION_NAMES[s], count);
                self.ctx.draw_text(26, (y + 18) as i16, &buf, 255, 255, 255);
            } else {
                let i = r.widget as usize;
                let sel = self.selected == Some(i);
                if sel {
                    self.ctx
                        .fill_rect(0, y as i16, win_w as u16, r.h as u16, 37, 99, 235);
                }
                match &self.icons[i] {
                    Some((rgba, w, h)) => {
                        self.ctx
                            .put_rgba(8, (y + 3) as i16, rgba, *w as u16, *h as u16);
                    }
                    None => {
                        // Missing icon: red box so a failure is visible, not silent.
                        self.ctx.fill_rect(8, (y + 3) as i16, 16, 16, 220, 38, 38);
                    }
                }
                let name = registry::WIDGETS[i].name;
                let (tr, tg, tb) = if sel { (255, 255, 255) } else { (0, 0, 0) };
                self.ctx.draw_text(32, (y + 16) as i16, name, tr, tg, tb);
            }
        }
        self.ctx.draw_line(
            0,
            K_TOP_BAR as i16,
            win_w as i16,
            K_TOP_BAR as i16,
            200,
            200,
            200,
        );
        self.ctx.flush();
    }

    fn row_at(&self, my: i32) -> Option<usize> {
        let cy = my + self.scroll_y;
        self.rows.iter().position(|r| cy >= r.y && cy < r.y + r.h)
    }

    fn scroll_to_widget(&mut self, idx: usize) {
        let s = registry::WIDGETS[idx].section_index;
        self.collapsed[s] = false;
        self.rebuild_rows();
        for r in &self.rows {
            if !r.is_header && r.widget as usize == idx {
                let y = r.y;
                if y - self.scroll_y < K_TOP_BAR {
                    self.scroll_y = y - K_TOP_BAR;
                }
                if y + r.h - self.scroll_y > self.win_h {
                    self.scroll_y = y + r.h - self.win_h;
                }
                if self.scroll_y < 0 {
                    self.scroll_y = 0;
                }
                break;
            }
        }
    }

    fn run_selftest(&mut self) -> i32 {
        let mut fails = 0;
        for i in 0..WIDGET_COUNT {
            self.scroll_to_widget(i);
            self.select_entry(i);
            self.draw_all();
            let name = registry::WIDGETS[i].name;
            match ipc::read_selection() {
                Some((got, idx)) if got == name && idx == i as i64 => {
                    println!("SELECT {} {} OK", i, name);
                }
                other => {
                    println!("SELECT {} {} FAIL (file={:?})", i, name, other);
                    fails += 1;
                }
            }
        }
        println!(
            "SELFTEST {}/{} selections OK",
            WIDGET_COUNT - fails,
            WIDGET_COUNT
        );
        if fails > 0 {
            1
        } else {
            0
        }
    }
}

fn run() -> Result<i32, Box<dyn std::error::Error>> {
    let argv: Vec<String> = std::env::args().collect();
    let selftest = argv.iter().any(|a| a == "--selftest");

    let x = X11::connect()?;
    let font = x.open_font(&[FONT_DEFAULT, "fixed"])?;
    let title = format!("LightGUI Palette - {} widgets", WIDGET_COUNT);
    let event_mask = EventMask::EXPOSURE
        | EventMask::KEY_PRESS
        | EventMask::STRUCTURE_NOTIFY
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION;
    let (win, gc) = x.create_window(60, 40, WIN_W, WIN_H, &title, event_mask)?;
    // Fixed width, free height: the palette is a 380 px column; a WM
    // that honours size hints refuses horizontal resizes but still
    // allows vertical ones.
    x.set_fixed_width(win, WIN_W)?;

    // Load icons — every one must load, like the C++ FATAL otherwise.
    // (Dec 2026: the 15 X* monitor widgets are mid-port; their C icons
    // have not landed yet, so at most those 15 may be pending. The draw
    // code already renders a red box for a missing icon, so the palette
    // stays usable meanwhile.)
    let idir = ipc::icons_dir();
    let mut icons: Vec<Option<(Vec<u8>, u32, u32)>> = Vec::with_capacity(WIDGET_COUNT);
    let mut icons_loaded = 0;
    let mut icons_pending = 0;
    for w in registry::WIDGETS.iter() {
        let path = idir.join(format!("{}.ico", w.name));
        match xframe_common::ico::load_ico_rgba(&path) {
            Some((rgba, iw, ih)) => {
                icons.push(Some((rgba, iw, ih)));
                icons_loaded += 1;
            }
            None => {
                let pending = w.name.starts_with('X')
                    && w.name != "XGraph"
                    && w.name != "XSpreadsheet";
                if pending {
                    icons_pending += 1;
                } else {
                    eprintln!("palette: icon missing/unreadable: {}", path.display());
                }
                icons.push(None);
            }
        }
    }
    eprintln!(
        "palette: icons loaded {}/{} from {} ({} pending)",
        icons_loaded,
        WIDGET_COUNT,
        idir.display(),
        icons_pending
    );
    if icons_loaded + icons_pending != WIDGET_COUNT || icons_pending > 15 {
        eprintln!("palette: FATAL: not all icons loaded");
        return Ok(1);
    }

    let ctx = DrawCtx::new(&x, win, gc, font);
    ctx.bind_font();
    let mut pal = Palette {
        x: &x,
        win,
        ctx,
        collapsed: [false; SECTION_COUNT],
        selected: None,
        scroll_y: 0,
        icons,
        rows: Vec::new(),
        content_h: 0,
        win_w: WIN_W as i32,
        win_h: WIN_H as i32,
    };
    pal.rebuild_rows();
    pal.draw_all();

    if selftest {
        return Ok(pal.run_selftest());
    }

    loop {
        let ev = match x.conn.poll_for_event()? {
            Some(ev) => ev,
            None => {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
        };
        match ev {
            Event::Expose(_) => pal.draw_all(),
            Event::ConfigureNotify(ev) => {
                pal.win_w = ev.width as i32;
                pal.win_h = ev.height as i32;
                pal.rebuild_rows();
                pal.draw_all();
            }
            Event::ButtonPress(ev) => match ev.detail {
                4 => {
                    pal.scroll_y = (pal.scroll_y - 44).max(0);
                    pal.draw_all();
                }
                5 => {
                    pal.scroll_y += 44;
                    pal.rebuild_rows();
                    pal.draw_all();
                }
                1 => {
                    if let Some(k) = pal.row_at(ev.event_y as i32) {
                        let row = pal.rows[k];
                        if row.is_header {
                            pal.collapsed[row.section] = !pal.collapsed[row.section];
                            pal.rebuild_rows();
                        } else {
                            pal.select_entry(row.widget as usize);
                        }
                        pal.draw_all();
                    }
                }
                _ => {}
            },
            Event::KeyPress(ev) => {
                let keysym = x.keysym_for_keycode(ev.detail);
                let mut redraw = false;
                match keysym {
                    KEY_UP => {
                        if let Some(sel) = pal.selected {
                            if sel > 0 {
                                pal.scroll_to_widget(sel - 1);
                                pal.select_entry(sel - 1);
                                redraw = true;
                            }
                        }
                    }
                    KEY_DOWN => {
                        if let Some(sel) = pal.selected {
                            if sel + 1 < WIDGET_COUNT {
                                pal.scroll_to_widget(sel + 1);
                                pal.select_entry(sel + 1);
                                redraw = true;
                            }
                        }
                    }
                    KEY_PAGE_DOWN => {
                        pal.scroll_y += 400;
                        pal.rebuild_rows();
                        redraw = true;
                    }
                    KEY_PAGE_UP => {
                        pal.scroll_y = (pal.scroll_y - 400).max(0);
                        redraw = true;
                    }
                    KEY_HOME => {
                        pal.scroll_y = 0;
                        redraw = true;
                    }
                    KEY_END => {
                        pal.rebuild_rows();
                        redraw = true;
                    }
                    KEY_ESCAPE | 0x71 => break, // Escape or 'q'
                    _ => {}
                }
                if redraw {
                    pal.draw_all();
                }
            }
            Event::ClientMessage(ev)
                if ev.type_ == x.wm_protocols && ev.data.as_data32()[0] == x.wm_delete =>
            {
                break;
            }
            _ => {}
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("xframe-palette: {}", e);
            ExitCode::from(1)
        }
    }
}

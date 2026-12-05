//! `lightgui-designer` — the LightGUI visual designer on gtk-rs 0.18.
//!
//! Port of `src/main.cpp` + `ui/designer.ui` (lightgui eb0b5fc). The
//! main window loads from the Glade file (embedded verbatim) via
//! `GtkBuilder`; the palette, Object Inspector and code windows are
//! separate top-level windows, parked in a cascade instead of over the
//! canvas. The palette is the XFrame-only 562-entry palette (built in
//! code from `data/palette.json`). The canvas is a `GtkDrawingArea`
//! (double-buffered FALSE) drawn on with x11rb by the XFrame-native
//! core in `canvas.rs` — the placed widgets are the real XFrame widget
//! classes; click to select, drag to move, double-click for resize
//! handles, Delete removes. The inspector edits the selected widget's
//! properties (per-type tables in `lightgui-core`, resolved through the
//! XFrame class name) and events; File → Generate emits C++/XFrame via
//! `lightgui-gen`; File → Open/Save use `.fdj` projects via
//! `lightgui-core` (XFrame-only: legacy GTK widgets are dropped on
//! load, never migrated).
//!
//! The four top-level windows of the designer are main, palette,
//! inspector and code. There is no separate layout process any more:
//! the standalone `xframe-layout` crate is deleted and the palette
//! talks to the canvas in-process (no selection file).
//!
//! Scope notes (owned by sibling crates, not stubbed here): the GDB
//! debugger (`lightgui-debug`), the codeview widget / themes /
//! preferences / CMake build (`lightgui-support`), bulk parameter
//! operations and the StockChart compare series. Their menu entries
//! report that on the statusbar instead of pretending to work.
//!
//! Test hooks (same names as the C++ designer):
//! * `LIGHTGUI_SELFTEST=1` — see `selftest::selftest_step`.
//! * `LIGHTGUI_PALETTE_SELFTEST=<logpath>` — see
//!   `selftest::palette_test_step` (562/562).
//! * `LIGHTGUI_PALETTE_DUMP=<path>` — palette position dump.
//! * `LIGHTGUI_ICONS=<dir>` — XFrame `.ico` directory.

mod bulk;
mod canvas;
mod codeview;
mod inspector;
mod palette_ui;
mod selftest;
mod state;
mod theme_ui;
mod version;

use canvas::{
    canvas_button_press, canvas_button_release, canvas_key, canvas_motion, load_into_canvas,
    realize_canvas, redraw_canvas, set_canvas_size,
};
use codeview::{
    monitor_geometry, open_code_file_tab, open_code_view, refresh_code_view, save_code_view,
    toggle_code_view,
};
use gtk::prelude::*;
use inspector::refresh_props;
use lightgui_core::model::Project;
use lightgui_core::{load_project_file, save_project_file};
use palette_ui::palette_build_xframe_sections;
use state::{App, Shared};
use std::cell::RefCell;
use std::rc::Rc;

/// The Glade file, embedded verbatim from `ui/designer.ui`.
const DESIGNER_UI: &str = include_str!("../ui/designer.ui");

/// Park the palette window left of the design window (right if there
/// is no room on the left) and the inspector right of the design
/// window (left if there is no room on the right). Mirrors the C++
/// `main()` parking code.
fn park_palette_inspector(app: &Shared) {
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    let (mx, my, mw, _mh) = {
        let a = app.borrow();
        let (x, y) = a.main_window.position();
        let (w, h) = a.main_window.size();
        (x, y, w, h)
    };
    let (mgx, _mgy, mgw, _mgh) = monitor_geometry();
    {
        let a = app.borrow();
        let (pw, _) = a.palette_window.size();
        let mut px = if mx >= pw + 12 {
            mx - pw - 12
        } else {
            mx + mw + 12
        };
        if px + pw > mgx + mgw {
            px = mgx + mgw - pw - 4;
        }
        if px < 0 {
            px = 0;
        }
        a.palette_window.move_(px, my);
    }
    {
        let a = app.borrow();
        let (iw, _) = a.inspector_window.size();
        let mut ix = mx + mw + 12;
        if a.palette_window.is_visible() {
            let (ppx, _) = a.palette_window.position();
            let (ppw, _) = a.palette_window.size();
            if ppx + ppw > mx + mw {
                ix = ppx + ppw + 12;
            }
        }
        if ix + iw > mgx + mgw {
            ix = mx - iw - 12;
        }
        if ix < 0 {
            ix = 0;
        }
        a.inspector_window.move_(ix, my);
    }
}

fn unowned_note(app: &Shared, what: &str) {
    let msg = format!("{what} — not wired in this build (see the owning crate)");
    app.borrow().status(&msg);
}

fn main() {
    gtk::init().expect("lightgui-designer: failed to initialise GTK");

    // Selection outline for placed widgets.
    let css = gtk::CssProvider::new();
    let _ = css
        .load_from_data(b".sel { border: 2px solid #3584e4; background: rgba(53,132,228,0.10); }");
    if let Some(screen) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let builder = gtk::Builder::from_string(DESIGNER_UI);
    let main_window: gtk::Window = builder
        .object("main_window")
        .expect("designer.ui is missing main_window");
    let canvas_area: gtk::DrawingArea = builder
        .object("canvas")
        .expect("designer.ui is missing canvas");
    let statusbar: gtk::Statusbar = builder
        .object("statusbar")
        .expect("designer.ui is missing statusbar");
    let props_grid: gtk::Grid = builder
        .object("props_grid")
        .expect("designer.ui is missing props_grid");
    let props_box: gtk::Box = builder
        .object("props_box")
        .expect("designer.ui is missing props_box");
    let selected_label: gtk::Label = builder
        .object("selected_label")
        .expect("designer.ui is missing selected_label");
    let palette_window: gtk::Window = builder
        .object("palette_window")
        .expect("designer.ui is missing palette_window");
    let inspector_window: gtk::Window = builder
        .object("inspector_window")
        .expect("designer.ui is missing inspector_window");
    let palette_scroll: gtk::ScrolledWindow = builder
        .object("palette_scroll")
        .expect("designer.ui is missing palette_scroll");
    let palette_box: gtk::Grid = builder
        .object("palette_box")
        .expect("designer.ui is missing palette_box");
    let status_ctx = statusbar.context_id("main");

    // The menu bar moves out of the main designer window into the
    // code window (see codeview::open_code_view): the main window is
    // just the canvas + statusbar. The builder objects (and their
    // signal wiring below) are unaffected — only the packing moves.
    let menubar: gtk::MenuBar = builder
        .object("menubar")
        .expect("designer.ui is missing menubar");
    let root_box: gtk::Box = builder
        .object("root_box")
        .expect("designer.ui is missing root_box");
    root_box.remove(&menubar);

    let gen_dir =
        std::env::temp_dir().join(format!("lightgui-designer-gen-{}", std::process::id()));
    let app: Shared = Rc::new(RefCell::new(App {
        project: Project::default(),
        items: Vec::new(),
        next_id: 1,
        selected: None,
        counters: Default::default(),
        cascade: 0,
        syncing_props: false,
        main_window: main_window.clone(),
        canvas_area: canvas_area.clone(),
        statusbar: statusbar.clone(),
        status_ctx,
        props_grid: props_grid.clone(),
        selected_label: selected_label.clone(),
        palette_window: palette_window.clone(),
        inspector_window: inspector_window.clone(),
        palette_scroll: palette_scroll.clone(),
        palette_menu_item: None,
        inspector_menu_item: None,
        code_window: None,
        code_notebook: None,
        code_tabs: Vec::new(),
        menubar: Some(menubar),
        xframe_buttons: Vec::new(),
        xframe_entries: Vec::new(),
        xframe_icons_attached: 0,
        selftest_rc: 1,
        palette_selftest_rc: 1,
        backend: canvas::canvas_backend(),
        gen_dir,
        last_cmake_dir: String::new(),
    }));

    // XFrame-only palette: the 562 XFrame entries in their sections,
    // built in code (the .ui carries no palette buttons any more).
    // Clicking one arms it for placement; the canvas click places it.
    palette_build_xframe_sections(&app, &palette_box);

    // Escape in the palette window cancels an armed placement (the
    // palette is its own top-level window, so the canvas key handler
    // never sees the key when the palette has focus).
    {
        let app2 = app.clone();
        palette_window.connect_key_press_event(move |_, ev| {
            if ev.keyval() == gdk::keys::constants::Escape {
                let was_armed = {
                    let mut a = app2.borrow_mut();
                    let was = a.backend.sel_type >= 0;
                    a.backend.sel_type = -1;
                    a.backend.sel_name.clear();
                    was
                };
                if was_armed {
                    app2.borrow().status("Placement cancelled");
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        });
    }

    // The XFrame canvas: a GtkDrawingArea (double-buffered FALSE) whose
    // GDK-managed X window the canvas core draws on with x11rb. GTK
    // signals drive the core (see canvas.rs).
    canvas_area.set_can_focus(true);
    canvas_area.set_property("double-buffered", false);
    canvas_area.add_events(
        gdk::EventMask::EXPOSURE_MASK
            | gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::POINTER_MOTION_MASK
            | gdk::EventMask::KEY_PRESS_MASK
            | gdk::EventMask::STRUCTURE_MASK,
    );
    {
        let app2 = app.clone();
        canvas_area.connect_realize(move |_| {
            realize_canvas(&app2);
        });
    }
    {
        let app2 = app.clone();
        canvas_area.connect_draw(move |_, _| {
            redraw_canvas(&app2);
            glib::Propagation::Stop
        });
    }
    {
        let app2 = app.clone();
        canvas_area.connect_size_allocate(move |_, alloc| {
            let (w, h) = (alloc.width(), alloc.height());
            let changed = {
                let mut a = app2.borrow_mut();
                if a.backend.win_w != w || a.backend.win_h != h {
                    a.backend.win_w = w;
                    a.backend.win_h = h;
                    true
                } else {
                    false
                }
            };
            if changed {
                redraw_canvas(&app2);
            }
        });
    }

    // Canvas follows the window (resize fix): the DrawingArea has a
    // fixed 800x600 size request, so it never grows when the designer
    // window is resized -- the viewport background shows as a dark
    // border around it. The viewport's size-allocate is the space the
    // canvas must fill; the canvas size IS the project window size,
    // so the project follows too. Deferred to an idle callback: the
    // size-allocate signal fires after the viewport has already
    // allocated its child for this pass, so resizing inside the
    // handler would lag one resize behind.
    if let Some(viewport) = canvas_area.parent() {
        let app2 = app.clone();
        let want: Rc<std::cell::Cell<(i32, i32)>> =
            Rc::new(std::cell::Cell::new((0, 0)));
        let idle_pending: Rc<std::cell::Cell<bool>> =
            Rc::new(std::cell::Cell::new(false));
        let want2 = want.clone();
        let idle_pending2 = idle_pending.clone();
        viewport.connect_size_allocate(move |_, alloc| {
            let (w, h) = (alloc.width(), alloc.height());
            if w <= 0 || h <= 0 {
                return;
            }
            let (pw, ph) = {
                let a = app2.borrow();
                (a.project.win_width, a.project.win_height)
            };
            if w == pw && h == ph {
                return;
            }
            want2.set((w, h));
            if !idle_pending2.get() {
                idle_pending2.set(true);
                let app3 = app2.clone();
                let want3 = want2.clone();
                let idle_pending3 = idle_pending2.clone();
                glib::idle_add_local(move || {
                    idle_pending3.set(false);
                    let (w, h) = want3.get();
                    if w > 0 && h > 0 {
                        let (pw, ph) = {
                            let a = app3.borrow();
                            (a.project.win_width, a.project.win_height)
                        };
                        if w != pw || h != ph {
                            {
                                let mut a = app3.borrow_mut();
                                a.project.win_width = w;
                                a.project.win_height = h;
                            }
                            set_canvas_size(&app3, w, h);
                        }
                    }
                    glib::ControlFlow::Break
                });
            }
        });
    }
    {
        let app2 = app.clone();
        canvas_area.connect_button_press_event(move |area, ev| {
            area.grab_focus();
            canvas_button_press(
                &app2,
                ev.position().0 as i32,
                ev.position().1 as i32,
                ev.button(),
            );
            glib::Propagation::Stop
        });
    }
    {
        let app2 = app.clone();
        canvas_area.connect_button_release_event(move |_, ev| {
            canvas_button_release(
                &app2,
                ev.position().0 as i32,
                ev.position().1 as i32,
                ev.button(),
            );
            glib::Propagation::Stop
        });
    }
    {
        let app2 = app.clone();
        canvas_area.connect_motion_notify_event(move |_, ev| {
            canvas_motion(&app2, ev.position().0 as i32, ev.position().1 as i32);
            glib::Propagation::Stop
        });
    }
    {
        let app2 = app.clone();
        canvas_area.connect_key_press_event(move |_, ev| {
            if canvas_key(&app2, ev.keyval()) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
    }

    // ---- Menus ----
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_quit") {
        mi.connect_activate(|_| gtk::main_quit());
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_generate") {
        let app2 = app.clone();
        mi.connect_activate(move |_| on_generate(&app2));
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_new") {
        let app2 = app.clone();
        mi.connect_activate(move |_| {
            crate::canvas::clear_canvas(&app2);
            {
                let mut a = app2.borrow_mut();
                a.project = Project::default();
            }
            let (w, h) = {
                let a = app2.borrow();
                (a.project.win_width, a.project.win_height)
            };
            set_canvas_size(&app2, w, h);
            refresh_props(&app2);
            app2.borrow().status("New project");
        });
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_open") {
        let app2 = app.clone();
        mi.connect_activate(move |_| on_open(&app2));
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_save") {
        let app2 = app.clone();
        mi.connect_activate(move |_| on_save(&app2));
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_preferences") {
        let app2 = app.clone();
        mi.connect_activate(move |_| unowned_note(&app2, "Preferences live in lightgui-support"));
    }
    for id in ["mi_cmake_settings"] {
        if let Some(mi) = builder.object::<gtk::MenuItem>(id) {
            let app2 = app.clone();
            mi.connect_activate(move |_| {
                unowned_note(&app2, "CMake build lives in lightgui-support")
            });
        }
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_cmake_build") {
        let app2 = app.clone();
        mi.connect_activate(move |_| on_cmake_build(&app2));
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_cmake_open") {
        let app2 = app.clone();
        mi.connect_activate(move |_| on_cmake_open(&app2));
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_install_libraries") {
        let app2 = app.clone();
        mi.connect_activate(move |_| on_install_libraries(&app2));
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_view_code") {
        let app2 = app.clone();
        mi.connect_activate(move |_| toggle_code_view(&app2));
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_view_code_save") {
        let app2 = app.clone();
        mi.connect_activate(move |_| {
            save_code_view(&app2);
        });
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_view_code_open") {
        let app2 = app.clone();
        mi.connect_activate(move |_| {
            let parent = {
                let a = app2.borrow();
                a.code_window
                    .clone()
                    .unwrap_or_else(|| a.main_window.clone())
            };
            let dlg = gtk::FileChooserDialog::builder()
                .title("Open file in code tab")
                .transient_for(&parent)
                .action(gtk::FileChooserAction::Open)
                .build();
            dlg.add_button("Cancel", gtk::ResponseType::Cancel);
            dlg.add_button("Open", gtk::ResponseType::Accept);
            if dlg.run() == gtk::ResponseType::Accept {
                if let Some(path) = dlg.filename() {
                    open_code_file_tab(&app2, &path, true);
                }
            }
            dlg.close();
        });
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_about") {
        let app2 = app.clone();
        mi.connect_activate(move |_| {
            let parent = app2.borrow().main_window.clone();
            let dlg = gtk::AboutDialog::builder()
                .transient_for(&parent)
                .program_name("LightGUI Designer")
                .version(&crate::version::version_string())
                .comments(
                    "Visual XFrame designer — Rust port of LightGUI.\n\
                     562 widgets, four windows, GDB step debugger.",
                )
                .website("https://github.com/cnmcdee/lightgui_rust")
                .build();
            dlg.run();
            dlg.close();
        });
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_view_theme") {
        let app2 = app.clone();
        mi.connect_activate(move |_| {
            // Clone the window out of the RefCell first: the picker is
            // modal and its on_apply callback borrows the app, so no
            // borrow of `app` may be held across the call.
            let main_win = app2.borrow().main_window.clone();
            let app3 = app2.clone();
            lightgui_support::theme_picker_open(
                Some(&main_win),
                Some(Box::new(move |t| theme_ui::apply_theme(&app3, t))),
            );
        });
    }
    if let Some(mi) = builder.object::<gtk::CheckMenuItem>("mi_view_palette") {
        app.borrow_mut().palette_menu_item = Some(mi.clone());
        let app2 = app.clone();
        mi.connect_toggled(move |item| {
            let a = app2.borrow();
            if item.is_active() {
                a.palette_window.show_all();
                a.palette_window.present();
            } else {
                a.palette_window.hide();
            }
        });
    }
    if let Some(mi) = builder.object::<gtk::CheckMenuItem>("mi_view_inspector") {
        app.borrow_mut().inspector_menu_item = Some(mi.clone());
        let app2 = app.clone();
        mi.connect_toggled(move |item| {
            let a = app2.borrow();
            if item.is_active() {
                a.inspector_window.show_all();
                a.inspector_window.present();
            } else {
                a.inspector_window.hide();
            }
        });
    }
    {
        let app2 = app.clone();
        palette_window.connect_delete_event(move |w, _| {
            if let Some(item) = app2.borrow().palette_menu_item.clone() {
                item.set_active(false);
            }
            w.hide();
            glib::Propagation::Stop
        });
    }
    {
        let app2 = app.clone();
        inspector_window.connect_delete_event(move |w, _| {
            if let Some(item) = app2.borrow().inspector_menu_item.clone() {
                item.set_active(false);
            }
            w.hide();
            glib::Propagation::Stop
        });
    }
    if let Some(mi) = builder.object::<gtk::MenuItem>("mi_debug_open") {
        let app2 = app.clone();
        mi.connect_activate(move |_| unowned_note(&app2, "Debugger lives in lightgui-debug"));
    }
    for id in ["mi_debug_settings", "mi_dbg_settings"] {
        if let Some(mi) = builder.object::<gtk::MenuItem>(id) {
            let app2 = app.clone();
            mi.connect_activate(move |_| {
                unowned_note(&app2, "Debugger settings live in lightgui-debug")
            });
        }
    }
    for id in ["mi_dbg_break_main", "mi_dbg_stop_entry", "mi_dbg_pretty"] {
        if let Some(mi) = builder.object::<gtk::CheckMenuItem>(id) {
            let app2 = app.clone();
            mi.connect_activate(move |_| {
                unowned_note(&app2, "Debugger toggles live in lightgui-debug")
            });
        }
    }

    main_window.connect_destroy(|_| gtk::main_quit());
    {
        let app2 = app.clone();
        main_window.connect_key_press_event(move |_, ev| {
            let kv = ev.keyval();
            if ev.state().contains(gdk::ModifierType::CONTROL_MASK)
                && (kv == gdk::keys::constants::e || kv == gdk::keys::constants::E)
            {
                // The menu lives in the code window now: Ctrl+E is
                // the way back when the code window is hidden.
                crate::codeview::toggle_code_view(&app2);
                return glib::Propagation::Stop;
            }
            if kv == gdk::keys::constants::Delete || kv == gdk::keys::constants::BackSpace {
                let sel = app2.borrow().selected;
                if let Some(id) = sel {
                    crate::canvas::delete_item(&app2, id);
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        });
    }

    // The canvas background follows the saved UI theme until the
    // project sets its own window background.
    theme_ui::apply_theme_to_canvas(&app, &lightgui_support::theme::theme_current());
    refresh_props(&app);
    // Bulk parameter + colour palette sections, packed into the
    // inspector box below the property grid (mirrors C++ main()).
    bulk::build_bulk_ui(&app, &props_box);
    bulk::build_colour_ui(&app, &props_box);
    app.borrow()
        .status("Pick a widget from the palette to place it — Ctrl+E toggles the code window");
    main_window.show_all();

    // Palette window: its own top-level window, opened together with
    // the designer. Tight Lazarus-style packing via USER-priority CSS.
    palette_window.set_widget_name("palette_window");
    let pal_css = gtk::CssProvider::new();
    let _ = pal_css.load_from_data(
        b"#palette_window button { min-height: 20px; padding: 1px 2px; }\
         #palette_window button label { padding: 0px; font-size: 9pt; }\
         #palette_window button image { padding: 0px; }\
         #palette_window label { padding: 0px; }",
    );
    if let Some(screen) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &pal_css,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
    palette_window.show_all();
    inspector_window.show_all();
    park_palette_inspector(&app);

    // The code window is a separate top-level window that opens
    // together with the designer (View -> Code View toggles it).
    open_code_view(&app);

    let selftest = std::env::var_os("LIGHTGUI_SELFTEST").is_some();
    if selftest {
        let app2 = app.clone();
        glib::idle_add_local(move || {
            selftest::selftest_step(&app2);
            glib::ControlFlow::Break
        });
    }
    let pal_selftest = std::env::var_os("LIGHTGUI_PALETTE_SELFTEST").is_some();
    if let Some(path) = std::env::var("LIGHTGUI_PALETTE_DUMP").ok() {
        let app2 = app.clone();
        glib::idle_add_local(move || {
            selftest::palette_dump_step(&app2, &path);
            glib::ControlFlow::Break
        });
    } else if let Some(log) = std::env::var("LIGHTGUI_PALETTE_SELFTEST").ok() {
        let app2 = app.clone();
        glib::idle_add_local(move || {
            selftest::palette_test_step(&app2, &log);
            glib::ControlFlow::Break
        });
    }

    gtk::main();
    let code = if selftest {
        app.borrow().selftest_rc
    } else if pal_selftest {
        app.borrow().palette_selftest_rc
    } else {
        0
    };
    std::process::exit(code);
}

fn current_project(app: &Shared) -> Project {
    let a = app.borrow();
    let mut p = a.project.clone();
    p.widgets = a.model_widgets();
    p
}

fn on_generate(app: &Shared) {
    let parent = app.borrow().main_window.clone();
    let dlg = gtk::FileChooserDialog::builder()
        .title("Generate C++/XFrame project")
        .transient_for(&parent)
        .action(gtk::FileChooserAction::SelectFolder)
        .build();
    dlg.add_button("Cancel", gtk::ResponseType::Cancel);
    dlg.add_button("Generate", gtk::ResponseType::Accept);
    if dlg.run() == gtk::ResponseType::Accept {
        if let Some(dir) = dlg.filename() {
            let project = current_project(app);
            let res = lightgui_gen::generate_project(&project, &project.widgets, &dir);
            if res.ok {
                // Remember the folder so File → Build with CMake…
                // rebuilds it without asking again (mirrors C++).
                app.borrow_mut().last_cmake_dir = dir.to_string_lossy().to_string();
                app.borrow().status(&format!(
                    "Generated {} files in {}",
                    res.files.len(),
                    dir.display()
                ));
            } else {
                app.borrow()
                    .status(&format!("Generate failed: {}", res.error));
            }
            refresh_code_view(app);
        }
    }
    dlg.close();
}

// ------------------------------------------------------- CMake
// (lightgui-support::cmake) Builds a project directory with CMake
// instead of the plain g++ / make command. Settings (generator, build
// type, build directory) live in ~/.config/lightgui/cmake.conf.
// Mirrors C++ `show_build_result` / `cmake_build_dir` /
// `on_cmake_build` / `on_cmake_open` in src/main.cpp, including the
// console-dialog fix: the log area is packed expanding so it fills
// the dialog (gtk-rs `pack_start` with expand=true — the C bug was
// packing with expand=FALSE), the full log is shown (no truncation),
// long lines wrap, and the view starts scrolled to the end of the
// log, where build failures are.
// Generic scrollable log dialog: the log area is packed expanding so
// it fills the dialog (see the CMake console fix), long lines wrap,
// and the view starts scrolled to the end of the log. Used by the
// CMake build result and by Install Libraries.
fn show_log_dialog(app: &Shared, title: &str, head: &str, log: &str) {
    let parent = app.borrow().main_window.clone();
    let dlg = gtk::Dialog::with_buttons(
        Some(title),
        Some(&parent),
        gtk::DialogFlags::MODAL,
        &[("Close", gtk::ResponseType::Close)],
    );
    dlg.set_default_size(700, 420);
    let view = gtk::TextView::new();
    view.set_editable(false);
    view.set_monospace(true);
    // Wrap long lines so the whole log is readable without horizontal
    // scrolling.
    view.set_wrap_mode(gtk::WrapMode::Char);
    if let Some(buf) = view.buffer() {
        buf.set_text(&format!("{head}{log}"));
    }
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.add(&view);
    // Pack expanding so the log fills the dialog (see note above).
    dlg.content_area().pack_start(&scroll, true, true, 0);
    dlg.show_all();
    // Failures land at the end of the log: start scrolled there so the
    // error is visible immediately; the user can scroll up for the
    // rest. Do it in an idle callback, not right after show_all:
    // scrolling before the dialog is realized/allocated computes
    // against the not-yet-final size and lands a few lines short of
    // the true end. The idle runs inside the dialog's loop, after
    // allocation.
    let view2 = view.clone();
    glib::idle_add_local_once(move || {
        if let Some(buf) = view2.buffer() {
            let mut end = buf.end_iter();
            view2.scroll_to_iter(&mut end, 0.0, false, 0.0, 0.0);
        }
    });
    dlg.run();
    // hide(), not close(): close() leaves the dialog mapped in this
    // gtk-rs build (verified live on the Install Libraries confirm).
    dlg.hide();
}

fn show_build_result(app: &Shared, title: &str, r: &lightgui_support::CMakeBuildResult) {
    let msg = if r.ok {
        format!("CMake build OK — {}", r.exe_path)
    } else {
        "CMake build FAILED — see log".to_string()
    };
    app.borrow().status(&msg);
    let head = if r.ok {
        format!("Build succeeded.\nExecutable: {}\n\n", r.exe_path)
    } else {
        "Build FAILED.\n\n".to_string()
    };
    // Show the full log: the text view scrolls, so a long build log is
    // fully visible instead of only its tail.
    show_log_dialog(app, title, &head, &r.output);
}

/// Configure + build `dir` with the saved CMake settings and report
/// the result. Returns false when `dir` holds no CMakeLists.txt.
fn cmake_build_dir(app: &Shared, dir: &str) -> bool {
    if !lightgui_support::cmake_project_exists(dir) {
        app.borrow()
            .status(&format!("No CMakeLists.txt in {dir}"));
        let parent = app.borrow().main_window.clone();
        let msg = gtk::MessageDialog::new(
            Some(&parent),
            gtk::DialogFlags::MODAL,
            gtk::MessageType::Error,
            gtk::ButtonsType::Ok,
            &format!("No CMakeLists.txt in:\n{dir}"),
        );
        msg.run();
        msg.close();
        return false;
    }
    let mut settings = lightgui_support::CMakeSettings::default();
    settings.load("");
    app.borrow()
        .status(&format!("Building with CMake in {dir} …"));
    let r = lightgui_support::cmake_build_project(dir, &settings);
    show_build_result(app, &format!("CMake build — {dir}"), &r);
    r.ok
}

/// File → Build with CMake… : rebuilds the last generated project, or
/// asks for a project folder when there is none yet.
fn on_cmake_build(app: &Shared) {
    let mut dir = app.borrow().last_cmake_dir.clone();
    if dir.is_empty() || !lightgui_support::cmake_project_exists(&dir) {
        let parent = app.borrow().main_window.clone();
        let dlg = gtk::FileChooserDialog::builder()
            .title("Build with CMake — choose a project folder")
            .transient_for(&parent)
            .action(gtk::FileChooserAction::SelectFolder)
            .build();
        dlg.add_button("Cancel", gtk::ResponseType::Cancel);
        dlg.add_button("Build", gtk::ResponseType::Accept);
        if dlg.run() != gtk::ResponseType::Accept {
            dlg.close();
            return;
        }
        let Some(folder) = dlg.filename() else {
            dlg.close();
            return;
        };
        dlg.close();
        dir = folder.to_string_lossy().to_string();
    }
    cmake_build_dir(app, &dir);
}

/// File → Open CMake Project… : point the designer at any directory
/// holding a CMakeLists.txt (generated or hand-written) and build it.
fn on_cmake_open(app: &Shared) {
    let parent = app.borrow().main_window.clone();
    let dlg = gtk::FileChooserDialog::builder()
        .title("Open CMake Project — choose a folder with a CMakeLists.txt")
        .transient_for(&parent)
        .action(gtk::FileChooserAction::SelectFolder)
        .build();
    dlg.add_button("Cancel", gtk::ResponseType::Cancel);
    dlg.add_button("Open & Build", gtk::ResponseType::Accept);
    if dlg.run() != gtk::ResponseType::Accept {
        dlg.close();
        return;
    }
    let Some(folder) = dlg.filename() else {
        dlg.close();
        return;
    };
    dlg.close();
    let dir = folder.to_string_lossy().to_string();
    // So Build with CMake… rebuilds it (mirrors C++).
    app.borrow_mut().last_cmake_dir = dir.clone();
    cmake_build_dir(app, &dir);
}

// ------------------------------------------------------- Install Libraries
// Tools → Install Libraries… : make LightGUI globally available by
// running `make install` in the checkout as root. The install target
// (Makefile) copies the widget headers to /usr/local/include/lightgui
// (so generated apps build), the designer binary to
// /usr/local/bin/lightgui-designer, the palette icons to
// /usr/local/share/lightgui, and a desktop entry + icon so the app
// menu lists it. There are no shared libraries to install (the
// widgets are header-only), so no ldconfig step is needed. Mirrors
// C++ `on_install_libraries` in src/main.cpp.
//
// The install runs as root via pkexec when available (graphical root
// password prompt) or, when pkexec is missing, via sudo -S with the
// password typed into a dialog (the password is piped to sudo's stdin
// and wiped from memory immediately after; it is never written to disk
// or passed on a command line). The build step runs first as the user
// so no root-owned build artefacts land in the checkout.

/// Run a command and capture its combined stdout+stderr; `stdin_text`
/// (empty = none) is written to the child's stdin first. Returns
/// (exit code, combined output).
fn run_command_capture(
    prog: &str,
    args: &[&str],
    stdin_text: &str,
    dir: Option<&str>,
) -> (i32, String) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(prog);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (-1, format!("cannot run {prog}: {e}\n")),
    };
    if !stdin_text.is_empty() {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(stdin_text.as_bytes());
        }
    }
    match child.wait_with_output() {
        Ok(out) => {
            let mut combined = String::from_utf8_lossy(&out.stdout).to_string();
            combined.push_str(&String::from_utf8_lossy(&out.stderr));
            (out.status.code().unwrap_or(-1), combined)
        }
        Err(e) => (-1, format!("cannot run {prog}: {e}\n")),
    }
}

/// Absolute path of a helper program, or "" when it is not on PATH.
fn find_program(name: &str) -> String {
    let (rc, out) = run_command_capture("which", &[name], "", None);
    if rc == 0 {
        out.trim().to_string()
    } else {
        String::new()
    }
}

/// Absolute path of `cargo` (it lives in ~/.cargo/bin, which is not
/// always on a GUI process's PATH).
fn find_cargo() -> String {
    let from_path = find_program("cargo");
    if !from_path.is_empty() {
        return from_path;
    }
    if let Ok(home) = std::env::var("HOME") {
        for cand in [
            format!("{home}/.cargo/bin/cargo"),
            "/root/.cargo/bin/cargo".to_string(),
            "/usr/local/bin/cargo".to_string(),
            "/usr/local/cargo/bin/cargo".to_string(),
        ] {
            if std::path::Path::new(&cand).is_file() {
                return cand;
            }
        }
    }
    "cargo".to_string()
}

/// The Rust checkout the designer is running from: the directory
/// holding the running binary's ancestors, or the current directory,
/// when it looks like a checkout (Cargo.toml + crates/
/// lightgui-designer). "" when neither does.
fn find_checkout_dir() -> String {
    fn looks_like_checkout(d: &std::path::Path) -> bool {
        d.join("Cargo.toml").is_file() && d.join("crates/lightgui-designer").is_dir()
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(|p| p.to_path_buf());
        while let Some(d) = dir {
            if looks_like_checkout(&d) {
                return d.to_string_lossy().to_string();
            }
            dir = d.parent().map(|p| p.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if looks_like_checkout(&cwd) {
            return cwd.to_string_lossy().to_string();
        }
    }
    String::new()
}

/// The C repo (for the widget headers + palette icons the Rust
/// install copies): the `lightgui` sibling of the Rust checkout.
/// "" when there is none (the Makefile then skips those parts).
fn find_cmake_src_dir(rust_repo: &str) -> String {
    let sib = std::path::Path::new(rust_repo).join("../lightgui");
    if sib.join("widgets/icons").is_dir() {
        if let Ok(c) = std::fs::canonicalize(&sib) {
            return c.to_string_lossy().to_string();
        }
        return sib.to_string_lossy().to_string();
    }
    String::new()
}

/// Ask for the sudo password (used only when pkexec is missing).
/// Returns None when the user cancels.
fn ask_sudo_password(app: &Shared) -> Option<String> {
    let parent = app.borrow().main_window.clone();
    let dlg = gtk::Dialog::with_buttons(
        Some("Install Libraries — sudo password"),
        Some(&parent),
        gtk::DialogFlags::MODAL,
        &[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Install", gtk::ResponseType::Accept),
        ],
    );
    // Enter in the password entry must submit (activates_default needs
    // a default response set on the dialog).
    dlg.set_default_response(gtk::ResponseType::Accept);
    let label = gtk::Label::new(Some(
        "pkexec is not installed, so the install will run with sudo.\n\
         Enter your login password (the one sudo asks for):",
    ));
    label.set_selectable(true);
    let entry = gtk::Entry::new();
    entry.set_visibility(false);
    entry.set_activates_default(true);
    // Enter in the entry must submit even if the default-widget chain
    // does not fire (verified live: Return alone did not submit, so
    // wire the entry's activate signal directly to Accept).
    {
        let d = dlg.clone();
        entry.connect_activate(move |_| {
            d.response(gtk::ResponseType::Accept);
        });
    }
    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 8);
    vbox.set_border_width(12);
    vbox.pack_start(&label, false, false, 0);
    vbox.pack_start(&entry, false, false, 0);
    dlg.content_area().pack_start(&vbox, false, false, 0);
    dlg.show_all();
    let ok = dlg.run() == gtk::ResponseType::Accept;
    let pw = if ok {
        entry.text().to_string()
    } else {
        String::new()
    };
    // hide(), not close(): close() leaves the dialog mapped in this
    // gtk-rs build (verified live — the dialog stayed visible).
    dlg.hide();
    if ok {
        Some(pw)
    } else {
        None
    }
}

fn on_install_libraries(app: &Shared) {
    let repo = find_checkout_dir();
    if repo.is_empty() {
        app.borrow().status("Install Libraries needs a LightGUI checkout");
        let parent = app.borrow().main_window.clone();
        let msg = gtk::MessageDialog::new(
            Some(&parent),
            gtk::DialogFlags::MODAL,
            gtk::MessageType::Error,
            gtk::ButtonsType::Ok,
            "Install Libraries needs a LightGUI checkout.\n\n\
             Run the designer from the checkout (cargo run -p \
             lightgui-designer) and try again.",
        );
        msg.run();
        msg.close();
        return;
    }
    let parent = app.borrow().main_window.clone();
    let confirm = gtk::Dialog::with_buttons(
        Some("Install Libraries"),
        Some(&parent),
        gtk::DialogFlags::MODAL,
        &[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Install", gtk::ResponseType::Accept),
        ],
    );
    confirm.set_default_response(gtk::ResponseType::Accept);
    let label = gtk::Label::new(Some(&format!(
        "Install LightGUI (Rust) system-wide from:\n{repo}\n\n\
         \u{2022} Widget headers  \u{2192} /usr/local/include/lightgui\n\
         \u{2003}(what generated apps include and link against)\n\
         \u{2022} Designer binary \u{2192} /usr/local/bin/lightgui-designer\n\
         \u{2022} Palette icons \u{2192} /usr/local/share/lightgui/icons\n\
         \u{2022} Desktop entry + icon \u{2192} the app menu\n\n\
         The widgets are header-only, so there are no shared\n\
         libraries and no ldconfig step.\n\n\
         This runs as root: a password prompt will appear."
    )));
    label.set_selectable(true);
    confirm.content_area().pack_start(&label, false, false, 0);
    confirm.show_all();
    let go = confirm.run() == gtk::ResponseType::Accept;
    // hide(), not close(): close() leaves the dialog mapped in this
    // gtk-rs build (verified live — the dialog stayed visible).
    confirm.hide();
    if !go {
        return;
    }

    // Step 1: make sure the binary is freshly built, as the user, so
    // the privileged install never rebuilds (and never leaves
    // root-owned build artefacts in the checkout).
    app.borrow()
        .status("Install Libraries: building designer…");
    let cargo = find_cargo();
    let (rc, out) = run_command_capture(
        &cargo,
        &["build", "-p", "lightgui-designer"],
        "",
        Some(&repo),
    );
    if rc != 0 {
        show_log_dialog(
            app,
            "Install Libraries",
            "Install FAILED — the designer did not build.\n\n\
             Rebuild it first (cargo build -p lightgui-designer) \
             and try again.\n\n",
            &out,
        );
        app.borrow()
            .status("Install Libraries FAILED — build failed");
        return;
    }
    // Step 2: the install itself, as root.
    app.borrow()
        .status("Install Libraries: installing as root…");
    let make = {
        let m = find_program("make");
        if m.is_empty() {
            "/usr/bin/make".to_string()
        } else {
            m
        }
    };
    let c_src = find_cmake_src_dir(&repo);
    let src_arg = if c_src.is_empty() {
        String::new()
    } else {
        format!("LIGHTGUI_SRC={c_src}")
    };
    let mut install_args: Vec<&str> =
        vec![make.as_str(), "-C", &repo, "install"];
    if !src_arg.is_empty() {
        install_args.push(src_arg.as_str());
    }
    let pkexec = find_program("pkexec");
    let (rc, out) = if !pkexec.is_empty() {
        let mut args: Vec<&str> = vec![pkexec.as_str()];
        args.extend_from_slice(&install_args);
        run_command_capture(&args[0], &args[1..], "", None)
    } else {
        let Some(mut pw) = ask_sudo_password(app) else {
            app.borrow().status("Install Libraries cancelled");
            return;
        };
        pw.push('\n');
        let mut args: Vec<&str> = vec!["sudo", "-S"];
        args.extend_from_slice(&install_args);
        let res = run_command_capture(&args[0], &args[1..], &pw, None);
        // Wipe the password from memory as soon as sudo has it.
        // (as_bytes_mut is unsafe: it can break String's UTF-8
        // invariant, but writing zeros is safe here.)
        unsafe {
            for b in pw.as_bytes_mut() {
                *b = 0;
            }
        }
        res
    };
    if rc == 0 {
        show_log_dialog(
            app,
            "Install Libraries",
            "Install succeeded.\n\n\
             LightGUI (Rust) is now available system-wide:\n\
             \u{2022} run `lightgui-designer` from anywhere\n\
             \u{2022} generated apps build against\n\
             \u{2003}/usr/local/include/lightgui\n\
             \u{2022} LightGUI (Rust) is in the app menu\n\n",
            &out,
        );
        app.borrow()
            .status("Install Libraries: installed to /usr/local");
    } else {
        show_log_dialog(app, "Install Libraries", "Install FAILED.\n\n", &out);
        app.borrow()
            .status("Install Libraries FAILED — see log");
    }
}

fn on_open(app: &Shared) {
    let parent = app.borrow().main_window.clone();
    let dlg = gtk::FileChooserDialog::builder()
        .title("Open project")
        .transient_for(&parent)
        .action(gtk::FileChooserAction::Open)
        .build();
    dlg.add_button("Cancel", gtk::ResponseType::Cancel);
    dlg.add_button("Open", gtk::ResponseType::Accept);
    if dlg.run() == gtk::ResponseType::Accept {
        if let Some(path) = dlg.filename() {
            match load_project_file(&path) {
                Ok(p) => {
                    load_into_canvas(app, &p);
                    app.borrow().status(&format!("Opened {}", path.display()));
                }
                Err(e) => app.borrow().status(&format!("Open failed: {e}")),
            }
        }
    }
    dlg.close();
}

fn on_save(app: &Shared) {
    let parent = app.borrow().main_window.clone();
    let dlg = gtk::FileChooserDialog::builder()
        .title("Save project")
        .transient_for(&parent)
        .action(gtk::FileChooserAction::Save)
        .build();
    dlg.add_button("Cancel", gtk::ResponseType::Cancel);
    dlg.add_button("Save", gtk::ResponseType::Accept);
    dlg.set_current_name("project.fdj");
    if dlg.run() == gtk::ResponseType::Accept {
        if let Some(path) = dlg.filename() {
            let project = current_project(app);
            match save_project_file(&path, &project) {
                Ok(()) => app.borrow().status(&format!("Saved {}", path.display())),
                Err(e) => app.borrow().status(&format!("Save failed: {e}")),
            }
        }
    }
    dlg.close();
}

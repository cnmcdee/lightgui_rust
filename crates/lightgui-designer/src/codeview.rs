//! Code window — the separate top-level window showing the generated
//! C++/GTK code for the current canvas, as a tabbed multi-file editor
//! (one tab per file).
//!
//! Port of `open_code_view()` / `toggle_code_view()` /
//! `refresh_code_view()` in `src/main.cpp` (lightgui eb0b5fc). The C++
//! window hosts the full codeview widget (syntax highlight, folding,
//! breakpoints — `src/codeview.cpp`, owned by the lightgui-support
//! crate); this window shows the generated code itself, refreshed from
//! `lightgui-gen` on every open and on every Generate, parked beside
//! the other top-level windows instead of over the canvas.
//!
//! Each tab shows one file's exact contents (no generated header is
//! prepended, so Ctrl+S writes the buffer back verbatim). The dirty
//! ●, the Ctrl+S save and the theme highlighting are all tracked per
//! tab. `refresh_code_view` regenerates the project and syncs the
//! *generated* tabs; files opened by hand with View -> Open File in
//! Code Tab… are left alone. A refresh still discards unsaved hand
//! edits in generated tabs, and the statusbar says so, exactly as the
//! old single-view code did.
//!
//! The menu bar lives at the top of this window (moved out of the
//! main designer window, which is just the canvas + statusbar now).
//!
//! Honest limit: this is generated code. The next Generate (or
//! reopening the code window) rewrites the file from the model and
//! wipes hand edits — the save status message says so. There is no
//! merge-back into the designer model.
//!
//! Note on folding: the designer's code window is a plain
//! `GtkTextView` and never had `//region` folding — folding lives in
//! the lightgui-support codeview widget, which is not wired into this
//! designer. Tabs preserve the behaviours this window actually had:
//! editable code, per-tab dirty indicator, Ctrl+S save, theme
//! highlighting.

use crate::state::Shared;
use gtk::prelude::*;
use lightgui_support::theme::{theme_apply_to_view, theme_current, theme_highlight_buffer};

/// Primary monitor geometry `(x, y, width, height)`, falling back to
/// 1920x1080 when no monitor is reported.
pub fn monitor_geometry() -> (i32, i32, i32, i32) {
    if let Some(display) = gdk::Display::default() {
        if let Some(mon) = display.primary_monitor() {
            let g = mon.geometry();
            return (g.x(), g.y(), g.width(), g.height());
        }
    }
    (0, 0, 1920, 1080)
}

/// One open file in the code window's notebook.
#[derive(Clone)]
pub struct CodeTab {
    pub view: gtk::TextView,
    /// The file this tab edits (`None` for the generation-error tab).
    pub file: Option<std::path::PathBuf>,
    /// True for tabs `refresh_code_view` manages (regenerated files);
    /// false for files opened by hand, which a refresh never touches.
    pub generated: bool,
    pub dirty: bool,
    /// The notebook tab label (basename, plus " ●" while dirty).
    pub label: gtk::Label,
}

fn tab_label_text(tab: &CodeTab) -> String {
    let base = tab
        .file
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "(error)".to_string());
    if tab.dirty {
        format!("{base} ●")
    } else {
        base
    }
}

fn current_tab_index(app: &Shared) -> Option<usize> {
    let a = app.borrow();
    let nb = a.code_notebook.clone()?;
    nb.current_page().map(|p| p as usize)
}

fn current_tab(app: &Shared) -> Option<CodeTab> {
    let idx = current_tab_index(app)?;
    app.borrow().code_tabs.get(idx).cloned()
}

/// Window title follows the current tab's dirty state.
fn update_code_title(app: &Shared) {
    let win = app.borrow().code_window.clone();
    let Some(win) = win else {
        return;
    };
    let dirty = current_tab(app).map(|t| t.dirty).unwrap_or(false);
    win.set_title(if dirty {
        "LightGUI — Code ●"
    } else {
        "LightGUI — Code"
    });
}

fn set_tab_dirty(app: &Shared, idx: usize, dirty: bool) {
    {
        let mut a = app.borrow_mut();
        if let Some(tab) = a.code_tabs.get_mut(idx) {
            tab.dirty = dirty;
            tab.label.set_text(&tab_label_text(tab));
        }
    }
    update_code_title(app);
}

/// Apply the current UI theme to every open tab (background/
/// foreground CSS + syntax highlighting of the shown text).
pub fn apply_code_theme(app: &Shared) {
    let views: Vec<gtk::TextView> = app
        .borrow()
        .code_tabs
        .iter()
        .map(|t| t.view.clone())
        .collect();
    let theme = theme_current();
    for view in views {
        theme_apply_to_view(view.upcast_ref(), &theme);
        if let Some(buf) = view.buffer() {
            theme_highlight_buffer(&buf, &theme);
        }
    }
}

/// Build a tab's widgets and wire its dirty tracking. `text` is the
/// file's exact contents.
fn make_tab(
    app: &Shared,
    file: Option<std::path::PathBuf>,
    generated: bool,
    text: &str,
) -> (gtk::ScrolledWindow, CodeTab) {
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    let view = gtk::TextView::new();
    view.set_monospace(true);
    view.set_editable(true);
    view.set_cursor_visible(true);
    view.set_wrap_mode(gtk::WrapMode::None);
    if let Some(buf) = view.buffer() {
        buf.set_text(text);
    }
    scroll.add(&view);
    let tab = CodeTab {
        view: view.clone(),
        file,
        generated,
        dirty: false,
        label: gtk::Label::new(None),
    };
    tab.label.set_text(&tab_label_text(&tab));
    // Any edit marks this tab dirty (● in the tab label + window
    // title). The tab is found by its view: page numbers shift as
    // tabs are added/removed, so never capture an index.
    {
        let app2 = app.clone();
        if let Some(buf) = view.buffer() {
            buf.connect_changed(move |_| {
                let idx = {
                    let a = app2.borrow();
                    a.code_tabs.iter().position(|t| t.view == view)
                };
                if let Some(idx) = idx {
                    set_tab_dirty(&app2, idx, true);
                }
            });
        }
    }
    (scroll, tab)
}

/// Regenerate the project into the scratch dir and sync the generated
/// tabs with the result: one tab per generated file (updated in place
/// when it already exists), stale generated tabs removed, the main
/// window source selected. Hand-opened tabs are left alone.
///
/// If a generated tab had unsaved hand edits, the refresh discards
/// them and the statusbar says so.
pub fn refresh_code_view(app: &Shared) {
    let (notebook, gen_dir, project, widgets) = {
        let a = app.borrow();
        (
            a.code_notebook.clone(),
            a.gen_dir.clone(),
            a.project.clone(),
            a.model_widgets(),
        )
    };
    let Some(notebook) = notebook else {
        return;
    };
    let _ = std::fs::create_dir_all(&gen_dir);
    let res = lightgui_gen::generate_project(&project, &widgets, &gen_dir);
    if !res.ok {
        let text = format!("Code generation failed: {}\n", res.error);
        let existing = app
            .borrow()
            .code_tabs
            .iter()
            .position(|t| t.file.is_none() && t.generated);
        match existing {
            Some(idx) => {
                let view = app.borrow().code_tabs[idx].view.clone();
                if let Some(buf) = view.buffer() {
                    buf.set_text(&text);
                }
                set_tab_dirty(app, idx, false);
                notebook.set_current_page(Some(idx as u32));
            }
            None => {
                let (scroll, tab) = make_tab(app, None, true, &text);
                let page = notebook.append_page(&scroll, Some(&tab.label));
                app.borrow_mut().code_tabs.push(tab);
                scroll.show_all();
                notebook.set_current_page(Some(page));
            }
        }
        app.borrow()
            .status(&format!("Code generation failed: {}", res.error));
        apply_code_theme(app);
        return;
    }
    let was_dirty = app
        .borrow()
        .code_tabs
        .iter()
        .any(|t| t.generated && t.dirty);
    // `GenResult::files` are absolute-path strings; work with paths.
    let file_paths: Vec<std::path::PathBuf> =
        res.files.iter().map(std::path::PathBuf::from).collect();
    // Drop generated tabs whose file vanished (this also drops the
    // generation-error tab, which has no file).
    {
        let mut a = app.borrow_mut();
        let mut i = a.code_tabs.len();
        while i > 0 {
            i -= 1;
            let drop = {
                let t = &a.code_tabs[i];
                t.generated && !file_paths.iter().any(|f| Some(f) == t.file.as_ref())
            };
            if drop {
                notebook.remove_page(Some(i as u32));
                a.code_tabs.remove(i);
            }
        }
    }
    // Update existing generated tabs, add new ones.
    for path in &file_paths {
        let body = match std::fs::read_to_string(path) {
            Ok(src) => src,
            Err(e) => format!("// (unreadable: {e})\n"),
        };
        let existing = app
            .borrow()
            .code_tabs
            .iter()
            .position(|t| t.file.as_ref() == Some(path));
        match existing {
            Some(idx) => {
                let view = app.borrow().code_tabs[idx].view.clone();
                if let Some(buf) = view.buffer() {
                    buf.set_text(&body);
                }
                set_tab_dirty(app, idx, false);
            }
            None => {
                let (scroll, tab) = make_tab(app, Some(path.clone()), true, &body);
                let _page = notebook.append_page(&scroll, Some(&tab.label));
                app.borrow_mut().code_tabs.push(tab);
                scroll.show_all();
            }
        }
    }
    // Select the main window source (the class .cpp), as before.
    let main_cpp = file_paths
        .iter()
        .find(|f| f.to_string_lossy().ends_with(".cpp") && !f.to_string_lossy().contains("main"))
        .or_else(|| {
            file_paths
                .iter()
                .find(|f| f.to_string_lossy().ends_with(".cpp"))
        })
        .or_else(|| file_paths.first());
    if let Some(path) = main_cpp {
        if let Some(idx) = app
            .borrow()
            .code_tabs
            .iter()
            .position(|t| t.file.as_ref() == Some(path))
        {
            notebook.set_current_page(Some(idx as u32));
        }
    }
    if was_dirty {
        app.borrow().status(
            "Code view refreshed — unsaved edits discarded (Generate overwrites hand edits)",
        );
    }
    // Re-apply the UI theme: the new text needs fresh highlighting.
    apply_code_theme(app);
    update_code_title(app);
}

/// Open `path` in its own tab (reusing the tab if it is already
/// open), optionally selecting it. Returns the page index.
pub fn open_code_file_tab(app: &Shared, path: &std::path::Path, select: bool) -> Option<i32> {
    let (notebook, existing) = {
        let a = app.borrow();
        (
            a.code_notebook.clone(),
            a.code_tabs
                .iter()
                .position(|t| t.file.as_deref() == Some(path)),
        )
    };
    let Some(notebook) = notebook else {
        return None;
    };
    if let Some(idx) = existing {
        if select {
            notebook.set_current_page(Some(idx as u32));
        }
        return Some(idx as i32);
    }
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            app.borrow()
                .status(&format!("Cannot open {}: {e}", path.display()));
            return None;
        }
    };
    let (scroll, tab) = make_tab(app, Some(path.to_path_buf()), false, &text);
    let page = notebook.append_page(&scroll, Some(&tab.label));
    app.borrow_mut().code_tabs.push(tab);
    scroll.show_all();
    if select {
        notebook.set_current_page(Some(page));
    }
    apply_code_theme(app);
    Some(page as i32)
}

/// Save the current tab's contents back to its file. Returns true on
/// success.
///
/// Honest limit: generated tabs hold generated code. The next
/// Generate (or reopening the code window) rewrites the file from the
/// model and wipes hand edits — the status message after saving says
/// so. There is no merge-back into the designer model.
pub fn save_code_view(app: &Shared) -> bool {
    let Some(tab) = current_tab(app) else {
        return false;
    };
    let Some(path) = tab.file.clone() else {
        app.borrow()
            .status("Nothing to save — the current tab is not a file");
        return false;
    };
    let Some(buf) = tab.view.buffer() else {
        return false;
    };
    let body = buf
        .text(&buf.start_iter(), &buf.end_iter(), false)
        .map(|t| t.to_string())
        .unwrap_or_default();
    match std::fs::write(&path, body) {
        Ok(()) => {
            if let Some(idx) = current_tab_index(app) {
                set_tab_dirty(app, idx, false);
            }
            if tab.generated {
                app.borrow().status(&format!(
                    "Saved {} — note: the next Generate overwrites hand edits",
                    path.display()
                ));
            } else {
                app.borrow().status(&format!("Saved {}", path.display()));
            }
            true
        }
        Err(e) => {
            app.borrow().status(&format!("Save failed: {e}"));
            false
        }
    }
}

/// Open (or re-show) the code window, parking it beside the other
/// top-level windows on first creation. Mirrors C++ `open_code_view()`.
///
/// The window carries the menu bar (moved out of the main designer
/// window) above the tabbed editor. Closing the window hides it (the
/// app keeps running); reopening from View -> Code View — or Ctrl+E
/// on the main window — restores it, refreshed.
pub fn open_code_view(app: &Shared) {
    let exists = app.borrow().code_window.is_some();
    if exists {
        let win = app.borrow().code_window.clone().unwrap();
        win.show();
        win.present();
        refresh_code_view(app);
        return;
    }
    let win = gtk::Window::new(gtk::WindowType::Toplevel);
    win.set_title("LightGUI — Code");
    win.set_default_size(1000, 700);
    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // The menu bar, moved out of the main designer window.
    if let Some(menubar) = app.borrow().menubar.clone() {
        vbox.pack_start(&menubar, false, false, 0);
    }
    let notebook = gtk::Notebook::new();
    notebook.set_scrollable(true);
    {
        let app2 = app.clone();
        notebook.connect_switch_page(move |_, _, _| {
            update_code_title(&app2);
        });
    }
    vbox.pack_start(&notebook, true, true, 0);
    win.add(&vbox);
    // Closing the window hides it (the app keeps running); reopening
    // from View -> Code View (or Ctrl+E) restores it, refreshed.
    win.connect_delete_event(|w, _| {
        w.hide();
        glib::Propagation::Stop
    });
    // Ctrl+S in the code window saves the current tab's file.
    {
        let app2 = app.clone();
        win.connect_key_press_event(move |_, ev| {
            if ev.state().contains(gdk::ModifierType::CONTROL_MASK) {
                let kv = ev.keyval();
                if kv == gdk::keys::constants::s || kv == gdk::keys::constants::S {
                    save_code_view(&app2);
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        });
    }
    {
        let mut a = app.borrow_mut();
        a.code_notebook = Some(notebook);
        a.code_window = Some(win.clone());
    }
    win.show_all();
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    // Park beside the other top-level windows instead of stacking over
    // the design window: first choice right of the rightmost visible
    // window; else below the design window; else a small cascade offset.
    let (mx, my, _mw, mh, right) = {
        let a = app.borrow();
        let (mx, my) = a.main_window.position();
        let (mw, mh) = a.main_window.size();
        let mut right = mx + mw;
        for w in [&a.palette_window, &a.inspector_window] {
            if w.is_visible() {
                let (px, _) = w.position();
                let (pw, _) = w.size();
                if px + pw > right {
                    right = px + pw;
                }
            }
        }
        (mx, my, mw, mh, right)
    };
    let (mgx, mgy, mgw, mgh) = monitor_geometry();
    let (cw, ch) = (1000, 700);
    let (mut cx, mut cy) = (mx + 48, my + 48);
    if right + 12 + cw <= mgx + mgw {
        cx = right + 12;
        cy = my;
    } else if my + mh + 12 + ch <= mgy + mgh {
        cx = mx;
        cy = my + mh + 12;
    }
    win.move_(cx, cy);
    refresh_code_view(app);
}

/// View -> Code View toggles the separate top-level code window.
pub fn toggle_code_view(app: &Shared) {
    let visible = app
        .borrow()
        .code_window
        .as_ref()
        .map(|w| w.is_visible())
        .unwrap_or(false);
    if visible {
        if let Some(w) = app.borrow().code_window.clone() {
            w.hide();
        }
    } else {
        open_code_view(app);
    }
}

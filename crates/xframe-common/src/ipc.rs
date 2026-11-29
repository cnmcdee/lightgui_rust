//! Palette <-> layout file IPC, a direct port of `widgets/common/ipc.h`.
//! Palette -> layout: the palette writes the selected widget name to the
//! selection file on every selection; the layout polls the file's mtime.
//! Layout -> tests: the layout writes its full placed-widget state to the
//! state file after every mutation.

use std::path::PathBuf;

/// `$LIGHTGUI_SELECTION` or `/tmp/lightgui-selection.txt`.
pub fn selection_path() -> PathBuf {
    std::env::var("LIGHTGUI_SELECTION")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/lightgui-selection.txt"))
}

/// `$LIGHTGUI_LAYOUT_STATE` or `/tmp/lightgui-layout-state.txt`.
pub fn layout_state_path() -> PathBuf {
    std::env::var("LIGHTGUI_LAYOUT_STATE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/lightgui-layout-state.txt"))
}

/// `$LIGHTGUI_ICONS`, else the read-only C source icon dir.
pub fn icons_dir() -> PathBuf {
    std::env::var("LIGHTGUI_ICONS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/opt/lightgui/widgets/icons"))
}

/// File format: "<name>\n<index>\n" (C++ `write_selection`).
pub fn write_selection(name: &str, index: usize) -> std::io::Result<()> {
    std::fs::write(selection_path(), format!("{}\n{}\n", name, index))
}

/// Returns `(name, index)`; index is -1 when the second line is absent.
pub fn read_selection() -> Option<(String, i64)> {
    let text = std::fs::read_to_string(selection_path()).ok()?;
    let mut lines = text.lines();
    let name = lines.next()?.to_string();
    let index = lines
        .next()
        .and_then(|l| l.trim().parse::<i64>().ok())
        .unwrap_or(-1);
    Some((name, index))
}

/// Modification time in nanoseconds since the Unix epoch, or `None`.
pub fn file_mtime_nanos(path: &std::path::Path) -> Option<i128> {
    let md = std::fs::metadata(path).ok()?;
    let t = md.modified().ok()?;
    t.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_nanos() as i128)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_roundtrip() {
        let dir = std::env::temp_dir().join("xframe-ipc-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("sel.txt");
        std::env::set_var("LIGHTGUI_SELECTION", &path);
        assert_eq!(selection_path(), path);
        write_selection("GtkButton", 8).unwrap();
        assert_eq!(read_selection(), Some(("GtkButton".to_string(), 8)));
        std::fs::write(&path, "IndRSI\n").unwrap();
        assert_eq!(read_selection(), Some(("IndRSI".to_string(), -1)));
        assert!(file_mtime_nanos(&path).is_some());
        assert!(file_mtime_nanos(&dir.join("nope.txt")).is_none());
        let _ = std::fs::remove_file(&path);
        std::env::remove_var("LIGHTGUI_SELECTION");
    }
}

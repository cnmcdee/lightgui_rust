//! ICO decoding — port of `widgets/common/ico.h` (`lg::load_ico_rgba`).
//!
//! The icons are 16x16, 24/32bpp BMP-format ICOs (uncompressed), so no
//! image library is needed. Pixels are RGBA, row-major, top-down.
//! The 562 files live in `assets/icons/` (547 copied as-is from the C
//! repo plus 15 generated placeholders for the monitor widgets;
//! see `assets/PROVENANCE.md`).

use std::path::{Path, PathBuf};

/// A decoded icon: 16x16 RGBA pixels, row-major, top-down.
#[derive(Debug, Clone)]
pub struct IcoImage {
    pub width: i32,
    pub height: i32,
    /// `width * height * 4` bytes, RGBA.
    pub rgba: Vec<u8>,
}

impl IcoImage {
    /// Pixel `(x, y)` as `[r, g, b, a]`.
    pub fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }

    /// How many pixels are fully opaque.
    pub fn opaque_count(&self) -> usize {
        self.rgba.chunks_exact(4).filter(|p| p[3] == 255).count()
    }
}

/// Decode a BMP-format ICO from bytes. Returns `None` on any parse
/// problem, exactly as the C++ returns false.
pub fn decode_ico(data: &[u8]) -> Option<IcoImage> {
    let u16 = |o: usize| -> Option<u16> {
        Some(u16::from_le_bytes([*data.get(o)?, *data.get(o + 1)?]))
    };
    let u32 = |o: usize| -> Option<u32> {
        Some(u32::from_le_bytes([
            *data.get(o)?,
            *data.get(o + 1)?,
            *data.get(o + 2)?,
            *data.get(o + 3)?,
        ]))
    };
    if data.len() < 22 || data[0] != 0 || data[1] != 0 {
        return None;
    }
    if u16(2)? != 1 || u16(4)? != 1 {
        return None;
    }
    let iw = if data[6] == 0 { 256 } else { data[6] as usize };
    let ih = if data[7] == 0 { 256 } else { data[7] as usize };
    // ICONDIRENTRY: wBitCount @12, dwBytesInRes @14, dwImageOffset @18.
    let bpp = u16(12)?;
    let size = u32(14)? as usize;
    let off = u32(18)? as usize;
    if iw != 16 || ih != 16 || (bpp != 24 && bpp != 32) {
        return None;
    }
    if off + 40 > data.len() || off + size > data.len() {
        return None;
    }
    let hdr = u32(off)?;
    let bw = u32(off + 4)? as i32;
    let bh = u32(off + 8)? as i32;
    if hdr != 40 || bw != 16 || bh != 32 {
        return None; // XOR + AND masks
    }
    let bytes = (bpp / 8) as usize;
    let px = &data[off + 40..];
    let mut rgba = vec![255u8; 16 * 16 * 4];
    for y in 0..16 {
        for x in 0..16 {
            // BMP rows are bottom-up.
            let p = &px[((15 - y) * 16 + x) * bytes..];
            let o = &mut rgba[(y * 16 + x) * 4..];
            o[0] = p[2];
            o[1] = p[1];
            o[2] = p[0];
            o[3] = if bytes == 4 { p[3] } else { 255 };
        }
    }
    Some(IcoImage {
        width: 16,
        height: 16,
        rgba,
    })
}

/// Decode a BMP-format ICO from a file.
pub fn load_ico_file(path: &Path) -> Option<IcoImage> {
    let data = std::fs::read(path).ok()?;
    decode_ico(&data)
}

/// Path to a widget's icon inside this crate's `assets/icons/`.
pub fn icon_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join("icons")
        .join(format!("{name}.ico"))
}

/// Load a widget's icon by registry name (`"GtkButton"` ->
/// `assets/icons/GtkButton.ico`).
pub fn load_icon(name: &str) -> Option<IcoImage> {
    load_ico_file(&icon_path(name))
}

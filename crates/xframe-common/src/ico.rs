//! Minimal BMP-format ICO decoder, a direct port of `widgets/common/ico.h`
//! `load_ico_rgba`. The palette icons are 16x16, 24bpp (or 32bpp) BMP ICOs,
//! so no image library is needed.

/// Decode ICO bytes into RGBA pixels (row-major, top-down).
/// Returns `None` on any parse problem. Mirrors the C++ checks exactly:
/// 16x16, 24 or 32 bpp, BITMAPINFOHEADER 40, width 16, height 32 (XOR+AND).
pub fn decode_ico_rgba(data: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let u16le = |o: usize| -> u16 { (data[o] as u16) | ((data[o + 1] as u16) << 8) };
    let u32le = |o: usize| -> u32 {
        (data[o] as u32)
            | ((data[o + 1] as u32) << 8)
            | ((data[o + 2] as u32) << 16)
            | ((data[o + 3] as u32) << 24)
    };
    if data.len() < 22 || data[0] != 0 || data[1] != 0 || u16le(2) != 1 || u16le(4) != 1 {
        return None;
    }
    let iw = if data[6] == 0 { 256 } else { data[6] as usize };
    let ih = if data[7] == 0 { 256 } else { data[7] as usize };
    let bpp = u16le(12);
    let size = u32le(14) as usize;
    let off = u32le(18) as usize;
    if iw != 16 || ih != 16 || (bpp != 24 && bpp != 32) {
        return None;
    }
    if off + 40 > data.len() || off + size > data.len() {
        return None;
    }
    let hdr = u32le(off);
    let bw = u32le(off + 4) as i32;
    let bh = u32le(off + 8) as i32;
    if hdr != 40 || bw != 16 || bh != 32 {
        return None;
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
    Some((rgba, 16, 16))
}

/// Load an `.ico` file from disk and decode it.
pub fn load_ico_rgba(path: &std::path::Path) -> Option<(Vec<u8>, u32, u32)> {
    let data = std::fs::read(path).ok()?;
    decode_ico_rgba(&data)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a synthetic 16x16 24bpp BMP ICO in memory (1 image).
    fn synthetic_ico() -> Vec<u8> {
        let mut v = vec![];
        // ICONDIR: reserved 0, type 1, count 1.
        v.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
        // ICONDIRENTRY: w 16, h 16, colors 0, reserved 0, planes 1, bpp 24,
        // bytes 40 + 16*16*3 = 808, offset 22.
        let bytes: u32 = 40 + 16 * 16 * 3;
        v.extend_from_slice(&[16, 16, 0, 0, 1, 0, 24, 0]);
        v.extend_from_slice(&bytes.to_le_bytes());
        v.extend_from_slice(&22u32.to_le_bytes());
        // BITMAPINFOHEADER: size 40, w 16, h 32, planes 1, bpp 24, rest 0.
        v.extend_from_slice(&40u32.to_le_bytes());
        v.extend_from_slice(&16i32.to_le_bytes());
        v.extend_from_slice(&32i32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&24u16.to_le_bytes());
        v.extend_from_slice(&[0u8; 24]);
        // Pixel data, bottom-up rows: BGR, red gradient by x.
        for _ in 0..16 {
            for x in 0..16 {
                v.extend_from_slice(&[0, 0, x as u8]);
            }
        }
        v
    }

    #[test]
    fn decodes_synthetic_ico() {
        let (rgba, w, h) = decode_ico_rgba(&synthetic_ico()).unwrap();
        assert_eq!((w, h), (16, 16));
        assert_eq!(rgba.len(), 16 * 16 * 4);
        // Top row, x=5: red channel 5, alpha 255.
        assert_eq!(&rgba[5 * 4..5 * 4 + 4], &[5, 0, 0, 255]);
        // Bottom row is BMP row 0, same gradient.
        assert_eq!(
            &rgba[(15 * 16 + 15) * 4..(15 * 16 + 15) * 4 + 4],
            &[15, 0, 0, 255]
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode_ico_rgba(&[]).is_none());
        assert!(decode_ico_rgba(&[0, 0, 1, 0, 1, 0]).is_none());
        assert!(decode_ico_rgba(b"not an icon at all, just text........").is_none());
    }

    #[test]
    fn real_icons_decode() {
        // The real icon set lives in the read-only C source tree.
        let dir = crate::ipc::icons_dir();
        let probe = dir.join("GtkButton.ico");
        if !probe.exists() {
            eprintln!("icons dir {:?} not present; skipping real-icon test", dir);
            return;
        }
        let mut n = 0;
        let mut pending = 0;
        for w in crate::registry::WIDGETS.iter() {
            let p = dir.join(format!("{}.ico", w.name));
            if !p.exists() {
                // The 15 X* monitor widgets are mid-port: their C icons
                // have not landed yet (see `make check` drift). Any
                // other missing icon is a real failure.
                // (Registry order is sorted, so the monitor widgets
                // no longer sit at indices >= 547; match by name.)
                assert!(
                    w.name.starts_with('X')
                        && w.name != "XGraph"
                        && w.name != "XSpreadsheet",
                    "icon missing for {}: {}",
                    w.name,
                    p.display()
                );
                pending += 1;
                continue;
            }
            let (rgba, iw, ih) =
                load_ico_rgba(&p).unwrap_or_else(|| panic!("icon unreadable: {}", p.display()));
            assert_eq!((iw, ih), (16, 16));
            assert_eq!(rgba.len(), 16 * 16 * 4);
            n += 1;
        }
        assert_eq!(n + pending, 562);
        assert!(pending <= 15, "at most the 15 monitor icons may be pending");
    }
}

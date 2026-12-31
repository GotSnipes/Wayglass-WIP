//! One explicit clipboard picture request. No listener, clipboard writes, text,
//! file paths or secondary format requests. The returned frame owns its pixels.
use super::Frame;
use windows_sys::Win32::{
    Foundation::{HGLOBAL, HWND},
    System::{
        DataExchange::{
            CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        },
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
    },
};

const CF_DIB: u32 = 8;
const MAX_DIB: usize = 10240 * 4320 * 4 + 65536;
const MISSING: &str = "Copy a screenshot with Win+Shift+S, then try again.";
const FORMAT: &str = "Use an unedited 24-bit or 32-bit Windows screenshot.";
const SIZE: &str = "Copy the stash or game window, at least 450 × 450 pixels.";
const BUSY: &str = "Clipboard busy. Try again in a moment.";

struct Open;
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

struct Locked(HGLOBAL);
impl Drop for Locked {
    fn drop(&mut self) {
        unsafe {
            GlobalUnlock(self.0);
        }
    }
}

/// Called only by the explicit picture button. GetClipboardData returns
/// a borrowed global handle, so release the lock before closing the clipboard.
/// Windows retains ownership of the image on every return path.
pub(super) fn image(window: HWND) -> Result<Frame, String> {
    unsafe {
        if window.is_null() || OpenClipboard(window) == 0 {
            return Err(BUSY.into());
        }
        let _open = Open;
        if IsClipboardFormatAvailable(CF_DIB) == 0 {
            return Err(MISSING.into());
        }
        let mem = GetClipboardData(CF_DIB);
        if mem.is_null() {
            return Err(MISSING.into());
        }
        let n = GlobalSize(mem);
        if !(40..=MAX_DIB).contains(&n) {
            return Err(FORMAT.into());
        }
        let p = GlobalLock(mem);
        if p.is_null() {
            return Err(BUSY.into());
        }
        let _lock = Locked(mem);
        // SAFETY: the DIB is locked for its bounded GlobalSize until decode
        // returns. No reference to that allocation escapes the function.
        decode(std::slice::from_raw_parts(p.cast::<u8>(), n)).map_err(String::from)
    }
}

/// A packed CF_DIB starts with BITMAPINFOHEADER or its V4/V5 extension.
/// Accept only byte-aligned BGR and standard BGRX masks. Skip DWORD row
/// padding and ignore the reserved byte rather than treating it as alpha.
fn decode(data: &[u8]) -> Result<Frame, &'static str> {
    if !(40..=MAX_DIB).contains(&data.len()) {
        return Err(FORMAT);
    }
    let word = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
    let dword = |i: usize| u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
    let header = dword(0) as usize;
    if !matches!(header, 40 | 108 | 124)
        || header > data.len()
        || word(12) != 1
        || dword(32) != 0
        || (header == 124 && (dword(112) != 0 || dword(116) != 0))
    {
        return Err(FORMAT);
    }
    let w = dword(4) as usize;
    let height = dword(8) as i32;
    let h = height.unsigned_abs() as usize;
    if !(450..=10240).contains(&w) || !(450..=4320).contains(&h) {
        return Err(SIZE);
    }
    let (pixel, start) = match (word(14), dword(16)) {
        (24, 0) => (3, header),
        (32, 0) => (4, header),
        (32, 3)
            if data.len() >= 52
                && [dword(40), dword(44), dword(48)] == [0x00ff0000, 0x0000ff00, 0x000000ff] =>
        {
            // V4/V5 keep the channel masks inside the header.
            (4, header.max(52))
        }
        _ => return Err(FORMAT),
    };
    // The bounded dimensions above keep products below 177 MiB even on x86.
    let stride = (w * pixel + 3) & !3;
    let len = stride * h;
    let declared = dword(20) as usize;
    if declared != 0 && declared != len {
        return Err(FORMAT);
    }
    let src = data.get(start..start + len).ok_or(FORMAT)?;
    // A tight snip can lose a few pixels of the outer page border. Leave
    // the grid finder a margin without rescaling the digits or recopying the frame.
    let pad = if w.abs_diff(h) <= h / 4 && h <= 4256 {
        32
    } else {
        0
    };
    let pitch = w + 2 * pad;
    let rows = h + 2 * pad;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(pitch * rows * 4)
        .map_err(|_| "Not enough memory. Copy a smaller screenshot.")?;
    bytes.resize(pitch * rows * 4, 0);
    for y in 0..h {
        let row = if height < 0 { y } else { h - 1 - y };
        let line = &src[row * stride..row * stride + w * pixel];
        let start = ((y + pad) * pitch + pad) * 4;
        for (dst, p) in bytes[start..start + w * 4]
            .chunks_exact_mut(4)
            .zip(line.chunks_exact(pixel))
        {
            dst[..3].copy_from_slice(&p[..3]);
        }
    }
    Ok(Frame {
        bytes,
        w: pitch,
        h: rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(d: &mut [u8], i: usize, n: u32) {
        d[i..i + 4].copy_from_slice(&n.to_le_bytes());
    }

    fn dib(header: usize, bits: u16, height: i32, masks: bool) -> Vec<u8> {
        let start = if masks { header.max(52) } else { header };
        let stride = (641 * (bits as usize / 8) + 3) & !3;
        let n = stride * height.unsigned_abs() as usize;
        let mut d = vec![0; start + n];
        put(&mut d, 0, header as u32);
        put(&mut d, 4, 641);
        put(&mut d, 8, height as u32);
        put(&mut d, 12, 1 | (u32::from(bits) << 16));
        if masks {
            put(&mut d, 16, 3);
            put(&mut d, 40, 0xff0000);
            put(&mut d, 44, 0x00ff00);
            put(&mut d, 48, 0x0000ff);
        }
        d[start..start + 4].copy_from_slice(&[1, 2, 3, 200]);
        d[start + stride - 1] = 201;
        d[start + n - stride..start + n - stride + 4].copy_from_slice(&[4, 5, 6, 202]);
        d
    }

    #[test]
    fn tight_crop_keeps_pixels_inside_a_search_margin() {
        let f = decode(&dib(40, 32, -641, false)).unwrap();
        assert_eq!((f.w, f.h), (705, 705));
        let first = (32 * f.w + 32) * 4;
        assert!(f.bytes[..first].iter().all(|&p| p == 0));
        assert_eq!(&f.bytes[first..first + 4], &[1, 2, 3, 0]);
    }
    #[test]
    fn padded_24_bit_dib_is_flipped_without_padding_bleed() {
        let mut d = dib(40, 24, 450, false);
        let n = d.len() - 40;
        put(&mut d, 20, n as u32);
        d.extend_from_slice(&[17; 7]);
        let f = decode(&d).unwrap();
        assert_eq!((f.w, f.h, f.bytes.len()), (641, 450, 641 * 450 * 4));
        assert_eq!(&f.bytes[..4], &[4, 5, 6, 0]);
        assert_eq!(&f.bytes[449 * 641 * 4..][..4], &[1, 2, 3, 0]);
        assert!(!f.bytes.contains(&201));
        assert!(!f.bytes.contains(&17));
    }

    #[test]
    fn top_down_dib_handles_inline_and_external_masks() {
        for (header, masks) in [(40, false), (40, true), (108, true), (124, true)] {
            let f = decode(&dib(header, 32, -450, masks)).unwrap();
            assert_eq!(&f.bytes[..4], &[1, 2, 3, 0]);
            assert_eq!(&f.bytes[449 * 641 * 4..][..4], &[4, 5, 6, 0]);
        }
    }

    #[test]
    fn square_stash_crop_works_at_the_minimum_size() {
        let mut d = dib(40, 32, -450, false);
        put(&mut d, 4, 450);
        d.truncate(40 + 450 * 450 * 4);
        let f = decode(&d).unwrap();
        assert_eq!((f.w, f.h), (450 + 64, 450 + 64));
        let first = (32 * f.w + 32) * 4;
        assert_eq!(&f.bytes[first..first + 4], &[1, 2, 3, 0]);
    }

    #[test]
    fn malformed_headers_and_incomplete_pixel_arrays_are_rejected() {
        let mut d = dib(124, 32, -450, true);
        for n in [0, 39, 40, 51, 123, d.len() - 1] {
            assert!(decode(&d[..n]).is_err());
        }
        for (i, v) in [
            (0, 39),
            (0, u32::MAX),
            (4, 0),
            (4, 449),
            (4, u32::MAX),
            (4, 10241),
            (8, i32::MIN as u32),
            (8, 4321),
            (8, 449),
            (12, 32 << 16),
            (12, 1 | 16 << 16),
            (16, 1),
            (20, 1),
            (32, 1),
            (40, 0xff),
            (44, 0),
            (48, 0),
            (112, 124),
            (116, 16),
        ] {
            let original = u32::from_le_bytes(d[i..i + 4].try_into().unwrap());
            put(&mut d, i, v);
            assert!(decode(&d).is_err(), "field {i} value {v}");
            put(&mut d, i, original);
        }
    }
}

//! One English OCR pass on a caller-supplied, top-down BGRX image. No window or
//! capture APIs, UI automation, file I/O, language downloads or web fallback.
use std::{
    ffi::c_void,
    ptr::null_mut,
    time::{Duration, Instant},
};

type Line = (String, i32, i32, i32, i32);
type ResultOf<T> = Result<T, String>;
type Raw = *mut c_void;
type Out<T> = *mut *mut *const T;
type Getter<T> = unsafe extern "system" fn(Raw, *mut T) -> i32;
type FactoryGetter<T> = unsafe extern "system" fn(Raw, Out<T>) -> i32;

pub(super) fn read(pixels: &[u8], width: usize, height: usize) -> ResultOf<Vec<Line>> {
    if !(1..=16384).contains(&width)
        || !(1..=16384).contains(&height)
        || width * height > 32 * 1024 * 1024
        || width * height * 4 != pixels.len()
    {
        return Err("Invalid OCR image size.".into());
    }
    // Scope keeps the borrowed bytes alive, even on an early WinRT error.
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("wayglass-ocr".into())
            .spawn_scoped(scope, move || {
                recognize(pixels, width as i32, height as i32)
            })
            .map_err(|_| "Could not start the Windows OCR worker.")?
            .join()
            .map_err(|_| "Windows OCR stopped unexpectedly.")?
    })
}

// The prefix of each vtable follows the Windows SDK WinRT metadata. Each
// IInspectable has six inherited slots and IUnknown has three. Unused slots
// are pointer-sized padding. The concrete output type fixes the next vtable.
#[repr(C)]
struct OcrStatics {
    base: [usize; 6],
    max_dimension: Getter<u32>,
    available: FactoryGetter<Vector<Language>>,
    is_supported: usize,
    create: unsafe extern "system" fn(Raw, Raw, Out<Engine>) -> i32,
}
#[repr(C)]
struct Language {
    base: [usize; 6],
    tag: Getter<Raw>,
}
#[repr(C)]
struct Engine {
    base: [usize; 6],
    recognize_async: unsafe extern "system" fn(Raw, Raw, Out<Operation>) -> i32,
}
#[repr(C)]
struct Operation {
    base: [usize; 6],
    completion: [usize; 2],
    results: FactoryGetter<Reading>,
}
#[repr(C)]
struct AsyncInfo {
    base: [usize; 6],
    id: usize,
    status: Getter<i32>,
    error: Getter<i32>,
    cancel: unsafe extern "system" fn(Raw) -> i32,
}
#[repr(C)]
struct Reading {
    base: [usize; 6],
    lines: FactoryGetter<Vector<OcrLine>>,
}
#[repr(C)]
struct OcrLine {
    base: [usize; 6],
    words: FactoryGetter<Vector<Word>>,
    text: Getter<Raw>,
}
#[repr(C)]
struct Word {
    base: [usize; 6],
    bounds: Getter<Rect>,
}
#[repr(C)]
struct Vector<T> {
    base: [usize; 6],
    at: unsafe extern "system" fn(Raw, u32, Out<T>) -> i32,
    size: Getter<u32>,
}
#[repr(C)]
struct BufferFactory {
    base: [usize; 6],
    create: unsafe extern "system" fn(Raw, u32, Out<Buffer>) -> i32,
}
#[repr(C)]
struct Buffer {
    base: [usize; 6],
    capacity: Getter<u32>,
    length: usize,
    set_length: unsafe extern "system" fn(Raw, u32) -> i32,
}
#[repr(C)]
struct ByteAccess {
    base: [usize; 3],
    data: Getter<*mut u8>,
}
#[repr(C)]
struct BitmapStatics {
    base: [usize; 6],
    copy_convert: [usize; 4],
    from_buffer: unsafe extern "system" fn(Raw, Raw, i32, i32, i32, i32, Out<Bitmap>) -> i32,
}
#[repr(C)]
struct Bitmap {
    base: [usize; 6],
}
#[repr(C)]
struct Unknown {
    query: unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> i32,
    add_ref: usize,
    release: unsafe extern "system" fn(Raw) -> u32,
}
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
impl Guid {
    fn new(x: u128) -> Self {
        Self(
            (x >> 96) as u32,
            (x >> 80) as u16,
            (x >> 64) as u16,
            (x as u64).to_be_bytes(),
        )
    }
}

#[link(name = "runtimeobject")]
extern "system" {
    fn RoInitialize(kind: u32) -> i32;
    fn RoUninitialize();
    fn RoGetActivationFactory(class: Raw, iid: *const Guid, object: *mut Raw) -> i32;
    fn WindowsCreateString(s: *const u16, len: u32, out: *mut Raw) -> i32;
    fn WindowsGetStringRawBuffer(s: Raw, len: *mut u32) -> *const u16;
    fn WindowsDeleteString(s: Raw) -> i32;
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

struct HString(Raw);
impl Drop for HString {
    fn drop(&mut self) {
        unsafe {
            WindowsDeleteString(self.0);
        }
    }
}

fn ok(hr: i32) -> ResultOf<()> {
    if hr < 0 {
        Err(format!("Windows OCR unavailable (0x{hr:08X})."))
    } else {
        Ok(())
    }
}

struct Obj<T>(*mut *const T);
impl<T> Drop for Obj<T> {
    fn drop(&mut self) {
        unsafe {
            (self.unknown().release)(self.raw());
        }
    }
}
impl<T> Obj<T> {
    fn raw(&self) -> Raw {
        self.0.cast()
    }
    fn table(&self) -> &T {
        unsafe { &**self.0 }
    }
    fn unknown(&self) -> &Unknown {
        unsafe { &**self.0.cast::<*const Unknown>() }
    }

    // These two constructors are only used with the corresponding SDK IID.
    unsafe fn activate(class: &str, iid: u128) -> ResultOf<Self> {
        let units = class.encode_utf16().collect::<Vec<_>>();
        let mut name = HString(null_mut());
        ok(WindowsCreateString(
            units.as_ptr(),
            units.len() as u32,
            &mut name.0,
        ))?;
        object::<T>(|out| RoGetActivationFactory(name.0, &Guid::new(iid), out.cast()))
    }
    unsafe fn query<U>(&self, iid: u128) -> ResultOf<Obj<U>> {
        object::<U>(|out| (self.unknown().query)(self.raw(), &Guid::new(iid), out.cast()))
    }

    unsafe fn string(&self, f: Getter<Raw>) -> ResultOf<String> {
        let mut value = HString(null_mut());
        ok(f(self.raw(), &mut value.0))?;
        let mut len = 0;
        let buf = WindowsGetStringRawBuffer(value.0, &mut len);
        if len == 0 {
            return Ok(String::new());
        }
        if len > 8192 || buf.is_null() {
            return Err("Invalid Windows OCR text.".into());
        }
        Ok(String::from_utf16_lossy(std::slice::from_raw_parts(
            buf,
            len as usize,
        )))
    }
}

// A successful factory/getter returns one COM reference. Every such pointer is
// released on this same worker before its MTA is uninitialized.
unsafe fn object<T>(call: impl FnOnce(Out<T>) -> i32) -> ResultOf<Obj<T>> {
    let mut p = null_mut();
    ok(call(&mut p))?;
    if p.is_null() {
        Err("Windows OCR component unavailable.".into())
    } else {
        Ok(Obj(p))
    }
}

impl<T> Obj<Vector<T>> {
    fn size(&self) -> ResultOf<u32> {
        let mut count = 0;
        unsafe {
            ok((self.table().size)(self.raw(), &mut count))?;
        }
        if count > 4096 {
            return Err("Too much text. Try a smaller OCR area.".into());
        }
        Ok(count)
    }
    fn at(&self, index: u32) -> ResultOf<Obj<T>> {
        unsafe { object(|out| (self.table().at)(self.raw(), index, out)) }
    }
}

fn english_engine(width: i32, height: i32) -> ResultOf<Obj<Engine>> {
    unsafe {
        let factory = Obj::<OcrStatics>::activate(
            "Windows.Media.Ocr.OcrEngine",
            0x5bffa85a_3384_3540_9940_699120d428a8,
        )?;
        let mut limit = 0;
        ok((factory.table().max_dimension)(factory.raw(), &mut limit))?;
        if width.max(height) as u32 > limit {
            return Err(format!(
                "Windows OCR supports up to {limit} pixels per side."
            ));
        }
        // Use an installed English recognizer, independent of the UI locale.
        let languages = object(|out| (factory.table().available)(factory.raw(), out))?;
        for index in 0..languages.size()? {
            let language = languages.at(index)?;
            let tag = language.string(language.table().tag)?;
            if tag
                .split('-')
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case("en"))
            {
                return object(|out| (factory.table().create)(factory.raw(), language.raw(), out));
            }
        }
        Err("Install English OCR in Windows language settings.".into())
    }
}

fn bitmap(pixels: &[u8], width: i32, height: i32) -> ResultOf<Obj<Bitmap>> {
    unsafe {
        let factory = Obj::<BufferFactory>::activate(
            "Windows.Storage.Streams.Buffer",
            0x71af914d_c10f_484b_bc50_14bc623b3a27,
        )?;
        let len = pixels.len() as u32;
        let buffer = object(|out| (factory.table().create)(factory.raw(), len, out))?;
        let mut capacity = 0;
        ok((buffer.table().capacity)(buffer.raw(), &mut capacity))?;
        let access = buffer.query::<ByteAccess>(0x905a0fef_bc53_11df_8c49_001e4fc686da)?;
        let mut data = null_mut();
        ok((access.table().data)(access.raw(), &mut data))?;
        if capacity < len || data.is_null() {
            return Err("Windows OCR buffer unavailable.".into());
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), data, pixels.len());
        ok((buffer.table().set_length)(buffer.raw(), len))?;
        let images = Obj::<BitmapStatics>::activate(
            "Windows.Graphics.Imaging.SoftwareBitmap",
            0xdf0385db_672f_4a9d_806e_c2442f343e86,
        )?;
        // BitmapPixelFormat::Bgra8 = 87, BitmapAlphaMode::Ignore = 2.
        object(|out| {
            (images.table().from_buffer)(images.raw(), buffer.raw(), 87, width, height, 2, out)
        })
    }
}

fn wait(op: &Obj<Operation>) -> ResultOf<Obj<Reading>> {
    unsafe {
        let info = op.query::<AsyncInfo>(0x00000036_0000_0000_c000_000000000046)?;
        let start = Instant::now();
        loop {
            let mut status = 0;
            ok((info.table().status)(info.raw(), &mut status))?;
            match status {
                0 if start.elapsed() < Duration::from_secs(8) => {
                    std::thread::sleep(Duration::from_millis(8))
                }
                0 => {
                    (info.table().cancel)(info.raw());
                    return Err("Windows OCR timed out. Try a smaller area.".into());
                }
                1 => return object(|out| (op.table().results)(op.raw(), out)),
                3 => {
                    let mut hr = 0;
                    ok((info.table().error)(info.raw(), &mut hr))?;
                    ok(hr)?;
                    return Err("Windows OCR failed.".into());
                }
                _ => return Err("Windows OCR cancelled.".into()),
            }
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct Rect {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}
impl Rect {
    fn corners(&self, width: i32, height: i32) -> Option<(i32, i32, i32, i32)> {
        let right = self.x + self.width;
        let bottom = self.y + self.height;
        if self.width <= 0.0
            || self.height <= 0.0
            || ![self.x, self.y, right, bottom]
                .iter()
                .all(|v| v.is_finite())
        {
            return None;
        }
        let l = (self.x.floor() as i32).max(0);
        let t = (self.y.floor() as i32).max(0);
        let r = (right.ceil() as i32).min(width);
        let b = (bottom.ceil() as i32).min(height);
        (r > l && b > t).then_some((l, t, r, b))
    }
}

fn recognize(pixels: &[u8], width: i32, height: i32) -> ResultOf<Vec<Line>> {
    unsafe {
        ok(RoInitialize(1))?; // RO_INIT_MULTITHREADED
        let _mta = Apartment;
        let engine = english_engine(width, height)?;
        let image = bitmap(pixels, width, height)?;
        let op = object(|out| (engine.table().recognize_async)(engine.raw(), image.raw(), out))?;
        let result = wait(&op)?;
        let lines = object(|out| (result.table().lines)(result.raw(), out))?;
        let mut out = Vec::new();
        for i in 0..lines.size()? {
            let line = lines.at(i)?;
            let text = line.string(line.table().text)?;
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let words = object(|out| (line.table().words)(line.raw(), out))?;
            let (mut l, mut t, mut r, mut b) = (width, height, 0, 0);
            for j in 0..words.size()? {
                let word = words.at(j)?;
                let mut rect = Rect::default();
                ok((word.table().bounds)(word.raw(), &mut rect))?;
                if let Some((x, y, right, bottom)) = rect.corners(width, height) {
                    l = l.min(x);
                    t = t.min(y);
                    r = r.max(right);
                    b = b.max(bottom);
                }
            }
            if r > l && b > t {
                out.push((text.to_owned(), l, t, r - l, b - t));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_frames_fail_before_ocr() {
        for (w, h) in [
            (0, 0),
            (usize::MAX, usize::MAX),
            (1, usize::MAX),
            (1, 1),
            (4096, 16384),
        ] {
            assert!(read(&[0; 3], w, h).unwrap_err().contains("size"));
        }
        assert!(read(&[0; 8], 1, 1).is_err());
    }

    #[test]
    fn bounds_round_outwards_clip_and_reject_bad_boxes() {
        let mut rect = Rect {
            x: -1.2,
            y: 4.9,
            width: 11.4,
            height: 12.7,
        };
        assert_eq!(rect.corners(32, 16), Some((0, 4, 11, 16)));
        rect.x = 33.;
        assert_eq!(rect.corners(32, 16), None);
        rect.x = f32::NAN;
        assert_eq!(rect.corners(32, 16), None);
        rect.x = 0.;
        rect.width = -3.;
        assert_eq!(rect.corners(32, 16), None);
    }

    // Private memory DC and synthetic text only. No desktop, clipboard,
    // window handle, screenshot, profile or external test image is used.
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: Raw) -> Raw;
        fn CreateDIBSection(
            dc: Raw,
            info: *const i32,
            usage: u32,
            pixels: *mut Raw,
            section: Raw,
            offset: u32,
        ) -> Raw;
        fn CreateFontW(
            height: i32,
            width: i32,
            escape: i32,
            angle: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike: u32,
            charset: u32,
            out: u32,
            clip: u32,
            quality: u32,
            family: u32,
            name: *const u16,
        ) -> Raw;
        fn TextOutW(dc: Raw, x: i32, y: i32, text: *const u16, len: i32) -> i32;
        fn SelectObject(dc: Raw, obj: Raw) -> Raw;
        fn DeleteObject(obj: Raw) -> i32;
        fn DeleteDC(dc: Raw) -> i32;
        fn GdiFlush() -> i32;
        fn SetBkMode(dc: Raw, mode: i32) -> i32;
        fn SetTextColor(dc: Raw, color: u32) -> u32;
        fn GetTextExtentPoint32W(dc: Raw, s: *const u16, len: i32, size: *mut i32) -> i32;
    }

    type Box4 = (i32, i32, i32, i32);
    fn fixture(
        w: usize,
        h: usize,
        face: &str,
        px: i32,
        background: u8,
        lines: &[(&str, Option<i32>, i32, u32)],
    ) -> (Vec<u8>, Vec<Box4>) {
        let mut boxes = Vec::new();
        let data = unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let info = [
                40,
                w as i32,
                -(h as i32),
                1 | (32 << 16),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ];
            let mut ptr = null_mut();
            let dib = CreateDIBSection(dc, info.as_ptr(), 0, &mut ptr, null_mut(), 0);
            assert!(!dib.is_null() && !ptr.is_null());
            let old_bitmap = SelectObject(dc, dib);
            std::ptr::write_bytes(ptr.cast::<u8>(), background, w * h * 4);
            let face = face.encode_utf16().chain([0]).collect::<Vec<_>>();
            let font = CreateFontW(-px, 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr());
            assert!(!font.is_null());
            let old_font = SelectObject(dc, font);
            SetBkMode(dc, 1);
            for &(line, x, y, color) in lines {
                let s = line.encode_utf16().collect::<Vec<_>>();
                let mut size = [0, 0];
                assert_ne!(
                    GetTextExtentPoint32W(dc, s.as_ptr(), s.len() as i32, size.as_mut_ptr()),
                    0
                );
                let x = x.unwrap_or((w as i32 - size[0]) / 2);
                boxes.push((x, y, size[0], size[1]));
                SetTextColor(dc, color);
                assert_ne!(TextOutW(dc, x, y, s.as_ptr(), s.len() as i32), 0);
            }
            GdiFlush();
            let mut data = std::slice::from_raw_parts(ptr.cast::<u8>(), w * h * 4).to_vec();
            SelectObject(dc, old_font);
            SelectObject(dc, old_bitmap);
            DeleteObject(font);
            DeleteObject(dib);
            DeleteDC(dc);
            for p in data.as_chunks_mut::<4>().0 {
                p[3] = 0;
            }
            data
        };
        (data, boxes)
    }

    #[test]
    fn private_english_ocr_recognizes_synthetic_lines_and_native_positions() {
        const W: usize = 736;
        const H: usize = 204;
        let (pixels, _) = fixture(
            W,
            H,
            "Arial",
            38,
            255,
            &[
                ("Fire Resistance", Some(36), 28, 0),
                ("Cold Damage", Some(160), 126, 0),
            ],
        );
        let rows = read(&pixels, W, H).expect("Windows English OCR required for this test");
        for (needle, x, y) in [("fire resistance", 36, 28), ("cold damage", 160, 126)] {
            assert!(
                rows.iter()
                    .any(|(s, l, t, w, h)| s.to_ascii_lowercase().contains(needle)
                        && (l - x).abs() < 18
                        && (t - y).abs() < 26
                        && *w > 120
                        && *h >= 15
                        && l + w <= W as i32
                        && t + h <= H as i32),
                "{rows:?}"
            );
        }
    }

    // Mirror the Well crop and its brightest-channel enlargement, without a
    // screen or an installed game. All dimensions round back to source pixels.
    fn well_fixture(screen_h: usize, base_px: i32, face: &str) -> (Vec<Line>, Vec<Box4>) {
        let (w, h) = (screen_h * 115 / 100, screen_h * 8 / 10);
        let font_px = (base_px * screen_h as i32 + 540) / 1080;
        let (px, boxes) = fixture(
            w,
            h,
            face,
            font_px,
            20,
            &[
                (
                    "17% increased Cooldown Recovery Rate",
                    None,
                    h as i32 * 3 / 10,
                    0xf676c2,
                ),
                (
                    "Minions Revive 8% faster",
                    None,
                    h as i32 * 5 / 10,
                    0xee8888,
                ),
                (
                    "Gain 10% of Damage as Extra Chaos Damage",
                    None,
                    h as i32 * 7 / 10,
                    0xf6f6f6,
                ),
            ],
        );
        let zoom = (1840.0 / h as f64).clamp(1., 2.4).min(3000.0 / w as f64);
        let ow = (w as f64 * zoom).round() as usize;
        let oh = (h as f64 * zoom).round() as usize;
        let mut target = vec![255; ow * oh * 4];
        for (y, row) in target.chunks_exact_mut(4 * ow).enumerate() {
            let base = (y * h / oh) * 4 * w;
            for (x, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let j = base + 4 * (x * w / ow);
                let peak = px[j].max(px[j + 1]).max(px[j + 2]);
                p[..3].fill(255 - peak.saturating_sub(65).saturating_mul(2));
            }
        }
        let rows = read(&target, ow, oh).expect("Windows English OCR required for this test");
        let sx = |x: i32| (x as f64 * w as f64 / ow as f64).round() as i32;
        let sy = |y: i32| (y as f64 * h as f64 / oh as f64).round() as i32;
        let mapped = rows
            .into_iter()
            .map(|(s, x, y, a, b)| (s, sx(x), sy(y), sx(a), sy(b)))
            .collect();
        (mapped, boxes)
    }

    #[test]
    fn private_coloured_serif_well_rolls_have_usable_badge_positions() {
        for screen_h in [720, 1080, 1440, 2160] {
            let (rows, boxes) = well_fixture(screen_h, 20, "Georgia");
            // The smallest source is only 13 px high. OCR can omit a number,
            // but its line must still map back to the correct visual choice.
            for ((x, y, w, h), (word, roll)) in
                boxes
                    .into_iter()
                    .zip([("cooldown", "17%"), ("revive", "8%"), ("damage", "10%")])
            {
                let tolerance = (h / 3).max(4);
                let candidate = rows.iter().find(|(s, l, t, a, b)| {
                    s.to_ascii_lowercase().contains(word)
                        && (*l - x).abs() <= tolerance
                        && (l + a - x - w).abs() <= tolerance
                        && (t + b / 2 - y - h / 2).abs() <= tolerance
                        && *b >= h / 2
                        && *b <= h + tolerance
                });
                let Some((text, ..)) = candidate else {
                    panic!("Missing or misplaced {word} at {screen_h}p: {rows:?}");
                };
                if screen_h >= 1080 {
                    let compact = text.split_whitespace().collect::<String>();
                    assert!(
                        compact.contains(roll),
                        "Unreadable roll at {screen_h}p: {rows:?}"
                    );
                }
            }
        }
    }
}

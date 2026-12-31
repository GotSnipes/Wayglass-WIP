use std::{cell::RefCell, collections::HashMap, ptr::null_mut};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*};
pub const FG: u32 = 0xf0e6d2;
pub const DUST: u32 = 0xc4b8a3;
pub const GOLD: u32 = 0xf0d594;
pub const VIOLET: u32 = 0xb7b1ff;
pub const AMBER: u32 = 0xe8ad7e;
pub const DARK: u32 = 0x0d0c0b;
pub const LINE: u32 = 0x705839;
pub const RED: u32 = 0xff9680;
pub const GREEN: u32 = 0x9ed7ad;
pub fn wide(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}
fn rgb(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
fn info(w: i32, h: i32) -> BITMAPINFO {
    let mut i = BITMAPINFO::default();
    i.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    i.bmiHeader.biWidth = w;
    i.bmiHeader.biHeight = -h;
    i.bmiHeader.biPlanes = 1;
    i.bmiHeader.biBitCount = 32;
    i
}
struct Sprite {
    w: i32,
    h: i32,
    pixels: Vec<u8>,
    transparent: bool,
    scaled: Option<(i32, i32, Vec<u8>)>,
}
const VAULT_ART: [&str; 12] = [
    "vault-abyss",
    "vault-breach",
    "vault-expedition",
    "vault-runes",
    "vault-kalguuran",
    "vault-cores",
    "vault-idols",
    "vault-ancient",
    "vault-currency",
    "vault-delirium",
    "vault-custom-a",
    "vault-custom-b",
];
impl Sprite {
    // Keep the workshop pillars, blank cartouche and carved corners. Carry the
    // interior stone up under the new relief instead of stacking two emblems.
    fn vault_frame(&mut self) {
        assert_eq!((self.w, self.h), (864, 1152));
        // A second sample of unmarked stone replaces the crossed hammers.
        for y in 581usize..707 {
            for x in 370usize..494 {
                let weight = ((62. - x.abs_diff(432) as f32) / 19.).clamp(0., 1.)
                    * ((63. - y.abs_diff(644) as f32) / 19.).clamp(0., 1.);
                let d = (y * 864 + x) * 4;
                for k in 0..3 {
                    self.pixels[d + k] = (self.pixels[d + k] as f32 * (1. - weight)
                        + self.pixels[d + k + 620] as f32 * weight)
                        as u8;
                }
            }
        }
        for y in 48usize..365 {
            for x in 28usize..836 {
                let edge = x.min(863 - x);
                let top = if edge < 105 {
                    (135. - edge as f32 * 0.65).max(65.)
                } else if (225..278).contains(&edge) {
                    68.
                } else if edge >= 278 {
                    76.
                } else {
                    67.
                };
                let a =
                    ((y as f32 - top) / 8.).clamp(0., 1.) * ((365. - y as f32) / 94.).clamp(0., 1.);
                let dst = 4 * (y * 864 + x);
                let src = dst + 4 * 864 * 365;
                for k in 0..3 {
                    self.pixels[dst + k] = (self.pixels[dst + k] as f32 * (1. - a)
                        + self.pixels[src + k] as f32 * a * 0.68)
                        as u8;
                }
            }
        }
    }
    fn relief(&self, index: usize) -> Self {
        let i = [0, 1, 2, 4, 5, 6, 7, 8, 9, 3, 10, 11][index];
        let cuts = [0, 178, 348, 510, 687, 861, 1024];
        let y = cuts[i / 2];
        let mut art = self.region(((i % 2) as i32 * 512, y, 512, cuts[i / 2 + 1] - y));
        art.transparent = true;
        for px in art.pixels.as_chunks_mut::<4>().0 {
            // Black matte coverage for premultiplied area filtering. Keep the
            // dark carved recesses, feather only the outermost samples.
            let peak = *px[..3].iter().max().unwrap();
            px[3] = peak.saturating_sub(2).saturating_mul(9);
            for c in &mut px[..3] {
                *c = c.saturating_sub(2).saturating_add(*c / 6);
            }
        }
        art
    }
    // The two pilasters in the shared trade frame end square under the grille.
    // Turn each inner rail into the lintel and seat the joint under a brass cap.
    // Work once, at the artwork's native size, before caching or DPI scaling.
    fn finish_rails(&mut self) {
        if (self.w, self.h) != (488, 658) {
            return;
        }
        for right in [false, true] {
            let rail = if right { 13.5 } else { 14.5 };
            for y in 97..119 {
                for x in 5..32 {
                    let col = if right { 487 - x } else { x };
                    let off = (y * 488 + col) * 4;
                    let pixel = &mut self.pixels[off..off + 3];
                    let u = x as f32 + 0.5;
                    let v = y as f32 + 0.5;
                    let mut glaze = |color: u32, opacity: f32| {
                        let k = opacity.clamp(0., 1.);
                        for (channel, p) in pixel.iter_mut().enumerate() {
                            let ink = ((color >> (channel * 8)) & 255) as f32;
                            *p = (*p as f32 + (ink - *p as f32) * k).round() as u8;
                        }
                    };
                    let fade = ((32. - u) / 9.).clamp(0., 1.) * ((119. - v) / 5.).clamp(0., 1.);
                    let arc = |radius: f32| {
                        (rail + radius - u)
                            .max(0.)
                            .hypot((104.5 + radius - v).max(0.))
                            - radius
                    };
                    if v >= 103. && u >= rail {
                        let d = arc(11.);
                        glaze(0x130e0b, (d + 1.5) * fade);
                        glaze(0x493727, (1.8 - d.abs()) * fade);
                        glaze(0x99805a, (1. - d.abs()) * fade);
                        glaze(0x614c33, (0.9 - arc(5.).abs()) * fade);
                    }
                    let t = (u - (5. + rail) * 0.5) / ((rail - 5.) * 0.5);
                    let lip = (v - 103.).abs() + 1.2 * t.abs();
                    let sheen = (1. - (t + 0.4).abs()).max(0.);
                    let a = (1.7 - t.abs()).clamp(0., 1.);
                    glaze(0x0d0a07, (6.2 - lip) * a);
                    glaze(0x644b32, (4.8 - lip) * a);
                    glaze(0x251a11, (3.7 - lip) * a);
                    glaze(0x95774d, (3.0 - lip) * a * sheen);
                    glaze(
                        0xe9c68e,
                        (1. - (v - 101.5 - 0.6 * t.abs()).abs()) * a * (0.35 + 0.6 * sheen),
                    );
                    glaze(0x120e09, (1. - (v - 104.5 + 0.5 * t.abs()).abs()) * a);
                    glaze(
                        0xcda36b,
                        (1. - (v - 105.5 + 0.5 * t.abs()).abs()) * a * sheen,
                    );
                }
            }
        }
    }
    fn new(bytes: &[u8]) -> Self {
        Self::decode(bytes, false).expect("invalid built-in sprite")
    }
    fn decode(bytes: &[u8], local: bool) -> Option<Self> {
        if local && bytes.len() > 262144 {
            return None;
        }
        let mut decoder = png::Decoder::new(bytes);
        if local {
            decoder.set_limits(png::Limits {
                bytes: 2 * 1024 * 1024,
            });
        }
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().ok()?;
        let meta = reader.info();
        if local
            && (!(16..=256).contains(&meta.width)
                || meta.width != meta.height
                || meta.animation_control.is_some())
        {
            return None;
        }
        let mut data = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut data).ok()?;
        let n = frame.color_type.samples();
        if !(3..=4).contains(&n)
            || (local && (n != 4 || data[3] > 8 || data[frame.buffer_size() - 1] > 8))
        {
            return None;
        }
        let mut pixels = Vec::with_capacity(frame.width as usize * frame.height as usize * 4);
        for (index, c) in data[..frame.buffer_size()].chunks_exact(n).enumerate() {
            let mut opacity = if n == 4 { c[3] as u32 } else { 255 };
            // Four currency icons carry very faint shadows right to the
            // crop. Taper the outer samples, preserving the opaque design.
            if n == 4 && frame.width >= 48 && frame.width == frame.height && opacity < 64 {
                let (x, y) = (index as u32 % frame.width, index as u32 / frame.width);
                let edge = x.min(y).min(frame.width - 1 - x).min(frame.height - 1 - y);
                let fade = (frame.width / 16).max(3);
                opacity = opacity * edge.min(fade) / fade;
            }
            let premul = |v: u8| ((v as u32 * opacity + 127) / 255) as u8;
            pixels.extend([premul(c[2]), premul(c[1]), premul(c[0]), opacity as u8]);
        }
        Some(Self {
            w: frame.width as i32,
            h: frame.height as i32,
            pixels,
            transparent: n == 4,
            scaled: None,
        })
    }
    fn region(&self, (x, y, w, h): Box4) -> Self {
        assert!(x >= 0 && y >= 0 && w > 0 && h > 0 && x + w <= self.w && y + h <= self.h);
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for row in y..y + h {
            let start = ((row * self.w + x) * 4) as usize;
            pixels.extend_from_slice(&self.pixels[start..start + (4 * w) as usize]);
        }
        Self {
            w,
            h,
            pixels,
            transparent: false,
            scaled: None,
        }
    }
    // Centre-aligned interpolation for icons above their native resolution.
    // Keep RGB premultiplied right through filtering to avoid dark fringes.
    fn enlarge(&self, w: i32, h: i32) -> Vec<u8> {
        let taps = |i: i32, src: i32, dst: i32| {
            let v = (((2 * i + 1) * src - dst) * 128 / dst).clamp(0, (src - 1) * 256);
            [
                (v / 256, 256 - v % 256),
                ((v / 256 + 1).min(src - 1), v % 256),
            ]
        };
        let mut output = Vec::with_capacity((w * h * 4) as usize);
        for j in 0..h {
            let ys = taps(j, self.h, h);
            for i in 0..w {
                let xs = taps(i, self.w, w);
                let mut acc = [0u32; 4];
                for (y, dy) in ys {
                    for (x, dx) in xs {
                        let at = ((y * self.w + x) * 4) as usize;
                        for (sum, c) in acc.iter_mut().zip(&self.pixels[at..at + 4]) {
                            *sum += u32::from(*c) * (dx * dy) as u32;
                        }
                    }
                }
                output.extend(acc.map(|v| ((v + 32768) >> 16) as u8));
            }
        }
        output
    }
    /// Area average premultiplied RGBA before blending. Fully transparent
    /// pixels never contribute hidden RGB values to the silhouette.
    fn icon(&mut self, w: i32, h: i32) -> &[u8] {
        if (self.w, self.h) == (w, h) {
            return &self.pixels;
        }
        if self.scaled.as_ref().is_none_or(|s| (s.0, s.1) != (w, h)) {
            if w >= self.w && h >= self.h {
                self.scaled = Some((w, h, self.enlarge(w, h)));
                return &self.scaled.as_ref().unwrap().2;
            }
            let mut output = Vec::with_capacity((w * h * 4) as usize);
            let area = (self.w * self.h) as u32;
            for j in 0..h {
                let (y0, y1) = (j * self.h, (j + 1) * self.h);
                for i in 0..w {
                    let (x0, x1) = (i * self.w, (i + 1) * self.w);
                    let mut acc = [0u32; 4];
                    for y in (y0 / h)..=((y1 - 1) / h) {
                        let dy = y1.min((y + 1) * h) - y0.max(y * h);
                        for x in (x0 / w)..=((x1 - 1) / w) {
                            let dx = x1.min((x + 1) * w) - x0.max(x * w);
                            let at = ((self.w * y + x) * 4) as usize;
                            for (d, src) in acc.iter_mut().zip(&self.pixels[at..at + 4]) {
                                *d += (*src as u32) * (dx * dy) as u32;
                            }
                        }
                    }
                    output.extend(acc.map(|v| ((v + area / 2) / area) as u8));
                }
            }
            self.scaled = Some((w, h, output));
        }
        &self.scaled.as_ref().unwrap().2
    }
}
thread_local! {static ART:RefCell<HashMap<&'static str,Sprite>>=RefCell::new(HashMap::new());}
pub type Box4 = (i32, i32, i32, i32);
pub fn hit(r: Box4, p: (i32, i32)) -> bool {
    p.0 >= r.0 && p.1 >= r.1 && p.0 < r.0 + r.2 && p.1 < r.1 + r.3
}
pub struct Canvas {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    fonts: HashMap<(i32, u32), HFONT>,
    pub w: i32,
    pub h: i32,
    pub scale: f64,
}
impl Canvas {
    pub fn new(w: i32, h: i32, scale: f64) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info(w, h), DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT as i32);
            SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, null_mut());
            Some(Self {
                dc,
                bmp,
                old,
                bits: bits.cast(),
                fonts: HashMap::new(),
                w,
                h,
                scale,
            })
        }
    }
    fn d(&self, n: i32) -> i32 {
        (n as f64 * self.scale).round() as i32
    }
    pub fn rect(&self, (x, y, w, h): Box4) -> RECT {
        RECT {
            left: self.d(x),
            top: self.d(y),
            right: self.d(x + w),
            bottom: self.d(y + h),
        }
    }
    // Match the pin's cast rim and engrave an aperture in the centre.
    // Draw into the existing surface so the outer alpha is left intact.
    pub(super) fn snapshot_seal(&self, bounds: Box4, saved: bool, hot: bool) {
        self.header_seal(bounds, saved, hot, false);
    }
    pub(super) fn back_seal(&self, bounds: Box4, hot: bool) {
        self.header_seal(bounds, false, hot, true);
    }
    fn header_seal(&self, bounds: Box4, saved: bool, hot: bool, back: bool) {
        self.image(if hot { "pinhot" } else { "pin" }, bounds);
        let r = self.rect(bounds);
        if r.left < 0 || r.top < 0 || r.right > self.w || r.bottom > self.h {
            return;
        }
        let mix = |a: u32, b: u32, t: f32| {
            let k = (t.clamp(0., 1.) * 256.).round() as u32;
            let blend = |shift: u32| {
                ((((a >> shift) & 255) * (256 - k) + ((b >> shift) & 255) * k) >> 8) << shift
            };
            blend(16) | blend(8) | blend(0)
        };
        let w = (r.right - r.left) as f32;
        let h = (r.bottom - r.top) as f32;
        let aa = |d: f32| (0.5 - d * w / 36.).clamp(0., 1.);
        unsafe {
            GdiFlush();
            let surface =
                std::slice::from_raw_parts_mut(self.bits.cast::<u32>(), (self.w * self.h) as usize);
            for j in r.top..r.bottom {
                for i in r.left..r.right {
                    let x = ((i - r.left) as f32 + 0.5) * 36. / w - 18.;
                    let y = ((j - r.top) as f32 + 0.5) * 36. / h - 18.;
                    let d = (x * x + y * y).sqrt();
                    if d > 13.55 {
                        continue;
                    }
                    let gold = mix(0xffedba, 0xb38549, (y + 6.) / 14.);
                    let mut color = mix(
                        if saved { 0x731e11 } else { 0x44280d },
                        0x130e09,
                        (d + y * 0.4) / 14.,
                    );
                    let p = &mut surface[(j * self.w + i) as usize];
                    if back {
                        // Bevel the arrow in logical coordinates, including fractional DPI.
                        let arrow = |x: f32, y: f32| {
                            let head = ((x + 7.0 - y.abs()).abs()
                                * std::f32::consts::FRAC_1_SQRT_2
                                - 1.35)
                                .max((x + y.abs() - 7.25) * std::f32::consts::FRAC_1_SQRT_2);
                            head.min((y.abs() - 1.25).max((x - 1.0).abs() - 7.5))
                        };
                        color = mix(color, 0x0c0704, aa(arrow(x, y - 1.0) - 0.55));
                        color = mix(color, if hot { 0xfff3be } else { gold }, aa(arrow(x, y)));
                        color = mix(color, 0xffefc1, aa(arrow(x, y)) * aa(-arrow(x, y - 0.8)));
                        *p = mix(*p, color, aa(d - 13.15));
                        continue;
                    }
                    let bx = x.abs() - 8.55;
                    let by = (y - 1.).abs() - 5.15;
                    let body =
                        (bx.max(0.).powi(2) + by.max(0.).powi(2)).sqrt() + bx.max(by).min(0.) - 1.2;
                    let crown = (x.abs() + 0.48 * (-y - 5.) - 4.65)
                        .max(-y - 7.6)
                        .max(y + 3.);
                    let aperture = (x * x + (y - 1.).powi(2)).sqrt();
                    let silhouette = body.min(crown);
                    color = mix(
                        color,
                        gold,
                        aa(silhouette).min(aa(-silhouette - 1.65).max(aa(crown))),
                    );
                    color = mix(color, 0x140d06, aa(aperture - 5.65));
                    color = mix(color, gold, aa(aperture - 4.9));
                    color = mix(
                        color,
                        if saved { 0xd94a23 } else { 0x642316 },
                        aa(aperture - 3.25),
                    );
                    color = mix(color, 0xffddb0, aa((x + 1.1).hypot(y - 0.05) - 0.95));
                    *p = mix(*p, color, aa(d - 13.15));
                }
            }
        }
    }
    /// Optional, user-owned sprites only. Never derive paths from clipboard
    /// text, search other applications, or perform a network lookup.
    pub fn item_icon(&self, item: &str, bounds: Box4) -> bool {
        let name = match item {
            "Exalted Orb" | "Exalted" | "exalted" => "exa.png",
            "Divine Orb" | "Divine" | "divine" => "divine.png",
            "Chaos Orb" | "Chaos" | "chaos" => "chaos.png",
            "Orb of Annulment" => "annul.png",
            "Gold" => "gold.png",
            _ => return false,
        };
        let ready = ART.with(|cache| {
            let mut cache = cache.borrow_mut();
            let entry = cache.entry(name).or_insert_with(|| {
                let sprite = std::env::current_exe().ok().and_then(|exe| {
                    let dir = exe.parent()?.join("Currency");
                    let path = dir.join(name);
                    for p in [&dir, &path] {
                        use std::os::windows::fs::MetadataExt;
                        let m = std::fs::symlink_metadata(p).ok()?;
                        if m.file_attributes() & 0x400 != 0 {
                            return None;
                        }
                    }
                    let file = std::fs::File::open(path).ok()?;
                    use std::io::Read;
                    let mut bytes = Vec::new();
                    file.take(262145).read_to_end(&mut bytes).ok()?;
                    Sprite::decode(&bytes, true)
                });
                // Cache a miss too, so every repaint stays in memory.
                sprite.unwrap_or(Sprite {
                    w: 0,
                    h: 0,
                    pixels: vec![],
                    transparent: false,
                    scaled: None,
                })
            });
            entry.w > 0
        });
        if ready {
            self.image(name, bounds)
        }
        ready
    }
    pub(super) fn vault_art(&self, index: usize, b: Box4) {
        if let Some(name) = VAULT_ART.get(index) {
            self.image(name, b)
        }
    }
    pub fn image(&self, name: &'static str, r: Box4) {
        let a = self.rect(r);
        ART.with(|cache| {
            let mut cache = cache.borrow_mut();
            if !cache.contains_key(name) {
                if let Some(idx) = VAULT_ART.iter().position(|&a| a == name) {
                    let sheet = Sprite::new(include_bytes!("../art/stash-crests.png"));
                    for i in 0..VAULT_ART.len() {
                        cache.insert(VAULT_ART[i], sheet.relief(i));
                    }
                    debug_assert!(cache.contains_key(VAULT_ART[idx]));
                }
                let region = match name {
                    "cast-button" | "cast-tab" | "cast-active" | "cast-hover" => {
                        Some((274, 14, 316, 63))
                    }
                    _ => None,
                };
                if let Some(bounds) = region {
                    // Reuse the empty inset plate from the matching workshop frame.
                    // Preserve relief by tinting the sampled metal once per state.
                    let mut plate = cache
                        .entry("workshop")
                        .or_insert_with(|| Sprite::new(include_bytes!("../art/workshop.png")))
                        .region(bounds);
                    let factors = match name {
                        "cast-active" => [82_u16, 128, 166],
                        "cast-hover" => [100, 128, 145],
                        "cast-tab" => [78, 77, 77],
                        _ => [91, 94, 94],
                    };
                    for px in plate.pixels.as_chunks_mut::<4>().0 {
                        for i in 0..3 {
                            px[i] = ((u16::from(px[i]) * factors[i]) / 100).min(255) as u8;
                        }
                    }
                    cache.insert(name, plate);
                }
            }
            let key = if name == "well-face" {
                "well-inset"
            } else {
                name
            };
            let img = cache.entry(key).or_insert_with(|| {
                let mut sprite = Sprite::new(match name {
                    "slate" => include_bytes!("../art/slate.png"),
                    "socket" => include_bytes!("../art/socket.png"),
                    "quarry" => include_bytes!("../art/quarry.png"),
                    "atlas-card-long" => include_bytes!("../art/atlas-card-long.png"),
                    "atlas-card-short" => include_bytes!("../art/atlas-card-short.png"),
                    "atlas-compact" => include_bytes!("../art/atlas-compact.png"),
                    "atlas-tree" => include_bytes!("../art/atlas-tree.png"),
                    "atlas-stone" => include_bytes!("../art/atlas-stone.png"),
                    "atlas-key" => include_bytes!("../art/atlas-key.png"),
                    "atlas-key-active" => include_bytes!("../art/atlas-key-active.png"),
                    "well-inset" | "well-face" => include_bytes!("../art/well-inset.png"),
                    "well-catalogue" => include_bytes!("../art/well-catalogue.png"),
                    "armour" => include_bytes!("../art/armour.png"),
                    "vault-frame" | "workshop" => include_bytes!("../art/workshop.png"),
                    "back" => include_bytes!("../art/back.png"),
                    "folio" => include_bytes!("../art/folio.png"),
                    "pin" => include_bytes!("../art/pin.png"),
                    "pinned" => include_bytes!("../art/pinned.png"),
                    "cross" => include_bytes!("../art/cross.png"),
                    "pinhot" => include_bytes!("../art/pinhot.png"),
                    "pinnedhot" => include_bytes!("../art/pinnedhot.png"),
                    "closehover" => include_bytes!("../art/closehover.png"),
                    "pinpressed" => include_bytes!("../art/pinpressed.png"),
                    "pindisabled" => include_bytes!("../art/pindisabled.png"),
                    "closepressed" => include_bytes!("../art/closepressed.png"),
                    "closedisabled" => include_bytes!("../art/closedisabled.png"),
                    "league" => include_bytes!("../art/league.png"),
                    "leaguehot" => include_bytes!("../art/leaguehot.png"),
                    "clear" => include_bytes!("../art/clear.png"),
                    "spare" => include_bytes!("../art/spare.png"),
                    "warn" => include_bytes!("../art/warn.png"),
                    "input" => include_bytes!("../art/input.png"),
                    "focus" => include_bytes!("../art/focus.png"),
                    "lit" => include_bytes!("../art/lit.png"),
                    "unlit" => include_bytes!("../art/unlit.png"),
                    "row0" => include_bytes!("../art/row0.png"),
                    "row1" => include_bytes!("../art/row1.png"),
                    "row2" => include_bytes!("../art/row2.png"),
                    "row3" => include_bytes!("../art/row3.png"),
                    "frieze" => include_bytes!("../art/frieze.png"),
                    "rail" => include_bytes!("../art/rail.png"),
                    "rule" => include_bytes!("../art/rule.png"),
                    "lens" => include_bytes!("../art/lens.png"),
                    "arch" => include_bytes!("../art/arch.png"),
                    "stone232" => include_bytes!("../art/stone232.png"),
                    "stone208" => include_bytes!("../art/stone208.png"),
                    "iron" => include_bytes!("../art/iron.png"),
                    "gold" => include_bytes!("../art/gold.png"),
                    "select" => include_bytes!("../art/select.png"),
                    _ => include_bytes!("../art/field.png"),
                });
                if name == "vault-frame" {
                    sprite.vault_frame();
                }
                if name == "back" {
                    sprite.finish_rails();
                }
                sprite
            });
            if img.transparent {
                let (w, h) = (a.right - a.left, a.bottom - a.top);
                if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) {
                    return;
                }
                let src = img.icon(w, h);
                // The 32-bit DIB belongs to this UI thread. Flush preceding
                // GDI operations before reading or updating its backing store.
                unsafe {
                    GdiFlush();
                    let dest =
                        std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize);
                    for y in a.top.max(0)..a.bottom.min(self.h) {
                        for x in a.left.max(0)..a.right.min(self.w) {
                            let i = ((y - a.top) * w + x - a.left) as usize * 4;
                            if src[i + 3] == 0 {
                                continue;
                            }
                            let d = (y * self.w + x) as usize * 4;
                            let inv = 255 - u32::from(src[i + 3]);
                            for k in 0..3 {
                                dest[d + k] =
                                    src[i + k] + ((dest[d + k] as u32 * inv + 127) / 255) as u8;
                            }
                        }
                    }
                }
                return;
            }
            // Stretch just the central panel on wide or narrow controls.
            // Keep the bronze corner ornaments in proportion to their height.
            let (w, h) = (a.right - a.left, a.bottom - a.top);
            // Fit the raised armour crest above the first controls. Scale
            // its textured field separately to keep the footer bezel intact.
            if name == "well-face" {
                // Sample only the centre of the original iron surface. Leaving the
                // carved ends off adjacent rows keeps the plate continuous.
                let dx = img.w / 5;
                let dy = img.h / 6;
                unsafe {
                    StretchDIBits(
                        self.dc,
                        a.left,
                        a.top,
                        w,
                        h,
                        dx,
                        dy,
                        img.w - 2 * dx,
                        img.h - 2 * dy,
                        img.pixels.as_ptr().cast(),
                        &info(img.w, img.h),
                        DIB_RGB_COLORS,
                        SRCCOPY,
                    );
                }
                return;
            }
            if matches!(name, "armour" | "workshop" | "vault-frame") {
                let header = self.d(106);
                let seam = img.h * 274 / 1152;
                for (dy, dh, sy, sh) in [
                    (0, header, 0, seam),
                    (header, h - header, seam, img.h - seam),
                ] {
                    // SAFETY: both source bands belong to this cached top-down DIB.
                    unsafe {
                        StretchDIBits(
                            self.dc,
                            a.left,
                            a.top + dy,
                            w,
                            dh,
                            0,
                            0,
                            img.w,
                            sh,
                            img.pixels[(sy * img.w * 4) as usize..].as_ptr().cast(),
                            &info(img.w, sh),
                            DIB_RGB_COLORS,
                            SRCCOPY,
                        );
                    }
                }
                return;
            }
            let cap = match name {
                "cast-button" | "cast-tab" | "cast-active" | "cast-hover" => 16,
                "gold" | "iron" => 21,
                "select" | "field" => 8,
                "input" | "focus" => 6,
                "frieze" => 31,
                _ => 0,
            };
            let stretch = |left: i32, width: i32, source: i32, sw: i32| unsafe {
                StretchDIBits(
                    self.dc,
                    a.left + left,
                    a.top,
                    width,
                    h,
                    source,
                    0,
                    sw,
                    img.h,
                    img.pixels.as_ptr().cast(),
                    &info(img.w, img.h),
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            };
            let side = (cap * h + img.h / 2) / img.h;
            if side > 0
                && side * 2 < w
                && cap * 2 < img.w
                && (img.w * h - w * img.h).abs() > w * img.h / 8
            {
                stretch(0, side, 0, cap);
                stretch(side, w - 2 * side, cap, img.w - 2 * cap);
                stretch(w - side, side, img.w - cap, cap);
            } else {
                stretch(0, w, 0, img.w);
            }
        })
    }
    pub fn fill(&self, b: Box4, color: u32) {
        unsafe {
            let br = CreateSolidBrush(rgb(color));
            FillRect(self.dc, &self.rect(b), br);
            DeleteObject(br);
        }
    }
    pub fn frame(&self, b: Box4, color: u32) {
        unsafe {
            let br = CreateSolidBrush(rgb(color));
            FrameRect(self.dc, &self.rect(b), br);
            DeleteObject(br);
        }
    }
    fn font(&mut self, size: i32, style: u32) -> HFONT {
        // Only a work area smaller than 391 × 527 can force this scale.
        let px = self.d(size).max(if self.scale < 0.8 { 5 } else { 9 });
        let face = if style & 8 != 0 {
            "Consolas"
        } else {
            "Palatino Linotype"
        };
        let font = *self
            .fonts
            .entry((px, style & 12))
            .or_insert_with(|| unsafe {
                CreateFontW(
                    -px,
                    0,
                    0,
                    0,
                    if style & 4 != 0 { 700 } else { 400 },
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    wide(face).as_ptr(),
                )
            });
        font
    }
    pub fn fits(&mut self, s: &str, b: Box4, size: i32, style: u32) -> bool {
        let font = self.font(size, style);
        let area = self.rect(b);
        let mut r = area;
        let words = wide(s);
        unsafe {
            let prev = SelectObject(self.dc, font);
            DrawTextW(
                self.dc,
                words.as_ptr(),
                -1,
                &mut r,
                DT_NOPREFIX
                    | DT_CALCRECT
                    | if style & 16 != 0 {
                        DT_WORDBREAK | DT_EDITCONTROL
                    } else {
                        DT_SINGLELINE
                    },
            );
            SelectObject(self.dc, prev);
        }
        r.right - r.left <= area.right - area.left && r.bottom - r.top <= area.bottom - area.top
    }
    pub fn text(&mut self, s: impl AsRef<str>, b: Box4, size: i32, c: u32, style: u32) {
        let font = self.font(size, style);
        let mut r = self.rect(b);
        let words = wide(s.as_ref());
        unsafe {
            let prev = SelectObject(self.dc, font);
            SetTextColor(self.dc, rgb(c));
            DrawTextW(
                self.dc,
                words.as_ptr(),
                -1,
                &mut r,
                DT_NOPREFIX
                    | DT_END_ELLIPSIS
                    | if style & 16 != 0 {
                        DT_WORDBREAK | DT_EDITCONTROL
                    } else {
                        DT_SINGLELINE | DT_VCENTER
                    }
                    | (style & 3),
            );
            SelectObject(self.dc, prev);
        }
    }
    pub(super) fn blit_keyed(&mut self, src: &Canvas, x: i32, y: i32, key: u32) {
        assert!(x >= 0 && y >= 0 && x + src.w <= self.w && y + src.h <= self.h);
        unsafe {
            GdiFlush();
            let target =
                std::slice::from_raw_parts_mut(self.bits.cast::<u32>(), (self.w * self.h) as usize);
            let source =
                std::slice::from_raw_parts(src.bits.cast::<u32>(), (src.w * src.h) as usize);
            for (j, row) in source.chunks_exact(src.w as usize).enumerate() {
                let base = (y as usize + j) * self.w as usize + x as usize;
                for (i, &p) in row.iter().enumerate() {
                    if p & 0xffffff != key {
                        target[base + i] = p
                    }
                }
            }
        }
    }
    // Raster art is painted underneath all final text so glyphs stay at native DPI.
    pub(super) fn raster(&mut self, mut pixel: impl FnMut(f32, f32) -> u32) {
        unsafe {
            GdiFlush();
            let target =
                std::slice::from_raw_parts_mut(self.bits.cast::<u32>(), (self.w * self.h) as usize);
            for (y, row) in target.chunks_exact_mut(self.w as usize).enumerate() {
                for (x, p) in row.iter_mut().enumerate() {
                    *p = pixel(
                        (x as f32 + 0.5) / self.scale as f32,
                        (y as f32 + 0.5) / self.scale as f32,
                    );
                }
            }
        }
    }
    #[cfg(test)]
    pub(super) fn fixture_pixels(&self) -> Vec<u8> {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize).to_vec()
        }
    }
    #[cfg(test)]
    pub fn save(&self, p: &std::path::Path) {
        unsafe {
            GdiFlush();
            let mut v = Vec::new();
            for b in std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize)
                .as_chunks::<4>()
                .0
            {
                v.extend([b[2], b[1], b[0]])
            }
            let mut enc = png::Encoder::new(
                std::fs::File::create(p).unwrap(),
                self.w as u32,
                self.h as u32,
            );
            enc.set_depth(png::BitDepth::Eight);
            enc.set_color(png::ColorType::Rgb);
            enc.write_header().unwrap().write_image_data(&v).unwrap();
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            for f in self.fonts.values() {
                DeleteObject(*f);
            }
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dpi_enlargement_blends_the_edge_without_a_black_halo() {
        let mut seal = Sprite {
            w: 2,
            h: 1,
            pixels: vec![0, 0, 0, 0, 80, 120, 200, 255],
            transparent: true,
            scaled: None,
        };
        assert_eq!(
            seal.icon(4, 1),
            &[0, 0, 0, 0, 20, 30, 50, 64, 60, 90, 150, 191, 80, 120, 200, 255]
        );
    }
    #[test]
    fn optional_icons_reject_wrong_shape_and_malformed_bytes() {
        assert!(Sprite::decode(&[0; 32], true).is_none());
        assert!(Sprite::decode(include_bytes!("../art/iron.png"), true).is_none());
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 32, 32);
            encoder.set_color(png::ColorType::Rgba);
            let mut data = [0; 4096];
            data[2048..2052].copy_from_slice(&[175, 112, 80, 255]);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&data)
                .unwrap();
        }
        let mut icon = Sprite::decode(&bytes, true).unwrap();
        assert_eq!(&icon.icon(32, 32)[2048..2052], &[80, 112, 175, 255]);
        bytes.resize(262145, 0);
        assert!(Sprite::decode(&bytes, true).is_none());
        assert!(!Canvas::new(96, 96, 1.)
            .unwrap()
            .item_icon("../user.png", (0, 0, 20, 20)));
    }
    #[test]
    fn transparent_corners_preserve_actual_surface() {
        for scale in [0.8, 1., 1.25, 1.5, 2.] {
            let c = Canvas::new(96, 96, scale).unwrap();
            for art in [
                "pin",
                "pinned",
                "cross",
                "pinhot",
                "pinnedhot",
                "closehover",
                "pinpressed",
                "pindisabled",
                "closepressed",
                "closedisabled",
                "spare",
                "clear",
                "warn",
                "lit",
                "unlit",
                "lens",
            ] {
                for color in [0xe6d495, 0x112433, 0x484125] {
                    let area = (3, 3, 32, 32);
                    c.fill(area, color);
                    c.image(art, area);
                    let rect = c.rect(area);
                    for (x, y) in [
                        (rect.left, rect.top),
                        (rect.right - 1, rect.top),
                        (rect.left, rect.bottom - 1),
                        (rect.right - 1, rect.bottom - 1),
                    ] {
                        assert_eq!(
                            unsafe { GetPixel(c.dc, x, y) },
                            rgb(color),
                            "corner changed for {art} {scale} at {x},{y}"
                        );
                    }
                }
            }
        }
    }
}

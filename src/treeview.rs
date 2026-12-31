//! One foreground-client sample per explicit tree, stash or Well request. Focus is
//! checked around the GDI copy. A borrowed buffer is valid only for this call.
//! The Well takes a separate, in-memory copy for its local OCR worker.
use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{
        GetAncestor, GetClientRect, GetForegroundWindow, GetWindow, GetWindowRect, IsIconic,
        IsWindowVisible, GA_ROOT, GW_HWNDPREV,
    },
};

pub fn scan() -> Result<crate::registration::View, &'static str> {
    with_client(|p, x, y, w, h| Some(detect(p, x, y, w, h)))
        .ok_or("NO FRAME")?
        .ok_or("TREE NOT FOUND")
}
pub(super) fn with_client<T>(
    sample: impl FnOnce(&[u8], i32, i32, i32, i32) -> Option<T>,
) -> Option<T> {
    let game = crate::host::foreground_game()?;
    with_visible_client(game, None, |p, x, y, w, h, _| sample(p, x, y, w, h))
}

/// Allow the panel's own click to hold focus only for this visible stash
/// action. The original game still has to be the active visible client below it.
pub(super) fn with_stash_client<T>(
    game: HWND,
    panel: HWND,
    sample: impl FnOnce(&[u8], i32, i32, i32, i32, &[Bounds]) -> Option<T>,
) -> Result<T, String> {
    if !crate::host::stash_focus(game, panel) {
        return Err("Press Ctrl+Alt+V in PoE2 or use Paste image.".into());
    }
    with_visible_client(game, Some(panel), sample).ok_or_else(|| {
        if !crate::host::stash_focus(game, panel) {
            "Game focus changed. Press Ctrl+Alt+V or use Paste image."
        } else if unsafe { IsIconic(game) != 0 || IsWindowVisible(game) == 0 } {
            "Restore the PoE2 window or use Paste image."
        } else {
            "Screen capture failed. Take a snip and select Paste image."
        }
        .to_owned()
    })
}

// The inventory, overlay controls and unrelated windows on the right
// cannot change the contents of the stash on the left.
pub(super) fn stash_width(w: i32, h: i32) -> i32 {
    (h + (w - h * 16 / 9).max(0) / 2).min(w)
}

type Bounds = [i32; 4];
fn clipped(r: RECT, origin: POINT, w: i32, h: i32) -> Option<Bounds> {
    let l = r.left.saturating_sub(origin.x).max(0);
    let t = r.top.saturating_sub(origin.y).max(0);
    let rgt = r.right.saturating_sub(origin.x).min(w);
    let b = r.bottom.saturating_sub(origin.y).min(h);
    (l < rgt && t < b).then_some([l, t, rgt, b])
}

unsafe fn cloaked(window: HWND) -> bool {
    let mut value = 0u32;
    DwmGetWindowAttribute(
        window,
        DWMWA_CLOAKED as u32,
        std::ptr::from_mut(&mut value).cast(),
        size_of::<u32>() as u32,
    ) == 0
        && value != 0
}

// Express every above-game window as a rectangle to exclude from the
// destination DIB. Never retrieve window titles, owners or content for these.
unsafe fn exclusions(game: HWND, origin: POINT, w: i32, h: i32) -> Option<Vec<Bounds>> {
    if IsWindowVisible(game) == 0 || cloaked(game) || GetAncestor(game, GA_ROOT) != game {
        return None;
    }
    // Only the area being sampled needs to fit. Maximised clients
    // can extend slightly beyond the monitor at the other edges.
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(MonitorFromWindow(game, MONITOR_DEFAULTTONULL), &mut monitor) == 0 {
        return None;
    }
    let [l, t, r, b] = clipped(monitor.rcMonitor, origin, w, h)?;
    if l > 16 || t > 16 || r < w - 16 || b < h - 16 {
        return None;
    }
    // Ignore overlays over the inventory. The foreground is independently
    // validated, and every window over the sampled region is masked below.
    let mut masked = Vec::new();
    let mut window = game;
    // Bound the walk in case a window is destroyed or reordered mid-sample.
    for _ in 0..512 {
        window = GetWindow(window, GW_HWNDPREV);
        if window.is_null() {
            masked.sort_unstable();
            masked.dedup();
            return Some(masked);
        }
        if IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
            continue;
        }
        let mut r = RECT::default();
        if GetWindowRect(window, &mut r) == 0 {
            return None;
        }
        if let Some(b) = clipped(r, origin, w, h) {
            if !cloaked(window) {
                masked.push(b)
            }
        }
    }
    None
}

fn with_visible_client<T>(
    game: HWND,
    panel: Option<HWND>,
    sample: impl FnOnce(&[u8], i32, i32, i32, i32, &[Bounds]) -> Option<T>,
) -> Option<T> {
    unsafe {
        let mut rect = RECT::default();
        let mut origin = POINT::default();
        if game.is_null()
            || IsIconic(game) != 0
            || GetClientRect(game, &mut rect) == 0
            || ClientToScreen(game, &mut origin) == 0
        {
            return None;
        }
        let (w, h) = (rect.right, rect.bottom);
        if !(640..=10240).contains(&w) || !(450..=4320).contains(&h) || w < h || w > 4 * h {
            return None;
        }
        let width = if panel.is_some() {
            stash_width(w, h)
        } else {
            w
        };
        let masked = exclusions(game, origin, width, h)?;
        let valid = || {
            let mut check = POINT::default();
            let mut size = RECT::default();
            IsIconic(game) == 0
                && GetClientRect(game, &mut size) != 0
                && (size.right, size.bottom) == (w, h)
                && ClientToScreen(game, &mut check) != 0
                && (origin.x, origin.y) == (check.x, check.y)
                && exclusions(game, origin, width, h).as_ref() == Some(&masked)
                && match panel {
                    Some(panel) => crate::host::stash_focus(game, panel),
                    None => {
                        game == GetForegroundWindow()
                            && crate::host::foreground_game() == Some(game)
                    }
                }
        };
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let memory = CreateCompatibleDC(screen);
        if memory.is_null() {
            ReleaseDC(null_mut(), screen);
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut matched = None;
        if !bitmap.is_null() {
            let previous = SelectObject(memory, bitmap);
            if !previous.is_null() && previous as isize != -1 {
                // BitBlt clips only the destination. Explicitly zero masked
                // pixels so no previous image or overlying UI reaches OCR.
                if !bits.is_null() && (width < w || !masked.is_empty()) {
                    std::ptr::write_bytes(bits.cast::<u8>(), 0, (w * h * 4) as usize);
                    GdiFlush();
                }
                if !bits.is_null()
                    && (masked.is_empty()
                        || masked
                            .iter()
                            .all(|&[l, t, r, b]| ExcludeClipRect(memory, l, t, r, b) > NULLREGION))
                    && valid()
                    && BitBlt(memory, 0, 0, width, h, screen, origin.x, origin.y, SRCCOPY) != 0
                    && GdiFlush() != 0
                    && valid()
                {
                    // A top-down 32-bit BI_RGB DIB has exactly w * 4 bytes per scanline.
                    let data = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize);
                    matched = sample(data, origin.x, origin.y, w, h, &masked);
                }
                SelectObject(memory, previous);
            }
            DeleteObject(bitmap);
        }
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
        if valid() {
            matched
        } else {
            None
        }
    }
}

// Detect in the active viewport, but fit in the original client coordinate
// system so that borders, DPI and non-primary monitor offsets survive.
fn detect(data: &[u8], x: i32, y: i32, w: i32, h: i32) -> Option<crate::registration::View> {
    classify(data, w as usize, h as usize)
        .then(|| crate::registration::View::extract(data, x, y, w, h))
}

#[derive(Default)]
struct Samples {
    count: usize,
    gold: usize,
    red: usize,
    light: usize,
    white: usize,
    dark: usize,
    warmth: i32,
}

impl Samples {
    fn add(&mut self, pixel: &[u8]) {
        let (b, g, r) = (pixel[0] as i32, pixel[1] as i32, pixel[2] as i32);
        let l = (r + g + b) / 3;
        self.count += 1;
        self.gold += usize::from(r > 102 && r + 10 > g && g > b + 18);
        self.red += usize::from(r > 65 && r > g + 25 && g >= b - 8);
        self.light += usize::from(l >= 90);
        self.white += usize::from(l > 122);
        self.dark += usize::from(l < 60);
        self.warmth += r - b;
    }
}

// A borrowed viewport in the one captured client DIB. Do not re-capture,
// resample the desktop, or adjust cursor coordinates for black borders.
#[derive(Clone, Copy)]
struct Frame<'a> {
    data: &'a [u8],
    stride: usize,
    left: usize,
    top: usize,
    w: usize,
    h: usize,
}

impl Frame<'_> {
    fn pixel(&self, x: usize, y: usize) -> &[u8] {
        let at = ((y + self.top) * self.stride + x + self.left) * 4;
        &self.data[at..at + 3]
    }

    // Probe both opposite edges at the same time. Ignore occasional bright
    // pixels (e.g. an FPS counter), but never treat a dark scene as a bar.
    fn border(&self, vertical: bool, end: bool) -> usize {
        let (across, depth) = if vertical {
            (self.h, self.w)
        } else {
            (self.w, self.h)
        };
        let blank = |d| {
            let mut lit = 0;
            for i in 0..96 {
                let at = (2 * i + 1) * across / 192;
                let p = if vertical {
                    self.pixel(d, at)
                } else {
                    self.pixel(at, d)
                };
                if p.iter().any(|&n| n > 12) {
                    lit += 1;
                    if lit >= 4 {
                        return false;
                    }
                }
            }
            true
        };
        // Permit e.g. a centred 16:9 viewport on a 32:9 monitor.
        (0..=depth * 3 / 10)
            .find(|&i| !blank(if end { depth - i - 1 } else { i }))
            .unwrap_or(0)
    }

    // Signed rectangles prevent a large HUD or an inset control from
    // wrapping around the left/top edge. A clipped region is not evidence.
    fn sample(&self, rect: [i32; 4], step: usize) -> Samples {
        let [x0, y0, x1, y1] = rect;
        let mut s = Samples::default();
        if x0 < 0 || y0 < 0 || x1 > self.w as i32 || y1 > self.h as i32 {
            return s;
        }
        for y in (y0 as usize..y1 as usize).step_by(step) {
            for x in (x0 as usize..x1 as usize).step_by(step) {
                s.add(self.pixel(x, y));
            }
        }
        s
    }

    // Anchor x in actual client pixels, offsets in reference HUD units.
    // Test one internally consistent scale for plaque, close and point UI.
    fn hud(&self, scale: i32, offset: i32) -> bool {
        let center = (self.w / 2) as i32;
        let unit = self.h as i32 * scale / 100;
        let dx = |u| u * unit / 1080;
        let region = |x: i32, [x0, y0, x1, y1]: [i32; 4]| {
            self.sample(
                [x + dx(x0), dx(y0 + offset), x + dx(x1), dx(y1 + offset)],
                (unit as usize / 1080).max(1),
            )
        };
        let close = region(center, [233, 15, 268, 40]);
        if close.count == 0 || close.red * 100 < close.count * 3 {
            return false;
        }
        let title = region(center, [-100, 16, 100, 41]);
        let below = region(center, [-100, 49, 100, 59]);
        if title.count == 0
            || title.gold * 100 < 31 * title.count
            || title.light * 100 < 49 * title.count
            || below.count == 0
            || below.light * 4 > below.count
        {
            return false;
        }

        // Atlas also has a gold plaque and red close button. The two
        // separate character point controls must still be visible.
        let points = |right| {
            let header = region(right, [-162, 21, -32, 41]);
            let fields = region(right, [-162, 59, -16, 97]);
            header.count > 0
                && fields.count > 0
                && header.warmth >= 4 * header.count as i32
                && header.light * 1000 >= 28 * header.count
                && header.white * 1000 >= 6 * header.count
                && header.light * 3 < header.count
                && fields.light * 1000 >= 5 * fields.count
                && fields.light * 4 < fields.count
                && fields.dark * 100 >= 68 * fields.count
        };
        // The client can put controls at the physical edge or limit their
        // distance from the centre independently of the monitor width.
        let width = self.w as i32;
        let height = self.h as i32;
        points(width)
            || [
                height * 8 / 9,
                height * 7 / 6,
                height * 32 / 27,
                height * 43 / 36,
            ]
            .into_iter()
            .map(|half| center + half)
            .any(|right| right + 8 < width && points(right))
    }

    fn tree(&self) -> bool {
        // Check for a title and controls before spending time on the body.
        // At 1080p a 10% UI adjustment moves the close button 25 pixels.
        // A single fixed box cannot reliably see it. Check the default first.
        let scales = [
            100, 95, 105, 90, 110, 85, 115, 80, 120, 75, 125, 70, 130, 65, 135, 60, 140, 55, 145,
            50, 150, 155, 160, 165, 170, 175, 180,
        ];
        if !scales
            .into_iter()
            .any(|scale| [0, -5, 5].into_iter().any(|offset| self.hud(scale, offset)))
        {
            return false;
        }

        // Look for distributed highlights on the dark node field. The
        // field is anchored to the viewport, independently of HUD scale.
        let h = self.h as i32;
        let x = |i| self.w as i32 / 2 + (i - 2) * 250 * h / 1080;
        let y = |i| (120 + i * 220) * h / 1080;
        let (mut dark, mut light, mut count, mut dotted) = (0, 0, 0, 0);
        for row in 0..3 {
            for col in 0..4 {
                let s = self.sample(
                    [x(col), y(row), x(col + 1), y(row + 1)],
                    (self.h / 300).max(1),
                );
                count += s.count;
                light += s.light;
                dark += s.dark;
                dotted += usize::from(s.count > 0 && s.light * 1000 >= s.count);
            }
        }
        dotted >= 3
            && dark * 100 >= 76 * count
            && light * 10000 >= 13 * count
            && light * 100 <= 13 * count
    }
}

pub(crate) fn classify(data: &[u8], w: usize, h: usize) -> bool {
    if !(640..=10240).contains(&w)
        || !(450..=4320).contains(&h)
        || w < h
        || w > h * 4
        || data.len() != w * h * 4
    {
        return false;
    }
    let mut frame = Frame {
        data,
        stride: w,
        left: 0,
        top: 0,
        w,
        h,
    };
    if frame.tree() {
        return true;
    }
    let top = frame.border(false, false);
    let bottom = frame.border(false, true);
    let left = frame.border(true, false);
    let right = frame.border(true, true);
    if top < 3 && bottom < 3 && left < 3 && right < 3 {
        return false;
    }
    frame.top = top;
    frame.left = left;
    frame.w -= left + right;
    frame.h -= top + bottom;
    frame.w >= 480 && frame.h >= 360 && frame.w >= frame.h && frame.tree()
}

#[cfg(test)]
mod tests {
    use super::classify;
    #[test]
    fn stash_width_excludes_right_overlay_even_on_widescreen() {
        assert_eq!(super::stash_width(1920, 1080), 1080);
        assert_eq!(super::stash_width(3440, 1440), 1880);
        assert_eq!(super::stash_width(1024, 768), 768);
    }
    #[test]
    fn stash_masks_use_client_coordinates_and_half_open_edges() {
        use super::{clipped, POINT, RECT};
        let origin = POINT { x: -2010, y: 30 };
        let mask = |left, top, right, bottom| {
            clipped(
                RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                origin,
                1920,
                1080,
            )
        };
        assert_eq!(mask(-2100, 5, -2010, 200), None);
        assert_eq!(mask(-90, 44, 300, 600), None);
        assert_eq!(mask(-2010, 30, -90, 1110), Some([0, 0, 1920, 1080]));
        assert_eq!(mask(-550, 44, 100, 1200), Some([1460, 14, 1920, 1080]));
        assert_eq!(mask(-2150, -42, -2009, 31), Some([0, 0, 1, 1]));
    }
    // Test only generated pixels. None of the tests touch the desktop.
    fn sample(w: usize, h: usize, right: usize, controls: bool, highlights: bool) -> Vec<u8> {
        scaled(w, h, right, controls, highlights, 100, 0)
    }

    fn scaled(
        w: usize,
        h: usize,
        right: usize,
        controls: bool,
        highlights: bool,
        pct: i32,
        offset: i32,
    ) -> Vec<u8> {
        let mut data = vec![18; w * h * 4];
        let mut fill = |anchor: usize, x: i32, y: i32, dx: i32, dy: i32, color: [u8; 3]| {
            // Leave the node field at its original zoom.
            let (percent, shift) = if y < 100 { (pct, offset) } else { (100, 0) };
            let scale = |v: i32| ((v * percent) as f64 * h as f64 / 108000.).round() as i32;
            for y in scale(y + shift)..scale(y + dy + shift) {
                for x in (anchor as i32 + scale(x))..(anchor as i32 + scale(x + dx)) {
                    let i = (y as usize * w + x as usize) * 4;
                    data[i..i + 3].copy_from_slice(&color);
                }
            }
        };
        fill(w / 2, -105, 14, 210, 30, [100, 169, 188]);
        fill(w / 2, 240, 17, 16, 20, [30, 40, 162]);
        if controls {
            fill(right, -162, 20, 130, 18, [18, 28, 35]);
            fill(right, -150, 26, 32, 8, [158, 180, 199]);
            fill(right, -120, 67, 25, 10, [114, 118, 124]);
        }
        if highlights {
            for y in 0..7 {
                for x in 0..10 {
                    fill(w / 2, -480 + x * 98, 111 + y * 98, 10, 10, [65, 129, 140]);
                }
            }
        }
        data
    }

    fn borders(data: &[u8], w: usize, h: usize, x: usize, y: usize) -> Vec<u8> {
        let width = w + 2 * x;
        let mut out = vec![0; 4 * width * (h + 2 * y)];
        for (i, row) in data.chunks_exact(w * 4).enumerate() {
            let start = 4 * ((i + y) * width + x);
            out[start..start + row.len()].copy_from_slice(row);
        }
        out
    }

    #[test]
    fn fractional_hud_size_and_dim_image() {
        for (w, h, right, pct, offset) in [
            (1280, 720, 1280, 75, -4),
            (1366, 768, 1366, 87, 0),
            (1600, 900, 1600, 113, 3),
            (1920, 1080, 1920, 125, 0),
            (2560, 1440, 2560, 150, 0),
            (3840, 1080, 3200, 112, 2),
            (3840, 1080, 3210, 78, 0),
        ] {
            let mut data = scaled(w, h, right, true, true, pct, offset);
            for row in data.chunks_exact_mut(w * 4).take(h / 6) {
                for c in row {
                    *c = (u16::from(*c) * 84 / 100) as u8;
                }
            }
            assert!(classify(&data, w, h), "{w}x{h} scale={pct} right={right}");
            assert!(!classify(
                &scaled(w, h, right, false, true, pct, offset),
                w,
                h
            ));
        }
    }

    #[test]
    fn letterbox_pillarbox_and_window_borders() {
        let (w, h) = (1280, 720);
        for (x, y) in [(0, 40), (290, 0), (640, 0), (111, 95)] {
            for controls in [true, false] {
                let data = scaled(w, h, w, controls, true, 125, 4);
                let mut boxed = borders(&data, w, h, x, y);
                let (width, height) = (w + 2 * x, h + 2 * y);
                // A few bright overlay pixels in a border do not shift the HUD.
                boxed[..16].fill(255);
                assert_eq!(classify(&boxed, width, height), controls, "{x}x{y}");
            }
        }
    }

    #[test]
    fn reject_bright_terrain_and_a_single_bright_dialog() {
        let (w, h) = (1920, 1080);
        let mut data = sample(w, h, w, true, false);
        for row in data.chunks_exact_mut(w * 4).skip(210).take(66) {
            row[600 * 4..711 * 4].fill(190);
        }
        assert!(!classify(&data, w, h));
        data[200 * 4 * w..].fill(160);
        assert!(!classify(&data, w, h));
    }

    #[test]
    fn same_frame_places_an_unused_passive_at_the_correct_desktop_position() {
        use crate::{marks::Hud, passives, registration::position, Profile};
        // Synthetic PoB2 fixture. The attack node is held out of the
        // painted points so its location must come from registration.
        const IDS: [u32; 29] = [
            327, 419, 683, 703, 1022, 1499, 1506, 1603, 2226, 3128, 3336, 3438, 3463, 3630, 3688,
            4031, 4328, 4346, 4664, 5186, 5257, 5335, 5594, 5797, 6079, 6238, 6695, 7302, 37691,
        ];
        let nodes = IDS.map(|id| id.to_string()).join(",");
        let xml = format!(
            r#"<PathOfBuilding2><Build className="Witch" level="85"/>
            <Tree><Spec treeVersion="1_0" nodes="{nodes}"/></Tree>
            <Skills><Skill><Gem nameSpec="Fireball"/></Skill></Skills></PathOfBuilding2>"#
        );
        let review = passives::import(&xml).unwrap();
        assert!(review
            .flagged_nodes
            .iter()
            .any(|(id, reason)| *id == 37691 && reason.starts_with("Unused")));
        let profile = Profile {
            review: Some(review),
            ..Default::default()
        };
        for (w, h, left, top, pct) in [
            (1280, 720, 0, 40, 80),
            (1920, 1080, 0, 0, 125),
            (1920, 1080, 510, 0, 110),
        ] {
            let project = |id| {
                let (x, y) = position("1_0", id).unwrap();
                let unit = h as f64 * 0.125 / 1080.;
                (
                    (w as f64 * 0.5 + (x - 6000.) * unit).round() as i32,
                    (h as f64 * 0.45 + (y + 7200.) * unit).round() as i32,
                )
            };
            let mut pixels = scaled(w, h, w, true, false, pct, 0);
            let radius = (h as i32 / 100).max(5);
            for &id in &IDS[..28] {
                let (x, y) = project(id);
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        let d = dx * dx + dy * dy;
                        if d > radius * radius
                            || !(0..w as i32).contains(&(x + dx))
                            || !(0..h as i32).contains(&(y + dy))
                        {
                            continue;
                        }
                        let i = ((y + dy) as usize * w + (x + dx) as usize) * 4;
                        let c = if d * 2 > radius * radius {
                            [46, 154, 225]
                        } else {
                            [48, 72, 88]
                        };
                        pixels[i..i + 3].copy_from_slice(&c);
                    }
                }
            }
            let data = borders(&pixels, w, h, left, top);
            let (width, height) = ((w + 2 * left) as i32, (h + 2 * top) as i32);
            let mut hud = Hud::default();
            hud.tree = true;
            hud.rect = (-width, -112, width, height);
            hud.view = super::detect(&data, -width, -112, width, height);
            assert!(hud.view.is_some(), "{w}x{h} tree rejected");
            hud.prepare(&profile);
            assert!(hud.map.is_some(), "{w}x{h} unregistered");
            let marker = hud
                .spots
                .iter()
                .find(|s| s.level == 2 && s.title == "Attack Damage")
                .unwrap();
            let (x, y) = project(37691);
            let drift = (x - width + left as i32 - marker.x).abs()
                + (y - 112 + top as i32 - marker.y).abs();
            assert!(drift <= 6, "{w}x{h}, error {drift}");
        }
    }

    #[test]
    fn normalized_window_and_hud_positions() {
        for (w, h, right) in [
            (800, 600, 800),
            (1280, 720, 1280),
            (1920, 1080, 1920),
            (2560, 1600, 2560),
            (3840, 2160, 3840),
            (3440, 1440, 3440),
            (3440, 1440, 3000),
            (5120, 1440, 4240),
        ] {
            let data = sample(w, h, right, true, true);
            assert!(classify(&data, w, h), "{w}x{h} right={right}");
        }
    }

    #[test]
    fn atlas_missing_controls_black_and_incomplete_frames_fail_closed() {
        let (w, h) = (1280, 720);
        assert!(!classify(&[], w, h));
        assert!(!classify(&[], usize::MAX, usize::MAX));
        assert!(!classify(&vec![0; w * h * 4], w, h));
        assert!(!classify(&sample(w, h, w, false, true), w, h));
        assert!(!classify(&sample(w, h, w, true, false), w, h));
        let mut covered = sample(w, h, w, true, true);
        covered[..w * 4 * 170].fill(26);
        assert!(!classify(&covered, w, h));
    }
}

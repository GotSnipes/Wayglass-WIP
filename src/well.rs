//! The Well is inspected on a shortcut, never on a timer. On the UI thread we
//! capture the foreground client once. Only local OCR runs on the worker. No
//! image cache, clipboard polling, gameplay input or file access.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use well_match::Hit;

type Lines = Vec<(String, i32, i32, i32, i32)>;
type Outcome = Response<Vec<Hit>>;
static BUSY: AtomicBool = AtomicBool::new(false);
struct Reservation;
impl Drop for Reservation {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

struct Sample {
    bytes: Vec<u8>,
    input: (i32, i32),
    offset: i32,
    top: i32,
}
// Keep the centred interface on ultra-wide displays. Enlarge small type and
// use the brightest channel so blue and green affixes survive greyscale OCR.
fn prepare(frame: Sample) -> (Vec<u8>, usize, usize) {
    let (w, h) = frame.input;
    let zoom = (1840.0 / h as f64).clamp(1., 2.4).min(3000.0 / w as f64);
    let ow = (w as f64 * zoom).round() as usize;
    let oh = (h as f64 * zoom).round() as usize;
    let mut target = vec![255; ow * oh * 4];
    // Interpolate the smallest glyphs before increasing contrast. At 720p,
    // scaling nearest pixels can close the counter of a 6 or split a percent.
    if (2..=640).contains(&h) {
        let interp = |i: usize, src: usize, out: usize| {
            let t = ((i as f64 + 0.5) * src as f64 / out as f64 - 0.5).clamp(0., (src - 1) as f64);
            let a = t as usize;
            (
                a,
                (a + 1).min(src - 1),
                ((t - a as f64) * 256.).round() as u32,
            )
        };
        let mix = |a: u32, b: u32, t: u32| (a * (256 - t) + b * t + 128) >> 8;
        let peak = |x: usize, y: usize| {
            let off = 4 * (y * w as usize + x);
            let p = &frame.bytes[off..off + 3];
            u32::from(p[0].max(p[1]).max(p[2]))
        };
        let columns: Vec<_> = (0..ow).map(|x| interp(x, w as usize, ow)).collect();
        for (y, row) in target.chunks_exact_mut(4 * ow).enumerate() {
            let (a, b, ty) = interp(y, h as usize, oh);
            for (p, &(l, r, tx)) in row.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
                let v = mix(
                    mix(peak(l, a), peak(r, a), tx),
                    mix(peak(l, b), peak(r, b), tx),
                    ty,
                ) as u8;
                p[..3].fill(255 - v.saturating_sub(65).saturating_mul(2));
            }
        }
        return (target, ow, oh);
    }
    for (y, row) in target.chunks_exact_mut(4 * ow).enumerate() {
        let base = (y * h as usize / oh) * 4 * w as usize;
        for (x, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let j = base + 4 * (x * w as usize / ow);
            let s = &frame.bytes[j..j + 3];
            let peak = s[0].max(s[1]).max(s[2]);
            let ink = 255 - peak.saturating_sub(65).saturating_mul(2);
            p[..3].fill(ink);
        }
    }
    (target, ow, oh)
}
fn read_frame(frame: Sample) -> Outcome {
    let mapped = read_lines(frame)?;
    Ok(well_match::match_lines(&mapped))
}
fn read_lines(frame: Sample) -> Response<Lines> {
    let (iw, ih) = frame.input;
    let dx = frame.offset;
    let dy = frame.top;
    let (bytes, w, h) = prepare(frame);
    let lines = ocr::read(&bytes, w, h)?;
    drop(bytes);
    let sx = |x: i32| (x as f64 * iw as f64 / w as f64).round() as i32;
    let sy = |y: i32| (y as f64 * ih as f64 / h as f64).round() as i32;
    let mapped: Lines = lines
        .into_iter()
        .filter(|(_, x, y, a, b)| {
            *x >= 0
                && *y >= 0
                && *a > 0
                && *b > 0
                && x.saturating_add(*a) <= w as i32 + 2
                && y.saturating_add(*b) <= h as i32 + 2
        })
        .map(|(s, x, y, a, b)| {
            (
                s,
                sx(x) + dx,
                sy(y) + dy,
                sx(x + a) - sx(x),
                sy(y + b) - sy(y),
            )
        })
        .collect();
    Ok(mapped)
}

#[derive(Default)]
pub(super) struct Session {
    screen: Option<Box4>,
    game: usize,
    waiting: Option<Receiver<Outcome>>,
    badges: Vec<marks::Badge>,
    started: Option<Instant>,
}
fn held(k: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(k)) < 0 }
}
impl App {
    pub(super) fn scan_well(&mut self) {
        // A repeat shortcut invalidates the old choices immediately. The
        // worker keeps its BUSY reservation until it finishes reading.
        self.well.clear();
        if self.test || !host::game_active() {
            return;
        }
        let game = unsafe { GetForegroundWindow() };
        let Some(rect) = marks::game_rect(game) else {
            return;
        };
        self.hide();
        self.well.game = game as usize;
        self.well.screen = Some(rect);
        self.well.started = Some(Instant::now());
        if BUSY.swap(true, Ordering::AcqRel) {
            self.well
                .notice(self.hwnd, "Finishing the previous scan. Retry Ctrl+Alt+E.");
            return;
        }
        let token = Reservation;
        let frame = treeview::with_client(|bytes, x, y, w, h| {
            if rect != (x, y, w, h) {
                return None;
            }
            let cw = w.min(h * 115 / 100);
            let top = h / 10;
            let ch = h - 2 * top;
            let offset = (w - cw) / 2;
            let step = w as usize * 4;
            let mut crop = Vec::with_capacity((cw * ch * 4) as usize);
            for row in bytes
                .chunks_exact(step)
                .skip(top as usize)
                .take(ch as usize)
            {
                crop.extend_from_slice(&row[(4 * offset) as usize..(4 * (offset + cw)) as usize]);
            }
            Some(Sample {
                bytes: crop,
                input: (cw, ch),
                offset,
                top,
            })
        });
        if !host::game_active() || unsafe { GetForegroundWindow() } != game {
            self.well.clear();
            return;
        }
        let Some(frame) = frame else {
            self.well.notice(
                self.hwnd,
                "Show the Well in windowed mode. Retry Ctrl+Alt+E.",
            );
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.well.waiting = Some(rx);
        let launch = std::thread::Builder::new()
            .name("Well".into())
            .spawn(move || {
                let result = read_frame(frame);
                drop(token);
                let _ = tx.send(result);
            });
        if launch.is_err() {
            self.well.waiting = None;
            self.well
                .notice(self.hwnd, "Local reader unavailable. Use Settings → Abyss.");
        } else {
            self.well.notice(self.hwnd, "Reading the Well…");
        }
    }
}
impl Session {
    pub(super) fn clear(&mut self) {
        *self = Self::default()
    }
    fn notice(&mut self, owner: HWND, msg: &str) {
        let Some((x, y, w, h)) = self.screen else {
            return;
        };
        self.badges.clear();
        let scale = scale(h);
        let width = if msg.chars().count() <= 22 { 235 } else { 450 };
        let Some(c) = draw(width, scale, "WELL OF SOULS", msg, true, None) else {
            return;
        };
        if let Some(b) = marks::Badge::label(owner, x + (w - c.w) / 2, y + h / 14, c, false) {
            self.badges.push(b)
        }
    }
    pub(super) fn tick(&mut self, owner: HWND) {
        let Some(screen) = self.screen else { return };
        let game = unsafe { GetForegroundWindow() };
        if game as usize != self.game
            || !host::game_active()
            || marks::game_rect(game) != Some(screen)
            || self
                .started
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(180))
            || held(VK_ESCAPE)
            || held(VK_LBUTTON)
            || held(VK_RBUTTON)
        {
            self.clear();
            return;
        }
        let Some(rx) = self.waiting.as_ref() else {
            return;
        };
        let answer = match rx.try_recv() {
            Ok(out)
                if self
                    .started
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(12)) =>
            {
                out
            }
            Ok(_) => Err("Reading expired. Retry Ctrl+Alt+E.".into()),
            Err(TryRecvError::Empty)
                if self
                    .started
                    .is_some_and(|s| s.elapsed() < Duration::from_secs(12)) =>
            {
                return
            }
            Err(_) => Err("Reader timed out. Retry or use Settings → Abyss.".into()),
        };
        self.waiting = None;
        self.badges.clear();
        let rows = match answer {
            Ok(hits) => hits,
            Err(note) => {
                self.notice(owner, &note);
                return;
            }
        };
        let (x, y, w, h) = screen;
        for (index, (left, top, width, _)) in places(&rows, w, h) {
            let hit = &rows[index];
            if let Some(c) = draw(
                width,
                scale(h),
                &hit.text,
                &hit.range,
                hit.ambiguous,
                hit.position,
            ) {
                if let Some(b) = marks::Badge::label(owner, x + left, y + top, c, false) {
                    self.badges.push(b)
                }
            }
        }
        if self.badges.is_empty() {
            self.notice(
                owner,
                "No clear roll. Show the options and retry Ctrl+Alt+E.",
            );
        }
    }
}

const HEIGHT: i32 = 62;
fn scale(h: i32) -> f64 {
    (h as f64 / 1080.).clamp(0.92, 2.4)
}
fn overlaps((x, y, w, h): Box4, (a, b, c, d): Box4) -> bool {
    x < a + c && x + w > a && y < b + d && y + h > b
}
fn places(rows: &[Hit], w: i32, h: i32) -> Vec<(usize, Box4)> {
    if w < 640 || h < 450 {
        return vec![];
    }
    let s = scale(h);
    let px = |n: i32| (f64::from(n) * s).round() as i32;
    let mut valid: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            let (x, y, a, b) = r.rect;
            x >= 0
                && y >= 0
                && a > 0
                && b > 0
                && x.saturating_add(a) <= w
                && y.saturating_add(b) <= h
        })
        .collect();
    valid.sort_by_key(|(_, r)| r.rect.1);
    let mut occupied: Vec<_> = valid.iter().map(|(_, r)| r.rect).collect();
    let widest = valid
        .iter()
        .map(|(_, r)| r.rect.0 + r.rect.2)
        .max()
        .unwrap_or(0);
    let left = valid.iter().map(|(_, r)| r.rect.0).min().unwrap_or(w);
    let mut result = Vec::new();
    for (i, r) in valid.into_iter().take(9) {
        let (x, y, a, b) = r.rect;
        let width =
            (80 + r.range.chars().count() as i32 * 8).clamp(if w < 760 { 170 } else { 206 }, 328);
        let (bw, bh) = (px(width), px(HEIGHT));
        let pos = (y + (b - bh) / 2).clamp(4, h - bh - 4);
        let gap = px(13);
        let candidates = [
            widest + gap,
            left - gap - bw,
            x + a + gap,
            x - gap - bw,
            w - 8 - bw,
            8,
        ];
        // Long ranges sometimes fit exactly in the gap between choices.
        // Keep the badge within one height of its own line and try the
        // nearest clear edges before abandoning the choice.
        let mut shifts = vec![0, -bh / 2, bh / 2, -bh, bh];
        for &(_, top, _, height) in &occupied {
            for shift in [top - bh - 3 - pos, top + height + 3 - pos] {
                if shift.abs() <= bh {
                    shifts.push(shift);
                }
            }
        }
        shifts.sort_by_key(|shift| shift.abs());
        shifts.dedup();
        'found: for shift in shifts {
            for xx in candidates {
                let yy = pos + shift;
                if xx < 3 || xx + bw > w - 3 || yy < 3 || yy + bh > h - 3 {
                    continue;
                }
                if occupied
                    .iter()
                    .any(|v| overlaps((xx - 3, yy - 3, bw + 6, bh + 6), *v))
                {
                    continue;
                }
                occupied.push((xx, yy, bw, bh));
                // The first two coordinates are device pixels, width is a logical dimension.
                result.push((i, (xx, yy, width, HEIGHT)));
                break 'found;
            }
        }
    }
    result
}
const KEY: u32 = 0x010101;
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let amount = (256. * t.clamp(0., 1.)) as u32;
    let pair = |c: u32, m: u32| ((a & m) * (256 - c) + (b & m) * c) >> 8 & m;
    pair(amount, 0xff00ff) | pair(amount, 0xff00)
}
// Put metrics in an opaque, recessed plaque. Keep text at native DPI and
// antialias the tiny locator inside the panel, away from the window edges.
fn draw(
    width: i32,
    s: f64,
    title: &str,
    range: &str,
    warning: bool,
    position: Option<f32>,
) -> Option<Canvas> {
    let mut c = Canvas::new(
        (width as f64 * s).round() as i32,
        (HEIGHT as f64 * s).round() as i32,
        s,
    )?;
    c.image("well-inset", (0, 0, width, HEIGHT));
    let pad = (width * 13 / 100).max(21);
    let w = width - 2 * pad;
    let pin = position.filter(|p| !warning && p.is_finite());
    let top = if pin.is_some() { 6 } else { 9 };
    let title_area = (pad, top, w, 18);
    let size = (11..=14)
        .rev()
        .find(|k| c.fits(title, title_area, *k, 1))
        .unwrap_or(11);
    c.text(title, title_area, size, 0xc7bc9e, 1);
    let area = (pad, top + 16, w, 25);
    let ink = if warning { 0xd6b18b } else { 0xe0dfc4 };
    if let Some(px) = (11..=21).rev().find(|px| c.fits(range, area, *px, 5)) {
        c.text(range, area, px, ink, 5);
    } else {
        c.text("See catalogue", area, 12, AMBER, 1);
    }
    if let Some(p) = pin {
        let left = pad + 8;
        let right = width - left;
        c.fill((left, 49, right - left, 1), 0x0a0908);
        c.fill((left, 50, right - left, 1), 0x4c473b);
        let pin_x = left + ((right - left) as f32 * p.clamp(0., 1.)).round() as i32;
        let rect = c.rect((pin_x - 4, 46, 8, 8));
        let mut jewel = Canvas::new(rect.right - rect.left, rect.bottom - rect.top, s)?;
        jewel.raster(|x, y| {
            let (dx, dy) = (x - 4., y - 4.);
            let r = (dx * dx + dy * dy).sqrt();
            let bg = if y < 4. { 0x0a0908 } else { 0x4c473b };
            if r > 3.85 {
                return if (3. ..5.).contains(&y) { bg } else { KEY };
            }
            let shade = ((1.8 - dx * 0.50 - dy * 0.95) / 4.).clamp(0., 1.);
            let center = mix(0x726147, 0xf3dfb0, shade);
            mix(0x100f0c, center, ((3.4 - r) * s as f32).clamp(0., 1.))
        });
        c.blit_keyed(&jewel, rect.left, rect.top, KEY);
    }
    Some(c)
}

#[cfg(test)]
pub(super) fn preview(path: &Path) {
    let mut c = Canvas::new(488, 658, 1.).unwrap();
    c.image("well-catalogue", (0, 0, 488, 658));
    c.text("WELL OF SOULS", (137, 51, 214, 44), 19, 0x2b2113, 5);
    c.text("Heart of the Well", (23, 152, 442, 35), 21, GOLD, 5);
    c.text("Revealed modifiers", (23, 187, 442, 28), 14, DUST, 1);
    c.image("rule", (28, 219, 432, 9));
    for (i, (effect, name, range, pos)) in [
        (
            "17% increased Cooldown\nRecovery Rate",
            "Cooldown recovery",
            "10–18%",
            0.875,
        ),
        (
            "Gain 10% of Damage as\nExtra Chaos Damage",
            "Extra chaos",
            "7–13%",
            0.5,
        ),
        ("Minions Revive 8% faster", "Minion revive", "5–10%", 0.6),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 235 + i as i32 * 96;
        crate::abyss::recess(&c, (23, y, 442, 92), i == 2);
        let n = effect.lines().count() as i32;
        for (j, line) in effect.lines().enumerate() {
            c.text(
                line,
                (26, y + 46 - 12 * n + 24 * j as i32, 224, 24),
                16,
                0xc7c8a7,
                1,
            );
        }
        c.blit_keyed(
            &draw(206, 1., name, range, false, Some(pos)).unwrap(),
            253,
            y + 15,
            KEY,
        );
    }
    c.image("rule", (28, 533, 432, 9));
    c.text("Ctrl + Alt + E", (23, 550, 442, 32), 18, GOLD, 5);
    c.text(
        "The stud marks your roll within its range.",
        (22, 583, 444, 25),
        14,
        FG,
        1,
    );
    c.text(
        "Example   ·   Only the ranges appear in game.",
        (22, 612, 444, 25),
        13,
        DUST,
        1,
    );
    c.save(&path.join("Well.png"));
}
#[cfg(test)]
mod tests {
    use super::*;
    fn rows(x: i32) -> Vec<Hit> {
        (0..3)
            .map(|i| Hit {
                text: "Cooldown".into(),
                range: "10–18%".into(),
                ambiguous: false,
                position: Some(0.875),
                rect: (x, 110 + 90 * i, 290, 27),
            })
            .collect()
    }
    #[test]
    fn rescan_discards_the_pending_answer_before_the_next_capture() {
        let mut app = App::new(true);
        let (tx, rx) = mpsc::channel();
        app.well.waiting = Some(rx);
        app.well.screen = Some((0, 0, 800, 600));
        app.scan_well();
        assert!(tx.send(Ok(rows(200))).is_err());
        assert!(app.well.screen.is_none() && app.well.waiting.is_none());
    }

    #[test]
    fn long_ranges_fit_between_choices_in_a_small_window() {
        let mut hits = rows(175);
        for row in &mut hits {
            row.range = "10–15% / 16–22% / 23–30% +2".into();
            row.ambiguous = true;
        }
        let placed = places(&hits, 640, 450);
        assert_eq!(placed.len(), 3);
        let mut used: Vec<_> = hits.iter().map(|hit| hit.rect).collect();
        for (_, (x, y, width, height)) in placed {
            let w = (width as f64 * scale(450)).round() as i32;
            let h = (height as f64 * scale(450)).round() as i32;
            assert!(x >= 3 && x + w <= 637 && y >= 3 && y + h <= 447);
            assert!(used
                .iter()
                .all(|r| !overlaps((x - 3, y - 3, w + 6, h + 6), *r)));
            used.push((x, y, w, h));
        }
    }
    #[test]
    fn choices_stay_unobstructed_on_either_side() {
        for (w, h) in [
            (640, 450),
            (1280, 720),
            (1920, 1080),
            (3440, 1440),
            (3840, 2160),
        ] {
            for x in [2, w / 2 - 145, w - 295] {
                let hits = rows(x);
                let p = places(&hits, w, h);
                assert_eq!(p.len(), 3);
                let mut used: Vec<_> = hits.iter().map(|r| r.rect).collect();
                for (_, (a, b, c, d)) in p {
                    let width = (c as f64 * scale(h)).round() as i32;
                    let height = (d as f64 * scale(h)).round() as i32;
                    assert!(a >= 0 && b >= 0 && a + width <= w && b + height <= h);
                    let r = (a, b, width, height);
                    assert!(!used.iter().any(|v| overlaps(r, *v)));
                    used.push(r)
                }
            }
        }
    }
    #[test]
    #[ignore = "Synthetic in-memory Well choices through Windows English OCR and range matching"]
    fn private_serif_choice_to_badge() {
        for h in [720, 1080, 1440] {
            let scale = h as f64 / 1080.;
            let w = h * 115 / 100;
            let ch = h * 8 / 10;
            let mut c = Canvas::new(w, ch, scale).unwrap();
            c.fill((0, 0, 1242, 864), 0x0b100c);
            for (s, y) in [
                ("Well of Souls", 70),
                ("Heart of the Well", 160),
                ("17% increased Cooldown Recovery Rate", 300),
                ("Minions Revive 8% faster", 400),
                ("Gain 10% of Damage as Extra Chaos Damage", 500),
                ("Confirm", 600),
            ] {
                c.text(s, (200, y, 842, 45), 22, VIOLET, 1);
            }
            let lines = read_lines(Sample {
                bytes: c.fixture_pixels(),
                input: (w, ch),
                offset: 80,
                top: h / 10,
            })
            .unwrap();
            let matched = well_match::match_lines(&lines);
            assert!(matched.len() >= 2, "at least two choices located at {h}");
            assert_eq!(places(&matched, w + 160, h).len(), matched.len());
        }
    }
    #[test]
    fn matching_only_uses_visible_region() {
        let mut bad = rows(100);
        for a in &mut bad {
            a.rect.1 = -1;
        }
        assert!(places(&bad, 800, 600).is_empty());
        assert!(places(&[], 800, 600).is_empty());
        let (p, w, h) = prepare(Sample {
            input: (2, 1),
            offset: 0,
            top: 0,
            bytes: vec![0, 0, 0, 0, 210, 0, 0, 0],
        });
        assert_eq!(p.len(), w * h * 4);
        assert_eq!(&p[..4], &[255; 4]);
        assert_eq!(&p[p.len() - 4..], &[0, 0, 0, 255]);
    }
    #[test]
    #[ignore = "Private transparent Win32 labels, no screen capture"]
    fn private_well_labels() {
        for s in [0.92, 1., 1.25, 1.5, 2.0] {
            let c = draw(200, s, "Cooldown recovery", "10–18%", false, Some(0.875)).unwrap();
            let b = marks::Badge::label(null_mut(), 30, 40, c, true).unwrap();
            drop(b);
        }
    }
}

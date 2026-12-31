//! On-demand stash counts. Only the upper bands of supplied slot rectangles
//! enter Windows OCR. Missing or ambiguous counts never become one or zero.
use crate::ocr;

type Slot = (i32, i32, i32);
type Line = (String, i32, i32, i32, i32);
const WIDTH: usize = 224;
const HEIGHT: usize = 64;
const PER_SHEET: usize = 16;
const GLYPH: usize = 32;
const MAX_SLOTS: usize = 256;

struct Label {
    width: usize,
    height: usize,
    ink: Vec<u8>,
}

/// Input is a top-down BGRX client area. Slots are (centre x, centre y,
/// square side) in the same pixels. Output order always matches the input.
pub(super) fn read(
    bgrx: &[u8],
    w: usize,
    h: usize,
    slots: &[Slot],
) -> Result<Vec<Option<u32>>, String> {
    if !(1..=16384).contains(&w)
        || !(1..=16384).contains(&h)
        || w * h > 32 * 1024 * 1024
        || bgrx.len() != w * h * 4
        || slots.len() > MAX_SLOTS
    {
        return Err("Invalid stash image or slot count.".into());
    }
    let mut counts = vec![None; slots.len()];
    let mut pending = Vec::with_capacity(slots.len());
    for (i, &slot) in slots.iter().enumerate() {
        if let Some(label) = label(bgrx, w, h, slot) {
            pending.push((i, label));
        }
    }
    // Windows often classifies a narrow digit as a letter when the final
    // sheet holds just one label. Distribute the same guarded pairs evenly.
    for range in batches(pending.len()) {
        let batch = &pending[range];
        let sheet = sheet(batch);
        let lines = ocr::read(&sheet, WIDTH, sheet.len() / (WIDTH * 4))?;
        assign(batch, &lines, &mut counts);
    }
    Ok(counts)
}

fn batches(n: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
    let sheets = n.div_ceil(PER_SHEET);
    (0..sheets).map(move |i| (i * n).div_ceil(sheets)..((i + 1) * n).div_ceil(sheets))
}

fn label(src: &[u8], w: usize, h: usize, (cx, cy, side): Slot) -> Option<Label> {
    // Below this size a missed digit can turn a four-digit stack into three.
    if !(46..=256).contains(&side) {
        return None;
    }
    let x = usize::try_from(cx.checked_sub(side / 2)?).ok()?;
    let y = usize::try_from(cy.checked_sub(side / 2)?).ok()?;
    let s = side as usize;
    if x + s > w || y + s > h {
        return None;
    }
    // The art below the label can be very bright. Use the weakest colour
    // channel and penalise saturation, retaining anti-aliased white strokes.
    let mut ink = Vec::with_capacity(s * (s / 2));
    let mut greys = [0usize; 256];
    let mut neutral = Vec::with_capacity(s * (s / 2));
    for row in y..y + s / 2 {
        let start = (row * w + x) * 4;
        for (column, px) in src[start..start + 4 * s].chunks_exact(4).enumerate() {
            let lo = px[0].min(px[1]).min(px[2]);
            let hi = px[0].max(px[1]).max(px[2]);
            if lo == hi && lo > 120 && lo < 255 && column < s * 3 / 10 {
                greys[lo as usize] += 1;
            }
            ink.push(lo.saturating_sub((hi - lo) / 3));
            neutral.push(lo.saturating_sub((hi - lo).saturating_mul(2)));
        }
    }
    // Native labels repeat the same antialiased greys along the leading
    // digit. In that case isolate the white text before looking for spans.
    // Even faintly tinted highlights can otherwise extend "18" to "182".
    // Avoid this pass on compressed images where tint varies within a digit.
    if greys.iter().any(|&n| n >= 6) && greys.iter().filter(|&&n| n >= 2).count() >= 3 {
        // The two masks differ by <=5 for strokes with RGB spread <=3.
        let stroke: Vec<_> = ink
            .iter()
            .zip(&neutral)
            .map(|(&a, &b)| if a - b <= 5 { a } else { 0 })
            .collect();
        if let Some(label) = locate(&stroke, s) {
            return Some(label);
        }
    }
    // Keep the broader fallback for scaled or compressed labels.
    locate(&ink, s).or_else(|| locate(&neutral, s))
}

// Find bright components near the top boundary. Crop the whole number,
// including space between digits, never just the brightest single component.
fn locate(ink: &[u8], s: usize) -> Option<Label> {
    // Small white strokes may not contain any fully illuminated pixels.
    let (edge, peak, stray) = if s < 65 {
        (147, 207, 200)
    } else {
        (151, 240, 215)
    };
    let mut active: Vec<_> = ink.iter().map(|&v| v >= edge).collect();
    let mut stack = Vec::new();
    let mut letters = Vec::new();
    for i in 0..ink.len() {
        if !std::mem::take(&mut active[i]) {
            continue;
        }
        let (mut l, mut t, mut r, mut b) = (s, s, 0, 0);
        let mut count = 0;
        let mut bright = 0;
        stack.push(i);
        while let Some(p) = stack.pop() {
            let (x, y) = (p % s, p / s);
            (l, t, r, b) = (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1));
            count += 1;
            bright = bright.max(ink[p]);
            for yy in y.saturating_sub(1)..=(y + 1).min(s / 2 - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(s - 1) {
                    let n = yy * s + xx;
                    if std::mem::take(&mut active[n]) {
                        stack.push(n);
                    }
                }
            }
        }
        let height = b - t;
        if t * 100 > s * 21 || height < (s * 13 / 100).max(7) || count < height || bright < peak {
            continue;
        }
        if height * 100 > s * 30 || b == s / 2 || l == 0 || r == s || t == 0 {
            return None;
        }
        letters.push((l, t, r, b));
    }
    letters.sort_unstable();
    let &(mut l, mut t, mut r, mut b) = letters.first()?;
    for &(x, y, right, bottom) in &letters[1..] {
        // Bright edges on the far side of an item can be as tall as a digit.
        // Only ignore them after a full character gap. Neighbouring strokes
        // and a second baseline within the count still invalidate the label.
        if x.saturating_sub(r) > s / 6 {
            break;
        }
        if y.abs_diff(t) > s / 16 + 1 || bottom.abs_diff(b) > s / 16 + 1 {
            return None;
        }
        (l, t, r, b) = (l.min(x), t.min(y), r.max(right), b.max(bottom));
    }
    let (width, height) = (r - l, b - t);
    if l * 100 > s * 24 || width * 5 < height || width * 2 > height * 7 {
        return None;
    }
    // Cover the same inclusive gap used to group adjacent digits above.
    // A low-contrast digit can miss the peak threshold by a single level.
    for x in (0..l).chain(r..(r + s / 6 + 1).min(s)) {
        if (t..b).filter(|&y| ink[y * s + x] >= stray).count() > height / 4 {
            return None;
        }
    }
    // A faint neighbour can lack a single bright column yet span nearly
    // every scanline of the digit. Reject the truncated count as ambiguous.
    for band in [0..l, r..(r + s / 6 + 1).min(s)] {
        if (t..b)
            .filter(|&y| band.clone().any(|x| ink[y * s + x] >= edge))
            .count()
            * 10
            >= height * 9
        {
            return None;
        }
    }
    let mut digits = Vec::with_capacity(width * height);
    for y in t..b {
        digits.extend_from_slice(&ink[y * s + l..y * s + r]);
    }
    Some(Label {
        width,
        height,
        ink: digits,
    })
}

fn sheet(pending: &[(usize, Label)]) -> Vec<u8> {
    // Keep a single vertical column. Windows can otherwise merge unrelated
    // numbers into a single OCR line with no per-number bounds.
    // Keep a portrait canvas even on a page with just one stack. Windows
    // OCR can mistake an isolated narrow digit for a letter in landscape.
    let mut data = vec![255; pending.len().max(2) * 2 * WIDTH * HEIGHT * 4];
    for ((_, label), pair) in pending
        .iter()
        .zip(data.chunks_exact_mut(2 * WIDTH * HEIGHT * 4))
    {
        for (row, cut) in pair
            .chunks_exact_mut(WIDTH * HEIGHT * 4)
            .zip(if label.height < 12 {
                [62u8, 96]
            } else if label.width > label.height {
                [95u8, 118]
            } else {
                [118u8, 138]
            })
        {
            render(row, label, cut);
        }
    }
    data
}

fn render(row: &mut [u8], label: &Label, cut: u8) {
    let mut put = |x: usize, y: usize, level: u8| {
        let i = 4 * (y * WIDTH + x);
        row[i..i + 3].fill(level);
    };
    let width = (label.width * GLYPH + label.height / 2) / label.height;
    let left = (WIDTH - width) / 2;
    let top = (HEIGHT - GLYPH) / 2;
    let axis = |i: usize, n: usize, target: usize| {
        let f = ((i as f32 + 0.5) * n as f32 / target as f32 - 0.5).clamp(0., (n - 1) as f32);
        let a = f as usize;
        (a, (a + 1).min(n - 1), f - a as f32)
    };
    let at = |x, y| label.ink[y * label.width + x] as f32;
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    for y in 0..GLYPH {
        let (a, b, fy) = axis(y, label.height, GLYPH);
        for x in 0..width {
            let (l, r, fx) = axis(x, label.width, width);
            let v = mix(mix(at(l, a), at(r, a), fx), mix(at(l, b), at(r, b), fx), fy);
            let black = (v as u8).saturating_sub(cut).saturating_mul(3);
            put(left + x, top + y, 255 - black);
        }
    }
    // Numeric guards help Windows interpret isolated glyphs as numbers
    // rather than letters. Both must be read back in full.
    for x in [left - 49, left - 25, left + width + 5, left + width + 29] {
        for y in 0..GLYPH {
            let from = if y < 4 { 0 } else { 16 - (y - 4) / 2 };
            let end = if y < 4 { 20 } else { from + 4 };
            for dx in from..end {
                put(x + dx, top + y, 0)
            }
        }
    }
}

fn assign(pending: &[(usize, Label)], lines: &[Line], counts: &mut [Option<u32>]) {
    for (i, (idx, label)) in pending.iter().enumerate() {
        let take = |j: usize| {
            let y = (j * HEIGHT) as i32;
            let mut matches = lines
                .iter()
                .filter(|(_, _, t, _, h)| *t < y + HEIGHT as i32 && t.saturating_add(*h) > y);
            let (text, x, t, w, h) = matches.next()?;
            if matches.next().is_some()
                || *t < y
                || t.saturating_add(*h) > y + HEIGHT as i32
                || !(20..=56).contains(h)
                || *x < 0
                || x.saturating_add(*w) > WIDTH as i32
            {
                return None;
            }
            // The OCR engine may deskew the whole column and shift each
            // line horizontally. Its span, not left offset, checks completeness.
            let expected = (label.width * GLYPH / label.height + 98) as i32;
            if w.abs_diff(expected) > 14 {
                return None;
            }
            let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            let digits = text.strip_prefix("77")?.strip_suffix("77")?;
            if !(1..=6).contains(&digits.len())
                || digits.starts_with('0')
                || !digits.bytes().all(|c| c.is_ascii_digit())
            {
                return None;
            }
            // Missing or extra digits should not fit the measured ink span.
            let n = digits.len();
            let units = label.width * 100 / label.height;
            // A third glyph lost by OCR can otherwise fit a generous two-digit box.
            if units < 20 + (n - 1) * 40 || units > n * 84 {
                return None;
            }
            // Small anti-aliased 5s sometimes read as 3s twice. The same
            // happens to damaged 6s as 5s. Reject a conflicting left stem.
            if matches!(digits, "3" | "5") {
                let band = if digits == "3" { 2..4 } else { 5..7 };
                let mut weight = [0usize; 2];
                for y in label.height * band.start / 10..label.height * band.end / 10 {
                    for x in 0..label.width {
                        let v = label.ink[y * label.width + x].saturating_sub(90);
                        weight[usize::from(2 * x >= label.width)] += v as usize;
                    }
                }
                if weight[0] * 3 > weight[1] * 2 {
                    return None;
                }
            }
            digits.parse::<u32>().ok()
        };
        let v = take(2 * i);
        if v.is_some() && v == take(2 * i + 1) {
            counts[*idx] = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_neighbouring_digits_must_not_shorten_a_stack() {
        // A digit just below the peak threshold can be dropped between
        // strong digits, leaving only the first one in the crop.
        let s = 76;
        for (first, second) in [(245, 239), (239, 245), (245, 215)] {
            let mut ink = vec![0u8; s * s / 2];
            for y in 9..23 {
                for x in 5..9 {
                    ink[y * s + x] = first;
                    ink[y * s + x + 14] = second;
                }
            }
            assert!(locate(&ink, s).is_none());
        }
    }
    #[test]
    fn sheet_boundaries_keep_every_label_without_a_singleton_tail() {
        for n in 0..=MAX_SLOTS {
            let groups: Vec<_> = batches(n).collect();
            assert_eq!(groups.len(), n.div_ceil(PER_SHEET));
            assert!(groups
                .iter()
                .all(|r| r.len() <= PER_SHEET && (n == 1 || r.len() > 1)));
            assert!(groups.into_iter().flatten().eq(0..n));
        }
        assert_eq!(batches(17).collect::<Vec<_>>(), [0..9, 9..17]);
    }

    #[test]
    fn coloured_glints_do_not_hide_a_stack_but_white_ambiguity_still_rejects() {
        let side = 57;
        let make = |glyph: bool, tint: [u8; 3]| {
            let mut data = vec![0; side * side * 4];
            for y in 0..side {
                for x in 0..side {
                    let i = 4 * (y * side + x);
                    if glyph && (9..12).contains(&x) && (6..15).contains(&y) {
                        data[i..i + 3].fill(235);
                    }
                    if (19..26).contains(&x) && (11..19).contains(&y) {
                        data[i..i + 3].copy_from_slice(&tint);
                    }
                }
            }
            label(&data, side, side, (28, 28, 57))
        };
        let glint = [222, 238, 255];
        assert!(make(false, glint).is_none());
        let v = make(true, glint).unwrap();
        assert_eq!((v.width, v.height), (3, 9));
        assert!(make(true, [230; 3]).is_none());
    }

    #[test]
    fn native_text_stays_separate_from_pale_item_highlights() {
        let s = 57;
        let mut frame = vec![0; 4 * s * s];
        for y in 7..17 {
            for x in 8..26 {
                let px = 4 * (y * s + x);
                let colour = match x {
                    8 | 14 => [165; 3],
                    9..=10 | 15..=18 => [253; 3],
                    11 | 19 => [223; 3],
                    22..=25 => [220, 228, 234],
                    _ => continue,
                };
                frame[px..px + 3].copy_from_slice(&colour);
            }
        }
        let sample = label(&frame, s, s, (28, 28, 57)).unwrap();
        assert_eq!((sample.width, sample.height), (12, 10));
        // Without a repeated neutral palette a tinted digit may be genuine.
        for px in frame.chunks_exact_mut(4) {
            if px[0] == px[1] && px[0] > 0 {
                px[1] -= 1;
            }
        }
        assert_eq!(label(&frame, s, s, (28, 28, 57)).unwrap().width, 18);
    }

    #[test]
    fn invalid_frame_and_offscreen_slots_never_read_ocr() {
        assert!(read(&[], usize::MAX, 1, &[]).is_err());
        assert!(read(&[0; 3], 1, 1, &[(0, 0, 20)]).is_err());
        assert!(read(&[0; 4], 1, 1, &[(1, 1, 32); 257]).is_err());
        let frame = vec![0; 128 * 64 * 4];
        assert_eq!(
            read(
                &frame,
                128,
                64,
                &[
                    (i32::MIN, i32::MAX, 48),
                    (64, 32, -1),
                    (20, 32, 64),
                    (64, 32, 64)
                ]
            )
            .unwrap(),
            vec![None; 4]
        );
    }

    #[test]
    fn two_matching_guarded_reads_are_required() {
        let entries = [(
            1,
            Label {
                width: 12,
                height: 10,
                ink: vec![200; 120],
            },
        )];
        let run = |a: &str, b: &str| {
            let mut values = [None, None];
            assign(
                &entries,
                &[
                    (a.to_owned(), 44, 15, 136, 31),
                    (b.to_owned(), 44, 79, 136, 31),
                ],
                &mut values,
            );
            values
        };
        assert_eq!(run("771277", "77 12 77"), [None, Some(12)]);
        assert_eq!(run("771277", "771377"), [None, None]);
        for invalid in [
            "712",
            "77I277",
            "77.1277",
            "77-1277",
            "770277",
            "77177",
            "7712345677",
        ] {
            assert_eq!(run(invalid, invalid), [None, None], "{invalid}");
        }
        let mut values = [None, None];
        let mut lines = vec![
            ("771277".into(), 44, 15, 136, 31),
            ("771277".into(), 44, 79, 136, 31),
        ];
        lines.push(lines[0].clone());
        assign(&entries, &lines, &mut values);
        assert_eq!(values, [None, None]);
        lines.pop();
        lines[1].3 = 86;
        assign(&entries, &lines, &mut values);
        assert_eq!(values, [None, None]);
    }

    #[test]
    fn count_band_ignores_bright_colours_and_item_art() {
        let mut frame = vec![0; 64 * 64 * 4];
        for y in 0..64 {
            for x in 0..64 {
                let i = 4 * (y * 64 + x);
                let v = if y > 32 {
                    [255, 255, 255]
                } else if x < 20 {
                    [50, 200, 255]
                } else {
                    [240, 110, 45]
                };
                frame[i..i + 3].copy_from_slice(&v);
            }
        }
        assert!(label(&frame, 64, 64, (32, 32, 64)).is_none());
        for y in 4..20 {
            for x in 5..10 {
                let i = 4 * (y * 64 + x);
                frame[i..i + 3].fill(235);
            }
        }
        let sample = label(&frame, 64, 64, (32, 32, 64)).unwrap();
        assert_eq!((sample.width, sample.height), (5, 16));
        let data = sheet(&[(0, sample)]);
        assert_eq!(data.len(), WIDTH * HEIGHT * 16);
        assert!(data[WIDTH * HEIGHT * 8..].iter().all(|&px| px == 255));
        assert_eq!(data[4 * (WIDTH * 25 + WIDTH / 2)], 0);
    }

    #[test]
    #[ignore = "Synthetic offscreen labels and installed Windows English OCR"]
    fn private_stash_stack_counts() {
        use crate::paint::Canvas;
        let mut c = Canvas::new(320, 80, 1.).unwrap();
        c.fill((0, 0, 320, 80), 0x110b04);
        for (i, n) in [(0, "24"), (2, "128"), (3, "8")] {
            c.text(n, (i * 80 + 4, 1, 72, 27), 22, 0xffffff, 4);
        }
        let results = read(
            &c.fixture_pixels(),
            320,
            80,
            &[(40, 40, 80), (120, 40, 80), (200, 40, 80), (280, 40, 80)],
        )
        .unwrap();
        assert_eq!(results, [Some(24), None, Some(128), Some(8)]);
        // A thin diagonal in Palatino's 7 may split into two components.
        // Never read only a prefix of the three-digit label.
        c.fill((160, 0, 80, 80), 0x110b04);
        c.text("137", (164, 1, 72, 27), 22, 0xffffff, 4);
        let check = read(&c.fixture_pixels(), 320, 80, &[(200, 40, 80)]).unwrap();
        assert!(matches!(check[0], None | Some(137)));
    }
}

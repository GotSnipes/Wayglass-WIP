//! Fallback for unrecognised stack counts. A possible label is a request for
//! manual review only, never evidence of a particular count or a priced item.

pub(super) fn possible(src: &[u8], w: usize, h: usize, (cx, cy, side): (i32, i32, i32)) -> bool {
    if !(1..=16384).contains(&w)
        || !(1..=16384).contains(&h)
        || w * h > 32 * 1024 * 1024
        || src.len() != w * h * 4
        || !(20..=256).contains(&side)
        || cx < side / 2
        || cy < side / 2
    {
        return false;
    }
    let s = side as usize;
    let x = cx as usize - s / 2;
    let y = cy as usize - s / 2;
    if x + s > w || y + s > h {
        return false;
    }
    // Focus on the first digit. Ignore most of the rim and the brighter art
    // lower down. Count lit scanlines rather than pixels so that a thin "1"
    // survives while isolated highlights and horizontal borders do not.
    let mut lit_rows = 0;
    let mut peak = 0;
    for row in y + s * 5 / 100..y + s * 38 / 100 {
        let start = (row * w + x + s * 9 / 100) * 4;
        let end = (row * w + x + s * 40 / 100) * 4;
        let mut dark = false;
        let mut light = 0;
        for px in src[start..end].chunks_exact(4) {
            let low = px[0].min(px[1]).min(px[2]);
            let high = px[0].max(px[1]).max(px[2]);
            dark |= high < 105;
            if high - low <= 55 {
                light = light.max(low);
            }
        }
        if dark && light >= 130 {
            lit_rows += 1;
            peak = peak.max(light);
        }
    }
    peak >= 160 && lit_rows >= (s / 12).max(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_thin_white_strokes_but_not_trim_or_coloured_art() {
        let mut image = vec![0; 80 * 80 * 4];
        let check = |img: &[u8]| possible(img, 80, 80, (40, 40, 76));
        for x in 2..78 {
            image[(80 * 8 + x) * 4..(80 * 8 + x + 1) * 4].fill(255);
        }
        for y in 9..23 {
            let p = (80 * y + 14) * 4;
            image[p..p + 4].copy_from_slice(&[255, 170, 135, 0]);
        }
        assert!(!check(&image));
        for y in 10..22 {
            let p = (80 * y + 14) * 4;
            image[p..p + 4].copy_from_slice(&[190, 180, 185, 0]);
        }
        assert!(check(&image));
        image.fill(255);
        assert!(!check(&image));
    }

    #[test]
    fn fails_closed_on_invalid_or_clipped_slots() {
        let pixels = vec![0; 80 * 80 * 4];
        for slot in [
            (40, 40, 0),
            (i32::MIN, 40, 76),
            (40, i32::MAX, 76),
            (40, 42, 80),
        ] {
            assert!(!possible(&pixels, 80, 80, slot));
        }
        assert!(!possible(&pixels[..400], 80, 80, (40, 40, 76)));
        assert!(!possible(&pixels, usize::MAX, 80, (40, 40, 76)));
    }
}

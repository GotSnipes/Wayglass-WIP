//! On-demand registration against one selected set of 850-unit slot centres.
//! No capture, OCR or saved positions. Failure leaves placement to the caller.
const H: usize = 850;
#[derive(Clone, Copy, Default)]
struct Edge {
    v: u8,
    h: u8,
}

// A foil rim produces a coherent gradient along the side of the slot.
// Sum signed samples first so unrelated texture tends to cancel.
fn edges(frame: &[u8], w: usize, h: usize, stride: usize) -> Vec<Edge> {
    let mut gray = vec![0i16; stride * H];
    for y in 0..H {
        let row = (y * h / H) * w;
        for x in 0..stride {
            let i = 4 * (row + x * h / H);
            gray[y * stride + x] =
                (frame[i] as i16 + 2 * frame[i + 1] as i16 + frame[i + 2] as i16) / 4;
        }
    }
    let mut raw = vec![Edge::default(); gray.len()];
    for y in 12..H - 12 {
        for x in 12..stride - 12 {
            let i = y * stride + x;
            let line = |a: usize, b: usize| {
                let band = |j: usize| {
                    let f = |p: usize| gray[p + a] - gray[p - a];
                    (f(j - b) + f(j) + f(j + b)) / 3
                };
                let (g, h, j) = (band(i - 11 * b), band(i), band(i + 11 * b));
                let lo = g.min(h).min(j);
                let hi = g.max(h).max(j);
                lo.max(-hi).clamp(0, 48) as u8
            };
            raw[i] = Edge {
                v: line(1, stride),
                h: line(stride, 1),
            };
        }
    }
    let mut out = vec![Edge::default(); gray.len()];
    for i in 2 * stride..gray.len() - 2 * stride {
        for k in 0..5 {
            out[i].v = out[i].v.max(raw[i - 2 + k].v);
            out[i].h = out[i].h.max(raw[i - 2 * stride + k * stride].h);
        }
    }
    out
}

fn offsets(centers: &[(i32, i32)], side: usize, stride: usize, radius: i32) -> Vec<[usize; 4]> {
    let px = |v: i32| (v as usize * side + 425) / H;
    centers
        .iter()
        .map(|&(x, y)| {
            let i = px(y) * stride + px(x);
            let d = px(radius);
            [i - d, i + d, i - d * stride, i + d * stride]
        })
        .collect()
}
fn score(e: &[Edge], base: usize, slots: &[[usize; 4]]) -> usize {
    let mut total = 0;
    for &[l, r, t, b] in slots {
        let (a, b, c, d) = (
            e[base + l].v as usize,
            e[base + r].v as usize,
            e[base + t].h as usize,
            e[base + b].h as usize,
        );
        // Require support from both axes, including the weaker sides.
        total += a + b + c + d + 2 * (a.min(b) + c.min(d));
    }
    total / slots.len()
}

pub(super) fn find(
    bgrx: &[u8],
    w: usize,
    h: usize,
    centers: &[(i32, i32)],
) -> Option<(i32, i32, i32)> {
    find_with_radius(bgrx, w, h, centers, 37)
}

/// Slot rim in 850-unit page coordinates. Essences has compressed banks
/// with a 34-unit radius. Keep the wider OCR margin independent of this.
pub(super) fn find_with_radius(
    bgrx: &[u8],
    w: usize,
    h: usize,
    centers: &[(i32, i32)],
    radius: i32,
) -> Option<(i32, i32, i32)> {
    // Centres have 40 units of margin, including rounding to client pixels.
    if !matches!(radius, 34 | 37)
        || !(400..=4320).contains(&h)
        || !(400..=10240).contains(&w)
        || bgrx.len() != w * h * 4
        || !(6..=256).contains(&centers.len())
    {
        return None;
    }
    // Include the left edge of a centred 16:9 viewport on very wide clients.
    let max_left = 510 + (w * H / h).min(3024).saturating_sub(1511) / 2;
    let stride = (w * H / h).min(max_left + H);
    let mut points = centers.to_vec();
    points.retain(|&(x, y)| (40..=810).contains(&x) && (40..=810).contains(&y));
    points.sort_unstable();
    points.dedup();
    if points.len() < 6 || stride < 340 {
        return None;
    }
    let edges = edges(bgrx, w, h, stride);
    let sample: Vec<_> = (0..points.len().min(12))
        .map(|i| points[i * (points.len() - 1) / (points.len().min(12) - 1)])
        .collect();
    let mut best = (0, 0, 0, 0);
    for s in (340..=stride.min(850)).step_by(6) {
        let probe = offsets(&sample, s, stride, radius);
        let slots = offsets(&points, s, stride, radius);
        for y in (0..=H - s).step_by(4) {
            for x in (0..=(stride - s).min(max_left)).step_by(4) {
                let p = y * stride + x;
                if score(&edges, p, &probe) < 52 {
                    continue;
                }
                let q = score(&edges, p, &slots);
                if q > best.0 {
                    best = (q, x, y, s)
                }
            }
        }
    }
    let (_, x, y, s) = best;
    for side in s.saturating_sub(7).max(340)..=(s + 7).min(stride).min(H) {
        let slots = offsets(&points, side, stride, radius);
        for top in y.saturating_sub(6)..=(y + 6).min(H - side) {
            for left in x.saturating_sub(6)..=(x + 6).min(stride - side) {
                let q = score(&edges, top * stride + left, &slots);
                if q > best.0 {
                    best = (q, left, top, side)
                }
            }
        }
    }
    let (quality, left, top, side) = best;
    if side == 0 {
        return None;
    }
    let offsets = offsets(&points, side, stride, radius);
    let margin = side * 13 / H;
    let mut noise = 0;
    let mut good = 0;
    // Older Rune and Essence pages share most of the grid but use
    // different item identities. Check the newly occupied positions too.
    let (mut markers, mut seen) = (0, 0);
    for (&[l, r, t, b], &point) in offsets.iter().zip(&points) {
        let marker = matches!(point, (286 | 565 | 647, 499) | (390 | 462, 548));
        if marker {
            markers += 1;
        }
        let p = top * stride + left;
        let a = edges[p + l].v as i32
            + edges[p + r].v as i32
            + edges[p + t].h as i32
            + edges[p + b].h as i32;
        let bg = edges[p + l + margin].v as i32
            + edges[p + r - margin].v as i32
            + edges[p + t + margin * stride].h as i32
            + edges[p + b - margin * stride].h as i32;
        noise += bg;
        if a > bg + 15
            && edges[p + l].v.min(edges[p + r].v) > 5
            && edges[p + t].h.min(edges[p + b].h) > 5
        {
            good += 1;
            if marker {
                seen += 1;
            }
        }
    }
    let quality = quality.saturating_sub(noise as usize / points.len());
    let px = |a: usize| ((a * h + 425) / H) as i32;
    // Other tabs can line up with whole rows. Demand complete rims at
    // four fifths of the unique locations as well as high total contrast.
    (seen * 2 >= markers && quality >= 155 && good * 5 >= points.len() * 4).then(|| {
        (
            px(left).min(w as i32 - px(side)),
            px(top).min(h as i32 - px(side)),
            px(side),
        )
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    const MODEL: &[(i32, i32)] = &[
        (425, 75),
        (250, 200),
        (425, 200),
        (600, 200),
        (320, 350),
        (530, 350),
        (110, 580),
        (320, 580),
        (530, 580),
        (740, 580),
        (425, 745),
    ];
    #[test]
    fn rejects_malformed_or_uninformative_inputs() {
        assert_eq!(find(&[], usize::MAX, H, MODEL), None);
        let blank = vec![0; H * H * 4];
        assert_eq!(find(&blank[1..], H, H, MODEL), None);
        assert_eq!(find(&blank, H, H, &[(50, 50); 12]), None);
        assert_eq!(find(&blank, H, H, MODEL), None);
        assert_eq!(find_with_radius(&blank, H, H, MODEL, i32::MAX), None);
        assert_eq!(find_with_radius(&blank, H, H, MODEL, -1), None);
    }
    #[test]
    fn compact_essence_banks_register_at_their_measured_radius() {
        let mut points = Vec::new();
        for row in 0..10 {
            let y = 62 + 81 * row;
            points.extend([75, 147, 219, 296].map(|x| (x, y)));
            if row < 9 {
                points.extend([556, 628, 700, 776].map(|x| (x, y)));
            }
            if row >= 6 {
                points.extend([390, 462].map(|x| (x, y)));
            }
        }
        assert_eq!(points.len(), 84);
        let mut frame = vec![10u8; H * H * 4];
        for &(cx, cy) in &points {
            for y in cy - 34..=cy + 34 {
                for x in cx - 34..=cx + 34 {
                    if i32::abs(x - cx).max(i32::abs(y - cy)) >= 33 {
                        let p = 4 * (y as usize * H + x as usize);
                        frame[p..p + 3].fill(175);
                    }
                }
            }
        }
        let (x, y, d) = find_with_radius(&frame, H, H, &points, 34).unwrap();
        assert!(x <= 4 && y <= 4 && d >= 844, "{x} {y} {d}");
        // Previously the otherwise similar grid had no sockets in this pair.
        for y in 513..=583 {
            frame[4 * (y * H + 355)..4 * (y * H + 498)].fill(10);
        }
        assert!(find_with_radius(&frame, H, H, &points, 34).is_none());
    }
    #[test]
    fn scaled_client_coordinates_and_wrong_page() {
        for (w, h, left, top, side) in [
            (1024, 768, 20, 198, 380),
            (1920, 1080, 24, 187, 640),
            (3840, 1080, 960, 240, 620),
        ] {
            let mut buf = vec![12u8; w * h * 4];
            for &(x, y) in MODEL {
                let cx = left + x * side / 850;
                let cy = top + y * side / 850;
                let r = 37 * side / 850;
                for j in cy - r..=cy + r {
                    for i in cx - r..=cx + r {
                        if (i - cx).abs().max((j - cy).abs()) >= r - 1 {
                            let p = 4 * (j as usize * w + i as usize);
                            buf[p..p + 3].fill(155);
                        }
                    }
                }
            }
            let (a, b, s) = find(&buf, w, h, MODEL).unwrap();
            assert!(
                (a - left).abs() <= 6 && (b - top).abs() <= 6 && (s - side).abs() <= 8,
                "{a} {b} {s}"
            );
            let other: Vec<_> = MODEL.iter().map(|&(x, y)| (y, x)).collect();
            assert_eq!(find(&buf, w, h, &other), None);
        }
    }
}

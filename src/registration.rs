//! Version-specific passive node positions. The tree pans and zooms,
//! preserving its orientation and using the same scale on both axes.
#[derive(Clone, Debug)]
pub struct View {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    features: Vec<Point>,
    linked: Vec<Point>,
}

#[derive(Clone, Debug)]
pub struct Mapping {
    tree: &'static str,
    ascendancy: bool,
    scale: f64,
    tx: f64,
    ty: f64,
    rect: (i32, i32, i32, i32),
}

const STRIDE: usize = 11;
fn version(tree: &str) -> Option<(&'static str, &'static [u8])> {
    match tree {
        "1_0" => Some(("1_0", include_bytes!("../data/passives/positions-1_0.bin"))),
        "0_5" => Some(("0_5", include_bytes!("../data/passives/positions-0_5.bin"))),
        _ => None,
    }
}
fn get(tree: &str, id: u32) -> Option<(f64, f64, u8)> {
    let (_, table) = version(tree)?;
    let (mut lo, mut hi) = (0, table.len() / STRIDE);
    while lo < hi {
        let mid = (lo + hi) / 2;
        let bytes = &table[mid * STRIDE..][..STRIDE];
        let key = u16::from_le_bytes([bytes[0], bytes[1]]) as u32;
        if key < id {
            lo = mid + 1;
        } else if key > id {
            hi = mid;
        } else {
            let coord = |n| i32::from_le_bytes(bytes[n..n + 4].try_into().unwrap()) as f64 / 64.0;
            return Some((coord(2), coord(6), bytes[10]));
        }
    }
    None
}

pub(crate) fn main_tree(tree: &str, id: u32) -> bool {
    get(tree, id).is_some_and(|(_, _, flags)| flags & 12 == 0)
}
pub fn position(tree: &str, id: u32) -> Option<(f64, f64)> {
    let (x, y, flags) = get(tree, id)?;
    (flags & 4 == 0).then_some((x, y))
}

impl Mapping {
    // A small passive's active centre is narrower than a notable. A tight
    // screen-space cap keeps the nearest-node search local at high zoom.
    pub(crate) fn pick_radius(&self) -> i32 {
        let unit = self.rect.3 as f64 / 1080.;
        (self.scale * 78.)
            .clamp(5. * unit, 17. * unit)
            .max(4.)
            .round() as i32
    }
    pub(crate) fn notable_radius(&self) -> Option<i32> {
        let unit = self.rect.3 as f64 / 1080.;
        (!self.ascendancy).then(|| {
            (self.scale * 135.)
                .clamp(8. * unit, 29. * unit)
                .max(6.)
                .round() as i32
        })
    }
    pub fn point(&self, id: u32) -> Option<(i32, i32)> {
        let (x, y, flags) = get(self.tree, id)?;
        // Ascendancy art can be relocated independently of the main tree.
        if flags & 4 != 0 || (flags & 8 != 0) != self.ascendancy {
            return None;
        }
        let px = (x * self.scale + self.tx).round() as i32;
        let py = (y * self.scale + self.ty).round() as i32;
        let (l, t, w, h) = self.rect;
        (px >= l && py >= t && px < l + w && py < t + h).then_some((px, py))
    }
}

impl View {
    #[cfg(test)]
    pub(crate) fn manual_only((left, top, width, height): (i32, i32, i32, i32)) -> Self {
        Self {
            left,
            top,
            width,
            height,
            features: Vec::new(),
            linked: Vec::new(),
        }
    }
    pub(crate) fn extract(data: &[u8], left: i32, top: i32, width: i32, height: i32) -> Self {
        let (features, linked) = centers(data, width as usize, height as usize);
        Self {
            left,
            top,
            width,
            height,
            features,
            linked,
        }
    }
    pub fn auto(&self, tree: &str, allocated: &[u32]) -> Option<Mapping> {
        let (tree, _) = version(tree)?;
        if allocated.len() > 300 {
            return None;
        }
        let mut world = Vec::new();
        for &id in allocated {
            if let Some((x, y, flags)) = get(tree, id) {
                if flags & 12 == 0 {
                    let p = Point(x, y);
                    if world.iter().all(|&q| p.delta(q).length2() > 1.0) {
                        world.push(p);
                    }
                }
            }
        }
        let unit = self.height as f64 / 1080.0;
        let fit = estimate(
            &world,
            [&self.features, &self.linked],
            self.width as f64 / unit,
        );
        if fit.is_none() {
            crate::listings::log_diag(&format!(
                "tree auto: no match tree={tree} world={} features={} linked={} w={} h={}",
                world.len(),
                self.features.len(),
                self.linked.len(),
                self.width,
                self.height
            ));
        }
        let fit = fit?;
        Some(Mapping {
            tree,
            ascendancy: false,
            scale: fit.scale * unit,
            tx: fit.x * unit + self.left as f64,
            ty: fit.y * unit + self.top as f64,
            rect: (self.left, self.top, self.width, self.height),
        })
    }
    #[cfg(test)]
    pub fn manual(
        &self,
        tree: &str,
        a: (u32, i32, i32),
        b: (u32, i32, i32),
    ) -> Result<Mapping, String> {
        let (version, _) = version(tree).ok_or("Unsupported passive tree version.")?;
        let anchor = |(id, x, y): (u32, i32, i32)| -> Result<(f64, f64, f64, f64), String> {
            if x < self.left
                || y < self.top
                || x >= self.left + self.width
                || y >= self.top + self.height
            {
                return Err("Select two nodes inside the current game window.".into());
            }
            let (u, v) =
                position(tree, id).ok_or("Node position unavailable in this tree version.")?;
            Ok((u, v, x as f64, y as f64))
        };
        let (u, v, x, y) = anchor(a)?;
        let (p, q, i, j) = anchor(b)?;
        let layer = |id| get(tree, id).is_some_and(|(_, _, f)| f & 8 != 0);
        if layer(a.0) != layer(b.0) {
            return Err("Choose two main-tree nodes or two Ascendancy nodes together.".into());
        }
        let (du, dv, dx, dy) = (p - u, q - v, i - x, j - y);
        let baseline = dx.hypot(dy);
        if du.hypot(dv) < 1.0 || baseline < (self.height as f64 * 0.13).max(72.0) {
            return Err("Choose two clearly separated passive nodes.".into());
        }
        let scale = (du * dx + dv * dy) / (du * du + dv * dv);
        let error = (dx - scale * du).hypot(dy - scale * dv);
        let unit = self.height as f64 / 1080.0;
        if !(0.006..=0.65).contains(&(scale / unit)) || error > (unit * 12.0).max(7.0) {
            return Err(
                "Those nodes do not line up. Check the names, order and tree version.".into(),
            );
        }
        let tx = ((x + i) - scale * (u + p)) / 2.0;
        let ty = ((y + j) - scale * (v + q)) / 2.0;
        Ok(Mapping {
            tree: version,
            ascendancy: layer(a.0),
            scale,
            tx,
            ty,
            rect: (self.left, self.top, self.width, self.height),
        })
    }
}
// Coordinates in this stage are normalized to a 1080-high client. Only
// center locations survive the capture. Never retain the frame or a crop.
#[derive(Debug, Clone, Copy)]
struct Point(f64, f64);
impl Point {
    fn delta(self, b: Self) -> Self {
        Self(self.0 - b.0, self.1 - b.1)
    }
    fn dot(self, b: Self) -> f64 {
        self.0 * b.0 + self.1 * b.1
    }
    fn length2(self) -> f64 {
        self.dot(self)
    }
    fn angle(self) -> usize {
        let degrees = self.1.atan2(self.0).to_degrees().round() as i32;
        degrees.rem_euclid(360) as usize
    }
}
fn centers(data: &[u8], width: usize, height: usize) -> (Vec<Point>, Vec<Point>) {
    if !(640..=10240).contains(&width)
        || !(450..=4320).contains(&height)
        || width > 4 * height
        || data.len() != width * height * 4
    {
        return (vec![], vec![]);
    }
    // Find compact bright regions at several scales. The integral table
    // is transient. Gold rims score higher, while thin lines, broad
    // highlights, tooltips and the fixed HUD tend to be suppressed.
    let step = height.div_ceil(1010);
    let (w, h) = (width / step, height / step);
    let pitch = w + 1;
    let mut sum = vec![0u32; pitch * (h + 1)];
    for y in 0..h {
        let mut total = 0;
        let start = y * step * width;
        for x in 0..w {
            let i = (start + x * step) * 4;
            let (r, g, b) = (data[i + 2] as u32, data[i + 1] as u32, data[i] as u32);
            let l = (2 * r + 3 * g + b) / 6;
            total += l.saturating_sub(24) + (r.saturating_sub(b)).min(l);
            let a = y * pitch + x + 1;
            sum[a + pitch] = total + sum[a];
        }
    }
    // Use the same temporary brightness table for both interpretations.
    // Keep the two point clouds independent so one node can never vote twice.
    let peaks = |linked: bool| {
        let area = |x: usize, y: usize, d: usize| {
            let a = y * pitch + x;
            let b = a + d * pitch;
            sum[b + d] + sum[a] - sum[a + d] - sum[b]
        };
        let mut candidates = Vec::new();
        for r in [2usize, 3, 5, 7, 11, 16, 23] {
            let stride = (r / 2).max(if linked { 1 } else { 2 });
            for y in ((h / 14).max(2 * r)..(h * 85 / 100).min(h - 2 * r)).step_by(stride) {
                for x in (2 * r..w - 2 * r).step_by(stride) {
                    if x * 100 > w * 85 && y * 100 < h * 25 {
                        continue;
                    }
                    let inner = area(x - r, y - r, r * 2);
                    let unit = (r * r) as u32;
                    if inner < 4 * unit * 21 {
                        continue;
                    }
                    let outer = area(x - r * 2, y - r * 2, r * 4) - inner;
                    // A luminous link entering the node can make the outer
                    // band nearly as bright as the interior. Permit that only
                    // in the alternate interpretation of this same frame.
                    let factor = if linked { 5 } else { 3 };
                    if 2 * outer > factor * inner {
                        continue;
                    }
                    let weakest = area(x - r, y - r, r)
                        .min(area(x, y - r, r))
                        .min(area(x - r, y, r))
                        .min(area(x, y, r));
                    if weakest * 10 < inner {
                        continue;
                    }
                    let score = (inner * 3 - outer + weakest * 4) / (12 * unit);
                    if score > 21 {
                        // Prefer a whole node over a bright fragment of its rim
                        // or a nearby link. The fraction measures how much of the
                        // neighbourhood's brightness lies inside the candidate.
                        let compact = score as u64 * inner as u64 * 128 / (inner + outer) as u64;
                        // A small centre with energy in every quadrant and
                        // a lit outer band is likelier to be a junction than
                        // a line. Add a ranking bonus on the 0..~60k scale.
                        let junction = linked
                            && r <= 5
                            && inner > unit * 265
                            && weakest * 6 >= inner
                            && outer * 3 > inner;
                        candidates.push((compact + if junction { 12_000 } else { 0 }, x, y, r));
                        if candidates.len() > 50000 {
                            return vec![];
                        }
                    }
                }
            }
        }
        candidates.sort_unstable_by(|a, b| b.cmp(a));
        let mut accepted = Vec::new();
        let k = 1080.0 * step as f64 / height as f64;
        for (_, x, y, r) in candidates {
            // A broad highlight often yields several off-centre maxima at
            // different scales. Collapse them at the local brightness centroid
            // before they can crowd real nodes out of the 180-feature budget.
            // Prefix differences give each row or column's mass in O(radius).
            let half = 2 * r;
            let side = 2 * half;
            let origin = (y - half) * pitch + (x - half);
            let total = area(x - half, y - half, side) as f64;
            let centroid = |start: usize, along: usize, across: usize| {
                let prefix = |i: usize| {
                    let a = origin + i * along;
                    sum[a + side * across] - sum[a]
                };
                let mut last = prefix(0);
                let mut moment = 0u64;
                for i in 0..side {
                    let next = prefix(i + 1);
                    moment += i as u64 * (next - last) as u64;
                    last = next;
                }
                ((start - half) as f64 + moment as f64 / total) * k
            };
            let p = Point(centroid(x, 1, pitch), centroid(y, pitch, 1));
            let radius = (r as f64 * k * 1.45).max(7.0);
            if accepted
                .iter()
                .all(|&(q, d): &(Point, f64)| p.delta(q).length2() > radius.max(d).powi(2))
            {
                accepted.push((p, radius));
                if accepted.len() == 180 {
                    break;
                }
            }
        }
        accepted.into_iter().map(|(p, _)| p).collect()
    };
    (peaks(false), peaks(true))
}

#[derive(Copy, Clone, Debug)]
struct Fit {
    scale: f64,
    x: f64,
    y: f64,
}
impl Fit {
    fn map(self, p: Point) -> Point {
        Point(p.0 * self.scale + self.x, p.1 * self.scale + self.y)
    }
    fn around(a: Point, b: Point, scale: f64) -> Self {
        Self {
            scale,
            x: b.0 - scale * a.0,
            y: b.1 - scale * a.1,
        }
    }
}
// Voting against all pairs of both point clouds is quadratic in each.
// Use a bounded sample for finding hypotheses only. Keep some bright peaks
// and cover the rest of the screen, including lower-ranked node centres
// behind highlights. Refinement and the ambiguity check see every peak.
fn seeds(screen: &[Point], limit: usize) -> Vec<Point> {
    if screen.len() <= limit {
        return screen.to_vec();
    }
    let mut selected = Vec::with_capacity(limit);
    let split = screen.len().min(80);
    let bright = (limit * 3 / 5)
        .max(limit.saturating_sub(screen.len() - split))
        .min(split);
    for (slice, n) in [
        (&screen[..split], bright),
        (&screen[split..], limit - bright),
    ] {
        for i in 0..n {
            // One peak per brightness band. Within each band favour separation,
            // so one bright cluster cannot supply all the starting points.
            let band = &slice[i * slice.len() / n..(i + 1) * slice.len() / n];
            let mut best = band[0];
            let mut distance = 0.;
            for &p in band {
                let gap = selected
                    .iter()
                    .map(|&q| p.delta(q).length2())
                    .fold(f64::INFINITY, f64::min);
                if gap > distance {
                    best = p;
                    distance = gap;
                }
            }
            selected.push(best);
        }
    }
    selected
}

fn hypotheses(vectors: &[Vec<(Point, Point)>], mean: Point, seeds: &[Point]) -> Option<Vec<Fit>> {
    let mut votes = std::collections::HashMap::new();
    // Pathological repeated directions can fill a bucket even when few
    // transforms survive. Never accept a partial, order-dependent vote.
    let mut remaining = 2_000_000usize;
    for (i, &s) in seeds.iter().enumerate() {
        for &t in &seeds[i + 1..] {
            let d = t.delta(s);
            if d.length2() < 205.0 * 205.0 {
                continue;
            }
            let angle = d.angle();
            for bucket in [angle, (angle + 1) % 360, (angle + 359) % 360] {
                remaining = remaining.checked_sub(vectors[bucket].len())?;
                for &(p, diff) in &vectors[bucket] {
                    let scale = d.dot(diff) / diff.length2();
                    if !(0.013..=0.5).contains(&scale) {
                        continue;
                    }
                    let fit = Fit::around(p, s, scale);
                    if d.delta(Point(diff.0 * scale, diff.1 * scale)).length2() > 36.0 {
                        continue;
                    }
                    let center = fit.map(mean);
                    let key = (
                        (center.0 / 14.0).round() as i32,
                        (center.1 / 14.0).round() as i32,
                        (scale.ln() * 64.0).round() as i32,
                    );
                    let vote = votes.entry(key).or_insert((0usize, fit));
                    vote.0 += 1;
                    if votes.len() > 175000 {
                        return None;
                    }
                }
            }
        }
    }
    let mut fits: Vec<_> = votes.into_iter().filter(|&(_, (v, _))| v >= 5).collect();
    fits.sort_unstable_by_key(|&(k, (n, _))| (std::cmp::Reverse(n), k));
    Some(fits.into_iter().take(32).map(|(_, (_, fit))| fit).collect())
}

fn estimate(world: &[Point], passes: [&[Point]; 2], width: f64) -> Option<Fit> {
    if !(9..=200).contains(&world.len()) || passes.iter().all(|p| p.len() < 9) {
        return None;
    }
    // Index oriented vectors. Only orientations consistent with a positive
    // uniform zoom can correspond. No rotations or mirrored fits.
    let mut vectors = vec![Vec::new(); 360];
    let mut mean = Point(0.0, 0.0);
    for &p in world {
        mean.0 += p.0 / world.len() as f64;
        mean.1 += p.1 / world.len() as f64;
        for &q in world {
            let diff = q.delta(p);
            if diff.length2() >= 250.0 * 250.0 {
                vectors[diff.angle()].push((p, diff));
            }
        }
    }
    // A second bounded search is useful only when the first pass has no
    // geometric match. Never override a conflicting fit with another pass.
    for screen in passes {
        if !(9..=180).contains(&screen.len()) {
            continue;
        }
        // Keep world × seed pairs roughly constant for endgame builds. A busy
        // field can still exhaust the budget. Retry once from a fresh, smaller
        // sample instead of accepting whichever region happened to vote first.
        let limit = (7800 / world.len()).min(112).min(screen.len());
        let Some(fits) = hypotheses(&vectors, mean, &seeds(screen, limit)).or_else(|| {
            let smaller = limit * 2 / 3;
            if smaller < 9 {
                return None;
            }
            hypotheses(&vectors, mean, &seeds(screen, smaller))
        }) else {
            continue;
        };
        let mut ranked = vec![];
        for fit in fits {
            if let Some(result) = refine(fit, world, screen, width) {
                ranked.push(result);
            }
        }
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
        let Some(&(hits, _, best, reliable)) = ranked.first() else {
            continue;
        };
        if !reliable {
            return None;
        };
        // An equally good, geographically different fit is not trustworthy.
        for &(other, _, fit, _) in ranked.iter().skip(1) {
            if other * 4 >= hits * 3
                && world.iter().any(|&p| {
                    let q = best.map(p);
                    (0.0..width).contains(&q.0)
                        && (72.0..918.0).contains(&q.1)
                        && q.delta(fit.map(p)).length2() > 144.0
                })
            {
                return None;
            }
        }
        return Some(best);
    }
    None
}
fn refine(
    mut fit: Fit,
    world: &[Point],
    screen: &[Point],
    width: f64,
) -> Option<(usize, f64, Fit, bool)> {
    let mut matches = vec![];
    let mut visible = 0;
    for limit in [9.0f64, 6.0, 5.5] {
        matches.clear();
        visible = 0;
        let mut occupied = [false; 180];
        for &p in world {
            let q = fit.map(p);
            if !(0.0..width).contains(&q.0) || !(72.0..918.0).contains(&q.1) {
                continue;
            }
            visible += 1;
            let mut nearest = limit * limit;
            let mut found = None;
            for (i, &candidate) in screen.iter().enumerate() {
                let d = candidate.delta(q).length2();
                if d < nearest && !occupied[i] {
                    found = Some(i);
                    nearest = d;
                }
            }
            if let Some(i) = found {
                occupied[i] = true;
                matches.push((p, screen[i], i));
            }
        }
        if matches.len() < 8 {
            return None;
        }
        let mut a = Point(0., 0.);
        let mut b = a;
        let n = matches.len() as f64;
        for &(p, q, _) in &matches {
            a.0 += p.0 / n;
            a.1 += p.1 / n;
            b.0 += q.0 / n;
            b.1 += q.1 / n;
        }
        let mut scale = 0.;
        let mut weight = 0.;
        for &(p, q, _) in &matches {
            scale += p.delta(a).dot(q.delta(b));
            weight += p.delta(a).length2();
        }
        if weight < 1.0 {
            return None;
        }
        fit = Fit::around(a, b, scale / weight);
    }
    let n = matches.len();
    if n < 9 || n * 4 < visible {
        return None;
    }
    let mut x = (f64::MAX, f64::MIN);
    let mut y = x;
    let mut sum = 0.;
    let (mut xx, mut xy, mut yy) = (0., 0., 0.);
    let center = matches
        .iter()
        .fold(Point(0., 0.), |Point(a, b), (_, q, _)| {
            Point(a + q.0 / n as f64, b + q.1 / n as f64)
        });
    for &(src, p, _) in &matches {
        let Point(dx, dy) = p.delta(center);
        xx += dx * dx;
        xy += dx * dy;
        yy += dy * dy;
        x.0 = x.0.min(p.0);
        x.1 = x.1.max(p.0);
        y.0 = y.0.min(p.1);
        y.1 = y.1.max(p.1);
        sum += fit.map(src).delta(p).length2();
    }
    let error = (sum / n as f64).sqrt();
    // A single long run of evenly spaced travel nodes admits multiple
    // equally plausible offsets. Require spread across the second axis.
    if x.1 - x.0 < 135.0
        || y.1 - y.0 < 110.0
        || error > 3.8
        || xx * yy - xy * xy < 18.0 * 18.0 * (xx + yy) * n as f64
    {
        return None;
    }
    // Accept a lower-contrast pattern only with stronger geometric evidence.
    // Even a weaker plausible alternative still vetoes an ambiguous winner.
    let bright = matches.iter().filter(|(_, _, index)| *index < 80).count();
    let reliable = bright >= 6 || (n >= 14 && n * 3 >= visible && error <= 2.8);
    Some((n, error, fit, reliable))
}

#[cfg(test)]
mod tests {
    use super::*;
    // Fixed IDs distributed over the north-east quadrant of the 1.0 tree.
    // Twenty-eight synthetic nodes are drawn. The other six are predictions.

    const NODES: [u32; 34] = [
        327, 419, 683, 703, 1022, 1499, 1506, 1603, 2226, 3128, 3336, 3438, 3463, 3630, 3688, 4031,
        4328, 4346, 4664, 5186, 5257, 5335, 5594, 5797, 6079, 6238, 6695, 7302, 8540, 8644, 8908,
        9663, 10159, 10382,
    ];
    fn screen(id: u32, w: usize, h: usize) -> (i32, i32) {
        let (x, y) = position("1_0", id).unwrap();
        let zoom = h as f64 * 0.145 / 1080.;
        (
            (w as f64 * 0.50 + (x - 6000.) * zoom).round() as i32,
            (h as f64 * 0.45 + (y + 7200.) * zoom).round() as i32,
        )
    }
    fn fixture(data: &mut [u8], w: usize, h: usize) {
        for &id in &NODES[..28] {
            let (x, y) = screen(id, w, h);
            let radius = (h as f64 * 0.009).round() as i32;
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let distance = dx * dx + dy * dy;
                    if x + dx < 0 || y + dy < 0 || (x + dx) as usize >= w || (y + dy) as usize >= h
                    {
                        continue;
                    }
                    if distance <= radius * radius {
                        let i = ((y + dy) as usize * w + (x + dx) as usize) * 4;
                        let color = if distance * 12 >= radius * radius * 7 {
                            [46, 154, 225]
                        } else {
                            [48, 72, 88]
                        };
                        data[i..i + 3].copy_from_slice(&color);
                    }
                }
            }
        }
    }

    #[test]
    fn exact_version_and_orbit() {
        for (tree, n) in [("0_5", 4914), ("1_0", 5459)] {
            let (_, table) = version(tree).unwrap();
            assert_eq!(table.len(), n * STRIDE);
            let mut last = None;
            for row in table.as_chunks::<STRIDE>().0 {
                let id = u16::from_le_bytes([row[0], row[1]]) as u32;
                assert!(last.is_none_or(|previous| previous < id));
                assert!(get(tree, id).is_some());
                last = Some(id);
            }
        }
        for (tree, id, x, y) in [
            ("1_0", 56349, 6120.42, -8463.87),
            ("0_5", 56349, 6372.73, -8307.67),
            ("1_0", 9240, 8705.112, 7154.15),
        ] {
            let (a, b) = position(tree, id).unwrap();
            assert!((x - a).abs() < 0.01 && (y - b).abs() < 0.01);
        }
        assert_eq!(position("other", 56349), None);
        assert_eq!(position("1_0", u32::MAX), None);
    }
    #[test]
    fn manual_negative_monitor_and_unreliable_anchors() {
        let v = View::extract(&[], -1920, -300, 1920, 1080);
        let anchor = |id| {
            let (x, y) = screen(id, 1920, 1080);
            (id, x + v.left, y + v.top)
        };
        let a = anchor(703);
        let b = anchor(327);
        let m = v.manual("1_0", a, b).unwrap();
        for id in NODES {
            let (_, x, y) = anchor(id);
            let (px, py) = m.point(id).unwrap();
            assert!((x - px).abs() <= 2 && (y - py).abs() <= 2);
        }
        assert!(m.point(526).is_none());
        assert!(m.point(62804).is_none());
        assert!(v.manual("1_0", a, a).is_err());
        assert!(v.manual("1_0", a, (b.0, b.1, b.2 + 85)).is_err());
        assert!(v.manual("1_0", a, (b.0, a.1 + 10, a.2 + 10)).is_err());
        assert!(v.manual("1_0", a, (b.0, 20, 20)).is_err());
        assert!(v.manual("1_0", a, (62804, b.1, b.2)).is_err());
        assert!(v.manual("1_0", (b.0, a.1, a.2), (a.0, b.1, b.2)).is_err());
    }
    #[test]
    fn automatic_registration_with_withheld_nodes() {
        for (w, h) in [(1280, 720), (1920, 1080), (3440, 1440)] {
            let mut pixels = vec![17; w * h * 4];
            fixture(&mut pixels, w, h);
            let view = View::extract(&pixels, -400, -130, w as i32, h as i32);
            let fit = view.auto("1_0", &NODES).unwrap();
            for &id in &NODES[28..] {
                let (x, y) = screen(id, w, h);
                let (px, py) = fit.point(id).unwrap();
                assert!((x - px - 400).abs() + (y - py - 130).abs() <= 6);
            }
            assert!(view.auto("1_0", &NODES[..8]).is_none());
            assert!(view.auto("1_0", &[703; 30]).is_none());
        }
    }
    #[test]
    fn rejects_duplicate_patterns_and_collinear_runs() {
        let nodes = NODES
            .iter()
            .map(|&id| {
                let (x, y) = position("1_0", id).unwrap();
                Point(x, y)
            })
            .collect::<Vec<_>>();
        let mut peaks = vec![];
        for dx in [0., 1200.] {
            for &p in &nodes {
                peaks.push(Point(
                    (p.0 - 6000.) * 0.12 + 560. + dx,
                    (p.1 + 7200.) * 0.12 + 460.,
                ));
            }
        }
        assert!(estimate(&nodes, [&peaks[..34], &[]], 2400.).is_some());
        assert!(estimate(&nodes, [&peaks, &peaks[..34]], 2400.).is_none());
        let line: Vec<_> = (0..20)
            .map(|i| Point(i as f64 * 300., i as f64 * 250.))
            .collect();
        let peaks: Vec<_> = line
            .iter()
            .map(|p| Point(p.0 * 0.1 + 100., p.1 * 0.1 + 100.))
            .collect();
        assert!(estimate(&line, [&peaks, &[]], 1920.).is_none());
    }

    // A dense connected main-tree cluster. Use the bundled links, independent
    // of the route finder or a player's import. With 145–195 allocations and
    // eighty good peaks, unrestricted voting used to run out of bins.
    fn cluster(tree: &str, count: usize) -> Vec<u32> {
        let raw: &[u8] = if tree == "1_0" {
            include_bytes!("../data/passives/1_0.z")
        } else {
            include_bytes!("../data/passives/0_5.z")
        };
        let graph: serde_json::Value =
            serde_json::from_reader(flate2::read::ZlibDecoder::new(raw)).unwrap();
        let mut ids = vec![327];
        for i in 0..count {
            let links = &graph["nodes"][ids[i].to_string()][2];
            for next in links.as_array().unwrap() {
                let id = next.as_u64().unwrap() as u32;
                if main_tree(tree, id) && !ids.contains(&id) {
                    ids.push(id);
                    if ids.len() == count {
                        return ids;
                    }
                }
            }
        }
        panic!("insufficient nodes");
    }

    #[test]
    fn dense_allocations_fit_both_trees_with_jitter_and_withheld_targets() {
        for (tree, count) in [("1_0", 145), ("0_5", 195)] {
            let mut allocated = cluster(tree, count);
            allocated.sort_unstable();
            let xy = |id| {
                let (x, y) = position(tree, id).unwrap();
                Point(x, y)
            };
            let mut mean = Point(0., 0.);
            for p in allocated.iter().copied().map(xy) {
                mean.0 += p.0 / count as f64;
                mean.1 += p.1 / count as f64;
            }
            let transform = Fit::around(mean, Point(960., 540.), 0.11);
            let mut shown = Vec::new();
            let mut held = Vec::new();
            for &id in &allocated {
                let p = transform.map(xy(id));
                if (20.0..1900.).contains(&p.0) && (90.0..900.).contains(&p.1) {
                    if shown.len() < 80 {
                        // Simulate subsampling at different phases of the pixel grid.
                        let jitter =
                            |coord: f64, v: u32| coord.round() + (v % 7) as f64 * 0.5 - 1.5;
                        shown.push(Point(jitter(p.0, id), jitter(p.1, id / 7)));
                    } else {
                        held.push((id, p));
                    }
                }
            }
            assert_eq!(shown.len(), 80);
            assert!(held.len() >= 50);
            let v = View {
                features: shown,
                ..View::manual_only((-1920, -120, 1920, 1080))
            };
            let map = v
                .auto(tree, &allocated)
                .expect("dense cluster should register");
            assert!(map.pick_radius() >= 5 && map.pick_radius() < map.notable_radius().unwrap());
            for (id, p) in held {
                let (x, y) = map.point(id).unwrap();
                assert!((x + 1920 - p.0.round() as i32).abs() <= 2);
                assert!((y + 120 - p.1.round() as i32).abs() <= 2);
            }
        }
    }

    #[test]
    fn bright_clutter_does_not_hide_a_clear_allocated_pattern() {
        let (w, h) = (1920usize, 1080usize);
        let mut data = vec![17; w * h * 4];
        fixture(&mut data, w, h);
        // Distractors are brighter than the allocated rings and occupy all
        // eighty original seed positions. Keep clear of the true node art.
        let mut placed = 0;
        for y in (110i32..900).step_by(125) {
            for x in (60i32..1890).step_by(101) {
                if NODES.iter().any(|&id| {
                    let (a, b) = screen(id, w, h);
                    (x - a).abs() < 36 && (y - b).abs() < 36
                }) {
                    continue;
                }
                for dy in -8..=8 {
                    for dx in -8..=8 {
                        let i = ((y + dy) as usize * w + (x + dx) as usize) * 4;
                        data[i..i + 3].copy_from_slice(&[35, 220, 255]);
                    }
                }
                placed += 1;
            }
        }
        assert!(placed >= 80);
        let view = View::extract(&data, 0, 0, w as i32, h as i32);
        let first = &view.features[..80];
        for id in NODES {
            let (x, y) = screen(id, w, h);
            assert!(first
                .iter()
                .all(|p| p.delta(Point(x as f64, y as f64)).length2() > 100.));
        }
        let map = view
            .auto("1_0", &NODES)
            .expect("lower-ranked points should recover the pattern");
        for &id in &NODES[28..] {
            let (x, y) = screen(id, w, h);
            let (px, py) = map.point(id).unwrap();
            assert!((x - px).abs() + (y - py).abs() <= 6);
        }
    }

    #[test]
    fn weak_lower_ranked_match_cannot_displace_an_ambiguous_alternative() {
        let nodes: Vec<_> = NODES
            .iter()
            .map(|&id| {
                let (x, y) = position("1_0", id).unwrap();
                Point(x, y)
            })
            .collect();
        let left = Fit::around(Point(6000., -7200.), Point(560., 460.), 0.12);
        let right = Fit {
            x: left.x + 1200.,
            ..left
        };
        let mut peaks: Vec<_> = nodes.iter().map(|&p| left.map(p)).collect();
        peaks.extend((0..46).map(|i| Point(60. + 41. * i as f64, 890.)));
        assert!(estimate(&nodes, [&peaks, &[]], 2400.).is_some());
        peaks.extend(nodes.iter().map(|&p| right.map(p)));
        assert!(estimate(&nodes, [&peaks, &peaks[..34]], 2400.).is_none());
        // A few dim peaks alone cannot override the confidence threshold.
        let mut only_dim: Vec<_> = (0..80).map(|i| Point(45. + 26. * i as f64, 890.)).collect();
        only_dim.extend(nodes[..12].iter().map(|&p| right.map(p)));
        assert!(estimate(&nodes[..12], [&only_dim, &[]], 2400.).is_none());
    }

    #[test]
    fn large_bright_rims_register_the_centre_instead_of_the_edges() {
        let (w, h) = (3840_usize, 2160_usize);
        let tree = "1_0";
        let ids = cluster(tree, 125);
        let mut mean = Point(0., 0.);
        for &id in &ids {
            let (x, y) = position(tree, id).unwrap();
            mean.0 += x / ids.len() as f64;
            mean.1 += y / ids.len() as f64;
        }
        let projection = Fit::around(mean, Point(874.3, 514.1), 0.24);
        let mut pixels = vec![17; w * h * 4];
        let mut withheld = Vec::new();
        for &id in &ids {
            let (x, y, flags) = get(tree, id).unwrap();
            let p = projection.map(Point(x, y));
            let (cx, cy) = ((2. * p.0).round() as i32, (2. * p.1).round() as i32);
            if !(60..w as i32 - 60).contains(&cx) || !(170..1810).contains(&cy) {
                continue;
            }
            if id % 5 == 0 {
                withheld.push((id, cx, cy));
                continue;
            }
            let r: i32 = if flags & 3 == 0 { 26 } else { 42 };
            for dy in -r..=r {
                for dx in -r..=r {
                    let d = dx * dx + dy * dy;
                    if d > r * r {
                        continue;
                    }
                    let noise = (((dx * 19 + dy * 31).unsigned_abs() + id) % 23) as u8;
                    let color = if d * 10 > 6 * r * r {
                        [30 + noise, 146 + noise, 222 + noise]
                    } else {
                        [35 + noise, 56 + noise, 71 + noise]
                    };
                    let i = ((cy + dy) as usize * w + (cx + dx) as usize) * 4;
                    pixels[i..i + 3].copy_from_slice(&color);
                }
            }
        }
        let view = View::extract(&pixels, 0, 0, w as i32, h as i32);
        let map = view
            .auto(tree, &ids)
            .expect("ring centres should win over arcs");
        assert!(withheld.len() > 8);
        for (id, x, y) in withheld {
            let (px, py) = map.point(id).unwrap();
            assert!((x - px).abs() + (y - py).abs() <= 6);
        }
    }

    #[test]
    fn attached_gold_links_can_hide_nodes_in_the_compact_pass() {
        let (w, h) = (2560usize, 1440usize);
        let unit = h as f64 / 1080.;
        let mut pixels = vec![14; w * h * 4];
        // Draw an attribute icon interrupting an illuminated connector.
        // Lengths differ, and every ninth node is left out for validation.
        for (i, &id) in NODES.iter().enumerate() {
            if i % 9 == 0 {
                continue;
            }
            let (cx, cy) = screen(id, w, h);
            let (sin, cos) = (id as f64 * std::f64::consts::FRAC_PI_6).sin_cos();
            let radius = 46. * 0.145;
            let length = (radius * (3. + (id % 8) as f64) * unit).round() as i32;
            for dy in -length..=length {
                for dx in -length..=length {
                    let (x, y) = (dx as f64 / unit, dy as f64 / unit);
                    let distance = x.hypot(y) / radius;
                    let link = (x * sin + y * cos).abs();
                    let color = if distance < 0.4 {
                        [167, 122, 153]
                    } else if distance < 0.73 {
                        [95, 56, 80]
                    } else if distance <= 1.0 {
                        [60, 106, 153]
                    } else if link < 1.25 {
                        [117, 183, 228]
                    } else if link < 2.25 {
                        [55, 83, 97]
                    } else {
                        continue;
                    };
                    let index = ((cy + dy) as usize * w + (cx + dx) as usize) * 4;
                    pixels[index..index + 3].copy_from_slice(&color);
                }
            }
        }
        // Brighter isolated glints compete for the same limited peak budget.
        for i in 0..144 {
            let x = ((45 + i * 127 % 1830) as f64 * unit) as usize;
            let y = ((104 + i * 173 % 760) as f64 * unit) as usize;
            if NODES.iter().any(|&id| {
                let (u, v) = screen(id, w, h);
                (u - x as i32).pow(2) + (v - y as i32).pow(2) < 80 * 80
            }) {
                continue;
            }
            for row in y..y + 10 {
                let start = (row * w + x) * 4;
                pixels[start..start + 40].fill(145);
            }
        }
        let view = View::extract(&pixels, 0, 0, w as i32, h as i32);
        let mut compact = view.clone();
        compact.linked.clear();
        assert!(compact.auto("1_0", &NODES).is_none());
        let map = view
            .auto("1_0", &NODES)
            .expect("alternate pass should align");
        for &id in NODES.iter().step_by(9) {
            let (x, y) = screen(id, w, h);
            let (u, v) = map.point(id).unwrap();
            assert!((u - x).abs() + (v - y).abs() <= 6);
        }
    }

    #[test]
    fn unrelated_highlights_and_sparse_nodes_cannot_establish_alignment() {
        let mut pixels = vec![16; 1920 * 1080 * 4];
        assert!(View::extract(&pixels, 0, 0, 1920, 1080)
            .auto("1_0", &NODES)
            .is_none());
        for i in 0..230 {
            let x = 20 + (i * 317 + i * i * 13) % 1850;
            let y = 90 + (i * 213 + i * i * 27) % 805;
            for dy in 0..10 {
                let start = ((y + dy) * 1920 + x) * 4;
                pixels[start..start + 40].fill(185);
            }
        }
        for &id in &NODES[..5] {
            let (x, y) = screen(id, 1920, 1080);
            for dy in 0..16 {
                let start = ((y as usize + dy - 8) * 1920 + x as usize - 8) * 4;
                pixels[start..start + 64].fill(248);
            }
        }
        let v = View::extract(&pixels, 0, 0, 1920, 1080);
        assert!(v.features.len() > 100);
        assert!(v.auto("1_0", &NODES).is_none());
    }
}

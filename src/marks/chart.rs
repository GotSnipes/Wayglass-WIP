//! The local planner uses PoB2 tree units. Neither picking nor drawing this
//! surface depends on a screen capture, a game window or an active overlay.
use super::*;
use crate::{passives::Review, routes};
use std::collections::HashSet;

pub(super) const AREA: (i32, i32, i32, i32) = (14, 75, 612, 362);
const DEFAULT: f64 = 0.082;
const OVERVIEW: f64 = 0.050;
const MIN: f64 = 0.012;
const MAX: f64 = 0.22;

struct Node {
    id: u32,
    x: f64,
    y: f64,
    kind: &'static str,
    owned: bool,
}

struct Cache {
    image: Canvas,
    spots: Vec<(u32, u8)>,
    edges: Vec<(u32, u32)>,
    focus: Vec<u32>,
    highlight: Option<u32>,
}

pub(super) struct Chart {
    nodes: Vec<Node>,
    links: Vec<(usize, usize)>,
    origin: (f64, f64),
    home: (f64, f64),
    bounds: (f64, f64, f64, f64),
    scale: f64,
    cache: RefCell<Option<Cache>>,
}

impl Chart {
    pub(super) fn new(r: &Review) -> Self {
        let owned: HashSet<_> = r.active_nodes.iter().map(|v| v.0).collect();
        let mut nodes: Vec<_> = routes::selectable(&r.tree)
            .iter()
            .filter_map(|&(id, _)| {
                let (x, y) = registration::position(&r.tree, id)?;
                Some(Node {
                    id,
                    x,
                    y,
                    kind: routes::kind(&r.tree, id),
                    owned: owned.contains(&id),
                })
            })
            .collect();
        nodes.sort_unstable_by_key(|n| n.id);
        let mut links = Vec::new();
        let mut bounds = (0_f64, 0_f64, 0_f64, 0_f64);
        let (mut x, mut y, mut count) = (0., 0., 0_f64);
        for (i, n) in nodes.iter().enumerate() {
            bounds.0 = bounds.0.min(n.x);
            bounds.1 = bounds.1.min(n.y);
            bounds.2 = bounds.2.max(n.x);
            bounds.3 = bounds.3.max(n.y);
            if n.owned {
                x += n.x;
                y += n.y;
                count += 1.;
            }
            for id in routes::linked(&r.tree, n.id).filter(|&other| other > n.id) {
                if let Ok(j) = nodes.binary_search_by_key(&id, |other| other.id) {
                    links.push((i, j));
                }
            }
        }
        // The geographic mean can lie in empty space between branches. Pick
        // an actual allocation near it so the centre is immediately usable.
        if count > 0. {
            x /= count;
            y /= count;
        }
        let distance = |n: &Node| (n.x - x).powi(2) + (n.y - y).powi(2);
        let origin = nodes
            .iter()
            .filter(|n| count == 0. || n.owned)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .map_or((0., 0.), |n| (n.x, n.y));
        // Preserve the close-up for the first 24 allocations. Gradually
        // widen to about two zoom steps out by 112 mapped build nodes.
        let progress = ((count - 24.) / 88.).clamp(0., 1.);
        let scale = DEFAULT - (DEFAULT - OVERVIEW) * progress;
        Self {
            nodes,
            links,
            origin,
            home: origin,
            bounds,
            scale,
            cache: RefCell::new(None),
        }
    }

    pub(super) fn zoom_scale(&self) -> f64 {
        self.scale
    }

    pub(super) fn restore_zoom(&mut self, scale: f64) {
        self.scale = scale.clamp(MIN, MAX);
        self.cache.get_mut().take();
    }

    pub(super) fn centre(&self) -> (i32, i32) {
        (AREA.0 + AREA.2 / 2, AREA.1 + AREA.3 / 2)
    }

    fn project(&self, node: &Node) -> (f64, f64) {
        let (x, y) = self.centre();
        (
            f64::from(x) + (node.x - self.origin.0) * self.scale,
            f64::from(y) + (node.y - self.origin.1) * self.scale,
        )
    }

    fn radius(&self, n: &Node) -> f64 {
        let base = (self.scale * 47.).clamp(1.1, 6.0);
        match n.kind {
            "Keystone" => base * 1.88,
            "Notable" => base * 1.48,
            "Socket" => base * 1.4,
            "Travel" => base * 0.91,
            _ => base,
        }
    }

    pub(super) fn at(&self, p: (i32, i32)) -> Option<u32> {
        if !hit(AREA, p) {
            return None;
        }
        let mut near = (f64::INFINITY, None);
        let mut second = f64::INFINITY;
        for n in &self.nodes {
            let (x, y) = self.project(n);
            let d = (x - f64::from(p.0)).powi(2) + (y - f64::from(p.1)).powi(2);
            if d < near.0 {
                second = near.0;
                near = (d, Some(n));
            } else if d < second {
                second = d;
            }
        }
        let n = near.1?;
        // At overview zoom the hit slop is wider than the gem itself. A
        // clipped neighbour must not turn an empty edge click into a stop.
        let (x, y) = self.project(n);
        if !(f64::from(AREA.0)..f64::from(AREA.0 + AREA.2)).contains(&x)
            || !(f64::from(AREA.1)..f64::from(AREA.1 + AREA.3)).contains(&y)
        {
            return None;
        }
        let limit = (self.radius(n) + 2.7).max(4.5);
        // A close tie in the gap between two gems should not spend a stop.
        (near.0 <= limit * limit && second.sqrt() - near.0.sqrt() > 0.8).then_some(n.id)
    }

    fn move_to(&mut self, x: f64, y: f64) -> bool {
        let next = (
            x.clamp(self.bounds.0, self.bounds.2),
            y.clamp(self.bounds.1, self.bounds.3),
        );
        if self.origin == next {
            return false;
        }
        self.origin = next;
        self.cache.get_mut().take();
        true
    }

    // Focus an exact tree ID, even when several nodes share a name.
    // Panning to it must leave the current zoom and the graph intact.
    pub(super) fn focus(&mut self, target: Option<u32>) {
        let (x, y) = target
            .and_then(|id| self.nodes.binary_search_by_key(&id, |n| n.id).ok())
            .map(|i| (self.nodes[i].x, self.nodes[i].y))
            .unwrap_or(self.home);
        self.move_to(x, y);
    }

    pub(super) fn pan(&mut self, dx: i32, dy: i32) -> bool {
        self.move_to(
            self.origin.0 - f64::from(dx) / self.scale,
            self.origin.1 - f64::from(dy) / self.scale,
        )
    }

    pub(super) fn zoom(&mut self, p: (i32, i32), delta: i32) {
        let next = (self.scale * 1.28_f64.powi(delta.signum())).clamp(MIN, MAX);
        if self.scale == next {
            return;
        }
        let (cx, cy) = self.centre();
        let (x, y) = if hit(AREA, p) { p } else { (cx, cy) };
        // Hold the tree location under the mouse fixed in logical pixels.
        let shift = 1. / self.scale - 1. / next;
        self.scale = next;
        self.cache.get_mut().take();
        self.move_to(
            self.origin.0 + f64::from(x - cx) * shift,
            self.origin.1 + f64::from(y - cy) * shift,
        );
    }

    pub(super) fn draw(
        &self,
        c: &mut Canvas,
        spots: &[(u32, u8)],
        edges: &[(u32, u32)],
        focus: &[u32],
        highlight: Option<u32>,
    ) {
        let b = c.rect(AREA);
        let (w, h) = (b.right - b.left, b.bottom - b.top);
        if b.left < 0 || b.top < 0 || b.right > c.w || b.bottom > c.h || w <= 0 || h <= 0 {
            return;
        }
        let mut cache = self.cache.borrow_mut();
        if cache.as_ref().is_none_or(|old| {
            old.image.w != w
                || old.image.h != h
                || old.spots != spots
                || old.edges != edges
                || old.focus != focus
                || old.highlight != highlight
        }) {
            let Some(mut image) = Canvas::new(w, h, c.scale) else {
                return;
            };
            let mut pixels = self.paint(w, h, spots, edges, focus, highlight).into_iter();
            image.raster(|_, _| pixels.next().unwrap_or(0));
            *cache = Some(Cache {
                image,
                spots: spots.to_vec(),
                edges: edges.to_vec(),
                focus: focus.to_vec(),
                highlight,
            });
        }
        if let Some(snapshot) = cache.as_ref() {
            c.blit_keyed(&snapshot.image, b.left, b.top, 0xff00ff);
        }
        c.frame(AREA, 0x92734a);
    }

    fn paint(
        &self,
        w: i32,
        h: i32,
        spots: &[(u32, u8)],
        edges: &[(u32, u32)],
        focus: &[u32],
        highlight: Option<u32>,
    ) -> Vec<u32> {
        let mut scene = Surface::new(w, h);
        let sx = w as f32 / AREA.2 as f32;
        let sy = h as f32 / AREA.3 as f32;
        let mut levels = vec![None; self.nodes.len()];
        for &(id, lv) in spots {
            if let Ok(i) = self.nodes.binary_search_by_key(&id, |n| n.id) {
                levels[i].get_or_insert(lv);
            }
        }
        let centres: Vec<_> = self
            .nodes
            .iter()
            .map(|n| {
                let (x, y) = self.project(n);
                (
                    ((x - AREA.0 as f64) as f32 + 0.5) * sx - 0.5,
                    ((y - AREA.1 as f64) as f32 + 0.5) * sy - 0.5,
                )
            })
            .collect();
        // Draw the ordinary graph once per edge. Two adjacent route markers
        // need not have been visited in sequence.
        let planned: HashSet<_> = edges.iter().map(|&(a, b)| (a.min(b), a.max(b))).collect();
        let active: HashSet<_> = focus
            .windows(2)
            .map(|p| (p[0].min(p[1]), p[0].max(p[1])))
            .collect();
        let mut planned_links = Vec::new();
        let mut active_links = Vec::new();
        for &(i, j) in &self.links {
            let (a, b) = (centres[i], centres[j]);
            if a.0.max(b.0) < -4.
                || a.1.max(b.1) < -4.
                || a.0.min(b.0) > w as f32 + 4.
                || a.1.min(b.1) > h as f32 + 4.
            {
                continue;
            }
            let pair = (self.nodes[i].id, self.nodes[j].id);
            if active.contains(&pair) {
                active_links.push((a, b));
            } else if planned.contains(&pair) {
                planned_links.push((a, b));
            } else {
                let style = u8::from(self.nodes[i].owned && self.nodes[j].owned);
                scene.link(a, b, style, sx);
            }
        }
        for (a, b) in planned_links {
            scene.link(a, b, 2, sx);
        }
        for (a, b) in active_links {
            scene.link(a, b, 3, sx);
        }
        // Lay the outer ring behind the gems so it cannot obscure adjacent
        // steps in a dense cluster. The selected gem itself stays on top.
        if let Some(&id) = focus.last() {
            if let Ok(i) = self.nodes.binary_search_by_key(&id, |n| n.id) {
                levels[i] = Some(5);
                let size = self.radius(&self.nodes[i]) as f32 * sx;
                scene.focus_ring(centres[i], size, sx);
            }
        }
        // Draw marked points last, then the cursor halo. At overview zoom
        // these remain legible even inside a dense group of ordinary nodes.
        for pass in 0..7 {
            for (i, n) in self.nodes.iter().enumerate() {
                let selected = highlight == Some(n.id);
                let layer = if selected {
                    6
                } else {
                    match levels[i] {
                        Some(5) => 5,
                        Some(4) => 4,
                        Some(0) => 3,
                        Some(_) => 2,
                        None if n.owned => 1,
                        None => 0,
                    }
                };
                if pass != layer {
                    continue;
                }
                let (x, y) = centres[i];
                let r = self.radius(n) as f32 * sx;
                if x < -r - 12. * sx
                    || y < -r - 12. * sx
                    || x > w as f32 + r + 12. * sx
                    || y > h as f32 + r + 12. * sx
                {
                    continue;
                }
                scene.gem((x, y), r, sx, n, levels[i], selected);
            }
        }
        scene.pixels
    }
}

// Packed RGB interpolation. Keep the red and blue products in separate
// 16-bit lanes, including at full opacity.
fn mix(a: u32, b: u32, amount: f32) -> u32 {
    let t = (amount.clamp(0., 1.) * 256.) as u32;
    let blend = |mask| (((a & mask) * (256 - t) + (b & mask) * t) >> 8) & mask;
    blend(0xff00ff) | blend(0x00ff00)
}

struct Surface {
    w: i32,
    h: i32,
    pixels: Vec<u32>,
}

impl Surface {
    fn new(w: i32, h: i32) -> Self {
        // A low-contrast blue-black enamel field with restrained grain.
        let mut pixels = Vec::with_capacity((w * h) as usize);
        let mut seed = 7717u32;
        for y in 0..h {
            let v = 2. * y as f32 / h as f32 - 1.;
            for x in 0..w {
                let u = 2. * x as f32 / w as f32 - 1.;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let light = 1. - 0.48 * (u * u + v * v);
                let color = mix(0x080a10, 0x172433, light);
                pixels.push(color + ((seed >> 30) * 0x010101));
            }
        }
        Self { w, h, pixels }
    }

    fn tint(&mut self, x: i32, y: i32, color: u32, opacity: f32) {
        if opacity > 0. && (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            let ink = &mut self.pixels[(y * self.w + x) as usize];
            *ink = mix(*ink, color, opacity);
        }
    }

    // Step along the major axis, sampling only the thin strip about the
    // centre line. Work is bounded by the visible part of each connection.
    fn link(&mut self, a: (f32, f32), b: (f32, f32), style: u8, scale: f32) {
        let steep = (b.1 - a.1).abs() > (b.0 - a.0).abs();
        let orient = |(x, y)| if steep { (y, x) } else { (x, y) };
        let ((x0, y0), (x1, y1)) = (orient(a), orient(b));
        if (x1 - x0).abs() < 0.01 {
            return;
        }
        let m = (y1 - y0) / (x1 - x0);
        let norm = (1. + m * m).sqrt();
        let (width, outer, inner) = match style {
            3 => (scale * 1.53, 0xe79635, 0xffdb83),
            2 => (scale * 1.25, 0x366aa8, 0x9ad1ff),
            1 => (scale * 1.13, 0x238d88, 0x7ee9cc),
            _ => (scale * 0.58, 0x03060b, 0x778495),
        };
        let reach = ((width + scale + 0.5) * norm).ceil() as i32;
        let limit = if steep { self.h } else { self.w };
        let begin = (x0.min(x1).floor() as i32).max(0);
        let end = (x0.max(x1).ceil() as i32).min(limit - 1);
        for x in begin..=end {
            let y = y0 + (x as f32 - x0) * m;
            for row in y as i32 - reach..=y as i32 + reach {
                let d = (row as f32 - y).abs() / norm;
                let (u, v) = orient((x as f32, row as f32));
                let (u, v) = (u as i32, v as i32);
                self.tint(u, v, outer, (width + scale + 0.5 - d) * 0.45);
                self.tint(u, v, inner, width + 0.5 - d);
            }
        }
    }

    fn focus_ring(&mut self, (x, y): (f32, f32), size: f32, unit: f32) {
        let r = size.max(3. * unit) + unit * 0.8;
        let limit = (r + 9. * unit + 1.).ceil() as i32;
        for j in (y as i32 - limit).max(0)..=(y as i32 + limit).min(self.h - 1) {
            for i in (x as i32 - limit).max(0)..=(x as i32 + limit).min(self.w - 1) {
                let (dx, dy) = (i as f32 - x, j as f32 - y);
                let radial = ((dx * dx + dy * dy).sqrt() - r) / unit;
                if radial <= 3. || radial > 9.5 {
                    continue;
                }
                let axis = dx.abs().min(dy.abs()) / unit;
                let band = (radial - 5.).abs();
                let tip = (radial - 5.5).abs() * 0.57 + axis;
                let arc = if axis > 3. { 0.64 - band } else { -3. };
                let shape = arc.max(1.9 - tip) * unit;
                self.tint(i, j, 0x291507, 1.4 + shape);
                self.tint(i, j, 0xffde81, 0.5 + shape);
                self.tint(i, j, 0xfff9d1, (1. - tip) * unit);
            }
        }
    }

    fn gem(
        &mut self,
        (x, y): (f32, f32),
        size: f32,
        unit: f32,
        n: &Node,
        level: Option<u8>,
        hover: bool,
    ) {
        let major = matches!(n.kind, "Notable" | "Keystone" | "Socket");
        let socket = n.kind == "Socket";
        let glow = level.is_some() || n.owned;
        let light = match level {
            Some(5) => 0xffdf81,
            Some(4) => 0xffca57,
            Some(3) => 0x71baff,
            Some(0) => 0x75ffe1,
            _ if n.owned => 0x42d7bd,
            _ if socket => 0x9987bf,
            _ if major => 0x8799b6,
            _ => 0x697b94,
        };
        let rim = if glow {
            mix(0xf0bd73, light, 0.45)
        } else if major {
            0xce9e5b
        } else {
            0x897c66
        };
        let r = if level.is_some() {
            size.max(3. * unit) + unit * 0.8
        } else {
            size
        };
        let outer = if hover {
            r + 5. * unit
        } else if glow {
            r + 3.5 * unit
        } else {
            r + unit
        };
        let limit = (outer + 1.).ceil() as i32;
        let thickness = (r * 0.28).clamp(unit * 0.9, unit * 1.7);
        for j in (y as i32 - limit).max(0)..=(y as i32 + limit).min(self.h - 1) {
            for i in (x as i32 - limit).max(0)..=(x as i32 + limit).min(self.w - 1) {
                let (dx, dy) = (i as f32 - x, j as f32 - y);
                let dist = (dx * dx + dy * dy).sqrt();
                if dist > outer + 0.5 {
                    continue;
                }
                // Faceted keystones and the hollow centre of a jewel socket
                // remain identifiable without relying on the colour alone.
                let edge = if n.kind == "Keystone" {
                    dist.max((dx.abs() + dy.abs()) * 0.84)
                } else {
                    dist
                };
                let lit = ((-dx * 0.47 - dy * 0.78) / r).clamp(-1., 1.);
                if glow {
                    let halo = (1. - (dist - r).max(0.) / (3.5 * unit)).max(0.);
                    self.tint(i, j, light, halo * halo * 0.53);
                }
                self.tint(i, j, 0x02050a, r + unit + 0.5 - edge);
                let metal = mix(
                    mix(0x432b1e, rim, 0.72 + lit * 0.53),
                    0xfff2ca,
                    lit.max(0.).powi(3) * 0.88,
                );
                self.tint(i, j, metal, r + 0.5 - edge);
                self.tint(i, j, 0x080d19, r - thickness + 0.5 - edge);
                if !socket || glow {
                    let t = dist / r;
                    let shade = if glow { 1.12 } else { 0.75 };
                    let glass = mix(0x0a1020, light, shade + lit * 0.61 - t * 0.62);
                    let spark =
                        (1. - ((dx / r + 0.17).powi(2) + (dy / r + 0.26).powi(2)) * 8.).max(0.);
                    let glass = mix(glass, 0xfffbe6, spark * if glow { 0.97 } else { 0.46 });
                    self.tint(i, j, glass, r - thickness * 1.43 + 0.5 - edge);
                }
                if level.is_some() || hover {
                    let color = if hover { 0xfff3c9 } else { light };
                    let offset = if hover { 3.0 } else { 1.8 };
                    let arc = (dist - r - offset * unit).abs();
                    let prong = dx.abs().min(dy.abs());
                    self.tint(i, j, color, 0.61 * unit + 0.5 - arc);
                    if dist > r && dist < outer {
                        self.tint(i, j, color, 0.9 * unit + 0.5 - prong);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(tree: &str, ids: &[u32]) -> Chart {
        Chart::new(&Review {
            tree: tree.to_owned(),
            active_nodes: ids
                .iter()
                .map(|&id| (id, "Imported name".to_owned()))
                .collect(),
            ..Review::default()
        })
    }

    fn point(c: &Chart, id: u32) -> (i32, i32) {
        let n = c.nodes.iter().find(|n| n.id == id).unwrap();
        let (x, y) = c.project(n);
        (x.round() as i32, y.round() as i32)
    }

    #[test]
    fn selected_version_uses_only_real_links_and_starts_on_the_build() {
        for (tree, links) in [("1_0", 5187), ("0_5", 4737)] {
            let c = chart(tree, &[1207, 38323, 22928, 54447]);
            assert_eq!(c.links.len(), links);
            assert_eq!(c.nodes.len(), routes::selectable(tree).len());
            assert_eq!(c.at(c.centre()), Some(38323));
            assert!(!c.nodes.iter().any(|n| n.id == 54447));
            assert!(c.links.iter().all(|&(a, b)| a < b));
            assert_eq!(c.at((AREA.0 - 1, c.centre().1)), None);
            assert_eq!(c.at((AREA.0 + AREA.2, c.centre().1)), None);
            assert_eq!(c.at((c.centre().0, AREA.1 + AREA.3)), None);
        }
        let unsupported = chart("other", &[1207]);
        assert_eq!(unsupported.at(unsupported.centre()), None);
    }

    #[test]
    fn large_builds_open_wider_and_keep_an_allocation_at_the_centre() {
        for tree in ["1_0", "0_5"] {
            // Expand a connected cluster from the Spell Damage start.
            let mut ids = vec![4739];
            let mut i = 0;
            while ids.len() < 120 {
                for id in routes::linked(tree, ids[i]) {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                i += 1;
            }
            let small = chart(tree, &ids[..24]);
            let medium = chart(tree, &ids[..68]);
            let mut large = chart(tree, &ids[..120]);
            assert_eq!(small.scale, DEFAULT);
            assert!((medium.scale - (DEFAULT + OVERVIEW) / 2.).abs() < 1e-9);
            assert!((large.scale - OVERVIEW).abs() < 1e-9);
            assert!(ids[..120].contains(&large.at(large.centre()).unwrap()));

            let visible = |c: &Chart| {
                c.nodes
                    .iter()
                    .filter(|n| n.owned && hit(AREA, point(c, n.id)))
                    .count()
            };
            let wider = visible(&large);
            large.scale = DEFAULT;
            assert!(wider > visible(&large));
        }
    }

    #[test]
    fn focus_by_id_keeps_zoom_and_falls_back_to_the_build() {
        for tree in ["1_0", "0_5"] {
            let mut c = chart(tree, &[51369]);
            c.zoom(c.centre(), 1);
            let zoom = c.scale;
            c.pan(90, -45);
            c.focus(Some(56061));
            assert_eq!(c.at(c.centre()), Some(56061));
            c.focus(Some(u32::MAX));
            assert_eq!(c.at(c.centre()), Some(51369));
            assert_eq!(c.scale, zoom);
        }
    }

    #[test]
    fn invisible_edge_nodes_do_not_capture_empty_map_clicks() {
        let mut c = chart("1_0", &[51369]);
        c.nodes.retain(|n| n.id == 51369);
        c.links.clear();
        c.scale = MIN;
        let (x, y) = c.centre();
        for (px, py, dx, dy) in [
            (AREA.0, y, -4, 0),
            (AREA.0 + AREA.2 - 1, y, 4, 0),
            (x, AREA.1, 0, -4),
            (x, AREA.1 + AREA.3 - 1, 0, 4),
        ] {
            c.nodes[0].x = c.origin.0 + f64::from(px + dx - x) / MIN;
            c.nodes[0].y = c.origin.1 + f64::from(py + dy - y) / MIN;
            assert_eq!(c.at((px, py)), None);
            c.nodes[0].x = c.origin.0 + f64::from(px - dx - x) / MIN;
            c.nodes[0].y = c.origin.1 + f64::from(py - dy - y) / MIN;
            assert_eq!(c.at((px, py)), Some(51369));
        }
    }

    #[test]
    fn cursor_zoom_preserves_the_selected_node_and_pan_follows_the_drag() {
        for tree in ["1_0", "0_5"] {
            let mut c = chart(tree, &[51369]);
            let a = point(&c, 51369);
            let b = point(&c, 56061);
            assert_eq!(routes::name(tree, 51369), routes::name(tree, 56061));
            assert_eq!(c.at(a), Some(51369));
            assert_eq!(c.at(b), Some(56061));
            assert_eq!(c.at(((a.0 + b.0) / 2, (a.1 + b.1) / 2)), None);
            c.zoom(b, 1);
            assert!(c.scale > DEFAULT);
            assert_eq!(c.at(b), Some(56061));
            c.zoom(b, -1);
            assert_eq!(point(&c, 51369), a);
            c.pan(46, -65);
            assert_eq!(c.at((b.0 + 46, b.1 - 65)), Some(56061));
            for _ in 0..48 {
                c.zoom(c.centre(), 1);
            }
            assert_eq!(c.scale, MAX);
            for _ in 0..48 {
                c.zoom(c.centre(), -1);
            }
            assert_eq!(c.scale, MIN);
            c.pan(i32::MAX, i32::MIN);
            assert_eq!(c.origin, (c.bounds.0, c.bounds.3));
        }
    }

    #[test]
    fn highlights_change_the_chart_only_inside_the_logical_viewport() {
        let mut chart = chart("1_0", &[1207, 38323]);
        let points = [(1207, 0), (38323, 3), (22928, 4)];
        for scale in [1., 1.25, 2.] {
            let Some(mut c) = Canvas::new((640. * scale) as i32, (480. * scale) as i32, scale)
            else {
                panic!("test canvas")
            };
            c.fill((0, 0, 640, 480), 0x821737);
            let initial = c.fixture_pixels();
            chart.draw(&mut c, &points, &[], &[], None);
            let plain = c.fixture_pixels();
            assert!(plain != initial);
            chart.draw(&mut c, &points, &[], &[], Some(38323));
            let hover = c.fixture_pixels();
            assert!(plain != hover);
            let b = c.rect(AREA);
            for y in 0..c.h {
                let row = y * c.w;
                let inside = (b.top..b.bottom).contains(&y);
                for (a, z) in [(0, if inside { b.left } else { c.w }), (b.right, c.w)] {
                    let range = ((row + a) * 4) as usize..((row + z) * 4) as usize;
                    assert_eq!(initial[range.clone()], hover[range]);
                }
            }
            chart.pan(14, 0);
            assert!(chart.cache.borrow().is_none());
        }
    }

    #[test]
    fn marked_stop_paints_above_higher_id_owned_neighbour() {
        let (stop, owned) = (1207, 38323);
        assert!(stop < owned && routes::linked("1_0", stop).any(|id| id == owned));
        let mut c = chart("1_0", &[owned]);
        c.scale = MAX;
        c.move_to(
            c.nodes.iter().find(|n| n.id == stop).unwrap().x,
            c.nodes.iter().find(|n| n.id == stop).unwrap().y,
        );
        let (w, h) = (AREA.2, AREA.3);
        let mut u = chart("1_0", &[]);
        u.scale = MAX;
        u.origin = c.origin;
        let with_owned = c.paint(w, h, &[(stop, 4)], &[], &[], None);
        let without_owned = u.paint(w, h, &[(stop, 4)], &[], &[], None);
        let px = ((w / 2) + (h / 2) * w) as usize;
        assert_eq!(with_owned[px], without_owned[px]);
    }

    #[test]
    fn planned_edges_change_link_midpoint_and_invalidate_cache() {
        let c = chart("1_0", &[]);
        let a = point(&c, 1207);
        let b = point(&c, 38323);
        assert!(routes::linked("1_0", 1207).any(|id| id == 38323));
        let mid = (((a.0 + b.0) / 2 - AREA.0) + ((a.1 + b.1) / 2 - AREA.1) * AREA.2) as usize;
        let plain = c.paint(AREA.2, AREA.3, &[(1207, 0), (38323, 4)], &[], &[], None);
        let lit = c.paint(
            AREA.2,
            AREA.3,
            &[(1207, 0), (38323, 4)],
            &[(1207, 38323)],
            &[],
            None,
        );
        assert_ne!(plain[mid], lit[mid]);
        let mut canvas = Canvas::new(640, 480, 1.).unwrap();
        let points = [(1207, 0), (38323, 4)];
        let edges = [(1207, 38323)];
        c.draw(&mut canvas, &points, &[], &[], None);
        let before = canvas.fixture_pixels();
        c.draw(&mut canvas, &points, &edges, &[], None);
        let planned = canvas.fixture_pixels();
        assert!(before != planned);
        // Moving focus alone must repaint even when the route is unchanged.
        c.draw(&mut canvas, &points, &edges, &[38323, 1207], None);
        let focused = canvas.fixture_pixels();
        assert!(planned != focused);
        c.draw(&mut canvas, &points, &edges, &[1207, 38323], None);
        assert!(focused != canvas.fixture_pixels());
    }
}

//! On-demand, local distance checks. Hover uses the existing two-dimensional
//! mapping and the mouse pointer. It neither samples new pixels nor clicks a node.
use super::*;
use crate::{
    passives::Review,
    routes::{self, Route},
};

#[path = "journey.rs"]
mod journey;
pub(super) use journey::Local;
const ROWS: usize = 4;
const START_INK: u32 = 0x88e1c5;
const STEP_INK: u32 = 0xb2ddff;

// Draw the metalwork at the destination DPI. Cache only the current scale,
// so continuous hover redraws don't recreate DIBs or accumulate GDI handles.
type BossCache = std::collections::HashMap<(i32, u32), Canvas>;
thread_local! {
    static BOSSES: std::cell::RefCell<BossCache> = std::cell::RefCell::new(BossCache::new());
}

fn node_boss(c: &mut Canvas, x: i32, y: i32, diameter: i32, tint: u32) {
    const CLEAR: u32 = 0x010203;
    let pixels = (diameter as f64 * c.scale).round() as i32;
    let bounds = c.rect((x, y, 1, 1));
    let left = bounds.left - pixels / 2;
    let top = bounds.top - pixels / 2;
    if left < 0 || top < 0 || left + pixels > c.w || top + pixels > c.h {
        return;
    }
    BOSSES.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|_, img| img.scale == c.scale);
        let key = (diameter, tint);
        if let std::collections::hash_map::Entry::Vacant(slot) = cache.entry(key) {
            let Some(mut img) = Canvas::new(pixels, pixels, c.scale) else {
                return;
            };
            let radius = pixels as f32 / (2. * c.scale as f32);
            let stone = [
                (tint >> 16) as f32,
                ((tint >> 8) & 255) as f32,
                (tint & 255) as f32,
            ];
            let sample = |dx: f32, dy: f32| -> [f32; 3] {
                let r = dx.hypot(dy);
                let light = -0.54 * dx - 0.83 * dy;
                let peak = |v: f32| (1. - v.abs()).max(0.).powi(2);
                if r < 0.65 {
                    if diameter < 20 {
                        let glint = peak((dx + 0.22).hypot(dy + 0.26) / 0.32);
                        return stone.map(|v| v * (0.81 + light * 0.63 - r * 0.49) + glint * 178.);
                    }
                    // A concave enamel seat leaves the numeral on near-black.
                    let bounce = peak((r - 0.60) / 0.22) * (0.5 - light * 0.62);
                    return stone.map(|v| v * (0.055 + bounce * 0.34));
                }
                let angle = dy.atan2(dx);
                let lugs = (angle * 8.).cos().max(0.).powi(4);
                let outer = 0.91 + lugs * 0.075;
                if r > outer {
                    return [10., 12., 18.];
                }
                let t = (r - 0.65) / (outer - 0.65);
                let cut = (angle * if diameter >= 30 { 32. } else { 16. }).cos();
                let inner = peak((t - 0.14) / 0.21);
                let ridge = peak((t - 0.73) / 0.36);
                let copper = 0.18
                    + (0.74 - light * 0.57) * inner
                    + (0.92 + light * 0.67) * ridge
                    + peak((t - 0.40) / 0.23) * (0.22 + 0.19 * cut)
                    + lugs * (0.6 - t * 0.22);
                let shine = 126. * (ridge * light.max(0.).powi(3) + inner * (-light).max(0.));
                [
                    242. * copper + shine,
                    161. * copper + shine,
                    89. * copper + shine,
                ]
            };
            // Nine subpixel samples smooth the narrow engraved rings and prongs.
            let delta = 2. / (3. * pixels as f32);
            img.raster(|u, v| {
                let (x, y) = (u / radius - 1., v / radius - 1.);
                if x * x + y * y > 1. {
                    return CLEAR;
                }
                let mut sum = [0.; 3];
                for dy in [-delta, 0., delta] {
                    for dx in [-delta, 0., delta] {
                        let rgb = sample(x + dx, y + dy);
                        for i in 0..3 {
                            sum[i] += rgb[i].min(255.);
                        }
                    }
                }
                let [r, g, b] = sum.map(|v| (v / 9.).round() as u32);
                r << 16 | g << 8 | b
            });
            slot.insert(img);
        }
        c.blit_keyed(&cache[&key], left, top, CLEAR);
    });
}

fn engraved_rail(c: &Canvas, x: i32, y: i32, width: i32) {
    c.fill((x, y - 1, width, 3), 0x402215);
    c.fill((x, y, width, 1), 0xdb9352);
    for offset in [width / 3, width * 2 / 3] {
        c.fill((x + offset - 8, y, 16, 1), 0xf6cd84);
    }
    for centre in [x, x + width] {
        for dy in -3i32..=3 {
            let half = 3 - dy.abs();
            c.fill(
                (centre - half, y + dy, half * 2 + 1, 1),
                if dy <= 0 { GOLD } else { LINE },
            );
        }
        c.fill((centre - 1, y - 1, 3, 3), 0x422e18);
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cmd {
    Open,
    Plan,
    Owned,
    Include,
    Pick,
    Undo,
    Branch,
    Reset,
    Leg,
    Shift(i8),
    Marks,
    Select(u32),
    Hover,
    Hold,
    Steps,
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Plan,
    Leg,
    Hover,
    Held,
    Steps,
}
pub(super) struct Measure {
    mode: Mode,
    clear_pending: bool,
    plan: journey::Journey,
    map_scale: Option<f64>,
    visible: Vec<(u32, i32, i32)>,
    radius: i32,
    last: Option<(i32, i32)>,
    candidate: Option<(u32, Instant)>,
    selected: Option<(u32, Result<Route, &'static str>)>,
}

impl Measure {
    fn new(tree: &str, map: Option<&registration::Mapping>) -> Self {
        let radius = map.and_then(|m| m.notable_radius()).unwrap_or_default();
        let visible = routes::notables(tree)
            .iter()
            .filter_map(|(id, _)| {
                let (x, y) = map?.point(*id)?;
                Some((*id, x, y))
            })
            .collect::<Vec<_>>();
        Self {
            mode: Mode::Hover,
            clear_pending: false,
            plan: journey::Journey::default(),
            map_scale: None,
            visible,
            radius,
            last: None,
            candidate: None,
            selected: None,
        }
    }
    pub(super) fn heading(&self) -> &'static str {
        match self.mode {
            Mode::Plan => "ROUTE PLAN",
            Mode::Leg => "ROUTE STEPS",
            Mode::Steps => "PATH STEPS",
            _ => "PASSIVE DISTANCE",
        }
    }
    pub(super) fn moved(&mut self) {
        self.visible.clear();
        self.last = None;
        self.candidate = None;
        if self.mode == Mode::Hover {
            self.mode = if self.selected.is_some() {
                Mode::Held
            } else {
                Mode::Hover
            };
        }
    }
    fn hover(&mut self, p: POINT) -> Option<u32> {
        if self.mode != Mode::Hover || (self.candidate.is_none() && self.last == Some((p.x, p.y))) {
            return None;
        }
        self.last = Some((p.x, p.y));
        let (d, id) = self
            .visible
            .iter()
            .map(|&(id, x, y)| {
                let dx = i64::from(x) - i64::from(p.x);
                let dy = i64::from(y) - i64::from(p.y);
                (dx * dx + dy * dy, id)
            })
            .min()?;
        if d > i64::from(self.radius).pow(2)
            || self.selected.as_ref().is_some_and(|s| s.0 == id)
            || self.visible.iter().any(|&(other, x, y)| {
                other != id
                    && (i64::from(p.x) - i64::from(x)).pow(2)
                        + (i64::from(p.y) - i64::from(y)).pow(2)
                        <= d + 2
            })
        {
            self.candidate = None;
            return None;
        }
        // Don't change a measured route just because the pointer crosses a
        // different notable on the way back to Hold or Steps.
        if self.selected.is_some() {
            match self.candidate {
                Some((pending, since)) if pending == id => {
                    if since.elapsed() < Duration::from_millis(145) {
                        return None;
                    }
                }
                _ => {
                    self.candidate = Some((id, Instant::now()));
                    return None;
                }
            }
        }
        self.candidate = None;
        Some(id)
    }
}

#[derive(Clone)]
pub(super) struct Recall {
    mode: Mode,
    id: Option<u32>,
    plan: journey::Journey,
    map_scale: Option<f64>,
}
#[derive(Clone)]
pub(super) struct Choices {
    review: String,
    allocated: Vec<u32>,
    extra: bool,
    notables: bool,
    scroll: usize,
    active: bool,
    local_open: bool,
    recall: Option<Recall>,
}
impl Measure {
    fn remember(&self) -> Recall {
        Recall {
            mode: self.mode,
            id: self.selected.as_ref().map(|v| v.0),
            plan: self.plan.clone(),
            map_scale: self.map_scale,
        }
    }
    fn restore(&mut self, r: &Review, saved: Recall) {
        self.selected = saved.id.map(|id| (id, routes::find(r, id)));
        self.mode = match saved.mode {
            Mode::Hover if self.visible.is_empty() && self.selected.is_some() => Mode::Held,
            Mode::Steps if self.steps().is_none_or(|v| v.path.is_empty()) => Mode::Held,
            v => v,
        };
        self.plan = saved.plan;
        self.map_scale = saved.map_scale;
    }
}
impl App {
    pub(super) fn tree_choices(&self) -> Option<Choices> {
        if self.hud.confirm {
            return self.hud.pending.clone();
        }
        let r = self.profile.review.as_ref()?;
        let recall = self
            .hud
            .distance
            .as_ref()
            .map(Measure::remember)
            .or_else(|| self.hud.remembered.clone());
        let mut allocated: Vec<u32> = r.active_nodes.iter().map(|n| n.0).collect();
        allocated.sort_unstable();
        allocated.dedup();
        Some(Choices {
            review: r.tree.clone(),
            allocated,
            extra: self.hud.extra,
            notables: self.hud.notables,
            scroll: self.scroll,
            active: self.hud.distance.is_some(),
            local_open: self.map_open(),
            recall,
        })
    }
    pub(super) fn resume_tree_choices(&mut self) -> usize {
        let h = &mut self.hud;
        if h.confirm {
            return 0;
        }
        let Some(v) = h.pending.take() else {
            return 0;
        };
        let Some(r) = self.profile.review.as_ref().filter(|r| {
            let mut ids: Vec<u32> = r.active_nodes.iter().map(|n| n.0).collect();
            ids.sort_unstable();
            ids.dedup();
            r.tree == v.review && ids == v.allocated
        }) else {
            return 0;
        };
        h.extra = v.extra;
        h.notables = v.notables;
        if v.active {
            let mut d = Measure::new(&r.tree, h.map.as_ref());
            if let Some(s) = v.recall {
                d.restore(r, s);
            }
            if v.local_open {
                h.local = Some(Local::new(r, &d));
                h.spots.clear();
                h.distance = Some(d);
                return 0;
            }
            h.distance = Some(d);
            h.path_spots(r);
            return v.scroll;
        }
        h.remembered = v.recall;
        h.populate(&self.profile);
        0
    }
}
impl Hud {
    fn path_registration_hint(&self) -> Option<&'static str> {
        if self.moved {
            Some("Tree moved  ·  Rescan for rings")
        } else if self.map.is_none() {
            Some("Zoom out and rescan for rings")
        } else if self.spots_truncated {
            Some("First 90 rings shown  ·  Count is full")
        } else {
            None
        }
    }
    fn path_spots(&mut self, r: &Review) {
        self.badges.clear();
        self.active = None;
        self.spots.clear();
        self.spots_truncated = false;
        let (Some(d), Some(m)) = (self.distance.as_ref(), self.map.as_ref()) else {
            return;
        };
        let mut mark = |id: u32, level| {
            if let Some((x, y)) = m.point(id) {
                if self.spots.len() >= 90 {
                    self.spots_truncated = true;
                    return;
                }
                self.spots.push(Spot {
                    x,
                    y,
                    level,
                    title: routes::name(&r.tree, id).unwrap_or("Passive").into(),
                    lines: vec![],
                });
            }
        };
        if d.planning() {
            d.plan.spots(mark);
            return;
        }
        let Some((target, Ok(route))) = &d.selected else {
            return;
        };
        mark(*target, 4);
        if route.start != *target {
            mark(route.start, 0);
        }
        for &id in route.path.iter().filter(|&&id| id != *target) {
            mark(id, 3);
        }
    }
}

impl App {
    pub(crate) fn path_scroll_limit(&self) -> usize {
        let Some(d) = &self.hud.distance else {
            return 0;
        };
        let n = match d.mode {
            Mode::Steps | Mode::Leg => d.steps().map_or(0, |v| v.path.len()),
            _ => 0,
        };
        n.saturating_sub(ROWS)
    }
    pub(super) fn path_hover_tick(&mut self, p: POINT, inside: bool, click: bool) -> bool {
        if inside || click || self.moving.is_some() {
            // Time spent interacting with the panel must not count as dwell.
            if let Some(d) = self.hud.distance.as_mut() {
                d.candidate = None;
                d.last = None;
            }
            return false;
        }
        self.path_hover(p)
    }
    fn path_hover(&mut self, p: POINT) -> bool {
        let (Some(d), Some(r)) = (&mut self.hud.distance, &self.profile.review) else {
            return false;
        };
        let Some(id) = d.hover(p) else { return false };
        d.selected = Some((id, routes::find(r, id)));
        self.hud.path_spots(r);
        self.hud.mount(self.hwnd, self.test);
        self.note.clear();
        true
    }
    pub(crate) fn path_command(&mut self, cmd: Cmd) {
        if self.page != Page::Inspect || !self.hud.tree || self.hud.confirm || self.hud.aligning {
            return;
        }
        // A second click after entering Plan lands over Clear. Never
        // discard stops on the first press, even outside the repeat guard.
        if let Some(d) = self.hud.distance.as_mut() {
            if cmd == Cmd::Reset && d.mode == Mode::Plan && !d.clear_pending {
                d.clear_pending = true;
                self.end_pick();
                return;
            }
            d.clear_pending = false;
        }
        if cmd == Cmd::Pick {
            self.pick_toggle();
            return;
        }
        if !matches!(
            cmd,
            Cmd::Select(_) | Cmd::Undo | Cmd::Branch | Cmd::Shift(_)
        ) {
            self.end_pick();
        }
        let Some(r) = &self.profile.review else {
            return;
        };
        let h = &mut self.hud;
        self.scroll = 0;
        if cmd == Cmd::Marks {
            if let Some(d) = h.distance.take() {
                h.remembered = Some(d.remember());
            }
            h.populate(&self.profile);
            h.mount(self.hwnd, self.test);
            return;
        }
        if cmd == Cmd::Open {
            if routes::notables(&r.tree).is_empty() {
                self.note = "This tree version has no mapped nodes.".into();
                return;
            }
            let mut d = Measure::new(&r.tree, h.map.as_ref());
            if let Some(saved) = h.remembered.take() {
                d.restore(r, saved);
            }
            h.distance = Some(d);
        }
        let Some(d) = h.distance.as_mut() else {
            return;
        };
        if matches!(cmd, Cmd::Plan | Cmd::Include) || d.planning() {
            if let Err(e) = d.plan_cmd(r, cmd) {
                self.note = e.into();
            }
        } else {
            match cmd {
                Cmd::Select(id) => {
                    d.selected = Some((id, routes::find(r, id)));
                    d.mode = Mode::Held;
                }
                Cmd::Steps if d.steps().is_some_and(|v| !v.path.is_empty()) => d.mode = Mode::Steps,
                Cmd::Hover if !d.visible.is_empty() => {
                    d.last = None;
                    d.candidate = None;
                    d.mode = Mode::Hover;
                }
                Cmd::Hold => d.mode = Mode::Held,
                Cmd::Back => {
                    d.mode = if d.selected.is_some() {
                        Mode::Held
                    } else {
                        Mode::Hover
                    };
                }
                _ => (),
            }
        }
        let begin = matches!(cmd, Cmd::Owned | Cmd::Include)
            && self.note.is_empty()
            && h.map.is_some()
            && h.local.is_none()
            && !self.test;
        h.path_spots(r);
        h.mount(self.hwnd, self.test);
        if matches!(cmd, Cmd::Shift(_)) && self.map_open() {
            self.centre_route_map();
        }
        if begin {
            self.pick_toggle();
        }
    }
    fn path_nav(&mut self, c: &mut Canvas, len: usize, note: Option<&str>) {
        let offset = self.scroll.min(len.saturating_sub(ROWS));
        self.btn(c, (13, 181, 89, 31), "‹  Back", false, Act::Path(Cmd::Back));
        for (x, label, delta, enabled) in [
            (107, "‹", -(ROWS as i32), offset > 0),
            (273, "›", ROWS as i32, offset + ROWS < len),
        ] {
            let rect = (x, 181, 38, 31);
            if enabled {
                self.btn(c, rect, label, false, Act::Scroll(delta));
            } else {
                crate::controls::draw(c, x, 181, 38, 31, 0, 3);
                c.text(label, rect, 13, 0x998d7c, 5);
            }
        }
        let start = (offset + 1).min(len);
        let end = (offset + ROWS).min(len);
        let count = match len {
            0 => "No results".to_owned(),
            1 => "1 of 1".to_owned(),
            _ => format!("{start}–{end}  of  {len}"),
        };
        if let Some(sub) = note {
            let top = (147, 182, 124, 15);
            let bot = (147, 196, 124, 14);
            let top_sz = if c.fits(&count, top, 12, 5) { 12 } else { 11 };
            let bot_sz = if c.fits(sub, bot, 11, 5) { 11 } else { 10 };
            c.text(count, top, top_sz, GOLD, 5);
            c.text(sub, bot, bot_sz, START_INK, 5);
        } else {
            let area = (145, 181, 128, 31);
            let sz = if c.fits(&count, area, 13, 5) { 13 } else { 11 };
            c.text(count, area, sz, GOLD, 5);
        }
    }
    fn path_steps(&mut self, c: &mut Canvas) {
        let (Some(d), Some(r)) = (&self.hud.distance, &self.profile.review) else {
            return;
        };
        let Some(route) = d.steps() else {
            return;
        };
        let from = routes::name(&r.tree, route.start).unwrap_or("Allocated node");
        c.fill((44, 73, 258, 1), LINE);
        node_boss(c, 30, 59, 18, START_INK);
        let area = (84, 44, 158, 30);
        let size = (11..=14)
            .rev()
            .find(|&n| c.fits(from, area, n, 4))
            .unwrap_or(11);
        c.text("From", (41, 44, 38, 30), 12, FG, 1);
        c.text(from, area, size, START_INK, 4);
        c.text(format!("#{}", route.start), (243, 44, 59, 30), 12, FG, 2);
        let offset = self.scroll.min(route.path.len().saturating_sub(ROWS));
        for (i, &id) in route.path.iter().skip(offset).take(ROWS).enumerate() {
            let idx = offset + i;
            let y = 76 + i as i32 * 26;
            let name = routes::name(&r.tree, id).unwrap_or("Passive");
            let kind = routes::kind(&r.tree, id);
            let last = idx + 1 == route.path.len();
            if i != 0 {
                c.fill((49, y - 1, 253, 1), 0x42372e);
            }
            let accent = if last { GOLD } else { STEP_INK };
            if last {
                c.image("row2", (47, y, 264, 25));
                c.frame((47, y, 264, 25), 0x92613d);
            }
            // Connect consecutive numbered sockets. Leave the bottom of the
            // destination closed, including on the last page of a long path.
            let top = if idx == 0 { 68 } else { y };
            c.fill((29, top, 3, y + if last { 12 } else { 26 } - top), 0x593f22);
            c.fill((30, top, 1, y + if last { 12 } else { 26 } - top), GOLD);
            node_boss(c, 30, y + 12, 24, accent);
            let step = (idx + 1).to_string();
            let cap = if idx < 9 {
                13
            } else if idx < 99 {
                11
            } else {
                9
            };
            let step_size = (9..=cap)
                .rev()
                .find(|&n| c.fits(&step, (23, y, 14, 24), n, 5))
                .unwrap_or(9);
            c.text(step, (16, y, 28, 24), step_size, accent, 5);
            let show_id = c.fits(name, (53, y, 118, 25), 12, 4);
            let area = (53, y, if show_id { 118 } else { 180 }, 25);
            let size = (11..=13)
                .rev()
                .find(|&n| c.fits(name, area, n, 4))
                .unwrap_or(11);
            c.text(name, area, size, if last { GOLD } else { FG }, 4);
            if show_id {
                c.text(format!("#{id}"), (172, y, 59, 25), 12, DUST, 2);
            }
            let duplicate = !show_id
                && route
                    .path
                    .iter()
                    .any(|&other| other != id && routes::name(&r.tree, other) == Some(name));
            let tag = if duplicate {
                format!("#{id}")
            } else {
                kind.to_owned()
            };
            c.fill((239, y + 5, 1, 15), LINE);
            c.text(
                tag,
                (241, y, 62, 25),
                12,
                if last {
                    GOLD
                } else if kind == "Travel" {
                    accent
                } else if kind == "Small" {
                    GREEN
                } else {
                    FG
                },
                2,
            );
        }
        let len = route.path.len();
        let nav_note = if d.mode == Mode::Leg && len > 3 {
            let owned = route.allocated(r);
            match (owned, d.plan.revisits_origin(r, route)) {
                (0, false) => None,
                (n, false) => Some(format!("{n} already owned")),
                (0, true) => Some("Start excluded".to_owned()),
                (n, true) => Some(format!("{n} owned + start")),
            }
        } else {
            None
        };
        if len <= 3 {
            let y = 76 + 26 * len as i32;
            c.image("rule", (40, y + 1, 244, 5));
            let summary = if d.mode == Mode::Leg {
                let owned = route.allocated(r);
                let unit = if len == 1 { "step" } else { "steps" };
                match (owned, d.plan.revisits_origin(r, route)) {
                    (n, false) => format!("{len} {unit}   ·   {n} already allocated"),
                    (0, true) => format!("{len} {unit}   ·   start excluded"),
                    (n, true) => format!("{len} {unit}   ·   {n} allocated + start"),
                }
            } else if len == 1 {
                "1 new point".to_string()
            } else {
                format!("{len} new points")
            };
            c.text(summary, (13, y + 5, 298, 20), 13, GOLD, 5);
        }
        self.path_nav(c, len, nav_note.as_deref());
    }
    pub(super) fn path_panel(&mut self, c: &mut Canvas) {
        let (Some(d), Some(r)) = (&self.hud.distance, &self.profile.review) else {
            return;
        };
        match d.mode {
            Mode::Plan => {
                self.journey_panel(c);
                return;
            }
            Mode::Steps | Mode::Leg => {
                self.path_steps(c);
                return;
            }
            _ => (),
        }
        let hover = d.mode == Mode::Hover;
        let can_hover = !d.visible.is_empty();
        let mut steps = false;
        if let Some((id, result)) = &d.selected {
            let name = routes::name(&r.tree, *id).unwrap_or("Unknown notable");
            let area = (34, 42, 256, 27);
            let size = (11..=17)
                .rev()
                .find(|&n| c.fits(name, area, n, 5))
                .unwrap_or(11);
            if c.fits(name, area, size, 5) {
                node_boss(c, 24, 55, 15, GOLD);
                node_boss(c, 300, 55, 15, GOLD);
                c.text(name, area, size, FG, 5);
            } else {
                c.text(name, (14, 42, 296, 27), size, FG, 5);
            }
            match result {
                Ok(route) => {
                    steps = !route.path.is_empty();
                    let total = route.path.len();
                    engraved_rail(c, 28, 91, 268);
                    for (i, (num, caption, ink)) in [
                        (total, "New points", GOLD),
                        (route.travel, "Travel (+5)", STEP_INK),
                        (route.small, "Small nodes", GREEN),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let x = 14 + 99 * i as i32;
                        let text = num.to_string();
                        let cap = if num >= 100 {
                            13
                        } else if num >= 10 {
                            17
                        } else if i == 0 {
                            22
                        } else {
                            19
                        };
                        let cavity = if i == 0 {
                            (x + 37, 76, 24, 30)
                        } else {
                            (x + 38, 76, 22, 30)
                        };
                        let size = (9..=cap)
                            .rev()
                            .find(|&n| c.fits(&text, cavity, n, 5))
                            .unwrap_or(9);
                        node_boss(c, x + 49, 91, if i == 0 { 42 } else { 38 }, ink);
                        c.text(text, (x, 76, 98, 30), size, ink, 5);
                        c.text(caption, (x, 113, 98, 17), 13, FG, 5);
                    }
                    let rest = total.saturating_sub(route.travel + route.small + 1);
                    let caption = if total == 0 {
                        "Already allocated in this build".to_owned()
                    } else if rest == 0 {
                        "Total includes the destination".into()
                    } else {
                        format!(
                            "Includes the target and {rest} other {}",
                            if rest == 1 { "node" } else { "nodes" }
                        )
                    };
                    c.text(caption, (13, 130, 298, 23), 13, FG, 1);
                    let status: String = if let Some(hint) = self.hud.path_registration_hint() {
                        hint.into()
                    } else if self.hud.map.as_ref().and_then(|m| m.point(*id)).is_none() {
                        "Destination outside this view".into()
                    } else if d.plan.has_stop(*id) {
                        "Already in plan  ·  Resume to add stops".into()
                    } else if d.plan.ready() {
                        "Plan + adds this stop to your plan".into()
                    } else if hover {
                        "Plan + keeps this stop and adds more".into()
                    } else {
                        "Plan + keeps the highlighted route".into()
                    };
                    let status = if self.hud.map.is_none() && host::tree_unavailable() {
                        "Passive shortcut unavailable".into()
                    } else {
                        status
                    };
                    c.image("frieze", (13, 153, 298, 24));
                    let area = (27, 153, 270, 24);
                    let size = if c.fits(&status, area, 13, 5) { 13 } else { 12 };
                    c.text(status, area, size, GOLD, 5);
                }
                Err(msg) => {
                    c.text(msg, (22, 84, 280, 85), 13, AMBER, 17);
                }
            }
        } else {
            engraved_rail(c, 74, 62, 176);
            for (x, ink) in [
                (100, START_INK),
                (141, STEP_INK),
                (182, STEP_INK),
                (223, GOLD),
            ] {
                node_boss(c, x, 62, if ink == GOLD { 19 } else { 15 }, ink);
            }
            c.text(
                if can_hover {
                    "Hover a notable"
                } else {
                    "Rescan for in-game rings"
                },
                (14, 76, 296, 24),
                15,
                GOLD,
                5,
            );
            c.text(
                if can_hover {
                    "See the fewest new points from your build."
                } else {
                    "Show several branches of allocated nodes."
                },
                (15, 100, 294, 20),
                13,
                FG,
                1,
            );
            c.image("rule", (44, 122, 236, 5));
            c.text(
                if can_hover {
                    "Plan a route between nodes"
                } else {
                    "Plan on your saved tree"
                },
                (14, 128, 296, 23),
                15,
                START_INK,
                5,
            );
            c.text(
                if can_hover {
                    "Continue from your last stop or the nearest node."
                } else {
                    "Choose Plan route. No scan needed."
                },
                (14, 152, 296, 21),
                13,
                FG,
                1,
            );
        }
        let selected = d.selected.is_some();
        let resume = d.selected.as_ref().is_some_and(|p| d.plan.has_stop(p.0));
        let keep = !resume && d.selected.as_ref().is_some_and(|p| p.1.is_ok());
        if selected {
            self.btn(
                c,
                (13, 181, 70, 31),
                "‹ Marks",
                false,
                Act::Path(Cmd::Marks),
            );
            if can_hover {
                self.btn(
                    c,
                    (86, 181, 83, 31),
                    if hover { "Hold" } else { "Hover" },
                    false,
                    Act::Path(if hover { Cmd::Hold } else { Cmd::Hover }),
                );
            } else {
                self.btn(c, (86, 181, 83, 31), "Rescan", false, Act::Rescan);
            }
            if steps {
                self.btn(c, (172, 181, 68, 31), "Steps", false, Act::Path(Cmd::Steps));
            } else {
                crate::controls::draw(c, 172, 181, 68, 31, 0, 3);
                c.text("Steps", (172, 181, 68, 31), 13, DUST, 5);
            }
            self.btn(
                c,
                (243, 181, 68, 31),
                if keep {
                    "Plan +"
                } else if resume {
                    "Resume"
                } else {
                    "Plan"
                },
                true,
                Act::Path(if keep { Cmd::Include } else { Cmd::Plan }),
            );
        } else {
            self.btn(
                c,
                (12, 181, 79, 31),
                "‹ Marks",
                false,
                Act::Path(Cmd::Marks),
            );
            self.btn(c, (94, 181, 102, 31), "Rescan", false, Act::Rescan);
            self.btn(
                c,
                (199, 181, 113, 31),
                "Plan route",
                true,
                Act::Path(Cmd::Plan),
            );
        }
        if !self.note.is_empty() {
            c.image("row2", (13, 127, 298, 48));
            c.text(&self.note, (17, 131, 290, 42), 12, GOLD, 17);
        }
    }
    #[cfg(test)]
    pub(super) fn distance_previews(&mut self, folder: &Path, c: &mut Canvas) {
        let Some(r) = &self.profile.review else {
            return;
        };
        let mut chosen = None;
        for &(id, _) in routes::notables(&r.tree).iter().take(80) {
            if let Ok(route) = routes::find(r, id) {
                if (4..=10).contains(&route.path.len()) && route.travel > 0 && route.small > 0 {
                    chosen = Some(id);
                    break;
                }
            }
        }
        let Some(id) = chosen else { return };
        self.act(Act::Path(Cmd::Open));
        self.render(c);
        c.save(&folder.join("DistanceHome.png"));
        self.act(Act::Path(Cmd::Select(id)));
        self.render(c);
        c.save(&folder.join("Distance.png"));
        self.act(Act::Path(Cmd::Steps));
        self.render(c);
        c.save(&folder.join("PathSteps.png"));
        self.act(Act::Path(Cmd::Back));
        self.act(Act::Path(Cmd::Plan));
        self.render(c);
        c.save(&folder.join("RouteStart.png"));
        for node in [1207, 6544, 27373] {
            self.act(Act::Path(Cmd::Select(node)));
        }
        self.render(c);
        c.save(&folder.join("RoutePlan.png"));
        self.act(Act::Path(Cmd::Leg));
        self.render(c);
        c.save(&folder.join("RouteSteps.png"));
    }
}

#[cfg(test)]
pub(in crate::marks) mod tests {
    use super::*;
    include!("plan_preview.rs");
    include!("map_tests.rs");
    include!("rescan_tests.rs");
    pub(in crate::marks) fn example(aligned: bool) -> App {
        let mut a = App::new(true);
        a.profile.review = Some(Review {
            tree: "1_0".into(),
            active_nodes: vec![(703, "North".into()), (327, "South".into())],
            ..Default::default()
        });
        a.hud.tree = true;
        a.hud.rect = (-1920, -180, 1920, 1080);
        a.hud.prepare(&a.profile);
        if aligned {
            let v = registration::View::manual_only(a.hud.rect);
            let anchor = |id| {
                let (x, y) = registration::position("1_0", id).unwrap();
                (
                    id,
                    -960 + ((x - 6000.) * 0.145).round() as i32,
                    306 + ((y + 7200.) * 0.145).round() as i32,
                )
            };
            a.hud.map = Some(v.manual("1_0", anchor(703), anchor(327)).unwrap());
            a.hud.view = Some(v);
        }
        a.page = Page::Inspect;
        a.visible = true;
        a.locked = true;
        a
    }
    fn at(a: &App) -> u32 {
        a.hud
            .distance
            .as_ref()
            .unwrap()
            .selected
            .as_ref()
            .unwrap()
            .0
    }
    #[test]
    fn rescan_keeps_ids_and_flags_but_rebuilds_screen_positions() {
        let mut a = example(true);
        let id = Measure::new("1_0", a.hud.map.as_ref()).visible[0].0;
        a.hud.extra = true;
        a.act(Act::Path(Cmd::Open));
        a.act(Act::Path(Cmd::Select(id)));
        assert!(!a.hud.spots.is_empty());
        let saved = a.tree_choices();
        a.hud = Hud {
            tree: true,
            confirm: true,
            pending: saved,
            ..Default::default()
        };
        a.resume_tree_choices();
        assert!(a.hud.distance.is_none());
        a.act(Act::ConfirmTree);
        assert!(a.hud.spots.is_empty() && a.hud.extra);
        assert_eq!(at(&a), id);
        assert!(a.hud.path_registration_hint().unwrap().contains("rescan"));
        a.act(Act::Path(Cmd::Marks));
        let mut again = example(true);
        again.hud.pending = a.tree_choices();
        again.resume_tree_choices();
        again.act(Act::Path(Cmd::Open));
        assert_eq!(at(&again), id);
        assert!(again.hud.spots.iter().any(|s| s.level == 4));
        again.inspect_refresh();
        assert!(
            again.hud.remembered.is_none()
                && again.hud.pending.is_none()
                && again.hud.distance.is_none()
        );
    }
    #[test]
    fn explicit_route_keeps_stops_after_pan_rescan_and_marks() {
        let mut a = example(true);
        let old = serde_json::to_vec(&a.profile).unwrap();
        for cmd in [
            Cmd::Open,
            Cmd::Plan,
            Cmd::Select(1207),
            Cmd::Select(6544),
            Cmd::Leg,
        ] {
            a.act(Act::Path(cmd));
            assert_controls(&mut a);
        }
        a.scroll(300);
        assert_eq!(a.scroll, 2);
        assert!(a.tree_moved());
        let mut b = example(false);
        b.hud.pending = a.tree_choices();
        b.scroll = b.resume_tree_choices();
        assert_eq!(b.scroll, 2);
        assert!(b.hud.spots.is_empty());
        assert_eq!(
            b.hud.distance.as_ref().unwrap().steps().unwrap().path.len(),
            6
        );
        for cmd in [
            Cmd::Back,
            Cmd::Select(27373),
            Cmd::Shift(-1),
            Cmd::Shift(1),
            Cmd::Branch,
            Cmd::Undo,
            Cmd::Reset,
            Cmd::Back,
            Cmd::Marks,
        ] {
            b.act(Act::Path(cmd));
            assert_controls(&mut b);
        }
        assert_eq!(serde_json::to_vec(&b.profile).unwrap(), old);
    }
    #[test]
    fn clearing_a_route_requires_two_deliberate_presses() {
        let mut a = example(true);
        for cmd in [
            Cmd::Open,
            Cmd::Plan,
            Cmd::Select(1207),
            Cmd::Select(6544),
            Cmd::Reset,
        ] {
            a.act(Act::Path(cmd));
        }
        let d = a.hud.distance.as_ref().unwrap();
        assert!(d.clear_pending && d.plan.step_route().is_some());
        a.act(Act::Path(Cmd::Branch));
        assert!(!a.hud.distance.as_ref().unwrap().clear_pending);
        a.act(Act::Path(Cmd::Reset));
        a.act(Act::Path(Cmd::Reset));
        let d = a.hud.distance.as_ref().unwrap();
        assert!(!d.clear_pending && d.plan.step_route().is_none());
    }

    #[test]
    fn interrupted_hover_requires_a_fresh_dwell_at_the_same_point() {
        for (inside, click, moving) in [
            (true, false, None),
            (false, true, None),
            (false, false, Some((1, 1))),
        ] {
            let mut a = example(true);
            a.act(Act::Path(Cmd::Open));
            let points = &a.hud.distance.as_ref().unwrap().visible;
            let (first, x, y) = points[0];
            let (next, nx, ny) = points[1];
            let target = POINT { x: nx, y: ny };
            assert!(a.path_hover_tick(POINT { x, y }, false, false));
            assert!(!a.path_hover_tick(target, false, false));
            let age_candidate = |app: &mut App| {
                let d = app.hud.distance.as_mut().unwrap();
                d.candidate.as_mut().unwrap().1 -= Duration::from_millis(150);
            };
            age_candidate(&mut a);
            a.moving = moving;
            assert!(!a.path_hover_tick(target, inside, click));
            a.moving = None;
            assert!(!a.path_hover_tick(target, false, false));
            assert_eq!(at(&a), first);
            age_candidate(&mut a);
            assert!(a.path_hover_tick(target, false, false));
            assert_eq!(at(&a), next);
        }
    }
    #[test]
    fn live_hover_is_only_for_notables_and_is_stable_between_targets() {
        let mut a = example(true);
        let old = serde_json::to_vec(&a.profile).unwrap();
        a.act(Act::Path(Cmd::Open));
        let points = a.hud.distance.as_ref().unwrap().visible.clone();
        assert!(points.len() > 5);
        let (id, x, y) = points[0];
        assert!(a.path_hover(POINT { x, y }));
        assert_eq!(at(&a), id);
        assert!(a
            .hud
            .spots
            .iter()
            .any(|m| m.x == x && m.y == y && m.level == 4));
        assert!(!a.path_hover(POINT { x, y }));
        assert!(!a.path_hover(POINT { x: 10, y: 10 }));
        assert_eq!(at(&a), id);
        let (next, x, y) = points[1];
        a.act(Act::Path(Cmd::Hold));
        assert!(!a.path_hover(POINT { x, y }));
        a.act(Act::Path(Cmd::Hover));
        assert!(!a.path_hover(POINT { x, y }));
        assert_eq!(at(&a), id);
        assert!(!a.path_hover(POINT { x: 10, y: 10 }));
        assert!(a.hud.distance.as_ref().unwrap().candidate.is_none());
        assert!(!a.path_hover(POINT { x, y }));
        a.hud
            .distance
            .as_mut()
            .unwrap()
            .candidate
            .as_mut()
            .unwrap()
            .1 -= Duration::from_millis(150);
        assert!(a.path_hover(POINT { x, y }));
        assert_eq!(at(&a), next);
        assert!(a.tree_moved());
        assert!(a.visible && a.hud.spots.is_empty() && a.hud.map.is_none());
        assert!(!a.path_hover(POINT { x, y }));
        a.act(Act::Path(Cmd::Marks));
        assert!(a.hud.distance.is_none() && a.hud.spots.is_empty());
        assert_eq!(serde_json::to_vec(&a.profile).unwrap(), old);
    }
    #[test]
    fn distance_requires_a_tree_session() {
        let mut a = example(false);
        a.hud.confirm = true;
        a.act(Act::Path(Cmd::Open));
        assert!(a.hud.distance.is_none());
        a.hud.confirm = false;
        a.hud.tree = false;
        a.act(Act::Path(Cmd::Open));
        assert!(a.hud.distance.is_none());
    }
    fn assert_controls(a: &mut App) {
        for scale in [0.80, 1., 1.25, 1.5, 2.] {
            let mut c = Canvas::new((324. * scale) as i32, (225. * scale) as i32, scale).unwrap();
            a.render(&mut c);
            for (i, &((x, y, w, h), act)) in a.actions.iter().enumerate() {
                assert!(x >= 0 && x + w <= 324 && y >= 0 && y + h <= 225, "{act:?}");
                if act == Act::Drag {
                    continue;
                }
                for &((l, t, r, b), prev) in &a.actions[..i] {
                    if prev != Act::Drag {
                        assert!(
                            x + w <= l || l + r <= x || y + h <= t || t + b <= y,
                            "{act:?} and {prev:?}"
                        )
                    }
                }
            }
        }
    }
    #[test]
    fn distance_panels_and_path_paging_across_scales() {
        let mut a = example(true);
        assert_controls(&mut a);
        a.act(Act::Path(Cmd::Open));
        assert_controls(&mut a);
        a.act(Act::Path(Cmd::Select(routes::notables("1_0")[0].0)));
        assert_controls(&mut a);
        a.act(Act::Path(Cmd::Steps));
        a.scroll(10000);
        assert_eq!(a.scroll, a.path_scroll_limit());
        assert_controls(&mut a);
        a.act(Act::Path(Cmd::Back));
        assert_controls(&mut a);
        let id = at(&a);
        a.profile
            .review
            .as_mut()
            .unwrap()
            .active_nodes
            .push((id, "Owned".into()));
        a.act(Act::Path(Cmd::Select(id)));
        assert_controls(&mut a);
        assert!(!a.actions.iter().any(|p| p.1 == Act::Path(Cmd::Steps)));
        a.act(Act::Path(Cmd::Marks));
        assert_controls(&mut a);
    }
    #[test]
    fn offscreen_steps_do_not_starve_onscreen_spots_and_cap_flags_truncation() {
        let mut a = example(true);
        let r = a.profile.review.clone().unwrap();
        let map = a.hud.map.as_ref().unwrap();
        let (mut inside, mut outside) = (Vec::new(), Vec::new());
        for &(id, _) in routes::selectable("1_0") {
            if map.point(id).is_some() {
                inside.push(id);
            } else {
                outside.push(id);
            }
        }
        assert!(outside.len() >= 5 && inside.len() >= 94);
        let (target, start) = (inside[0], inside[1]);

        a.act(Act::Path(Cmd::Open));
        let mut path: Vec<u32> = outside
            .iter()
            .copied()
            .take(5)
            .chain(inside.iter().copied().skip(2).take(88))
            .collect();
        path.push(target);
        a.hud.distance.as_mut().unwrap().selected = Some((
            target,
            Ok(Route {
                start,
                path,
                travel: 0,
                small: 0,
            }),
        ));
        a.hud.path_spots(&r);
        assert_eq!(a.hud.spots.len(), 90);
        assert!(!a.hud.spots_truncated);

        let mut long_path: Vec<u32> = inside.iter().copied().skip(2).take(90).collect();
        long_path.push(target);
        a.hud.distance.as_mut().unwrap().selected = Some((
            target,
            Ok(Route {
                start,
                path: long_path,
                travel: 0,
                small: 0,
            }),
        ));
        a.hud.path_spots(&r);
        assert_eq!(a.hud.spots.len(), 90);
        assert!(a.hud.spots_truncated);
        assert!(a.hud.path_registration_hint().unwrap().contains("90"));
    }
    #[test]
    fn resume_tree_choices_rejects_changed_allocations_on_same_tree() {
        let mut a = example(true);
        a.act(Act::Path(Cmd::Open));
        a.act(Act::Path(Cmd::Plan));
        a.act(Act::Path(Cmd::Select(1207)));
        a.act(Act::Path(Cmd::Select(6544)));
        let saved = a.tree_choices();
        let mut changed = example(true);
        changed
            .profile
            .review
            .as_mut()
            .unwrap()
            .active_nodes
            .push((38323, "Travel".into()));
        changed.hud.pending = saved;
        changed.resume_tree_choices();
        assert!(changed.hud.distance.is_none());
    }
    #[test]
    fn path_steps_page_two_omits_from_connector_and_fits_three_digit_steps() {
        let mut a = example(true);
        for cmd in [
            Cmd::Open,
            Cmd::Plan,
            Cmd::Select(1207),
            Cmd::Select(6544),
            Cmd::Leg,
        ] {
            a.act(Act::Path(cmd));
        }
        let is_gold_rail = |app: &mut App| {
            let mut c = Canvas::new(324, 225, 1.).unwrap();
            app.render(&mut c);
            let px = c.fixture_pixels();
            let i = (72 * 324 + 30) * 4;
            (px[i], px[i + 1], px[i + 2]) == (0x94, 0xd5, 0xf0)
        };
        assert_eq!(a.scroll, 0);
        assert!(is_gold_rail(&mut a));
        a.scroll(4);
        assert_eq!(a.scroll, 2);
        assert!(!is_gold_rail(&mut a));

        let mut c = Canvas::new(324, 225, 1.).unwrap();
        let step_size = |c: &mut Canvas, n: usize| {
            let s = (n + 1).to_string();
            let cap = if n < 9 {
                13
            } else if n < 99 {
                11
            } else {
                9
            };
            (9..=cap)
                .rev()
                .find(|&sz| c.fits(&s, (23, 76, 14, 24), sz, 5))
                .unwrap_or(9)
        };
        assert_eq!(step_size(&mut c, 0), 13);
        assert_eq!(step_size(&mut c, 9), 11);
        assert_eq!(step_size(&mut c, 99), 9);
    }
    #[test]
    fn steps_command_and_restore_ignore_empty_paths() {
        let mut a = example(true);
        a.profile
            .review
            .as_mut()
            .unwrap()
            .active_nodes
            .push((6544, "Burning Strikes".into()));
        let r = a.profile.review.clone().unwrap();
        a.act(Act::Path(Cmd::Open));
        a.act(Act::Path(Cmd::Select(6544)));
        assert!(a
            .hud
            .distance
            .as_ref()
            .unwrap()
            .steps()
            .unwrap()
            .path
            .is_empty());
        a.act(Act::Path(Cmd::Steps));
        assert_eq!(a.hud.distance.as_ref().unwrap().mode, Mode::Held);
        let mut d = Measure::new(&r.tree, None);
        d.restore(
            &r,
            Recall {
                mode: Mode::Steps,
                id: Some(6544),
                plan: journey::Journey::default(),
                map_scale: None,
            },
        );
        assert_eq!(d.mode, Mode::Held);
    }
}

//! A temporary passive plan. Never persisted, never sent to the game.
use super::*;
use std::collections::HashSet;

#[derive(Clone)]
struct Leg {
    to: u32,
    route: Route,
    branch: bool,
}

#[derive(Default, Clone)]
pub(super) struct Journey {
    // A named origin is assumed available when measuring a detached segment.
    origin: Option<u32>,
    build: bool,
    branch: bool,
    legs: Vec<Leg>,
    index: usize,
}

impl Journey {
    pub(super) fn ready(&self) -> bool {
        self.build || self.origin.is_some()
    }
    pub(super) fn has_stop(&self, id: u32) -> bool {
        self.origin == Some(id) || self.legs.iter().any(|leg| leg.to == id)
    }
    fn tail(&self) -> Option<u32> {
        self.legs.last().map(|v| v.to).or(self.origin)
    }
    fn planned(&self) -> impl Iterator<Item = u32> + '_ {
        self.origin
            .into_iter()
            .chain(self.legs.iter().flat_map(|l| l.route.path.iter().copied()))
    }
    pub(super) fn total(&self, r: &Review) -> usize {
        let owned: HashSet<_> = r
            .active_nodes
            .iter()
            .map(|v| v.0)
            .chain(self.origin)
            .collect();
        self.planned()
            .filter(|id| !owned.contains(id))
            .collect::<HashSet<_>>()
            .len()
    }
    pub(super) fn revisits_origin(&self, r: &Review, route: &Route) -> bool {
        self.origin.is_some_and(|start| {
            route.path.contains(&start) && !r.active_nodes.iter().any(|&(owned, _)| owned == start)
        })
    }
    fn push(&mut self, r: &Review, to: u32) -> Result<(), &'static str> {
        if !self.ready() {
            routes::between(r, to, to)?;
            self.origin = Some(to);
            return Ok(());
        }
        if self.legs.len() >= 64 {
            return Err("64 stops reached. Undo or start a new plan.");
        }
        if self.tail() == Some(to) {
            return Err("Already here. Choose another node.");
        }
        let branch = self.branch || self.tail().is_none();
        let route = match self.tail().filter(|_| !branch) {
            Some(from) => routes::between(r, from, to)?,
            None => routes::extend(r, &self.planned().collect::<Vec<_>>(), to)?,
        };
        self.index = self.legs.len();
        self.legs.push(Leg { to, route, branch });
        Ok(())
    }
    pub(super) fn step_route(&self) -> Option<&Route> {
        self.legs.get(self.index).map(|l| &l.route)
    }
    pub(super) fn edges(&self) -> Vec<(u32, u32)> {
        let mut edges = Vec::new();
        for leg in &self.legs {
            let mut prev = leg.route.start;
            for &id in &leg.route.path {
                edges.push((prev.min(id), prev.max(id)));
                prev = id;
            }
        }
        edges.sort_unstable();
        edges.dedup();
        edges
    }
    pub(super) fn spots(&self, mut mark: impl FnMut(u32, u8)) {
        let mut seen = HashSet::new();
        let mut place = |id, level| {
            if seen.insert(id) {
                mark(id, level)
            }
        };
        let active = self.legs.get(self.index);
        if let Some(leg) = active {
            place(leg.to, 4);
        }
        for leg in &self.legs {
            place(leg.to, 4);
        }
        if let Some(leg) = active {
            place(leg.route.start, 0);
        }
        if let Some(start) = self.origin {
            place(start, 0);
        }
        for leg in &self.legs {
            place(leg.route.start, 0);
        }
        if let Some(leg) = active {
            for &id in &leg.route.path {
                place(id, 3);
            }
        }
        for leg in self.legs.iter().rev() {
            for &id in &leg.route.path {
                place(id, 3);
            }
        }
    }
}

impl Measure {
    pub(super) fn plan_cmd(&mut self, r: &Review, cmd: Cmd) -> Result<(), &'static str> {
        let p = &mut self.plan;
        match cmd {
            Cmd::Plan => self.mode = Mode::Plan,
            Cmd::Include => {
                let Some((target, Ok(route))) = &self.selected else {
                    return Err("Hover a node to plan from it.");
                };
                // Even a full plan must reopen so Undo remains reachable.
                self.mode = Mode::Plan;
                if !p.ready() {
                    p.branch = false;
                    if route.path.is_empty() {
                        p.origin = Some(*target);
                    } else {
                        p.build = true;
                        p.legs.push(Leg {
                            to: *target,
                            route: route.clone(),
                            branch: true,
                        });
                        p.index = 0;
                    }
                } else if !p.has_stop(*target) {
                    // The held measurement survives Back. Only an explicit
                    // selection in the planner should add a return leg.
                    p.push(r, *target)?;
                }
            }
            Cmd::Owned if !p.ready() => {
                // Use the same main-tree membership as routes::extend. Without
                // a source every later destination fails until the user resets.
                if !r
                    .active_nodes
                    .iter()
                    .any(|&(id, _)| routes::name(&r.tree, id).is_some())
                {
                    return Err("No allocated main-tree nodes. Pick a start instead.");
                }
                p.build = true;
                p.branch = true;
            }
            Cmd::Select(id) if self.mode == Mode::Plan => {
                self.mode = Mode::Plan;
                p.push(r, id)?;
            }
            Cmd::Branch => {
                p.branch = !p.branch;
            }
            Cmd::Undo => {
                if p.legs.pop().is_none() {
                    *p = Journey::default();
                }
                p.index = p.legs.len().saturating_sub(1);
            }
            Cmd::Reset => {
                *p = Journey::default();
                self.selected = None;
                self.candidate = None;
                self.last = None;
            }
            Cmd::Leg if p.step_route().is_some_and(|path| !path.path.is_empty()) => {
                self.mode = Mode::Leg
            }
            Cmd::Shift(i) => {
                p.index = p
                    .index
                    .saturating_add_signed(i as isize)
                    .min(p.legs.len().saturating_sub(1))
            }
            Cmd::Back if self.mode == Mode::Plan => {
                self.mode = if self.selected.is_some() {
                    Mode::Held
                } else {
                    Mode::Hover
                };
            }
            Cmd::Back => self.mode = Mode::Plan,
            _ => (),
        }
        Ok(())
    }
    pub(super) fn planning(&self) -> bool {
        matches!(self.mode, Mode::Plan | Mode::Leg)
    }
    #[cfg(test)]
    pub(in crate::marks) fn planned_steps(&self) -> Option<&Route> {
        self.plan.step_route()
    }
    pub(super) fn steps(&self) -> Option<&Route> {
        if self.mode == Mode::Leg {
            self.plan.step_route()
        } else {
            self.selected.as_ref().and_then(|v| v.1.as_ref().ok())
        }
    }
}

fn pick_at(tree: &str, map: &registration::Mapping, point: (i32, i32)) -> Option<u32> {
    let radius = map.pick_radius();
    let mut first = (i64::MAX, 0);
    let mut second = i64::MAX;
    for &(id, _) in routes::selectable(tree) {
        let Some((x, y)) = map.point(id) else {
            continue;
        };
        let dx = i64::from(x) - i64::from(point.0);
        let dy = i64::from(y) - i64::from(point.1);
        let d = dx * dx + dy * dy;
        if d < first.0 {
            second = first.0;
            first = (d, id);
        } else if d < second {
            second = d;
        }
    }
    // A point in the gap between two nodes must not pick one arbitrarily.
    (first.0 <= i64::from(radius).pow(2) && second > first.0 * 2 + 4).then_some(first.1)
}

impl App {
    pub(crate) fn end_pick(&mut self) -> bool {
        let active = self.hud.picker.take().is_some();
        let waiting = self.hud.pick_wait.take().is_some();
        self.hud.pick_requested = false;
        if active || waiting {
            // Done can be pressed while the HUD is still foreground. Keep
            // that click here until its corresponding release.
            self.hud.return_after_click = !self.test
                && !self.hwnd.is_null()
                && unsafe {
                    GetForegroundWindow() == self.hwnd && GetAsyncKeyState(VK_LBUTTON as i32) < 0
                };
            if !self.hud.return_after_click {
                self.restore_game_focus();
            }
            if !self.test {
                self.hud.resume_keys();
            }
            self.note.clear();
        }
        active || waiting
    }
    pub(crate) fn picked_node(&mut self, down: (i32, i32), up: (i32, i32)) {
        let Some(surface) = &self.hud.picker else {
            return;
        };
        if !surface.armed(self.hwnd) {
            self.note = "Pick missed. Check the crosshair or use Map.".into();
            return;
        }
        if self.page != Page::Inspect
            || self.paused
            || !self.visible
            || !self.attached
            || !self.hud.tree
            || self
                .hud
                .distance
                .as_ref()
                .is_none_or(|d| d.mode != Mode::Plan)
            || game_rect(self.origin) != Some(self.hud.rect)
        {
            self.end_pick();
            self.note = "Tree view changed. Rescan to pick nodes.".into();
            return;
        }
        self.accept_pick(down, up);
    }
    // Only reached in production after checking the live surface, its
    // foreground owner and the game client geometry on each press pair.
    pub(in crate::marks) fn accept_pick(&mut self, down: (i32, i32), up: (i32, i32)) {
        let (left, top, w, h) = self.hud.rect;
        let candidate = |(x, y): (i32, i32)| {
            if !(0..w).contains(&x) || !(0..h).contains(&y) {
                return None;
            }
            pick_at(
                &self.profile.review.as_ref()?.tree,
                self.hud.map.as_ref()?,
                (x + left, y + top),
            )
        };
        let Some(id) = candidate(down).filter(|&id| down == up || candidate(up) == Some(id)) else {
            self.note = "Click closer to the centre of one node.".into();
            return;
        };
        self.note.clear();
        self.path_command(Cmd::Select(id));
    }
    pub(super) fn pick_toggle(&mut self) {
        if self.end_pick() {
            return;
        }
        if self.test
            || !self.visible
            || self.paused
            || !self.attached
            || self.hwnd.is_null()
            || self.origin.is_null()
            || self.page != Page::Inspect
            || !self.hud.tree
            || self.hud.map.is_none()
            || self
                .hud
                .distance
                .as_ref()
                .is_none_or(|d| d.mode != Mode::Plan)
            || game_rect(self.origin) != Some(self.hud.rect)
        {
            self.note = "Rescan the open tree to pick nodes.".into();
            return;
        }
        let fg = unsafe { GetForegroundWindow() };
        if !fg.is_null() && fg != self.origin && fg != self.hwnd {
            self.note = "Return to the tree and try Pick again.".into();
            return;
        }
        // This action runs during WM_LBUTTONDOWN. Don't put a click surface
        // under the pointer until its matching release and a foreground check.
        self.hud.return_after_click = false;
        self.hud.pick_wait = Some(Instant::now());
        self.hud.pick_requested = false;
        self.note = "Release, then move onto the tree.".into();
    }
    pub(crate) fn pick_tick(&mut self) -> bool {
        if self.hud.return_after_click && unsafe { GetAsyncKeyState(VK_LBUTTON as i32) >= 0 } {
            self.hud.return_after_click = false;
            self.restore_game_focus();
        }
        let Some(start) = self.hud.pick_wait else {
            return false;
        };
        if self.test
            || !self.visible
            || self.paused
            || !self.attached
            || self.hwnd.is_null()
            || self.origin.is_null()
            || self.page != Page::Inspect
            || !self.hud.tree
            || self.hud.map.is_none()
            || self
                .hud
                .distance
                .as_ref()
                .is_none_or(|d| d.mode != Mode::Plan)
            || game_rect(self.origin) != Some(self.hud.rect)
        {
            self.end_pick();
            self.note = "Tree view changed. Rescan to pick nodes.".into();
            return true;
        }
        let fg = unsafe { GetForegroundWindow() };
        let pressed = unsafe { GetAsyncKeyState(VK_LBUTTON as i32) < 0 };
        use picker::Activation;
        match picker::activation(
            start.elapsed(),
            self.hud.pick_requested,
            pressed,
            fg,
            self.origin,
            self.hwnd,
        ) {
            Activation::Wait => return false,
            Activation::Cancel(reason) => {
                self.end_pick();
                self.note = reason.into();
            }
            Activation::Request => {
                // One request only, while the original game remains active.
                // A permission denial or delayed change must not steal focus
                // from another application by retrying SetForegroundWindow.
                unsafe {
                    if GetForegroundWindow() != self.origin {
                        return false;
                    }
                    self.hud.pick_requested = true;
                    self.hud.pick_wait = Some(Instant::now());
                    SetForegroundWindow(self.hwnd);
                }
                self.note = "Waiting for Wayglass to take focus…".into();
            }
            Activation::Arm => {
                unsafe {
                    if GetForegroundWindow() != self.hwnd {
                        return false;
                    }
                    SetFocus(self.hwnd);
                }
                if let Some(p) = picker::Picker::new(self.hwnd, self.hud.rect) {
                    self.hud.pick_wait = None;
                    self.hud.pick_requested = false;
                    self.hud.picker = Some(p);
                    self.note.clear();
                } else {
                    self.end_pick();
                    self.note = "Cannot open picker. Check other overlays.".into();
                }
            }
        }
        true
    }

    fn route_modes(&mut self, c: &mut Canvas, nearest: bool, boxes: [crate::paint::Box4; 2]) {
        for (i, name) in ["Last stop", "Nearest"].into_iter().enumerate() {
            let active = nearest == (i == 1);
            self.btn(
                c,
                boxes[i],
                name,
                active,
                if active {
                    Act::Noop
                } else {
                    Act::Path(Cmd::Branch)
                },
            );
        }
    }
    pub(super) fn journey_panel(&mut self, c: &mut Canvas) {
        let (Some(d), Some(r)) = (&self.hud.distance, &self.profile.review) else {
            return;
        };
        let p = &d.plan;
        let can_pick = self.hud.map.is_some();
        let waiting = self.hud.pick_wait.is_some();
        let picking = self.hud.picker.is_some();
        let action = Act::Path;
        if !p.ready() {
            engraved_rail(c, 65, 62, 194);
            for (x, tint) in [
                (93, START_INK),
                (139, STEP_INK),
                (185, STEP_INK),
                (231, GOLD),
            ] {
                node_boss(c, x, 62, if x == 93 || x == 231 { 20 } else { 14 }, tint);
            }
            c.text(
                if waiting {
                    "Preparing the crosshair"
                } else if picking {
                    "Click your starting node"
                } else {
                    if can_pick {
                        "Where do you want to start?"
                    } else {
                        "Plan on the saved tree"
                    }
                },
                (14, 78, 296, 23),
                16,
                FG,
                5,
            );
            let hint = if !self.note.is_empty() {
                self.note.as_str()
            } else if picking {
                "Then click each stop in order.\nRight-click to finish picking."
            } else if can_pick {
                "Use your build or start at a single node.\nPlanning spends no points."
            } else {
                "Use the map to pick nodes now.\nRescan to place rings over the game."
            };
            c.text(
                hint,
                (16, 102, 292, 41),
                13,
                if self.note.is_empty() { FG } else { AMBER },
                17,
            );
            if can_pick && (picking || waiting) {
                self.btn(
                    c,
                    (13, 147, 298, 30),
                    if waiting { "Cancel" } else { "Done" },
                    true,
                    action(Cmd::Pick),
                );
            } else if can_pick {
                self.btn(c, (13, 147, 146, 30), "My build", false, action(Cmd::Owned));
                self.btn(
                    c,
                    (164, 147, 147, 30),
                    "Pick start",
                    true,
                    action(Cmd::Pick),
                );
            } else {
                self.btn(
                    c,
                    (13, 147, 298, 30),
                    "Open planning map",
                    true,
                    Act::TreeMap,
                );
            }
            self.btn(c, (13, 181, 96, 31), "‹ Distance", false, action(Cmd::Back));
            if can_pick {
                self.btn(c, (112, 181, 95, 31), "Map", false, Act::TreeMap);
                self.btn(c, (210, 181, 101, 31), "Rescan", false, Act::Rescan);
            } else {
                self.btn(c, (112, 181, 199, 31), "Rescan tree", false, Act::Rescan);
            }
            return;
        }
        let leg = p.legs.get(p.index);
        let i = p.index;
        let n = p.legs.len();
        let has_steps = leg.is_some_and(|l| !l.route.path.is_empty());
        let name = |id| routes::name(&r.tree, id).unwrap_or("Passive");
        let label_id = leg.map(|l| l.to).or(p.origin);
        let raw = label_id.map(name).unwrap_or("My allocated nodes");
        let shown = label_id
            .map(|id| format!("{raw}  #{id}"))
            .unwrap_or_else(|| raw.into());
        let label = if c.fits(&shown, (42, 43, 240, 23), 11, 5) {
            shown.as_str()
        } else {
            raw
        };
        let box4 = (42, 43, 240, 23);
        let fs = (11..=16)
            .rev()
            .find(|&s| c.fits(label, box4, s, 5))
            .unwrap_or(11);
        c.text(label, box4, fs, GOLD, 5);
        if let Some(l) = leg {
            let caption = format!("{} / {}   ·   From {}", i + 1, n, name(l.route.start));
            let owned = l.route.allocated(r);
            if owned > 0 {
                let area = (16, 66, 220, 19);
                let cap_size = if c.fits(&caption, area, 13, 1) {
                    13
                } else {
                    11
                };
                c.text(
                    &caption,
                    area,
                    cap_size,
                    if l.branch { START_INK } else { FG },
                    1,
                );
                let badge = format!("{owned} owned");
                let b_area = (238, 66, 70, 19);
                let b_size = if c.fits(&badge, b_area, 11, 2) {
                    11
                } else {
                    10
                };
                c.text(badge, b_area, b_size, START_INK, 2);
            } else {
                let area = (16, 66, 292, 19);
                let cap_size = if c.fits(&caption, area, 13, 1) {
                    13
                } else {
                    11
                };
                c.text(
                    &caption,
                    area,
                    cap_size,
                    if l.branch { START_INK } else { FG },
                    1,
                );
            }
            let count = l.route.path.len();
            let travel = l.route.travel;
            let total = p.total(r);
            c.image("row1", (13, 86, 298, 28));
            for (col, number, caption, ink) in [
                (0, count, if count == 1 { "step" } else { "steps" }, FG),
                (1, travel, "travel", STEP_INK),
                (2, total, "", GOLD),
            ] {
                let x = 13 + col * 99;
                if col > 0 {
                    c.fill((x, 91, 1, 18), LINE);
                }
                let text = if col == 2 {
                    format!("Plan +{number}")
                } else {
                    format!("{number} {caption}")
                };
                let area = (x + 1, 86, 97, 28);
                let sz = (11..=14)
                    .rev()
                    .find(|&s| c.fits(&text, area, s, 5))
                    .unwrap_or(11);
                c.text(text, area, sz, ink, 5);
            }
        } else {
            c.text(
                if p.build {
                    "Connect from the closest allocated node."
                } else {
                    "Start selected. Add a destination."
                },
                (14, 67, 296, 23),
                13,
                FG,
                1,
            );
            c.text(
                if p.build {
                    "Shared steps only count once."
                } else {
                    "The start is excluded from the count."
                },
                (14, 90, 296, 22),
                13,
                START_INK,
                1,
            );
        }
        let confirm = d.clear_pending;
        let hint = if confirm {
            "Clear the whole route? Press Clear again.".into()
        } else if !self.note.is_empty() {
            self.note.clone()
        } else if self.hud.spots_truncated {
            "First 90 rings shown  ·  Count is full".into()
        } else if p.tail().is_none() {
            "First stop starts at the nearest allocated node".into()
        } else if picking {
            if p.branch {
                "Pick a node from the nearest point on your tree"
            } else {
                "Pick a node to continue from your last stop"
            }
            .into()
        } else if !can_pick {
            "Use Map to add stops or rescan the tree".into()
        } else if p.branch {
            "Start at the nearest allocated or planned node".into()
        } else if let Some(to) = p.tail() {
            format!("Next from {}", name(to))
        } else {
            "Add your first stop".into()
        };
        let area = (15, 115, 294, 29);
        let fs = (11..=13)
            .rev()
            .find(|&s| c.fits(&hint, area, s, 5))
            .unwrap_or(11);
        c.text(
            hint,
            area,
            fs,
            if self.note.is_empty() { FG } else { AMBER },
            5,
        );
        let branch = p.branch;
        self.leg_arrows(c, i, n, (12, 43, 30, 24), 282);
        self.route_modes(c, branch, [(13, 147, 78, 30), (94, 147, 75, 30)]);
        self.btn(c, (172, 147, 49, 30), "Map", false, Act::TreeMap);
        if can_pick {
            self.btn(
                c,
                (224, 147, 87, 30),
                if waiting {
                    "Cancel"
                } else if picking {
                    "Done"
                } else {
                    "Pick nodes"
                },
                true,
                action(Cmd::Pick),
            );
        } else {
            self.btn(c, (224, 147, 87, 30), "Rescan", false, Act::Rescan);
        }
        self.btn(c, (13, 181, 70, 31), "‹ Distance", false, action(Cmd::Back));
        self.btn(c, (86, 181, 83, 31), "Undo last", false, action(Cmd::Undo));
        if has_steps {
            self.btn(c, (172, 181, 68, 31), "Steps", true, action(Cmd::Leg));
        } else {
            crate::controls::draw(c, 172, 181, 68, 31, 0, 3);
            c.text("Steps", (172, 181, 68, 31), 13, DUST, 5);
        }
        self.btn(c, (243, 181, 68, 31), "Clear", confirm, action(Cmd::Reset));
    }

    fn leg_arrows(
        &mut self,
        c: &mut Canvas,
        index: usize,
        count: usize,
        (left, y, w, h): (i32, i32, i32, i32),
        right: i32,
    ) {
        if count < 2 {
            return;
        }
        for (x, label, delta, enabled) in [
            (left, "‹", -1, index > 0),
            (right, "›", 1, index + 1 < count),
        ] {
            if enabled {
                self.btn(c, (x, y, w, h), label, false, Act::Path(Cmd::Shift(delta)));
            } else {
                crate::controls::draw(c, x, y, w, h, 0, 3);
                c.text(label, (x, y, w, h), 13, 0x998d7c, 5);
            }
        }
    }
}

include!("map_panel.rs");
#[cfg(test)]
#[path = "journey_tests.rs"]
mod tests;

// The fallback map uses the imported tree's coordinates and ordinary links.
// No screen fit, keyboard focus transfer or transparent window is required.
pub(in crate::marks) struct Local {
    chart: chart::Chart,
    highlight: Option<u32>,
    down: Option<((i32, i32), Option<u32>)>,
    pan: Option<(i32, i32)>,
}
impl Measure {
    fn map_target(&self) -> Option<u32> {
        let plan = &self.plan;
        if plan.ready() {
            plan.legs
                .get(plan.index)
                .map(|leg| leg.to)
                .or_else(|| plan.tail())
        } else {
            self.selected.as_ref().map(|s| s.0)
        }
    }
}

#[cfg(test)]
#[test]
fn saved_map_focus_tracks_leg_after_pan_zoom_and_reopen() {
    let mut a = super::tests::example(false);
    a.act(Act::Path(Cmd::Open));
    a.act(Act::Path(Cmd::Plan));
    a.act(Act::TreeMap);
    let centre_id = |app: &App| {
        let chart = &app.hud.local.as_ref().unwrap().chart;
        chart.at(chart.centre())
    };
    for id in [34473, 26885, 61601] {
        a.act(Act::Path(Cmd::Select(id)));
        a.act(Act::MapCentre);
        assert_eq!(centre_id(&a), Some(id));
    }
    a.act(Act::Path(Cmd::Shift(-1)));
    assert_eq!(centre_id(&a), Some(26885));
    let original = a.hud.local.as_ref().unwrap().chart.zoom_scale();
    a.map_zoom(None, 1);
    let zoom = a.hud.local.as_ref().unwrap().chart.zoom_scale();
    assert!(zoom > original);
    assert!(a.hud.local.as_ref().unwrap().highlight.is_none());
    assert!(a.map_press((320, 256)));
    assert!(a.map_motion((410, 210)));
    a.act(Act::MapCentre);
    a.map_release((410, 210));
    assert_eq!(centre_id(&a), Some(26885));
    a.act(Act::TreeMap);
    a.act(Act::TreeMap);
    assert_eq!(centre_id(&a), Some(26885));
    assert_eq!(a.hud.local.as_ref().unwrap().chart.zoom_scale(), zoom);
    let d = a.hud.distance.as_ref().unwrap();
    assert_eq!(d.plan.legs.len(), 2);
    assert_eq!(d.plan.index, 0);

    // The matching tree can be restored without a live screen alignment.
    let mut b = super::tests::example(false);
    b.hud.pending = a.tree_choices();
    b.resume_tree_choices();
    assert!(b.map_open());
    assert!(b.hud.spots.is_empty());
    assert_eq!(centre_id(&b), Some(26885));
    assert_eq!(b.hud.local.as_ref().unwrap().chart.zoom_scale(), zoom);
    b.act(Act::Path(Cmd::Shift(1)));
    assert_eq!(centre_id(&b), Some(61601));
}

#[cfg(test)]
#[test]
fn map_suspension_cancels_the_press_and_clears_hover() {
    let mut a = super::tests::example(false);
    a.act(Act::TreeMap);
    let centre = a.hud.local.as_ref().unwrap().chart.centre();
    assert!(a.map_press(centre));
    assert!(a.hud.local.as_ref().unwrap().highlight.is_some());
    a.hud.suspend();
    a.map_release(centre);
    assert!(a.hud.local.as_ref().unwrap().highlight.is_none());
    assert!(!a.hud.distance.as_ref().unwrap().plan.ready());
}

impl Local {
    pub(in crate::marks) fn suspend_input(&mut self) {
        self.highlight = None;
        self.down = None;
        self.pan = None;
    }

    pub(super) fn new(r: &Review, d: &Measure) -> Self {
        let mut chart = chart::Chart::new(r);
        if let Some(scale) = d.map_scale {
            chart.restore_zoom(scale);
        }
        chart.focus(d.map_target());
        Self {
            chart,
            highlight: None,
            down: None,
            pan: None,
        }
    }
}
impl App {
    pub(crate) fn map_open(&self) -> bool {
        self.page == Page::Inspect && self.hud.local.is_some()
    }
    pub(crate) fn centre_route_map(&mut self) {
        if let Some(m) = &mut self.hud.local {
            m.chart
                .focus(self.hud.distance.as_ref().and_then(Measure::map_target));
            m.suspend_input();
        }
    }
    pub(crate) fn toggle_route_map(&mut self) {
        if self.page != Page::Inspect || !self.hud.tree {
            return;
        }
        self.end_pick();
        if self.map_open() {
            self.hud.local = None;
            if let Some(r) = &self.profile.review {
                self.hud.path_spots(r);
            }
        } else {
            if self.hud.confirm {
                self.inspect_action(Act::ConfirmTree);
                if self.hud.confirm {
                    return;
                }
            }
            if self.hud.distance.is_none() {
                self.path_command(Cmd::Open);
            }
            if self.hud.distance.is_none() {
                return;
            }
            self.path_command(Cmd::Plan);
            let (Some(r), Some(d)) = (&self.profile.review, &self.hud.distance) else {
                return;
            };
            self.hud.local = Some(Local::new(r, d));
            self.hud.spots.clear();
        }
        self.inspect_page(Page::Inspect);
    }
    pub(crate) fn map_zoom(&mut self, p: Option<(i32, i32)>, delta: i32) {
        let Some(local) = self.hud.local.as_mut() else {
            return;
        };
        // Only the wheel has a real pointer anchor. Toolbar zoom must
        // neither synthesize a hover nor steal the selected leg's caption.
        local.down = None;
        local.pan = None;
        if delta == 0 || p.is_some_and(|at| !hit(chart::AREA, at)) {
            local.highlight = None;
            return;
        }
        let point = p.unwrap_or_else(|| local.chart.centre());
        local.chart.zoom(point, delta);
        if let Some(d) = &mut self.hud.distance {
            d.map_scale = Some(local.chart.zoom_scale());
        }
        local.highlight = p.and_then(|at| local.chart.at(at));
    }
    pub(crate) fn map_press(&mut self, p: (i32, i32)) -> bool {
        let Some(local) = self.hud.local.as_mut() else {
            return false;
        };
        if !hit(chart::AREA, p) {
            return false;
        }
        local.highlight = local.chart.at(p);
        local.down = Some((p, local.highlight));
        local.pan = None;
        self.note.clear();
        self.hud.panel_press();
        if !self.test && !self.hwnd.is_null() {
            unsafe {
                SetCapture(self.hwnd);
            }
        }
        true
    }
    pub(crate) fn map_leave(&mut self) -> bool {
        self.hud
            .local
            .as_mut()
            .is_some_and(|m| m.highlight.take().is_some())
    }
    pub(crate) fn map_cancel_drag(&mut self) {
        if let Some(ref mut m) = self.hud.local {
            m.down = None;
            m.pan = None;
        }
    }
    pub(crate) fn map_release(&mut self, p: (i32, i32)) {
        let Some(m) = self.hud.local.as_mut() else {
            return;
        };
        let Some((from, pressed)) = m.down.take() else {
            return;
        };
        let pan = m.pan.take();
        let drag = pan.is_some() || from.0.abs_diff(p.0) > 4 || from.1.abs_diff(p.1) > 4;
        if drag || !hit(chart::AREA, p) {
            if drag {
                let last = pan.unwrap_or(from);
                m.chart.pan(p.0 - last.0, p.1 - last.1);
            }
            if self.map_motion(p) || drag {
                self.draw();
            }
            return;
        }
        if let Some(id) = pressed.filter(|id| Some(*id) == m.chart.at(p)) {
            self.act(Act::Path(Cmd::Select(id)));
        } else {
            self.note = "Click a node or zoom in for a closer view.".into();
        }
        self.draw();
    }
    pub(crate) fn map_motion(&mut self, p: (i32, i32)) -> bool {
        let Some(m) = self.hud.local.as_mut() else {
            return false;
        };
        let was = m.highlight;
        if let Some((from, _)) = m.down {
            if m.pan.is_some() || from.0.abs_diff(p.0) > 4 || from.1.abs_diff(p.1) > 4 {
                let last = m.pan.replace(p).unwrap_or(from);
                m.chart.pan(p.0 - last.0, p.1 - last.1);
                m.highlight = None;
                return true;
            }
        }
        m.highlight = if hit(chart::AREA, p) {
            m.chart.at(p)
        } else {
            None
        };
        was != m.highlight
    }
    pub(in crate::marks) fn route_map_panel(&mut self, c: &mut Canvas) {
        let (Some(local), Some(d), Some(r)) =
            (&self.hud.local, &self.hud.distance, &self.profile.review)
        else {
            return;
        };
        let plan = &d.plan;
        let mut spots = Vec::new();
        plan.spots(|id, level| spots.push((id, level)));
        let ready = plan.ready();
        let branch = plan.branch;
        let selected = plan.legs.get(plan.index);
        let target = d.map_target();
        let active = local.highlight.or(target);
        let name = match active {
            Some(id) => routes::name(&r.tree, id).unwrap_or("Passive"),
            None if ready => "Click a destination",
            None => "Click a starting node or choose My build",
        };
        let focus: Vec<_> = match selected {
            Some(leg) => std::iter::once(leg.route.start)
                .chain(leg.route.path.iter().copied())
                .collect(),
            None => target.into_iter().collect(),
        };
        c.image("atlas-compact", (0, 0, 640, 556));
        c.image("frieze", (12, 10, 616, 32));
        let heading = self.hud.scan.heading();
        c.text(
            heading
                .as_deref()
                .unwrap_or("PASSIVE ROUTE   ·   SAVED TREE"),
            (70, 11, 500, 30),
            16,
            GOLD,
            5,
        );
        c.image(
            if self.hot == Act::Close {
                "closehover"
            } else {
                "cross"
            },
            (594, 9, 33, 33),
        );
        self.actions.push(((8, 6, 580, 36), Act::Drag));
        self.actions.push(((594, 9, 33, 33), Act::Close));
        let area = if let Some(id) = active {
            c.text(format!("#{id}"), (364, 43, 74, 31), 13, 0xc9bca8, 2);
            (21, 43, 337, 31)
        } else {
            (21, 43, 424, 31)
        };
        let fs = (11..=16)
            .rev()
            .find(|&size| c.fits(name, area, size, 4))
            .unwrap_or(11);
        let chosen = target.is_some() && active == target;
        c.text(name, area, fs, if chosen { GOLD } else { FG }, 4);
        local
            .chart
            .draw(c, &spots, &plan.edges(), &focus, local.highlight);
        let n = plan.legs.len();
        let (segment, travel) = selected.map_or((0, 0), |l| (l.route.path.len(), l.route.travel));
        let index = plan.index;
        let leg_label = if n > 0 {
            format!("Leg {}/{}", index + 1, n)
        } else {
            "No stops".into()
        };
        let count = plan.total(r);
        let caption = if !self.note.is_empty() {
            self.note.clone()
        } else if !ready {
            "Drag to pan   ·   Wheel to zoom   ·   Click nodes to plan".into()
        } else if plan.tail().is_none() {
            "First stop starts from the nearest allocated node".into()
        } else if branch {
            "Branch from the nearest allocated or planned node".into()
        } else {
            "Chain from the last stop   ·   Drag to pan   ·   Wheel to zoom".into()
        };
        c.image("row1", (14, 442, 612, 29));
        for (j, label, ink) in [
            (0, leg_label, GOLD),
            (
                1,
                format!("{segment} {}", if segment == 1 { "step" } else { "steps" }),
                FG,
            ),
            (2, format!("{travel} travel"), STEP_INK),
            (3, format!("Plan  +{count}"), GOLD),
        ] {
            if j > 0 {
                c.fill((14 + j * 153, 448, 1, 16), LINE);
            }
            let inset = if j == 0 && n > 1 { 30 } else { 0 };
            c.text(
                label,
                (15 + j * 153 + inset, 442, 151 - 2 * inset, 29),
                14,
                ink,
                5,
            );
        }
        c.text(
            caption,
            (14, 473, 612, 24),
            14,
            if self.note.is_empty() { FG } else { AMBER },
            1,
        );
        self.leg_arrows(c, index, n, (16, 444, 28, 25), 136);
        self.btn(c, (448, 44, 41, 28), "−", false, Act::MapZoom(-1));
        self.btn(
            c,
            (492, 44, 88, 28),
            if target.is_some() { "Focus" } else { "Centre" },
            false,
            Act::MapCentre,
        );
        self.btn(c, (583, 44, 43, 28), "+", false, Act::MapZoom(1));
        self.btn(c, (14, 502, 111, 36), "‹ Route", false, Act::TreeMap);
        if ready {
            self.btn(
                c,
                (129, 502, 109, 36),
                "Chain",
                !branch,
                if branch {
                    Act::Path(Cmd::Branch)
                } else {
                    Act::Noop
                },
            );
            self.btn(
                c,
                (242, 502, 110, 36),
                "Branch",
                branch,
                if !branch {
                    Act::Path(Cmd::Branch)
                } else {
                    Act::Noop
                },
            );
            self.btn(
                c,
                (356, 502, 137, 36),
                "Undo last",
                false,
                Act::Path(Cmd::Undo),
            );
            self.btn(
                c,
                (497, 502, 129, 36),
                "Clear",
                false,
                Act::Path(Cmd::Reset),
            );
        } else {
            self.btn(
                c,
                (129, 502, 164, 36),
                "My build",
                true,
                Act::Path(Cmd::Owned),
            );
            c.text(
                "Planning only   ·   No points spent",
                (298, 503, 327, 34),
                14,
                START_INK,
                5,
            );
        }
    }
}

// The fallback map uses the imported tree's coordinates and ordinary links.
// No screen fit, keyboard focus transfer or transparent window is required.
pub(in crate::marks) struct Local {
    chart: chart::Chart,
    highlight: Option<u32>,
    down: Option<((i32, i32), Option<u32>)>,
    pan: Option<(i32, i32)>,
}
impl Local {
    fn new(r: &Review) -> Self {
        Self {
            chart: chart::Chart::new(r),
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
        if let (Some(m), Some(r)) = (&mut self.hud.local, &self.profile.review) {
            *m = Local::new(r);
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
            let Some(r) = &self.profile.review else {
                return;
            };
            self.hud.local = Some(Local::new(r));
            self.hud.spots.clear();
        }
        self.inspect_page(Page::Inspect);
    }
    pub(crate) fn map_zoom(&mut self, p: Option<(i32, i32)>, delta: i32) {
        let Some(local) = self.hud.local.as_mut() else {
            return;
        };
        let point = p
            .filter(|p| hit(chart::AREA, *p))
            .unwrap_or_else(|| local.chart.centre());
        local.chart.zoom(point, delta);
        local.highlight = local.chart.at(point);
        local.down = None;
        local.pan = None;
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
        if m.pan.take().is_some()
            || from.0.abs_diff(p.0) > 4
            || from.1.abs_diff(p.1) > 4
            || !hit(chart::AREA, p)
        {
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
        let active = local.highlight.or_else(|| plan.tail());
        let name = active
            .map(|id| format!("{}   #{id}", routes::name(&r.tree, id).unwrap_or("Passive")))
            .unwrap_or_else(|| {
                if ready {
                    "Click a destination".to_owned()
                } else {
                    "Click a starting node or choose My build".to_owned()
                }
            });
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
        let fs = if c.fits(&name, (21, 43, 424, 31), 15, 4) {
            15
        } else {
            12
        };
        c.text(
            &name,
            (21, 43, 424, 31),
            fs,
            if local.highlight.is_some() { GOLD } else { FG },
            4,
        );
        local.chart.draw(c, &spots, local.highlight);
        let n = plan.legs.len();
        let (segment, travel) = plan
            .legs
            .last()
            .map_or((0, 0), |l| (l.route.path.len(), l.route.travel));
        let count = plan.total(r);
        let caption = if !self.note.is_empty() {
            self.note.clone()
        } else if !ready {
            "Drag to pan   ·   Wheel to zoom   ·   Click nodes to plan".into()
        } else if branch {
            "Branch from the nearest allocated or planned node".into()
        } else {
            "Chain from the last stop   ·   Drag to pan   ·   Wheel to zoom".into()
        };
        c.image("row1", (14, 442, 612, 29));
        for (j, label, ink) in [
            (0, format!("Stops  {n}"), FG),
            (1, format!("Last leg  {segment}"), STEP_INK),
            (2, format!("Travel  {travel}"), STEP_INK),
            (3, format!("Plan  +{count}"), GOLD),
        ] {
            if j > 0 {
                c.fill((14 + j * 153, 448, 1, 16), LINE);
            }
            c.text(label, (15 + j * 153, 442, 151, 29), 14, ink, 5);
        }
        c.text(
            caption,
            (14, 473, 612, 24),
            14,
            if self.note.is_empty() { FG } else { AMBER },
            1,
        );
        self.btn(c, (448, 44, 41, 28), "−", false, Act::MapZoom(-1));
        self.btn(c, (492, 44, 88, 28), "Centre", false, Act::MapCentre);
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

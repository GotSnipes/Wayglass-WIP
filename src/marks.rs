//! Non-activating and mouse-transparent spot markers. A small GDI surface
//! for each visible marker avoids a full-monitor bitmap or render loop.
use super::*;
mod chart;
mod distance;
pub(crate) mod picker;
mod rescan;
pub(crate) use distance::Cmd as PathCmd;
use std::ptr::null;
use std::rc::Rc;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
const KEY: u32 = 0x010101;
pub(super) struct Badge {
    handle: HWND,
    _canvas: Rc<Canvas>,
}
impl Drop for Badge {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.handle, GWLP_USERDATA, 0);
            DestroyWindow(self.handle);
        }
    }
}
unsafe extern "system" fn paint_badge(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_NCHITTEST => return HTTRANSPARENT as isize,
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Canvas;
            if let Some(c) = ptr.as_ref() {
                BitBlt(dc, 0, 0, c.w, c.h, c.dc, 0, 0, SRCCOPY);
            }
            EndPaint(h, &ps);
            return 0;
        }
        _ => (),
    }
    DefWindowProcW(h, msg, w, l)
}
fn badge_art(c: &Canvas, tree: bool, level: u8) {
    c.fill((0, 0, 56, 56), KEY);
    if !tree {
        c.image(
            match level {
                2 => "warn",
                1 => "spare",
                _ => "clear",
            },
            (0, 0, 32, 32),
        );
        return;
    }
    if level == 3 {
        // Steps are small, transparent-backed diamonds. Keep the node art legible.
        for j in -8i32..=8 {
            let width = 8 - j.abs();
            for i in -width..=width {
                let ink = match i.abs() + j.abs() {
                    8 => 0x140f08,
                    7 => 0xf3db9c,
                    6 => 0x233855,
                    _ if i + j < -1 => 0xa0ebff,
                    _ if i - j < 1 => 0x559ecf,
                    _ => 0x255a96,
                };
                c.fill((28 + i, 28 + j, 1, 1), ink);
            }
        }
        c.fill((27, 26, 2, 3), 0xfdf7cb);
        return;
    }
    let gem = match level {
        4 => 0xffdf80,
        2 => 0xff4930,
        1 => 0xffbf3f,
        _ => 0x81e6cc,
    };
    let pen = |x, y, r, tone| c.fill((x - r, y - r, r * 2 + 1, r * 2 + 1), tone);
    for r in [24, 23, 22, 21, 20, 19, 18] {
        for i in 0..360 {
            let a = (i as f64).to_radians();
            let x = 28 + (a.cos() * r as f64).round() as i32;
            let y = 28 + (a.sin() * r as f64).round() as i32;
            if level < 2 && i % 90 > 36 && i % 90 < 54 {
                continue;
            }
            pen(
                x,
                y,
                if r == 24 { 1 } else { 0 },
                match r {
                    24 => 0x241405,
                    23 => GOLD,
                    20..=22 => gem,
                    19 => (gem & 0xfefefe) >> 1,
                    _ => 0x492915,
                },
            );
        }
    }
    for (x, y) in [(28, 5), (5, 28), (51, 28), (28, 51)] {
        for i in -4i32..=4 {
            let width = 4 - i.abs();
            c.fill((x - width, y + i, width * 2 + 1, 1), GOLD);
            if width > 0 {
                c.fill(
                    (x - width + 1, y + i, width * 2 - 1, 1),
                    if i < 0 { gem } else { (gem & 0xfefefe) >> 1 },
                );
            }
        }
    }
}
impl Badge {
    #[cfg(test)]
    fn create(owner: HWND, pos: &Spot, tree: bool, unit: f64, hidden: bool) -> Option<Self> {
        Self::create_cached(owner, pos, tree, unit, hidden, &mut Default::default())
    }
    fn create_cached(
        owner: HWND,
        pos: &Spot,
        tree: bool,
        unit: f64,
        hidden: bool,
        art: &mut [Option<Rc<Canvas>>; 5],
    ) -> Option<Self> {
        let dim = if tree { 56 } else { 32 };
        let n = (dim as f64 * unit).round().clamp(16., 190.) as i32;
        // Every badge from the same mount has the same dimensions.
        // Render each colour once and share that immutable memory DC.
        let slot = art.get_mut(pos.level as usize)?;
        let canvas = if let Some(existing) = slot {
            Rc::clone(existing)
        } else {
            let drawing = Rc::new(Canvas::new(n, n, n as f64 / dim as f64)?);
            badge_art(&drawing, tree, pos.level);
            *slot = Some(Rc::clone(&drawing));
            drawing
        };
        Self::mount_canvas(owner, pos.x - n / 2, pos.y - n / 2, canvas, hidden)
    }
    pub(super) fn label(owner: HWND, x: i32, y: i32, canvas: Canvas, hidden: bool) -> Option<Self> {
        Self::mount_canvas(owner, x, y, Rc::new(canvas), hidden)
    }
    fn mount_canvas(owner: HWND, x: i32, y: i32, canvas: Rc<Canvas>, hidden: bool) -> Option<Self> {
        unsafe {
            let name = wide("Wayglass.Pointer");
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSW {
                hInstance: instance,
                lpszClassName: name.as_ptr(),
                lpfnWndProc: Some(paint_badge),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST
                    | WS_EX_LAYERED,
                name.as_ptr(),
                null(),
                WS_POPUP,
                x,
                y,
                canvas.w,
                canvas.h,
                owner,
                null_mut(),
                instance,
                null(),
            );
            if h.is_null() {
                return None;
            }
            SetWindowLongPtrW(h, GWLP_USERDATA, Rc::as_ptr(&canvas) as isize);
            if SetLayeredWindowAttributes(h, KEY, 255, LWA_COLORKEY) == 0 {
                DestroyWindow(h);
                return None;
            }
            if !hidden {
                if SetWindowPos(
                    h,
                    HWND_TOPMOST,
                    x,
                    y,
                    canvas.w,
                    canvas.h,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                ) == 0
                {
                    SetWindowLongPtrW(h, GWLP_USERDATA, 0);
                    DestroyWindow(h);
                    return None;
                }
                InvalidateRect(h, null(), 0);
                UpdateWindow(h);
            }
            Some(Self {
                handle: h,
                _canvas: canvas,
            })
        }
    }
}
#[derive(Clone, Debug)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub level: u8,
    pub title: String,
    pub lines: Vec<String>,
}
/// Keep the stat and the build totals on separate lines. A red conflict
/// always takes precedence over an attribute check.
fn gear_hover(spot: &Spot) -> Option<[String; 2]> {
    if spot.level != 1 {
        return None;
    }
    let mut rows = character::gear_requirement(spot.lines.first()?)?;
    if spot.lines.len() > 1 {
        rows[0].push_str(&format!("   ·   {} more in Gear", spot.lines.len() - 1));
    }
    Some(rows)
}

#[derive(Default)]
pub struct Hud {
    pub tree: bool,
    pub view: Option<registration::View>,
    pub map: Option<registration::Mapping>,
    pub spots: Vec<Spot>,
    pub spots_truncated: bool,
    pub active: Option<usize>,
    pub extra: bool,
    pub notables: bool,
    pub confirm: bool,
    pub moved: bool,
    distance: Option<distance::Measure>,
    remembered: Option<distance::Recall>,
    pending: Option<distance::Choices>,
    picker: Option<picker::Picker>,
    pick_wait: Option<Instant>,
    pick_requested: bool,
    return_after_click: bool,
    scan: rescan::Scan,
    local: Option<distance::Local>,
    pan_start: Option<(i32, i32)>,
    pub aligning: bool,
    pub first: Option<(i32, i32)>,
    pub anchors: Vec<(u32, String)>,
    pub status: String,
    pub rect: (i32, i32, i32, i32),
    badges: Vec<Badge>,
    held: bool,
    pressed: bool,
}
pub(super) fn game_rect(game: HWND) -> Option<(i32, i32, i32, i32)> {
    let mut p = POINT::default();
    let mut r = RECT::default();
    unsafe {
        if game.is_null()
            || GetClientRect(game, &mut r) == 0
            || ClientToScreen(game, &mut p) == 0
            || r.right < 480
            || r.bottom < 360
        {
            return None;
        }
    }
    Some((p.x, p.y, r.right, r.bottom))
}
// Offsets are measured from the inventory's right edge and normalized
// to the client height, so changing a monitor's DPI needs no new profile.
fn aligned(dx: i32, y: i32, h: i32, adjust: [f64; 3]) -> (i32, i32) {
    let [k, a, b] = adjust;
    let k = if (0.65..=1.45).contains(&k) { k } else { 1. };
    let norm = |v: f64| (v.clamp(-1., 1.) * h as f64).round() as i32;
    (
        (dx as f64 * k).round() as i32 + norm(a),
        (y as f64 * k).round() as i32 + norm(b),
    )
}
fn inventory_fit(w: i32, h: i32, first: (i32, i32), second: (i32, i32)) -> Option<[f64; 3]> {
    let slots = inventory::slots_with_charms(w, h, false);
    let (_, ax, ay) = *slots.iter().find(|p| p.0 == "Helmet")?;
    let (_, bx, by) = *slots.iter().find(|p| p.0 == "Boots")?;
    let (u, v) = ((bx - ax) as f64, (by - ay) as f64);
    let (dx, dy) = ((second.0 - first.0) as f64, (second.1 - first.1) as f64);
    let k = (u * dx + v * dy) / (u * u + v * v);
    if !(0.65..=1.45).contains(&k) || (dx - u * k).hypot(dy - v * k) > h as f64 * 0.04 {
        return None;
    }
    Some([
        k,
        ((first.0 - w) as f64 - (ax - w) as f64 * k) / h as f64,
        (first.1 as f64 - ay as f64 * k) / h as f64,
    ])
}
impl Hud {
    pub(crate) fn clear_scan(&mut self) {
        self.scan.reset_label();
    }
    pub(super) fn prepare(&mut self, profile: &Profile) {
        self.local = None;
        self.distance = None;
        self.remembered = None;
        self.pending = None;
        self.picker = None;
        self.pick_wait = None;
        self.pick_requested = false;
        self.spots.clear();
        self.badges.clear();
        self.active = None;
        self.anchors.clear();
        self.first = None;
        self.aligning = false;
        self.status.clear();
        self.map = None;
        if self.confirm {
            return;
        }
        let Some(r) = profile.review.as_ref() else {
            return;
        };
        if self.tree {
            self.notables = !r
                .flagged_nodes
                .iter()
                .any(|(_, reason)| !reason.contains("travel choice"));
            self.anchors = r
                .active_nodes
                .iter()
                .filter(|(id, n)| {
                    (r.notables.contains(n) || r.keystones.contains(n))
                        && registration::main_tree(&r.tree, *id)
                })
                .cloned()
                .collect();
            self.anchors.sort_by_key(|a| a.0);
            self.anchors.dedup_by_key(|a| a.0);
            self.anchors
                .sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
            self.map = self.view.as_ref().and_then(|v| {
                v.auto(
                    &r.tree,
                    &r.active_nodes.iter().map(|p| p.0).collect::<Vec<_>>(),
                )
            });
        }
        self.populate(profile);
    }
    fn populate(&mut self, profile: &Profile) {
        self.spots.clear();
        self.badges.clear();
        self.active = None;
        let Some(r) = profile.review.as_ref() else {
            return;
        };
        let (left, top, w, h) = self.rect;
        if self.tree {
            let mut spare_count = 0;
            let mut red = 0;
            for (id, reason) in &r.flagged_nodes {
                let spare = reason.contains("travel choice");
                spare_count += usize::from(spare);
                red += usize::from(reason.starts_with("Unused"));
                if spare && !self.extra {
                    continue;
                }
                let Some((x, y)) = self.map.as_ref().and_then(|m| m.point(*id)) else {
                    continue;
                };
                let name = r
                    .active_nodes
                    .iter()
                    .find(|n| n.0 == *id)
                    .map_or("Passive", |v| v.1.as_str());
                self.spots.push(Spot {
                    x,
                    y,
                    level: if reason.starts_with("Unused") { 2 } else { 1 },
                    title: name.to_owned(),
                    lines: vec![reason.clone()],
                });
            }
            if self.notables {
                for (id, label) in &self.anchors {
                    if let Some((x, y)) = self.map.as_ref().and_then(|m| m.point(*id)) {
                        if !self.spots.iter().any(|s| (s.x, s.y) == (x, y)) {
                            self.spots.push(Spot {
                                x,
                                y,
                                level: 0,
                                title: label.clone(),
                                lines: vec!["Allocated in your imported build.".into()],
                            });
                        }
                    }
                }
            }
            self.spots.sort_by_key(|s| std::cmp::Reverse(s.level));
            self.spots.truncate(90);
            self.status = format!(
                "{} nodes   ·   {} red   ·   {} spare",
                r.active_nodes.len(),
                red,
                spare_count
            );
        } else {
            let four = r
                .gear
                .iter()
                .any(|v| matches!(v.slot.as_str(), "Charm 4" | "Charm 5" | "Charm 6"));
            let slots = inventory::slots_with_charms(w, h, four);
            for g in &r.gear {
                let Some(&(_, x, y)) = slots.iter().find(|s| s.0 == g.slot) else {
                    continue;
                };
                let (x, y) = aligned(x - w, y, h, profile.inventory);
                let gap = h / 68;
                let (x, y) = (left + w + x + gap, top + y - gap);
                if x < left + gap || x >= left + w - gap || y < top + gap || y >= top + h - gap {
                    continue;
                }
                let level = if !g.conflicts.is_empty() {
                    2
                } else if !g.notes.is_empty() {
                    1
                } else {
                    0
                };
                self.spots.push(Spot {
                    x,
                    y,
                    level,
                    title: format!("{}   ·   {}", g.slot, g.name),
                    lines: g.conflicts.iter().chain(&g.notes).cloned().collect(),
                });
            }
            self.status = format!(
                "{} slots    ·    {} amber    ·    {} red",
                self.spots.len(),
                self.spots.iter().filter(|s| s.level == 1).count(),
                self.spots.iter().filter(|s| s.level == 2).count()
            );
        }
    }
    pub(super) fn suspend(&mut self) {
        self.scan.abort();
        if let Some(local) = &mut self.local {
            local.suspend_input();
        }
        self.return_after_click = false;
        self.picker = None;
        self.pick_wait = None;
        self.pick_requested = false;
        self.badges.clear();
        self.active = None;
    }
    pub(super) fn resume_keys(&mut self) {
        self.held = self.close_down();
        self.pan_start = None;
        self.pressed = true;
    }
    pub(super) fn mount(&mut self, owner: HWND, test: bool) {
        self.badges.clear();
        self.active = None;
        if test || self.aligning || owner.is_null() || self.local.is_some() {
            return;
        }
        let unit = self.unit();
        let mut art = Default::default();
        self.spots.retain(|spot| {
            if let Some(b) = Badge::create_cached(owner, spot, self.tree, unit, false, &mut art) {
                self.badges.push(b);
                true
            } else {
                false
            }
        });
    }
    fn unit(&self) -> f64 {
        (self.rect.3 as f64 / 1080.).clamp(0.7, 2.5)
    }
    fn close_down(&self) -> bool {
        let key = if self.tree { b'P' } else { b'I' };
        unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
    }
    fn close_edge(&mut self, down: bool, eligible: bool) -> bool {
        let close = eligible && down && !self.held;
        self.held = down;
        close
    }
    pub(super) fn panel_press(&mut self) {
        // Changing panels on WM_LBUTTONDOWN can put the cursor outside the
        // new rectangle before the button comes up. It is still our click.
        self.pressed = true;
        self.pan_start = None;
    }
    fn panned(&mut self, p: POINT, inside: bool, click: bool) -> bool {
        if !click || !self.tree || self.confirm || self.moved {
            self.pan_start = None;
        } else if !self.pressed && !inside {
            self.pan_start = Some((p.x, p.y));
        }
        self.pressed = click;
        self.pan_start
            .is_some_and(|(x, y)| (x - p.x).abs().max((y - p.y).abs()) >= 7)
    }
    fn hit(&mut self, p: POINT) -> bool {
        let range = if self.tree {
            (27. * self.unit()).ceil() as i32
        } else {
            self.rect.3 / 25
        };
        let near = self
            .spots
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let dx = (p.x - m.x) as i64;
                let dy = (p.y - m.y) as i64;
                (dx * dx + dy * dy, i)
            })
            .min()
            .filter(|(d, _)| *d <= i64::from(range).pow(2))
            .map(|pair| pair.1);
        // Inventory labels should not flicker at a ring's edge. Allow a
        // few pixels of drift on exit only, never delay a different slot.
        if !self.tree && near.is_none() {
            if let Some(s) = self.active.and_then(|i| self.spots.get(i)) {
                let keep = i64::from(range + (self.rect.3 / 240).max(2));
                if i64::from(p.x - s.x).pow(2) + i64::from(p.y - s.y).pow(2) <= keep.pow(2) {
                    return false;
                }
            }
        }
        if near == self.active {
            return false;
        }
        self.active = near;
        true
    }
}
impl App {
    #[cfg(test)]
    pub(super) fn preview_marks(&mut self, path: &Path) {
        self.hud.rect = (0, 0, 1920, 1080);
        self.hud.prepare(&self.profile);
        self.change(Page::Inspect);
        let mut c = Canvas::new(324, 225, 1.).unwrap();
        self.render(&mut c);
        c.save(&path.join("Inspect.png"));
        self.hud.tree = true;
        self.hud.confirm = true;
        self.render(&mut c);
        c.save(&path.join("TreeDetection.png"));
        self.hud.confirm = false;
        self.hud.tree = false;
        if self.profile.review.is_some() {
            self.hud.active = self.hud.spots.iter().position(|s| s.level > 0);
            self.render(&mut c);
            c.save(&path.join("InspectDetail.png"));
            self.hud.active = None;
            self.hud.tree = true;
            self.hud.prepare(&self.profile);
            self.render(&mut c);
            c.save(&path.join("TreeMarks.png"));
            self.distance_previews(path, &mut c);
        }
    }
    pub(super) fn inspect_hotkey(&mut self, tree: bool) {
        if tree
            && self.visible
            && self.hud.tree
            && self.attached
            && self.page == Page::Inspect
            && !self.paused
        {
            self.request_tree_scan();
            return;
        }
        if !host::game_active() {
            if !tree {
                self.show(Page::Gear, true, false)
            }
            return;
        }
        let origin = unsafe { GetForegroundWindow() };
        let Some(rect) = game_rect(origin) else {
            return;
        };
        let same = self.visible
            && (tree || !self.paused)
            && self.origin == origin
            && self.hud.rect.2 > 0
            && self.hud.tree == tree
            && matches!(
                self.page,
                Page::Inspect | Page::Gear | Page::Damage | Page::Defence | Page::Tree
            );
        if same && !tree {
            if self.page == Page::Inspect && self.hud.aligning {
                let mut p = POINT::default();
                let mut r = RECT::default();
                if unsafe { GetCursorPos(&mut p) == 0 || GetWindowRect(self.hwnd, &mut r) == 0 } {
                    return;
                }
                if (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y) {
                    self.note = "Move the pointer off this panel to the target.".into();
                    self.draw();
                    return;
                }
                if !host::game_active() || rect != self.hud.rect {
                    self.hide();
                    return;
                }
                self.anchor_point(p.x, p.y);
                self.draw();
            } else {
                self.hide()
            }
            return;
        }
        if tree {
            self.scan_passives(origin, rect, same);
            return;
        }
        self.hide();
        let mut hud = Hud {
            rect,
            ..Hud::default()
        };
        hud.prepare(&self.profile);
        if host::game_active()
            && unsafe { GetForegroundWindow() } == origin
            && game_rect(origin) == Some(rect)
        {
            self.hud = hud;
            self.inspect_page(Page::Inspect);
        }
    }
    pub(super) fn inspect_page(&mut self, page: Page) {
        self.hud.picker = None;
        self.hud.pick_requested = false;
        self.hud.pick_wait = None;
        self.hud.badges.clear();
        // Opening inventory or passives often overlaps the overlay shortcut.
        // Only a fresh keypress after this panel appears may dismiss it.
        self.hud.held = self.hud.close_down();
        self.show(page, true, true);
        if page == Page::Inspect {
            self.hud.mount(self.hwnd, self.test);
            self.draw();
        }
    }
    pub(super) fn inspect_refresh(&mut self) {
        self.hud.prepare(&self.profile);
        if self.page == Page::Inspect {
            self.hud.mount(self.hwnd, self.test);
        }
    }
    pub(super) fn inspect_action(&mut self, act: Act) {
        let h = &mut self.hud;
        match act {
            Act::ConfirmTree if h.tree && h.confirm => {
                // This is a saved-build action, even when Wayglass itself
                // has focus. Never reuse a live projection on this path.
                // Only a new foreground scan can enable rings or picking.
                h.view = None;
                h.map = None;
                h.moved = false;
                let pending = h.pending.take();
                h.confirm = false;
                h.prepare(&self.profile);
                h.pending = pending;
                self.scroll = self.resume_tree_choices().min(self.path_scroll_limit());
            }
            Act::Notables if h.tree => {
                h.notables = !h.notables;
                h.populate(&self.profile);
            }
            Act::Align if !h.tree => {
                h.aligning = !h.aligning;
                h.first = None;
            }
            Act::Extra => {
                if h.tree {
                    h.extra = !h.extra
                } else {
                    self.profile.inventory = [0.; 3]
                }
                h.populate(&self.profile);
                if !h.tree {
                    self.persist()
                }
            }
            _ => (),
        }
        self.hud.mount(self.hwnd, self.test);
    }
    fn anchor_point(&mut self, x: i32, y: i32) {
        let h = &mut self.hud;
        let (l, t, w, height) = h.rect;
        if h.tree || !(l..l + w).contains(&x) || !(t..t + height).contains(&y) {
            return;
        }
        self.note.clear();
        let Some(a) = h.first else {
            h.first = Some((x, y));
            return;
        };
        let Some(fit) = inventory_fit(w, height, (a.0 - l, a.1 - t), (x - l, y - t)) else {
            self.note = "Check the slot positions and try again.".into();
            return;
        };
        self.profile.inventory = fit;
        h.first = None;
        h.aligning = false;
        h.populate(&self.profile);
        h.mount(self.hwnd, self.test);
        self.persist();
    }
    pub(super) fn tree_moved(&mut self) -> bool {
        self.end_pick();
        let h = &mut self.hud;
        if !h.tree || h.confirm || h.moved || (h.view.is_none() && !h.aligning) {
            return false;
        }
        h.scan.reset_label();
        h.moved = true;
        if let Some(d) = h.distance.as_mut() {
            d.moved();
        }
        h.first = None;
        h.aligning = false;
        h.view = None;
        h.map = None;
        h.active = None;
        h.badges.clear();
        h.spots.clear();
        h.pan_start = None;
        self.note = if self.page == Page::Tree && host::tree_unavailable() {
            "Tree moved. Passive shortcut unavailable.".into()
        } else if self.page == Page::Tree {
            format!("Tree moved. Press {} to scan again.", host::tree_shortcut())
        } else {
            String::new()
        };
        true
    }
    pub(super) fn inspect_tick(&mut self, p: POINT, inside: bool) -> bool {
        if !self.attached
            || !matches!(
                self.page,
                Page::Inspect | Page::Tree | Page::Gear | Page::Damage | Page::Defence
            )
        {
            return false;
        }
        if self.hud.rect.2 == 0 {
            return false;
        }
        if game_rect(self.origin) != Some(self.hud.rect) {
            self.hide();
            return false;
        }
        let key = |n: u16| unsafe { GetAsyncKeyState(n as i32) < 0 };
        let click = key(VK_LBUTTON) || key(VK_MBUTTON) || key(VK_RBUTTON);
        let eligible = self.editor.is_none()
            && !key(VK_CONTROL)
            && !key(VK_MENU)
            && unsafe { GetForegroundWindow() } == self.origin;
        if self.hud.close_edge(self.hud.close_down(), eligible) {
            self.hide();
            return false;
        }
        if self.pick_tick() {
            return true;
        }
        if self.hud.picker.is_none()
            && self.hud.pick_wait.is_none()
            && self.hud.panned(p, inside, click)
        {
            return self.tree_moved();
        }
        if self.page == Page::Inspect && self.hud.distance.is_some() {
            return self.path_hover_tick(p, inside, click);
        }
        let changed = self.page == Page::Inspect
            && !self.hud.aligning
            && if inside {
                self.hud.active.take().is_some()
            } else {
                self.hud.hit(p)
            };
        if changed {
            self.note.clear();
        }
        changed
    }
    pub(super) fn inspect_panel(&mut self, c: &mut Canvas) {
        if self.map_open() {
            self.route_map_panel(c);
            return;
        }
        c.image(
            if self.hud.tree {
                "atlas-compact"
            } else {
                "folio"
            },
            (0, 0, 324, 225),
        );
        c.image("frieze", (10, 11, 304, 30));
        let scan = self.hud.scan.heading();
        c.text(
            if let Some(s) = scan.as_deref() {
                s
            } else if let Some(d) = &self.hud.distance {
                d.heading()
            } else if self.hud.tree {
                "PASSIVE TREE"
            } else {
                "EQUIPMENT"
            },
            (43, 11, 238, 30),
            if scan.is_some() { 14 } else { 16 },
            GOLD,
            5,
        );
        self.actions.push(((4, 4, 276, 40), Act::Drag));
        c.image(
            if self.hot == Act::Close {
                "closehover"
            } else {
                "cross"
            },
            (280, 8, 34, 34),
        );
        self.actions.push(((280, 8, 34, 34), Act::Close));
        let tree = self.hud.tree;
        if self.hud.distance.is_some() {
            self.path_panel(c);
            return;
        }
        if tree && self.hud.confirm {
            c.text("Tree not recognised", (17, 46, 290, 27), 17, FG, 5);
            c.image("rule", (46, 73, 232, 5));
            let mappable = self
                .profile
                .review
                .as_ref()
                .is_some_and(|r| !routes::notables(&r.tree).is_empty());
            let message = if mappable {
                "Open the saved map or report now.\nFor rings, open the passive tree,\nzoom out and rescan."
            } else if self.profile.review.is_none() {
                "Open Report to import a build.\nFor rings, open the passive tree,\nzoom out and rescan."
            } else {
                "Open Report to review your build.\nThis tree version has no map data."
            };
            c.text(message, (14, 80, 296, 63), 14, FG, 17);
            self.btn(
                c,
                (14, 145, 113, 32),
                if self.profile.review.is_some() {
                    "Saved tree"
                } else {
                    "Import options"
                },
                false,
                Act::ConfirmTree,
            );
            self.btn(
                c,
                (131, 145, 87, 32),
                "Report",
                !mappable,
                Act::Page(Page::Tree),
            );
            self.btn(c, (222, 145, 87, 32), "Rescan", false, Act::Rescan);
            if mappable {
                self.btn(
                    c,
                    (14, 181, 295, 31),
                    "Open planning map",
                    true,
                    Act::TreeMap,
                );
            } else {
                c.text(
                    if host::tree_unavailable() {
                        "Passive shortcut unavailable".to_owned()
                    } else {
                        format!("{}   ·   Retry detection", host::tree_shortcut())
                    },
                    (14, 189, 296, 24),
                    12,
                    DUST,
                    1,
                );
            }
            if !self.note.is_empty() {
                c.image("row2", (15, 78, 294, 66));
                c.text(&self.note, (18, 80, 288, 62), 12, GOLD, 17);
            }
            return;
        }
        if self.hud.aligning && !tree {
            let second = self.hud.first.is_some();
            let node = if second { "Boots" } else { "Helmet" };
            for (i, label) in ["1   First point", "2   Second point"].iter().enumerate() {
                let active = (i == 1) == second;
                let x = 14 + 150 * i as i32;
                c.image(if active { "row2" } else { "row1" }, (x, 46, 146, 24));
                if active {
                    c.fill((x + 1, 68, 144, 2), GOLD);
                }
                c.text(
                    label,
                    (x, 46, 146, 22),
                    13,
                    if active { GOLD } else { DUST },
                    if active { 5 } else { 1 },
                );
            }
            c.text(node, (43, 74, 238, 31), 17, FG, 5);
            c.text(
                if host::display_chord("Ctrl+Alt+G") == "Unavailable" {
                    "Inventory shortcut unavailable."
                } else {
                    "Hover the centre and press Ctrl+Alt+G."
                },
                (14, 108, 296, 23),
                13,
                GOLD,
                5,
            );
            c.text(
                "Use the equipped item, even if unmarked.",
                (14, 130, 296, 21),
                13,
                FG,
                1,
            );
            self.btn(c, (85, 157, 154, 31), "Cancel alignment", false, Act::Align);
        } else if self.profile.review.is_none() {
            c.text("Import a build", (19, 49, 285, 28), 18, GOLD, 5);
            c.text("Copy the Path of Building 2 export code from poe.ninja or PoB2. Wayglass checks the selected build on this PC.",(24,84,276,70),13,FG,17);
            self.btn(c, (14, 158, 135, 32), "Open poe.ninja", false, Act::Open);
            self.btn(c, (151, 158, 159, 32), "Import PoB2", true, Act::Import);
        } else {
            let current = self.hud.active.and_then(|i| self.hud.spots.get(i));
            if let Some(s) = current {
                let size = (11..=15)
                    .rev()
                    .find(|&n| c.fits(&s.title, (16, 45, 292, 25), n, 5))
                    .unwrap_or(11);
                c.text(
                    &s.title,
                    (16, 45, 292, 25),
                    size,
                    if s.level == 2 {
                        RED
                    } else if s.level == 0 && tree {
                        0x81e6cc
                    } else {
                        GOLD
                    },
                    5,
                );
                c.image("rule", (33, 69, 258, 5));
                if let Some(rows) = (!tree).then(|| gear_hover(s)).flatten() {
                    for (i, text) in rows.iter().enumerate() {
                        let area = (14, 76 + 31 * i as i32, 296, 30);
                        let size = (10..=if i == 0 { 16 } else { 14 })
                            .rev()
                            .find(|&n| c.fits(text, area, n, 1))
                            .unwrap_or(10);
                        c.text(text, area, size, if i == 0 { GOLD } else { FG }, 1);
                    }
                } else {
                    let details = if s.lines.is_empty() {
                        "No mismatch detected".into()
                    } else {
                        s.lines
                            .iter()
                            .take(2)
                            .map(|n| format!("•  {n}"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    };
                    let area = (19, 78, 286, 69);
                    let size = if c.fits(&details, area, 14, 17) {
                        14
                    } else if c.fits(&details, area, 13, 17) {
                        13
                    } else {
                        12
                    };
                    c.text(details, area, size, FG, 17);
                }
            } else {
                if tree {
                    if let Some(review) = &self.profile.review {
                        let unused = review
                            .flagged_nodes
                            .iter()
                            .filter(|(_, why)| why.starts_with("Unused"))
                            .count();
                        let spare = review
                            .flagged_nodes
                            .iter()
                            .filter(|(_, why)| why.contains("travel choice"))
                            .count();
                        for (x, n, label, ink) in [
                            (13, review.active_nodes.len(), "Nodes", FG),
                            (113, unused, "Red", RED),
                            (213, spare, "Spare", GOLD),
                        ] {
                            c.image("row1", (x, 44, 98, 28));
                            c.fill((x + 1, 45, 96, 1), 0x65523b);
                            let number = n.to_string();
                            let slot = (x + 2, 44, 40, 28);
                            let size = (11..=17)
                                .rev()
                                .find(|&s| c.fits(&number, slot, s, 5))
                                .unwrap_or(11);
                            c.text(number, slot, size, ink, 5);
                            c.text(label, (x + 44, 44, 53, 28), 13, FG, 4);
                        }
                    }
                } else {
                    let area = (14, 43, 296, 24);
                    let size = if c.fits(&self.hud.status, area, 14, 5) {
                        14
                    } else {
                        12
                    };
                    c.text(&self.hud.status, area, size, FG, 5);
                    c.image("rule", (31, 65, 262, 5));
                }
                if tree {
                    let h = &self.hud;
                    c.image("row0", (13, 74, 298, 71));
                    if h.map.is_none() {
                        character::passive_socket(c, 38, 89, GOLD);
                        character::passive_socket(c, 286, 89, GOLD);
                        let (state, guide) = if h.moved {
                            (
                                "Tree moved",
                                "Rescan to place rings at this zoom.\nYour route is still here.",
                            )
                        } else if self
                            .profile
                            .review
                            .as_ref()
                            .is_some_and(|r| crate::routes::notables(&r.tree).is_empty())
                        {
                            ("Tree version unknown", "Open Report to check your import.\nThis tree has no position data.")
                        } else {
                            (
                                "Rings paused",
                                "Zoom out and rescan for rings.\nUse Map to plan right away.",
                            )
                        };
                        c.text(state, (55, 76, 214, 25), 15, GOLD, 5);
                        let area = (17, 101, 290, 43);
                        let size = if c.fits(guide, area, 14, 17) { 14 } else { 13 };
                        c.text(guide, area, size, FG, 17);
                    } else {
                        let shown = h.spots.len();
                        let state = if shown == 0 {
                            "Aligned   ·   No rings in view".to_owned()
                        } else {
                            format!(
                                "Aligned   ·   {shown} {} in view",
                                if shown == 1 { "ring" } else { "rings" }
                            )
                        };
                        c.text(state, (14, 74, 296, 22), 14, GREEN, 5);
                        c.text("Red   ·   Likely unused", (16, 94, 292, 23), 13, RED, 5);
                        c.text("Amber  ·  Review", (16, 118, 145, 22), 13, GOLD, 5);
                        c.fill((162, 122, 1, 14), LINE);
                        c.text("Teal  ·  Notable", (164, 118, 144, 22), 13, 0x81e6cc, 5);
                    }
                } else {
                    for (i, (icon, label, ink)) in [
                        ("warn", "Likely unused modifier", RED),
                        ("spare", "Review or partly useful", GOLD),
                        ("clear", "No mismatch detected", GREEN),
                    ]
                    .iter()
                    .enumerate()
                    {
                        let y = 71 + i as i32 * 25;
                        c.image(icon, (58, y, 23, 23));
                        c.text(label, (89, y, 213, 23), 14, *ink, 4);
                    }
                }
            }
            self.btn(
                c,
                (12, 148, 90, 31),
                if tree { "Report" } else { "Gear" },
                false,
                Act::Page(if tree { Page::Tree } else { Page::Gear }),
            );
            self.btn(
                c,
                (105, 148, 105, 31),
                if tree {
                    if self.hud.extra {
                        "Hide spare"
                    } else {
                        "Spare stats"
                    }
                } else {
                    "Defences"
                },
                !tree || self.hud.extra,
                if tree {
                    Act::Extra
                } else {
                    Act::Page(Page::Defence)
                },
            );
            if tree {
                self.btn(
                    c,
                    (212, 148, 99, 31),
                    "Rescan",
                    self.hud.map.is_none(),
                    Act::Rescan,
                );
            } else {
                if host::display_chord("Ctrl+Alt+G") == "Unavailable" {
                    c.text("Unavailable", (212, 148, 99, 31), 12, DUST, 5);
                } else {
                    self.btn(c, (212, 148, 99, 31), "Align", false, Act::Align);
                }
            }
            if tree {
                if self.hud.map.is_none()
                    && self
                        .profile
                        .review
                        .as_ref()
                        .is_some_and(|r| !routes::notables(&r.tree).is_empty())
                {
                    self.btn(c, (12, 182, 90, 30), "Map", false, Act::TreeMap);
                } else {
                    self.btn(
                        c,
                        (12, 182, 90, 30),
                        "Notables",
                        self.hud.notables,
                        Act::Notables,
                    );
                }
                self.btn(
                    c,
                    (105, 182, 105, 30),
                    "Distance",
                    true,
                    Act::Path(PathCmd::Open),
                );
                self.btn(c, (212, 182, 99, 30), "Import PoB2", false, Act::Import);
            } else {
                self.btn(c, (12, 182, 154, 30), "Import PoB2", false, Act::Import);
                self.btn(c, (170, 182, 141, 30), "Reset slots", false, Act::Extra);
            }
        }
        if !self.note.is_empty() {
            let top = if self.hud.aligning { 107 } else { 79 };
            let h = if self.hud.aligning { 48 } else { 66 };
            c.image("row2", (12, top, 300, h));
            c.text(&self.note, (18, top + 1, 288, h - 2), 12, GOLD, 17);
        }
        if self.hud.aligning || self.profile.review.is_none() {
            c.text(
                if tree {
                    "Passive tree   ·   Esc to close"
                } else {
                    "Inventory   ·   Esc to close"
                },
                (15, 191, 294, 24),
                12,
                DUST,
                1,
            );
        }
    }
}
#[cfg(test)]
mod visibility;

#[cfg(test)]
mod tests {
    use super::*;
    fn mapped_app(red: bool) -> App {
        let mut a = App::new(true);
        a.page = Page::Inspect;
        a.visible = true;
        a.locked = true;
        a.hud.tree = true;
        a.hud.rect = (-1920, -225, 1920, 1080);
        a.hud.confirm = true;
        let mut review = passives::Review {
            tree: "1_0".into(),
            notables: vec!["First".into(), "Second".into()],
            active_nodes: vec![
                (703, "First".into()),
                (327, "Second".into()),
                (419, "Travel".into()),
            ],
            flagged_nodes: vec![(419, "Optional travel choice".into())],
            ..Default::default()
        };
        if red {
            review
                .flagged_nodes
                .push((703, "Unused attack modifier".into()));
        }
        a.profile.review = Some(review);
        a.hud.prepare(&a.profile);
        assert!(a.hud.spots.is_empty() && a.hud.anchors.is_empty());
        let mut c = Canvas::new(324, 225, 1.).unwrap();
        a.render(&mut c);
        assert!(a.actions.iter().any(|e| e.1 == Act::ConfirmTree));
        assert!(a.actions.iter().any(|e| e.1 == Act::Page(Page::Tree)));
        a.act(Act::ConfirmTree);
        assert!(!a.hud.confirm && a.hud.map.is_none());
        a.render(&mut c);
        assert!(!a.actions.iter().any(|v| v.1 == Act::Align));
        assert!(a.actions.iter().any(|v| v.1 == Act::Rescan));
        let v = registration::View::manual_only(a.hud.rect);
        let pt = |id| {
            let (x, y) = registration::position("1_0", id).unwrap();
            (
                id,
                -960 + ((x - 6000.) * 0.145).round() as i32,
                261 + ((y + 7200.) * 0.145).round() as i32,
            )
        };
        a.hud.map = Some(v.manual("1_0", pt(703), pt(327)).unwrap());
        a.hud.view = Some(v);
        a.hud.populate(&a.profile);
        assert!(a.hud.map.is_some() && !a.hud.aligning && a.visible);
        a
    }

    #[test]
    fn import_from_a_live_tree_session_updates_all_pages() {
        let mut a = mapped_app(false);
        a.attached = true;
        let pages = [Page::Inspect, Page::Tree, Page::Gear, Page::Defence];
        let classes = [
            "Witch",
            "Warrior",
            "Huntress",
            "Ranger",
            "Sorceress",
            "Monk",
            "Mercenary",
        ];
        for step in 0..112 {
            let class = classes[step % classes.len()];
            let life = 1960 + step as i32;
            let code = format!(
                r#"<PathOfBuilding2><Build className="{class}" level="80">
            <PlayerStat stat="Life" value="{life}"/><PlayerStat stat="Armour" value="7000"/>
            <PlayerStat stat="EnergyShield" value="300"/><PlayerStat stat="FireResist" value="70"/>
            <PlayerStat stat="ColdResist" value="71"/><PlayerStat stat="LightningResist" value="72"/>
            <PlayerStat stat="ChaosResist" value="45"/></Build>
            <Tree><Spec treeVersion="1_0" nodes="703,327,419"/></Tree>
            <Skills><Skill><Gem nameSpec="Fireball"/></Skill></Skills></PathOfBuilding2>"#
            );
            let p = pages[step % 4];
            a.change(p);
            a.hud.tree = matches!(p, Page::Tree | Page::Inspect);
            a.import_result(Ok(code));
            assert_eq!(a.page, p);
            assert_eq!(a.profile.stats[0], life);
            let saved = serde_json::to_vec(&a.profile).unwrap();
            let mut after = App::new(true);
            after.profile = serde_json::from_slice(&saved).unwrap();
            for page in [Page::Defence, Page::Gear, Page::Tree] {
                after.change(page);
                assert_eq!(
                    &after.profile.stats[..7],
                    &[life, 300, 7000, 70, 71, 72, 45]
                );
                assert_eq!(after.profile.review.as_ref().unwrap().active_nodes.len(), 3);
            }
            a.import_result(Err("Empty clipboard".into()));
            assert_eq!(a.page, p);
            assert_eq!(serde_json::to_vec(&a.profile).unwrap(), saved);
        }
    }

    #[test]
    fn no_red_flags_still_shows_landmarks_without_false_positives() {
        let mut a = mapped_app(false);
        assert!(a.hud.notables);
        assert!(a.hud.status.contains("0 red"));
        assert_eq!(a.hud.spots.len(), 2);
        assert!(a.hud.spots.iter().all(|s| s.level == 0));
        for _ in 0..5 {
            a.act(Act::Extra);
            assert_eq!(a.hud.spots.len(), 3);
            assert_eq!(a.hud.spots[0].level, 1);
            a.act(Act::Notables);
            assert_eq!(a.hud.spots.len(), 1);
            a.act(Act::Extra);
            assert!(a.hud.spots.is_empty());
            a.act(Act::Notables);
            assert_eq!(a.hud.spots.len(), 2);
        }
        assert!(a.visible && a.locked);
    }

    #[test]
    fn reflow_and_pan_preserve_tree_without_manual_capture() {
        let mut a = mapped_app(true);
        let count_red = |a: &App| a.hud.spots.iter().filter(|s| s.level == 2).count();
        assert_eq!(count_red(&a), 1);
        a.act(Act::Notables);
        assert_eq!(a.hud.spots.len(), 2);
        assert_eq!(count_red(&a), 1);
        let p = |x| POINT { x, y: 155 };
        for _ in 0..50 {
            a.hud.panel_press();
            assert!(!a.hud.panned(p(700), false, true));
            assert!(!a.hud.panned(p(1410), false, true));
            assert!(!a.hud.panned(p(1200), false, false));
            assert!(!a.hud.panned(p(700), false, true));
            assert!(!a.hud.panned(p(704), false, true));
            assert!(!a.hud.panned(p(705), false, false));
        }
        assert!(a.visible && a.hud.map.is_some());
        assert!(!a.hud.panned(p(600), false, true));
        assert!(a.hud.panned(p(613), false, true));
        assert!(a.tree_moved());
        assert!(a.visible && a.locked && a.hud.map.is_none() && a.hud.spots.is_empty());
        assert!(!a.tree_moved());
        a.act(Act::Align);
        assert!(a.hud.moved && !a.hud.aligning && a.hud.first.is_none());
    }
    #[test]
    fn alignment_uses_uniform_offsets_on_negative_monitors() {
        let (w, h) = (1920, 1080);
        let fit = inventory_fit(w, h, (1547, 173), (1677, 409)).unwrap();
        let pos = aligned(-333, 163, h, fit);
        assert_eq!(pos, (-373, 173));
        assert!(inventory_fit(w, h, (1547, 173), (171, 192)).is_none());
        assert!(inventory_fit(w, h, (1547, 173), (1547, 173)).is_none());
    }
    #[test]
    fn held_keys_and_scaled_hit_targets() {
        let mut h = Hud {
            tree: true,
            held: true,
            ..Default::default()
        };
        for _ in 0..250 {
            assert!(!h.close_edge(true, true));
        }
        assert!(!h.close_edge(false, true));
        assert!(!h.close_edge(true, false));
        assert!(!h.close_edge(true, true));
        assert!(!h.close_edge(false, true));
        assert!(h.close_edge(true, true));
        assert!(!h.close_edge(true, true));
        h.spots.push(Spot {
            x: 250,
            y: 205,
            title: "Passive".into(),
            level: 2,
            lines: Vec::new(),
        });
        for height in [450, 540, 720, 900, 1080, 1440, 2160, 4320] {
            h.rect = (0, 0, height * 16 / 9, height);
            let size = h.unit();
            let edge = (26. * size).round() as i32;
            assert!(h.hit(POINT {
                x: 250 + edge,
                y: 205
            }));
            assert_eq!(h.active, Some(0));
            assert!(h.hit(POINT {
                x: 250 + edge + 6,
                y: 205
            }));
            assert_eq!(h.active, None);
        }
    }
    #[test]
    fn gear_requirement_hover_fits_and_tolerates_minor_drift() {
        let mut h = Hud {
            rect: (0, 0, 1920, 1080),
            ..Default::default()
        };
        h.spots.push(Spot {
            x: 260,
            y: 190,
            title: "Gloves".into(),
            level: 1,
            lines: vec!["Int 103 / 95 required  ·  8 spare of +23".into()],
        });
        assert!(!h.hit(POINT { x: 305, y: 190 }));
        assert!(h.hit(POINT { x: 260, y: 190 }));
        assert!(!h.hit(POINT { x: 305, y: 190 }));
        assert_eq!(h.active, Some(0));
        assert!(h.hit(POINT { x: 315, y: 190 }));
        assert_eq!(h.active, None);
        let spot = &mut h.spots[0];
        let rows = gear_hover(spot).unwrap();
        assert_eq!(rows[1], "103 total  /  95 required  ·  8 spare");
        assert_eq!(rows[0], "Intelligence +23");
        spot.lines.push("Another review".into());
        let multiple = gear_hover(spot).unwrap();
        assert!(multiple[0].ends_with("1 more in Gear"));
        for scale in [0.5, 0.8, 1., 1.25, 1.5, 2.] {
            let mut c = Canvas::new((324. * scale) as i32, (225. * scale) as i32, scale).unwrap();
            for row in rows.iter().chain(&multiple) {
                assert!(c.fits(row, (14, 76, 296, 30), 11, 1), "{scale} {row}");
            }
        }
        spot.level = 2;
        assert!(gear_hover(spot).is_none());
    }

    #[test]
    fn severity_and_pointer_target() {
        let mut a = App::new(true);
        let mut r = passives::Review::default();
        for (i, slot) in ["Boots", "Amulet", "Ring 1"].iter().enumerate() {
            let mut g = passives::Gear {
                slot: slot.to_string(),
                ..Default::default()
            };
            if i > 0 {
                g.notes.push("Optional".into());
            }
            if i > 1 {
                g.conflicts.push("Unused".into());
            }
            r.gear.push(g);
        }
        a.profile.review = Some(r);
        a.hud.rect = (-1920, 0, 1920, 1080);
        a.hud.prepare(&a.profile);
        assert_eq!(a.hud.spots.len(), 3);
        assert_eq!(
            a.hud.spots.iter().map(|s| s.level).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert!(a.hud.hit(POINT { x: -436, y: 307 }));
        assert_eq!(a.hud.active, Some(2));
        assert_eq!(a.hud.spots[2].lines[0], "Unused");
        assert!(a.hud.hit(POINT { x: -1200, y: 780 }));
        assert!(a.hud.active.is_none());
    }
    #[test]
    fn anchors_exclude_ascendancy_and_keep_same_name_notables() {
        let mut h = Hud {
            tree: true,
            ..Default::default()
        };
        let review = passives::Review {
            tree: "1_0".into(),
            notables: vec!["Devastation".into()],
            active_nodes: vec![
                (48006, "Devastation".into()),
                (1155, "Devastation".into()),
                (1155, "Devastation".into()),
                (62804, "Devastation".into()),
            ],
            ..Default::default()
        };
        assert!(registration::position("1_0", 62804).is_some());
        assert!(!registration::main_tree("1_0", 62804));
        h.prepare(&Profile {
            review: Some(review),
            ..Default::default()
        });
        assert_eq!(
            h.anchors,
            vec![(1155, "Devastation".into()), (48006, "Devastation".into())]
        );
    }
    #[test]
    fn hovered_tree_notable_title_uses_teal_ink() {
        let mut a = mapped_app(false);
        assert_eq!(a.hud.spots[0].level, 0);
        let mut hovered = Canvas::new(324, 225, 1.).unwrap();
        a.hud.active = Some(0);
        a.render(&mut hovered);
        let px = hovered.fixture_pixels();
        let has_teal = (45..70).any(|y| {
            (16..308).any(|x| {
                let i = (y * 324 + x) * 4;
                px[i] >= 0x90 && px[i + 1] >= 0xb0 && px[i + 2] <= 0xa0
            })
        });
        assert!(has_teal);
    }
    #[test]
    #[ignore = "Creates private hidden marker windows"]
    fn private_marker_styles_and_release() {
        let mut app = App::new(true);
        app.init_window();
        assert!(!app.hwnd.is_null());
        for tree in [true, false] {
            for level in 0..3 {
                let pos = Spot {
                    x: 200,
                    y: 220,
                    level,
                    title: String::new(),
                    lines: vec![],
                };
                let badge = Badge::create(app.hwnd, &pos, tree, 1.25, true).unwrap();
                let h = badge.handle;
                let mask = WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
                unsafe {
                    assert_eq!(IsWindowVisible(h), 0);
                    assert_eq!(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & mask, mask);
                    assert_eq!(SendMessageW(h, WM_NCHITTEST, 0, 0), HTTRANSPARENT as isize);
                    drop(badge);
                    assert_eq!(IsWindow(h), 0);
                }
            }
        }
        unsafe {
            DestroyWindow(app.hwnd);
        }
    }
}

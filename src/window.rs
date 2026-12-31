use super::*;
use std::ptr::null;
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::MK_LBUTTON;
fn key(v: u16) -> bool {
    unsafe { GetAsyncKeyState(v as i32) < 0 }
}
fn waystone_modifier() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(key)
}
fn cursor() -> POINT {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        p
    }
}
fn work(p: POINT) -> (RECT, f64) {
    unsafe {
        let m = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(m, &mut info);
        let (mut x, mut y) = (96, 96);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (info.rcWork, (x as f64 / 96.).clamp(1., 4.))
    }
}
// No idle clock. Only time continuously spent beyond the reading area counts.
fn should_dismiss(locked: bool, card: bool, entered: bool, away: Duration) -> bool {
    !locked
        && if card {
            away >= Duration::from_secs(3)
        } else {
            entered && away >= Duration::from_millis(2500)
        }
}
// Ctrl+F places a check just off the item. The tooltip, the gap and
// the target panel form one reading area, including on scaled monitors.
fn in_reading_margin(p: POINT, b: &RECT, scale: f64) -> bool {
    let px = (96. * scale).round() as i32;
    p.x >= b.left.saturating_sub(px)
        && p.x < b.right.saturating_add(px)
        && p.y >= b.top.saturating_sub(px)
        && p.y < b.bottom.saturating_add(px)
}
fn place(p: POINT, r: RECT, w: i32, h: i32, dx: i32, dy: i32) -> (i32, i32) {
    let x = (p.x - dx).clamp(r.left, (r.right - w).max(r.left));
    let y = (p.y - dy).clamp(r.top, (r.bottom - h).max(r.top));
    (x, y)
}
impl App {
    pub fn init_window(&mut self) {
        unsafe {
            let class = wide("WayglassOverlay2");
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                ..Default::default()
            };
            RegisterClassW(&wc);
            self.hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                wide("Wayglass").as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if self.hwnd.is_null() {
                host::quit();
                return;
            }
            // The frame is painted to all four client edges. Windows 11 otherwise
            // masks its corners and adds a second one-pixel system outline.
            // Older Windows versions ignore these two optional preferences.
            for (attribute, value) in [
                (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND as u32),
                (DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE),
            ] {
                let _hr = DwmSetWindowAttribute(
                    self.hwnd,
                    attribute as u32,
                    std::ptr::from_ref(&value).cast(),
                    size_of_val(&value) as u32,
                );
            }
        }
    }
    pub fn show(&mut self, page: Page, lock: bool, game: bool) {
        if !self.test && page == Page::Card {
            host::waystone_keys(false);
        }
        self.history.clear();
        self.stash = stash::Panel::default();
        self.well.clear();
        self.return_to_swap = false;
        if self.hwnd.is_null() {
            return;
        }
        if !matches!(
            page,
            Page::Inspect | Page::Gear | Page::Defence | Page::Tree
        ) || !game
        {
            self.hud = marks::Hud::default();
        }
        let p = cursor();
        let (r, dpi) = work(p);
        if page != Page::Card {
            self.preview = false
        }
        zoom::watch(
            self.hwnd,
            !self.test && game && self.hud.tree && matches!(page, Page::Tree | Page::Inspect),
        );
        unsafe {
            KillTimer(self.hwnd, CHECK_FRONT);
        }
        self.page = page;
        self.locked = lock;
        self.attached = game;
        self.note.clear();
        self.editor = None;
        self.release();
        self.scroll = 0;
        self.detail = None;
        self.held = [true; 3];
        self.entered = false;
        self.last_front_check = Instant::now();
        self.paused = false;
        self.transition_press = None;
        self.lost_focus = false;
        self.outside = None;
        self.hot = Act::Noop;
        self.hover = (-1, -1);
        unsafe {
            let fg = GetForegroundWindow();
            let switching_hud = fg.is_null()
                && game
                && !self.test
                && self.hud.rect.2 > 0
                && marks::game_rect(self.origin) == Some(self.hud.rect);
            if fg != self.hwnd && !switching_hud {
                self.origin = if game && !self.test {
                    host::foreground_game()
                        .or_else(|| {
                            (self.hud.rect.2 > 0 && !self.origin.is_null()).then_some(self.origin)
                        })
                        .unwrap_or(null_mut())
                } else {
                    fg
                }
            }
        }
        let (w, h) = self.size();
        self.scale = dpi
            .min((r.right - r.left) as f64 / w as f64)
            .min((r.bottom - r.top) as f64 / h as f64)
            .max(0.4);
        let px = |n: i32| (n as f64 * self.scale).round() as i32;
        let (wid, hei) = (px(w), px(h));
        let (l, t, gw, gh) = self.hud.rect;
        let (dx, dy) = match page {
            Page::Inspect | Page::Gear | Page::Defence if game && !self.hud.tree && gw > 0 => {
                let ideal = l + gw - gh * 610 / 1080 - wid - px(14);
                (p.x - ideal.max(l), p.y - t - ((gh - hei) / 2).max(0))
            }
            Page::Inspect | Page::Tree if game && self.hud.tree => {
                (p.x - l - px(16), p.y - t - ((gh - hei) / 2).max(0))
            }
            Page::Stash => (
                p.x - (r.right - wid - px(22)),
                p.y - (r.top + (r.bottom - r.top - hei) / 2),
            ),
            Page::Card => (px(15), px(15)),
            Page::Stone if game => (px(30 + 428 * self.pct / 125), px(280)),
            Page::Check | Page::Swap | Page::Value | Page::Abyss | Page::Craft | Page::Plan => {
                if p.x + wid + px(14) <= r.right {
                    (-px(12), px(110))
                } else {
                    (wid + px(12), px(110))
                }
            }
            _ => (px(244), px(138)),
        };
        let (x, y) = place(p, r, wid, hei, dx, dy);
        self.paint = Canvas::new(wid, hei, self.scale);
        self.visible = true;
        self.sync_waystone_keys();
        if !self.test {
            let inside = (x..x + wid).contains(&p.x) && (y..y + hei).contains(&p.y);
            self.escape_edge(unsafe { GetForegroundWindow() }, inside, key);
        }
        self.draw();
        unsafe {
            let mut style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            if page == Page::Card {
                style |= WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT
            }
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style as isize);
            if page == Page::Card {
                SetLayeredWindowAttributes(self.hwnd, 0, 254, LWA_ALPHA);
            }
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                wid,
                hei,
                SWP_NOACTIVATE
                    | (if self.test {
                        SWP_HIDEWINDOW
                    } else {
                        SWP_SHOWWINDOW
                    })
                    | SWP_FRAMECHANGED,
            );
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    pub(super) fn dock_stash(&self) {
        if self.test || !self.attached || self.hwnd.is_null() {
            return;
        }
        unsafe {
            let mut r = RECT::default();
            if GetWindowRect(self.hwnd, &mut r) == 0 {
                return;
            }
            let (area, _) = work(POINT {
                x: (r.left + r.right) / 2,
                y: (r.top + r.bottom) / 2,
            });
            let x = (area.right - (r.right - r.left) - (22. * self.scale).round() as i32)
                .max(area.left);
            let y = (area.top + (area.bottom - area.top - (r.bottom - r.top)) / 2).max(area.top);
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE,
            );
        }
    }
    pub(super) fn restore_game_focus(&self) {
        if self.test || !self.attached {
            return;
        }
        unsafe {
            if GetForegroundWindow() == self.hwnd && IsWindow(self.origin) != 0 {
                SetForegroundWindow(self.origin);
            }
        }
    }
    pub fn hide(&mut self) {
        if matches!(&self.live, listings::State::Working(_)) {
            self.live = listings::State::Inactive;
        }
        if !self.test {
            host::waystone_keys(false);
        }
        self.history.clear();
        self.stash = stash::Panel::default();
        self.well.clear();
        if !self.test {
            zoom::watch(self.hwnd, false);
        }
        if !self.visible {
            return;
        }
        self.visible = false;
        self.paused = false;
        self.transition_press = None;
        self.hud = marks::Hud::default();
        self.editor = None;
        self.sliding = false;
        self.moving = None;
        unsafe {
            if !self.hwnd.is_null() {
                KillTimer(self.hwnd, CHECK_FRONT);
            }
            let return_focus =
                self.attached && GetForegroundWindow() == self.hwnd && IsWindow(self.origin) != 0;
            if !self.hwnd.is_null() && GetCapture() == self.hwnd {
                ReleaseCapture();
            }
            ShowWindow(self.hwnd, SW_HIDE);
            if return_focus {
                SetForegroundWindow(self.origin);
            }
        }
        self.paint = None;
    }
    // The foreground game and a focused overlay deliver Escape differently.
    // Both paths consume just the innermost layer for each key press.
    fn escape_panel(&mut self) {
        if self.end_pick() {
            self.draw();
        } else if self.editor.take().is_some() {
            self.restore_game_focus();
            self.draw();
        } else if self.page == Page::Stash && self.stash.in_setup() {
            self.stash_back();
            self.draw();
        } else {
            self.hide();
        }
    }
    fn reading_item(&self) -> bool {
        self.attached
            && self.hud.rect.2 == 0
            && matches!(
                self.page,
                Page::Check
                    | Page::Swap
                    | Page::Stash
                    | Page::Value
                    | Page::Craft
                    | Page::Plan
                    | Page::Gear
                    | Page::Defence
                    | Page::Abyss
            )
    }
    // A temporary change of focus retains the page. Windows often passes
    // through NULL. Only an actual other app temporarily takes us off screen.
    pub(super) fn pause_for_focus(&mut self, fg: HWND, _sample: Instant) -> bool {
        if !self.attached {
            return false;
        }
        if !self.test
            && self.origin != fg
            && self.hud.rect.2 == 0
            && host::foreground_game() == Some(fg)
        {
            self.origin = fg;
        }
        let away = fg.is_null() || (fg != self.hwnd && fg != self.origin);
        let prev_lost = std::mem::replace(&mut self.lost_focus, away);
        let returning = prev_lost && !away;
        if away {
            self.outside = None;
            if !fg.is_null() && !self.paused {
                self.paused = true;
                self.release();
                self.hud.suspend();
                self.hot = Act::Noop;
                self.hover = (-1, -1);
                if !self.test && !self.hwnd.is_null() {
                    zoom::watch(self.hwnd, false);
                    unsafe {
                        KillTimer(self.hwnd, CHECK_FRONT);
                        ShowWindow(self.hwnd, SW_HIDE);
                    }
                }
            }
            return true;
        }
        if returning || self.paused {
            let suspended = std::mem::take(&mut self.paused);
            self.outside = None;
            if suspended {
                self.entered = false;
            }
            if !self.test && !self.hwnd.is_null() {
                // The first eligible sample after a focus gap is a baseline.
                self.held = [true; 3];
                if self.hud.rect.2 != 0 {
                    self.hud.resume_keys();
                }
                if suspended {
                    if self.hud.tree {
                        self.tree_moved();
                    }
                    if self.page == Page::Inspect
                        && marks::game_rect(self.origin) == Some(self.hud.rect)
                    {
                        self.hud.mount(self.hwnd, false);
                    }
                    if self.editor.is_some() {
                        self.note = "Click the field to resume editing.".into();
                    }
                    // poll_frame_prices repaints after polling this frame,
                    // including replies consumed while the panel was hidden.
                    zoom::watch(
                        self.hwnd,
                        self.hud.tree && matches!(self.page, Page::Tree | Page::Inspect),
                    );
                }
                if fg == self.origin {
                    unsafe {
                        PostMessageW(self.hwnd, REASSERT, 0, 0);
                    }
                }
            }
        }
        false
    }
    fn pointer_left(&mut self, p: POINT, b: &RECT, now: Instant) -> bool {
        let card = self.page == Page::Card;
        let inside = p.x >= b.left && p.x < b.right && p.y >= b.top && p.y < b.bottom;
        if inside || (!card && in_reading_margin(p, b, self.scale)) {
            // Ctrl+F opens beside the pointer, inside the margin. Only a visit
            // to the panel itself should arm dismissal after the pointer leaves.
            self.entered |= inside;
            self.outside = None;
            return false;
        }
        if self.locked || self.sliding || self.moving.is_some() || self.editor.is_some() {
            self.outside = None;
            return false;
        }
        let elapsed = now.saturating_duration_since(*self.outside.get_or_insert(now));
        should_dismiss(false, card, self.entered, elapsed)
    }
    fn poll_frame_prices(
        &mut self,
        fg: HWND,
        now: Instant,
        poll: impl FnOnce(&mut Self) -> bool,
    ) -> Option<bool> {
        // Focus gates input and visibility, not exchange deadlines or worker
        // replies. A NULL foreground can persist with the panel still visible.
        let suspended = self.paused;
        let away = self.pause_for_focus(fg, now);
        let changed = poll(self);
        if away {
            if changed && self.visible && !self.paused {
                self.draw();
            }
            return None;
        }
        if changed && self.page == Page::Check && !self.entered {
            self.outside = None;
        }
        // A reply may have been consumed on any previous suspended tick.
        // Always present current state on the first frame after restoring.
        Some(changed || suspended)
    }
    fn accepts_waystone_key(&self) -> bool {
        self.visible
            && !self.paused
            && !self.preview
            && self.attached
            && self.last.is_some()
            && matches!(self.page, Page::Card | Page::Stone)
    }
    fn waystone_registration(&self) -> [bool; 2] {
        if self.test {
            [false; 2]
        } else {
            host::waystone_keys(self.accepts_waystone_key())
        }
    }
    pub(super) fn sync_waystone_keys(&mut self) {
        // A page change may occur between ticks. Seed the fallback keys
        // without acting on a press that started on the previous page.
        self.held[..2].fill(true);
        if !self.test {
            let registered = self.waystone_registration();
            self.waystone_edges(unsafe { GetForegroundWindow() }, registered, key);
        }
    }
    fn waystone_edges(
        &mut self,
        fg: HWND,
        registered: [bool; 2],
        mut read: impl FnMut(u16) -> bool,
    ) -> [bool; 2] {
        let eligible = self.accepts_waystone_key() && !fg.is_null() && fg == self.origin;
        [0, 1].map(|i| {
            if !eligible || registered[i] {
                // Registered keys are delivered via WM_HOTKEY. When polling
                // resumes, require release before accepting a fresh press.
                self.held[i] = true;
                return false;
            }
            let down = read([VK_F6, VK_F7][i]);
            let edge = down && !self.held[i];
            self.held[i] = down;
            edge
        })
    }
    fn escape_edge(&mut self, fg: HWND, inside: bool, read: impl FnOnce(u16) -> bool) -> bool {
        let eligible = self.visible
            && !self.paused
            && !self.lost_focus
            && !fg.is_null()
            && (fg == self.hwnd
                || if self.attached {
                    fg == self.origin
                } else {
                    inside
                });
        if !eligible {
            self.held[2] = true;
            return false;
        }
        let down = read(VK_ESCAPE);
        let edge = down && !self.held[2];
        self.held[2] = down;
        edge
    }
    pub(super) fn waystone_key(&mut self, index: usize) {
        if !self.accepts_waystone_key() || index > 1 {
            return;
        }
        self.held[index] = true;
        match (index, self.page) {
            (0, Page::Card) => self.show(Page::Stone, true, true),
            (0, Page::Stone) => self.hide(),
            (1, _) => self.act(Act::Trade(0)),
            _ => {}
        }
    }
    pub fn tick(&mut self) {
        self.well.tick(self.hwnd);
        if !self.visible {
            self.update_rates();
            return;
        }
        let fg = unsafe { GetForegroundWindow() };
        // A pending tree scan can consume this tick. Escape must still
        // dismiss the current layer before any sample is taken.
        if self.attached && self.escape_edge(fg, false, key) {
            self.escape_panel();
            return;
        }
        if self.page == Page::Stash {
            self.stash_tick();
        }
        if self.rescan_tick(fg) {
            return;
        }
        let Some(reprice) = self.poll_frame_prices(fg, Instant::now(), Self::update_rates) else {
            return;
        };
        let mut p = POINT::default();
        let mut b = RECT::default();
        if unsafe { GetCursorPos(&mut p) == 0 || GetWindowRect(self.hwnd, &mut b) == 0 } {
            self.outside = None;
            if reprice {
                self.draw();
            }
            return;
        }
        let inside = p.x >= b.left && p.x < b.right && p.y >= b.top && p.y < b.bottom;
        // Some borderless clients reclaim the topmost position well after
        // WM_LBUTTONUP. Repair only a panel actually covered by its own game.
        if self.reading_item()
            && !self.test
            && fg == self.origin
            && !fg.is_null()
            && self.last_front_check.elapsed() >= Duration::from_millis(400)
        {
            self.last_front_check = Instant::now();
            let center = POINT {
                x: b.left + (b.right - b.left) / 2,
                y: b.top + (b.bottom - b.top) / 2,
            };
            unsafe {
                if IsWindowVisible(self.hwnd) == 0 || WindowFromPoint(center) == fg {
                    PostMessageW(self.hwnd, REASSERT, 0, 0);
                }
            }
        }
        let hud_refresh = self.inspect_tick(p, inside);
        if !self.visible {
            return;
        }
        let refresh = hud_refresh || reprice;
        if !self.attached && self.escape_edge(fg, inside, key) {
            self.escape_panel();
            return;
        }
        let card = self.page == Page::Card;
        let registered = self.waystone_registration();
        let down = self.waystone_edges(fg, registered, key);
        if let Some(i) = down.iter().position(|&pressed| pressed) {
            if !waystone_modifier() {
                self.waystone_key(i);
                return;
            }
        }
        if card && !self.locked && (key(VK_LBUTTON) || key(VK_RBUTTON)) {
            self.hide();
            return;
        }
        if self.pointer_left(p, &b, Instant::now()) {
            self.hide();
            return;
        }
        if (self.sliding || self.moving.is_some()) && !key(VK_LBUTTON) {
            self.release()
        }
        if refresh {
            self.draw();
        }
    }
    pub fn draw(&mut self) {
        let Some(mut c) = self.paint.take() else {
            return;
        };
        self.render(&mut c);
        self.paint = Some(c);
        if !self.hwnd.is_null() {
            unsafe {
                InvalidateRect(self.hwnd, null(), 0);
            }
        }
    }
    fn client_point(&self, x: i32, y: i32) -> (i32, i32) {
        // Canvas::rect rounds both edges. Find the last logical edge already
        // painted at this pixel, including coincident edges below 100% DPI.
        let scale = self.scale.max(0.4);
        let logical = |pixel: i32| {
            let mut n = (f64::from(pixel) / scale).floor() as i32;
            while let Some(next) = n.checked_add(1) {
                if (f64::from(next) * scale).round() > f64::from(pixel) {
                    break;
                }
                n = next;
            }
            n
        };
        (logical(x), logical(y))
    }
    fn point(&self, l: LPARAM) -> (i32, i32) {
        self.client_point(l as i16 as i32, (l >> 16) as i16 as i32)
    }
    fn wheel_at(&mut self, p: (i32, i32), delta: i32) {
        // A focused edit can receive wheel messages intended for the game.
        // Never use a previous hover location for an out-of-panel event.
        let (w, h) = self.size();
        if delta == 0 || !hit((0, 0, w, h), p) {
            return;
        }
        self.hover = p;
        if !matches!(self.page, Page::Check | Page::Swap) {
            self.locked = true;
        }
        self.lost_focus = false;
        self.outside = None;
        if self.map_open() {
            self.map_zoom(Some(p), delta.signum());
        } else {
            self.scroll(-delta.signum());
        }
        self.draw();
    }
    fn target(&self, p: (i32, i32)) -> Act {
        self.actions
            .iter()
            .rev()
            .find(|(r, _)| hit(*r, p))
            .map_or(Act::Noop, |x| x.1)
    }
    fn adjust(&mut self, x: i32) {
        let lo = if self.page == Page::Check { 50 } else { 0 };
        let pct = lo + (((x - 30).clamp(0, 428) * (125 - lo) / 5 + 214) / 428) * 5;
        if lo == 50 {
            if pct != self.strict {
                self.strict = pct;
                self.forget()
            }
        } else {
            self.pct = pct
        }
    }
    fn release(&mut self) {
        self.stash.release_capture();
        self.map_cancel_drag();
        self.sliding = false;
        self.moving = None;
        unsafe {
            if !self.hwnd.is_null() && GetCapture() == self.hwnd {
                ReleaseCapture();
            }
        }
    }
    pub(crate) fn pressed(&mut self, p: (i32, i32)) -> bool {
        // A map transition can resize and reposition the panel under this
        // click. Remember where it landed on the desktop before dispatch.
        let mut origin = POINT::default();
        let screen =
            if !self.hwnd.is_null() && unsafe { ClientToScreen(self.hwnd, &mut origin) } != 0 {
                (
                    origin.x + (f64::from(p.0) * self.scale).round() as i32,
                    origin.y + (f64::from(p.1) * self.scale).round() as i32,
                )
            } else {
                p
            };
        self.pressed_at(p, screen)
    }
    fn pressed_at(&mut self, p: (i32, i32), screen: (i32, i32)) -> bool {
        let initial_page = self.page;
        let now = Instant::now();
        let tolerance = (self.scale * 5.).round().max(5.) as u32;
        if self.transition_press.take().is_some_and(|(at, t)| {
            now.saturating_duration_since(t) < Duration::from_millis(350)
                && screen.0.abs_diff(at.0) <= tolerance
                && screen.1.abs_diff(at.1) <= tolerance
        }) {
            // Consume one repeat before the new page can act on it, including
            // map picks, clipboard access and trade links.
            return false;
        }
        self.hover = p;
        if self.page == Page::Stash && self.stash.press(p) {
            self.note.clear();
            if !self.hwnd.is_null() {
                unsafe {
                    SetCapture(self.hwnd);
                }
            }
            self.draw();
            return true;
        }
        if self.map_open() && self.map_press(p) {
            self.draw();
            return true;
        }
        let a = self.target(p);
        if a != Act::Noop {
            // A direct click starts a new interaction. A focus transition
            // sampled on the previous page must not immediately close it.
            self.lost_focus = false;
            host::dismiss_item_result();
        }
        if !self.test
            && self
                .editor
                .as_ref()
                .is_some_and(|e| a == Act::Edit(e.field))
            && unsafe { GetForegroundWindow() } != self.hwnd
        {
            self.note.clear();
            unsafe {
                SetForegroundWindow(self.hwnd);
                SetFocus(self.hwnd);
            }
            self.draw();
            return true;
        }
        self.hud.panel_press();
        if !self.locked || a == Act::Pin {
            self.entered = true;
        }
        self.outside = None;
        // Keep an ordinary check and both slot choices in the user's
        // selected mode. A deliberate pin is preserved in both directions.
        let compare_nav = matches!(
            (initial_page, a),
            (Page::Check, Act::Page(Page::Swap))
                | (
                    Page::Swap,
                    Act::SwapSlot(_)
                        | Act::SwapMode
                        | Act::WeaponRef
                        | Act::ReturnPrice
                        | Act::Previous
                        | Act::Scroll(_)
                )
        );
        if !compare_nav && !matches!(a, Act::Pin | Act::Close | Act::Noop) {
            self.locked = true;
        }
        match a {
            Act::Drag => {
                let q = cursor();
                let mut r = RECT::default();
                unsafe {
                    GetWindowRect(self.hwnd, &mut r);
                    SetCapture(self.hwnd);
                }
                self.moving = Some((q.x - r.left, q.y - r.top))
            }
            Act::Scale => {
                let valid = self.commit();
                self.restore_game_focus();
                if !valid {
                    self.draw();
                    return false;
                }
                self.sliding = true;
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.adjust(p.0);
            }
            _ => self.act(a),
        }
        if self.visible {
            if self.page != initial_page {
                self.hot = Act::Noop;
            }
            self.draw();
            // Undo may repeat while it still removes a leg. Removing the
            // start replaces its button with Back, Map or Rescan.
            let undo_changed = a == Act::Path(marks::PathCmd::Undo) && self.target(p) != a;
            // Back can repeat through history while the same button remains.
            // Some views replace controls without changing the outer page:
            // e.g. Clear prices uncovers a lookup, Remove shifts the next row.
            let page_changed = self.page != initial_page
                && !(a == Act::Previous && self.target(p) == Act::Previous);
            if page_changed
                || (initial_page == Page::Stash && a == Act::Previous)
                || matches!(
                    a,
                    Act::WeaponRef
                        | Act::Stash(_)
                        | Act::ExchangeMode(_)
                        | Act::Live
                        | Act::ClearPrices
                        | Act::RemovePlan(_)
                        | Act::ClearPlan
                )
                || (self.page == Page::Inspect
                    && (undo_changed
                        || matches!(
                            a,
                            Act::Align
                                | Act::ConfirmTree
                                | Act::TreeMap
                                | Act::Import
                                | Act::Path(
                                    marks::PathCmd::Back
                                        | marks::PathCmd::Open
                                        | marks::PathCmd::Include
                                        | marks::PathCmd::Owned
                                        | marks::PathCmd::Plan
                                        | marks::PathCmd::Reset
                                        | marks::PathCmd::Marks
                                        | marks::PathCmd::Pick
                                )
                        )))
            {
                self.transition_press = Some((screen, now));
            }
        }
        self.visible && !matches!(a, Act::Noop | Act::Drag | Act::Scale)
    }
    // Item-stat rows show details on hover without being clickable. Match
    // roll_panel's row pitch so motion within one row needs no extra paints.
    fn roll_at(&self, p: (i32, i32)) -> Option<i32> {
        if self.page != Page::Swap || self.swap_resists {
            return None;
        }
        let count = self
            .comparisons
            .as_ref()
            .ok()?
            .get(self.swap_slot)?
            .rolls
            .len();
        let pitch = match count {
            0..=4 => 50,
            5 => 46,
            6 => 39,
            _ => 34,
        };
        hit((19, 251, 450, pitch * count.min(7) as i32), p).then(|| (p.1 - 251) / pitch)
    }
    fn pointer_leave(&mut self) {
        let unhighlight = self.map_leave() || self.roll_at(self.hover).is_some();
        if self.sliding || self.moving.is_some() {
            return;
        }
        self.hover = (-1, -1);
        if self.hot != Act::Noop || unhighlight {
            self.hot = Act::Noop;
            self.draw();
        }
    }
    fn motion(&mut self, p: (i32, i32)) {
        if let Some((dx, dy)) = self.moving {
            let q = cursor();
            let (r, _) = work(q);
            let Some(c) = self.paint.as_ref() else { return };
            let (x, y) = place(q, r, c.w, c.h, dx, dy);
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            return;
        }
        let hot = self.target(p);
        let roll = self.roll_at(p);
        let refresh = (self.page == Page::Stash && self.stash.motion(p))
            || self.map_motion(p)
            || hot != self.hot
            || self.sliding
            || roll != self.roll_at(self.hover);
        if self.hot == Act::Noop
            && (hot != Act::Noop || (refresh && (self.map_open() || roll.is_some())))
            && !self.hwnd.is_null()
        {
            unsafe {
                TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    dwHoverTime: 0,
                });
            }
        }
        self.hover = p;
        self.hot = hot;
        if self.sliding {
            self.adjust(p.0)
        }
        if refresh {
            self.draw()
        }
    }
    fn typed(&mut self, ch: u32) {
        if self.editor.is_none() || ch == 27 {
            return;
        }
        if ch == 13 || ch == 9 {
            self.commit();
            self.restore_game_focus();
            self.draw();
            return;
        }
        if let Some(e) = &mut self.editor {
            if e.field == Field::Abyss {
                self.scroll = 0;
            }
            if ch == 8 {
                if e.initial {
                    e.text.clear()
                } else {
                    e.text.pop();
                }
                e.initial = false;
            } else if let Some(c) = char::from_u32(ch).filter(|c| !c.is_control()) {
                let ok = match e.field {
                    Field::Abyss => c.is_alphanumeric() || " '%+-,./’".contains(c),
                    // Exchange names can contain parentheses and colons.
                    // Keep typed names and counts intact until Enter/Tab.
                    Field::ExchangeItem | Field::ExchangeCount => true,
                    // Commit validates the whole entry. Dropping a character here
                    // could change a price, a stat or the destination league.
                    _ => true,
                };
                if ok {
                    if e.initial {
                        e.text.clear();
                        e.initial = false
                    }
                    let limit = if e.field == Field::League { 100 } else { 90 };
                    if e.text.len() < limit {
                        e.text.push(c)
                    } else if e.field != Field::Abyss && e.text.len() == limit {
                        // An overlong entry must fail validation, never save its prefix.
                        e.text.push('!');
                    }
                }
            }
            self.draw()
        }
    }
}
const LEAVE: u32 = 0x02a3; // WM_MOUSELEAVE
const CHECK_FRONT: usize = 2;
const REASSERT: u32 = WM_APP + 91;

// A topmost borderless game can move back above a panel as it finishes
// processing a click. Present the completed frame immediately, then once
// more after that transition, provided the original game still has focus.
unsafe fn present_click(h: HWND, deferred: bool, repair: bool) {
    let Some((test, can_defer, origin)) = STATE.with(|cell| {
        let state = cell.try_borrow().ok()?;
        let app = state.as_ref()?;
        (app.hwnd == h && app.visible && !app.paused && (!repair || app.attached)).then_some((
            app.test,
            app.attached && app.page != Page::Card,
            app.origin,
        ))
    }) else {
        return;
    };
    if deferred && ((!repair && !can_defer) || origin.is_null() || GetForegroundWindow() != origin)
    {
        return;
    }
    SetWindowPos(
        h,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOACTIVATE
            | SWP_NOSIZE
            | SWP_NOMOVE
            | if test { SWP_HIDEWINDOW } else { SWP_SHOWWINDOW },
    );
    // UpdateWindow may call us synchronously. The mutable state borrow
    // must already have ended so WM_PAINT can read the completed canvas.
    InvalidateRect(h, null(), 0);
    UpdateWindow(h);
    if !deferred && can_defer && !test {
        SetTimer(h, CHECK_FRONT, 90, None);
    }
}
unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_INPUT => {
            if zoom::wheel(l) {
                STATE.with(|state| {
                    let Ok(mut state) = state.try_borrow_mut() else {
                        return;
                    };
                    if let Some(app) = state.as_mut() {
                        if !app.visible || app.paused || !app.hud.tree {
                            return;
                        }
                        let mut rect = RECT::default();
                        let p = cursor();
                        if GetWindowRect(h, &mut rect) != 0
                            && (p.x < rect.left
                                || p.y < rect.top
                                || p.x >= rect.right
                                || p.y >= rect.bottom)
                            && app.tree_moved()
                        {
                            app.draw();
                        }
                    }
                });
            }
            return DefWindowProcW(h, msg, w, l);
        }
        WM_KEYDOWN | WM_SYSKEYDOWN
            if (w == VK_T as usize || w == VK_F8 as usize)
                && GetForegroundWindow() == h
                && key(VK_CONTROL)
                && key(VK_MENU)
                && !key(VK_SHIFT)
                && !key(VK_LWIN)
                && !key(VK_RWIN) =>
        {
            let accepted = STATE.with(|v| {
                let Ok(mut state) = v.try_borrow_mut() else {
                    return false;
                };
                let Some(a) = state.as_mut() else {
                    return false;
                };
                if !a.visible
                    || a.paused
                    || !a.hud.tree
                    || a.page != Page::Inspect
                    || !a.attached
                    || !matches!(
                        (w as u16, host::tree_shortcut()),
                        (VK_T, "Ctrl+Alt+T") | (VK_F8, "Ctrl+Alt+F8")
                    )
                {
                    return false;
                }
                if l & (1 << 30) == 0 {
                    a.inspect_hotkey(true);
                }
                true
            });
            if accepted {
                return 0;
            }
        }
        marks::picker::PICK | marks::picker::END_PICK => {
            STATE.with(|v| {
                let Ok(mut state) = v.try_borrow_mut() else {
                    return;
                };
                let Some(a) = state.as_mut() else {
                    return;
                };
                if msg == marks::picker::PICK {
                    a.picked_node(marks::picker::point(w as isize), marks::picker::point(l));
                } else {
                    a.picker_ended(w, l);
                }
                if a.visible && !a.paused {
                    a.draw();
                }
            });
            return 0;
        }
        REASSERT => {
            present_click(h, true, true);
            return 0;
        }
        WM_TIMER if w == CHECK_FRONT => {
            KillTimer(h, CHECK_FRONT);
            present_click(h, true, false);
            return 0;
        }
        WM_MOUSEACTIVATE => {
            // Windows can grant focus as part of the initiating physical
            // click. Only controls that explicitly request picking opt in.
            if (l >> 16) as u16 == WM_LBUTTONDOWN as u16 {
                let wants = STATE.with(|v| {
                    let Ok(state) = v.try_borrow() else {
                        return false;
                    };
                    let Some(a) = state.as_ref() else {
                        return false;
                    };
                    if a.test
                        || a.paused
                        || !a.visible
                        || !a.attached
                        || a.page != Page::Inspect
                        || a.map_open()
                        || !a.hud.tree
                        || a.hud.map.is_none()
                        || GetForegroundWindow() != a.origin
                    {
                        return false;
                    }
                    let mut p = cursor();
                    if ScreenToClient(h, &mut p) == 0 {
                        return false;
                    }
                    let hit = a.target(a.client_point(p.x, p.y));
                    matches!(
                        hit,
                        Act::Path(
                            marks::PathCmd::Pick | marks::PathCmd::Owned | marks::PathCmd::Include
                        )
                    )
                });
                if wants {
                    return MA_ACTIVATE as isize;
                }
            }
            return MA_NOACTIVATE as isize;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            STATE.with(|v| {
                if let Ok(app) = v.try_borrow() {
                    if let Some(c) = app.as_ref().and_then(|a| a.paint.as_ref()) {
                        BitBlt(dc, 0, 0, c.w, c.h, c.dc, 0, 0, SRCCOPY);
                    }
                }
            });
            EndPaint(h, &ps);
            return 0;
        }
        WM_CLOSE | WM_RBUTTONUP | WM_MOUSEHWHEEL | WM_MOUSEWHEEL | WM_LBUTTONDOWN
        | WM_LBUTTONUP | WM_MOUSEMOVE | LEAVE | WM_CAPTURECHANGED | WM_CHAR | WM_KEYDOWN => {
            let mut present = false;
            STATE.with(|v| {
                let Ok(mut app) = v.try_borrow_mut() else {
                    return;
                };
                let Some(a) = app.as_mut() else { return };
                if (!a.visible || a.paused) && msg != WM_CLOSE {
                    return;
                }
                match msg {
                    WM_CLOSE => a.hide(),
                    WM_RBUTTONUP | WM_MOUSEHWHEEL => {
                        if a.end_pick() {
                            a.draw();
                        }
                    }
                    WM_MOUSEWHEEL => {
                        if a.end_pick() {
                            a.draw();
                            return;
                        }
                        let mut point = POINT {
                            x: l as i16 as i32,
                            y: (l >> 16) as i16 as i32,
                        };
                        if ScreenToClient(h, &mut point) != 0 {
                            let p = a.client_point(point.x, point.y);
                            a.wheel_at(p, (w >> 16) as i16 as i32);
                        }
                    }
                    WM_MOUSEMOVE => {
                        if w & MK_LBUTTON as usize == 0 && a.map_open() {
                            a.map_cancel_drag();
                        }
                        a.motion(a.point(l))
                    }
                    LEAVE => a.pointer_leave(),
                    WM_LBUTTONDOWN => present = a.pressed(a.point(l)),
                    WM_LBUTTONUP => {
                        let at = a.point(l);
                        if a.page == Page::Stash && a.stash.release(at) {
                            a.draw();
                        }
                        a.map_release(at);
                        a.release();
                        // Arm on the initiating release when focus is ready.
                        // A delayed focus transfer is completed by the next tick.
                        if a.pick_tick() {
                            a.draw();
                        }
                    }
                    WM_CAPTURECHANGED => a.release(),
                    WM_CHAR => a.typed(w as u32),
                    WM_KEYDOWN
                        if (w == VK_F6 as usize || w == VK_F7 as usize)
                            && (l & (1 << 30)) == 0
                            && GetForegroundWindow() == h
                            && a.accepts_waystone_key()
                            && !waystone_modifier() =>
                    {
                        a.waystone_key(usize::from(w == VK_F7 as usize));
                    }
                    WM_KEYDOWN if w == VK_ESCAPE as usize && (l & (1 << 30)) == 0 && !a.held[2] => {
                        a.held[2] = true;
                        a.escape_panel();
                    }
                    _ => (),
                }
            });
            if present {
                present_click(h, false, false);
            }
            return 0;
        }
        _ => (),
    }
    DefWindowProcW(h, msg, w, l)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waystone_polling_only_reads_unbound_keys_on_the_focused_game_panel() {
        let mut a = App::new(true);
        a.origin = HWND_MESSAGE;
        a.last = Some(stone::Stone::default());
        a.attached = true;
        a.visible = true;
        let no_read = |_| panic!("unexpected global key read");
        for page in [Page::Check, Page::Inspect, Page::Regex, Page::Setup] {
            a.page = page;
            assert_eq!(
                a.waystone_edges(HWND_MESSAGE, [false; 2], no_read),
                [false; 2]
            );
        }
        a.page = Page::Card;
        for fg in [null_mut(), HWND_BOTTOM] {
            assert_eq!(a.waystone_edges(fg, [false; 2], no_read), [false; 2]);
        }
        a.preview = true;
        assert_eq!(
            a.waystone_edges(HWND_MESSAGE, [false; 2], no_read),
            [false; 2]
        );
        a.preview = false;
        assert_eq!(
            a.waystone_edges(HWND_MESSAGE, [true; 2], no_read),
            [false; 2]
        );
        for index in 0..2 {
            let registered = [index != 0, index != 1];
            let mut sample = |pressed| {
                a.waystone_edges(HWND_MESSAGE, registered, |v| {
                    assert_eq!(v, [VK_F6, VK_F7][index]);
                    pressed
                })
            };
            assert_eq!(sample(true), [false; 2]);
            assert_eq!(sample(false), [false; 2]);
            assert_eq!(sample(true), [index == 0, index == 1]);
            assert_eq!(sample(true), [false; 2]);
        }
    }
    #[test]
    fn waystone_fallback_needs_a_new_press_after_page_or_focus_changes() {
        let mut a = App::new(true);
        a.origin = HWND_MESSAGE;
        a.last = Some(stone::Stone::default());
        a.attached = true;
        a.visible = true;
        a.page = Page::Card;
        let sample =
            |app: &mut App, down: bool| app.waystone_edges(HWND_MESSAGE, [false; 2], |_| down);
        assert_eq!(sample(&mut a, false), [false; 2]);
        assert_eq!(sample(&mut a, true), [true; 2]);
        a.page = Page::Stone;
        a.sync_waystone_keys();
        assert_eq!(sample(&mut a, true), [false; 2]);
        assert_eq!(sample(&mut a, false), [false; 2]);
        a.page = Page::Regex;
        a.sync_waystone_keys();
        a.page = Page::Stone;
        a.sync_waystone_keys();
        assert_eq!(sample(&mut a, true), [false; 2]);
        assert_eq!(sample(&mut a, false), [false; 2]);
        assert_eq!(
            a.waystone_edges(HWND_BOTTOM, [false; 2], |_| panic!()),
            [false; 2]
        );
        assert_eq!(sample(&mut a, true), [false; 2]);
        assert_eq!(sample(&mut a, false), [false; 2]);
        assert_eq!(sample(&mut a, true), [true; 2]);
    }
    #[test]
    fn escape_polling_respects_detached_hover_and_attached_rescan_focus() {
        let mut a = App::new(true);
        a.visible = true;
        a.origin = HWND_MESSAGE;
        let no_read = |_| panic!("unexpected global Escape read");
        assert!(!a.escape_edge(HWND_BOTTOM, false, no_read));
        assert!(!a.escape_edge(HWND_BOTTOM, true, |_| true));
        assert!(!a.escape_edge(HWND_BOTTOM, true, |_| false));
        assert!(a.escape_edge(HWND_BOTTOM, true, |_| true));
        a.attached = true;
        a.page = Page::Inspect;
        a.hud.tree = true;
        a.request_tree_scan();
        assert!(!a.escape_edge(HWND_BOTTOM, true, no_read));
        assert!(!a.escape_edge(null_mut(), true, no_read));
        assert!(!a.escape_edge(HWND_MESSAGE, false, |_| true));
        assert!(!a.escape_edge(HWND_MESSAGE, false, |_| false));
        assert!(a.escape_edge(HWND_MESSAGE, false, |_| true));
        assert!(!a.escape_edge(HWND_MESSAGE, false, |_| true));
    }
    #[test]
    fn page_switch_does_not_copy_clear_or_open_trade_on_the_second_press() {
        for (from, to, point, exposed) in [
            (Page::Stone, Page::Regex, (180, 590), Act::Copy),
            (Page::Stone, Page::Regex, (90, 590), Act::Clear),
            (Page::Setup, Page::Stone, (70, 535), Act::Trade(0)),
        ] {
            let mut a = App::new(true);
            a.visible = true;
            a.page = from;
            a.last = Some(stone::Stone::default());
            a.mins[0] = 30;
            a.paint = Canvas::new(488, 658, 1.);
            a.draw();
            assert_eq!(a.target(point), Act::Page(to));
            assert!(a.pressed(point));
            assert_eq!(a.page, to);
            assert_eq!(a.target(point), exposed);
            // Keep a failing regression safe: never dispatch a clipboard write.
            if exposed == Act::Copy {
                a.actions.retain(|(_, action)| *action != Act::Copy);
                a.actions.push(((167, 573, 303, 36), Act::Clear));
            }
            a.transition_press.as_mut().unwrap().1 = Instant::now();
            assert!(!a.pressed(point));
            assert_eq!(a.mins[0], 30);
            assert!(a.transition_press.is_none());
        }
    }
    #[test]
    fn page_guard_allows_movement_repeated_back_and_later_clicks() {
        let mut a = App::new(true);
        a.visible = true;
        a.paint = Canvas::new(488, 658, 1.);
        a.draw();
        assert!(a.pressed((70, 535)));
        assert!(a.pressed((90, 590)));
        assert_eq!(a.page, Page::Regex);
        for expected in [Page::Stone, Page::Setup] {
            assert_eq!(a.target((377, 28)), Act::Previous);
            assert!(a.pressed((377, 28)));
            assert_eq!(a.page, expected);
        }
        assert!(a.pressed((70, 535)));
        assert!(a.pressed((90, 590)));
        a.mins[0] = 30;
        a.transition_press.as_mut().unwrap().1 = Instant::now() - Duration::from_secs(1);
        assert!(a.pressed((90, 590)));
        assert_eq!(a.mins[0], 0);
    }
    #[test]
    fn changing_price_controls_does_not_request_an_hourly_lookup() {
        let mut a = App::new(true);
        a.visible = true;
        a.paint = Canvas::new(488, 658, 1.);
        a.check_item("Item Class: Socketable Items\nRarity: Currency\nGreater Body Rune\n--------\nStack Size: 4/20");
        a.page = Page::Check;
        assert!(a.replace_prices(offers::parse("2/4 chaos")).is_empty());
        a.draw();
        for (point, first) in [
            ((180, 420), Act::ClearPrices),
            ((307, 590), Act::ExchangeMode(false)),
        ] {
            assert_eq!(a.target(point), first);
            assert!(a.pressed(point));
            if first == Act::ClearPrices {
                assert_eq!(a.target(point), Act::Hourly);
            } else {
                assert_eq!(a.target(point), Act::ExchangeMode(true));
                assert_eq!(a.target((400, 590)), Act::Hourly);
            }
            a.transition_press.as_mut().unwrap().1 = Instant::now();
            assert!(!a.pressed(point));
            if a.page == Page::Check {
                a.act(Act::Page(Page::Value));
                a.draw();
                assert!(a.exchange_open());
            }
        }
    }
    #[test]
    fn plan_swap_does_not_clear_the_plan_and_remove_only_affects_one_row() {
        let mut a = App::new(true);
        a.visible = true;
        a.paint = Canvas::new(488, 658, 1.);
        a.profile.review = Some(passives::Review {
            gear: ["Ring 1", "Ring 2"]
                .map(|slot| passives::Gear {
                    slot: slot.into(),
                    name: "Ash Loop".into(),
                    base: "Ruby Ring".into(),
                    lines: vec!["+20% to Fire Resistance".into()],
                    ..Default::default()
                })
                .into(),
            ..Default::default()
        });
        let add = (410, 590);
        for (index, name) in ["Winter Coil", "Storm Coil"].into_iter().enumerate() {
            a.check_item(&format!(
                "Item Class: Rings\nRarity: Rare\n{name}\nGold Ring\n--------\nItem Level: 82\n--------\n+25% to Cold Resistance"
            ));
            a.act(Act::Page(Page::Swap));
            a.act(Act::SwapSlot(index));
            a.draw();
            assert_eq!(a.target(add), Act::PlanSlot);
            assert!(a.pressed(add));
            assert_eq!(a.target(add), Act::Page(Page::Swap));
            assert_eq!(a.target((238, 590)), Act::ClearPlan);
            a.transition_press.as_mut().unwrap().1 = Instant::now();
            assert!(!a.pressed(add));
        }
        let remove = (420, 306);
        assert_eq!(a.target((420, 348)), Act::RemovePlan(1));
        assert!(a.pressed(remove));
        assert_eq!(a.target(remove), Act::RemovePlan(0));
        a.transition_press.as_mut().unwrap().1 = Instant::now();
        assert!(!a.pressed(remove));
        assert_eq!(a.target(remove), Act::RemovePlan(0));
    }
    #[test]
    fn compact_transitions_block_a_second_press_even_after_a_map_resize() {
        for action in [
            Act::Path(marks::PathCmd::Reset),
            Act::Path(marks::PathCmd::Marks),
            Act::Align,
            Act::ConfirmTree,
            Act::TreeMap,
        ] {
            let mut a = App::new(true);
            a.visible = true;
            a.page = Page::Inspect;
            a.hud.tree = action != Act::Align;
            a.hud.aligning = action == Act::Align;
            a.hud.confirm = action == Act::ConfirmTree;
            a.actions.push(((12, 181, 68, 31), action));
            assert!(a.pressed_at((35, 197), (-453, 712)));
            a.actions = vec![((110, 254, 60, 30), Act::Pin)];
            let locked = a.locked;
            a.transition_press.as_mut().unwrap().1 = Instant::now();
            assert!(!a.pressed_at((134, 269), (-451, 713)));
            assert_eq!(a.locked, locked);
            assert!(a.pressed_at((134, 269), (-451, 713)));
            assert_ne!(a.locked, locked);
        }
    }
    #[test]
    fn compact_undo_repeats_until_the_start_disappears() {
        use marks::PathCmd as Cmd;
        let mut a = App::new(true);
        a.profile.review = Some(passives::Review {
            tree: "1_0".into(),
            active_nodes: vec![(703, "North".into()), (327, "South".into())],
            ..Default::default()
        });
        a.visible = true;
        a.page = Page::Inspect;
        a.hud.tree = true;
        a.paint = Canvas::new(324, 225, 1.);
        for cmd in [Cmd::Open, Cmd::Plan, Cmd::Select(1207), Cmd::Select(6544)] {
            a.act(Act::Path(cmd));
        }
        a.draw();
        let point = (127, 195);
        assert_eq!(a.target(point), Act::Path(Cmd::Undo));
        assert!(a.pressed(point));
        assert_eq!(a.target(point), Act::Path(Cmd::Undo));
        assert!(a.transition_press.is_none());
        assert!(a.pressed(point));
        assert_eq!(a.target(point), Act::Rescan);
        a.transition_press.as_mut().unwrap().1 = Instant::now();
        assert!(!a.pressed(point));
    }
    #[test]
    #[ignore = "Private hidden Win32 price controls, stationary pointer and focus transitions"]
    fn private_stationary_price_click() {
        let mut app = App::new(true);
        app.import_result(Ok(r#"<PathOfBuilding2><Build className="Witch" level="84"/>
<Tree><Spec treeVersion="1_0" nodes="36478"/></Tree>
<Items activeItemSet="1"><Item id="1">Rarity: RARE
Midnight Mantle
Sacrificial Regalia
+18% to Fire Resistance</Item><ItemSet id="1"><Slot name="Body Armour" itemId="1"/></ItemSet></Items>
</PathOfBuilding2>"#.into()));
        STATE.with_borrow_mut(|s| *s = Some(app));
        event(Event::Ready);
        let hwnd = STATE.with_borrow(|s| s.as_ref().unwrap().hwnd);
        assert!(!hwnd.is_null());
        // Only the corner preference supports readback on the target build.
        // A successful set of BORDER_COLOR may still return E_INVALIDARG on Get.
        {
            let attribute = DWMWA_WINDOW_CORNER_PREFERENCE;
            let mut value = 0u32;
            let result = unsafe {
                windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute(
                    hwnd,
                    attribute as u32,
                    std::ptr::from_mut(&mut value).cast(),
                    size_of::<u32>() as u32,
                )
            };
            if result >= 0 {
                assert_eq!(value, DWMWCP_DONOTROUND as u32);
            }
        }
        let raw = "Item Class: Body Armours\nRarity: Rare\nCorpse Cloak\nSacrificial Regalia\n--------\nItem Level: 82\n--------\n+88 to maximum Life\n+28% to Fire Resistance";
        let click = |action, expected| {
            let point = STATE.with_borrow_mut(|s| {
                let a = s.as_mut().unwrap();
                assert!(a.visible && a.attached);
                let &(r, _) = a
                    .actions
                    .iter()
                    .find(|(_, candidate)| *candidate == action)
                    .unwrap_or_else(|| panic!("Missing {action:?} on {:?}", a.page));
                let px = |v: i32| (f64::from(v) * a.scale).round() as isize;
                a.entered = true;
                a.outside = Some(Instant::now() - Duration::from_secs(15));
                a.lost_focus = true;
                px(r.0 + r.2 / 2) | (px(r.1 + r.3 / 2) << 16)
            });
            unsafe {
                assert_eq!(IsWindowVisible(hwnd), 0);
                assert_eq!(
                    SendMessageW(hwnd, WM_MOUSEACTIVATE, 0, 0),
                    MA_NOACTIVATE as isize
                );
                SendMessageW(hwnd, WM_MOUSEMOVE, 0, point);
                SendMessageW(hwnd, WM_LBUTTONDOWN, 1, point);
                SendMessageW(hwnd, WM_LBUTTONUP, 0, point);
                // No further mouse movement. Deliver the deferred frame check.
                SendMessageW(hwnd, WM_TIMER, CHECK_FRONT, 0);
                assert_eq!(IsWindowVisible(hwnd), 0);
                assert_ne!(
                    GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST,
                    0
                );
            }
            STATE.with_borrow_mut(|s| {
                let a = s.as_mut().unwrap();
                assert!(a.visible && a.locked && a.paint.is_some());
                assert_eq!(a.page, expected);
                assert_eq!(a.outside, None);
                let t = Instant::now();
                assert!(a.pause_for_focus(null_mut(), t));
                assert!(a.visible, "{action:?} inherited the old focus timer");
                assert!(!a.pause_for_focus(hwnd, t + Duration::from_millis(100)));
            });
            unsafe {
                SendMessageW(hwnd, LEAVE, 0, 0);
            }
            STATE.with_borrow(|s| {
                let a = s.as_ref().unwrap();
                assert!(a.visible && a.locked);
                assert!(!should_dismiss(
                    a.locked,
                    false,
                    true,
                    Duration::from_secs(60)
                ));
            });
        };
        event(Event::Price(raw.into(), false));
        STATE.with_borrow(|s| assert!(!s.as_ref().unwrap().locked));
        click(Act::Remember, Page::Check);
        STATE.with_borrow(|s| assert!(s.as_ref().unwrap().craft.has_item()));
        click(Act::Page(Page::Craft), Page::Craft);
        click(Act::ReturnPrice, Page::Check);
        let changed = format!("{raw}\n--------\nCorrupted");
        event(Event::Price(changed.clone(), false));
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert!(a.visible && a.locked && a.page == Page::Craft);
        });
        event(Event::Price(changed, false));
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert!(a.visible && !a.locked && a.page == Page::Check);
        });
        click(Act::Page(Page::Craft), Page::Craft);
        click(Act::ReturnPrice, Page::Check);
        click(Act::Page(Page::Value), Page::Value);
        click(Act::ReturnPrice, Page::Check);
        click(Act::Page(Page::Swap), Page::Swap);
        click(Act::PlanSlot, Page::Plan);
        click(Act::Page(Page::Gear), Page::Gear);
        click(Act::Page(Page::Defence), Page::Defence);
        let bow = "Item Class: Bows\nRarity: Rare\nOblivion Strike\nRider Bow\n--------\nPhysical Damage: 36-61\nAttacks per Second: 1.20\n--------\nItem Level: 80";
        event(Event::Price(bow.into(), false));
        click(Act::Page(Page::Value), Page::Value);
        click(Act::ReturnPrice, Page::Check);
        for page in [Page::Abyss, Page::Stone, Page::Regex, Page::Gear] {
            STATE.with_borrow_mut(|s| s.as_mut().unwrap().show(Page::Setup, true, true));
            click(Act::Page(page), page);
        }
        // A synthetic review HUD has no live markers or game capture.
        STATE.with_borrow_mut(|s| {
            let app = s.as_mut().unwrap();
            app.hud = marks::Hud::default();
            app.hud.rect = (0, 0, 1920, 1080);
            app.hud.tree = true;
            app.hud.prepare(&app.profile);
            app.inspect_page(Page::Inspect);
        });
        click(Act::Page(Page::Tree), Page::Tree);
        click(Act::Page(Page::Inspect), Page::Inspect);
        // A real switch away suspends the panel. Use a sentinel
        // for the other window, without activating any desktop application.
        STATE.with_borrow_mut(|s| {
            let a = s.as_mut().unwrap();
            let now = Instant::now();
            assert!(a.pause_for_focus(HWND_MESSAGE, now));
            assert!(a.visible);
            assert!(a.pause_for_focus(HWND_MESSAGE, now + Duration::from_secs(60)));
            assert!(a.visible && a.paused);
            assert!(!a.pause_for_focus(hwnd, now + Duration::from_secs(120)));
            assert!(a.visible && !a.paused);
        });
        unsafe {
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
            SendMessageW(hwnd, WM_TIMER, CHECK_FRONT, 0);
        }
        STATE.with_borrow(|s| assert!(!s.as_ref().unwrap().visible));
        event(Event::Exit);
    }
    #[test]
    fn typed_invalid_numbers_and_league_preserve_the_original() {
        fn edit(app: &mut App, field: Field, text: &str) {
            app.act(Act::Edit(field));
            for ch in text.chars() {
                app.typed(ch as u32);
            }
            app.typed(13);
        }
        let mut app = App::new(true);
        app.event(Event::Price(
            "Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nItem Level: 82\n--------\n+32 to Spirit".into(),
            false,
        ));
        let roll = Field::Roll(0, false);
        edit(&mut app, roll, "1.5");
        assert_eq!(app.item.as_ref().unwrap().rows[0].min, Some(1.5));
        for bad in ["1,5", "1e2", "7x2"] {
            edit(&mut app, roll, bad);
            assert!(!app.note.is_empty());
            assert_eq!(app.item.as_ref().unwrap().rows[0].min, Some(1.5));
        }
        app.change(Page::Defence);
        edit(&mut app, Field::Stat(3), "-10");
        assert_eq!(app.profile.stats[3], -10);
        edit(&mut app, Field::Stat(3), "7.5");
        assert_eq!(app.profile.stats[3], -10);
        assert!(!app.note.is_empty());
        app.change(Page::Stone);
        edit(&mut app, Field::Min(0), "9");
        for bad in ["1.5", "-12", "1,5"] {
            edit(&mut app, Field::Min(0), bad);
            assert_eq!(app.mins[0], 9);
            assert!(!app.note.is_empty());
        }
        app.change(Page::Setup);
        let league = "Hardcore Conquerors of Wraeclast";
        edit(&mut app, Field::League, league);
        for bad in ["One/Two", "One#Two", &"a".repeat(101)] {
            edit(&mut app, Field::League, bad);
            assert_eq!(app.profile.league, league);
            assert!(!app.note.is_empty());
        }
        edit(&mut app, Field::League, &"a".repeat(100));
        assert_eq!(app.profile.league.len(), 100);
    }
    #[test]
    fn manual_unpin_rearms_after_margin_at_each_scale() {
        for scale in [1., 1.25, 1.5, 2.] {
            let mut app = App::new(true);
            app.scale = scale;
            app.page = Page::Check;
            app.visible = true;
            app.locked = false;
            let rect = RECT {
                left: 0,
                top: 0,
                right: 400,
                bottom: 600,
            };
            let near = POINT { x: 420, y: 60 };
            let far = POINT { x: 700, y: 60 };
            let t = Instant::now();
            app.act(Act::Pin);
            assert!(app.locked);
            assert!(!app.pointer_left(far, &rect, t));
            app.act(Act::Pin);
            assert!(!app.locked && app.entered);
            assert!(!app.pointer_left(far, &rect, t));
            assert!(!app.pointer_left(near, &rect, t + Duration::from_secs(2)));
            assert!(!app.pointer_left(far, &rect, t + Duration::from_secs(3)));
            assert!(!app.pointer_left(far, &rect, t + Duration::from_millis(5499)));
            assert!(app.pointer_left(far, &rect, t + Duration::from_millis(5500)));
        }
    }
    #[test]
    fn million_mixed_pointer_and_focus_steps() {
        // Simulate delayed timer ticks, repeated passes over a window edge,
        // focus bounces, real app switches, and very long reading pauses.
        let mut state = 908_721_333_u64;
        let mut app = App::new(true);
        app.attached = true;
        app.visible = true;
        app.page = Page::Swap;
        app.origin = HWND_MESSAGE;
        let now = Instant::now();
        let mut counts = [0usize; 4];
        for step in 0..1_000_000 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let n = state >> 16;
            let unfocused = n & 0x40 != 0;
            // A series of focus bounces cannot expire a panel.
            if step % 4 == 0 {
                let target = if unfocused { null_mut() } else { HWND_MESSAGE };
                assert_eq!(
                    app.pause_for_focus(target, now + Duration::from_secs(step)),
                    unfocused
                );
                assert!(app.visible && !app.paused);
                counts[0] += 1;
            }
            let entered = n & 8 != 0;
            let card = n & 16 != 0;
            let locked = n & 32 != 0;
            let limit = if card { 3000 } else { 2500 };
            let dwell = match n % 5 {
                0 => limit - 1,
                1 => limit,
                2 => limit + 1,
                3 => n % 30000,
                _ => n % 86_400_000,
            };
            let expire = should_dismiss(locked, card, entered, Duration::from_millis(dwell));
            assert_eq!(
                expire,
                !locked && (card || entered) && dwell >= limit,
                "timing step {step}"
            );
            counts[if locked {
                1
            } else if expire {
                2
            } else {
                3
            }] += 1;
        }
        assert!(counts.into_iter().all(|n| n > 10_000));
    }

    #[test]
    fn value_results_repaint_on_null_foreground_and_after_suspension() {
        let mut a = App::new(true);
        a.visible = true;
        a.attached = true;
        a.origin = HWND_MESSAGE;
        a.page = Page::Value;
        a.scale = 1.;
        a.paint = Canvas::new(488, 658, 1.);
        a.draw();
        let pixels = |app: &App| app.paint.as_ref().unwrap().fixture_pixels();
        let start = pixels(&a);
        let now = Instant::now();
        // Inject a completed rate update without opening a network session.
        let result = a.poll_frame_prices(null_mut(), now, |app| {
            assert!(app.deal.set_rate(false, "12.5"));
            true
        });
        assert_eq!(result, None); // No pointer or key handling during the bounce.
        assert!(a.visible && !a.paused);
        let visible = pixels(&a);
        assert!(visible != start);
        assert_eq!(
            a.poll_frame_prices(HWND_BOTTOM, now, |app| {
                assert!(app.deal.set_rate(true, "259"));
                true
            }),
            None
        );
        assert!(a.paused);
        assert_eq!(a.deal.rates(), [Some(12.5), Some(259.)]);
        assert_eq!(a.poll_frame_prices(null_mut(), now, |_| false), None);
        assert!(a.paused && pixels(&a) == visible);
        // The worker has no second notification to send on return.
        assert_eq!(
            a.poll_frame_prices(HWND_MESSAGE, now, |_| false),
            Some(true)
        );
        assert!(!a.paused);
        a.draw();
        assert!(pixels(&a) != visible);
        assert_eq!(
            a.poll_frame_prices(HWND_MESSAGE, now, |_| false),
            Some(false)
        );
    }

    #[test]
    fn exchange_edits_keep_full_text_without_live_filtering() {
        let mut a = App::new(true);
        a.page = Page::Value;
        for (field, text) in [
            (Field::ExchangeItem, "Thaumaturgic Flux (Level 20)"),
            (Field::ExchangeItem, "Zarokh's Reliquary Key: Temporalis"),
            (Field::ExchangeItem, "Refined Uul-Netol's Catalyst"),
            (Field::ExchangeCount, "1.5"),
        ] {
            a.scroll = 4;
            a.editor = Some(Editor {
                field,
                text: "old entry".into(),
                initial: true,
            });
            for ch in text.chars() {
                a.typed(ch as u32);
            }
            let editor = a.editor.as_ref().unwrap();
            assert_eq!(editor.text, text);
            assert!(!editor.initial);
            assert_eq!(a.scroll, 4);
            assert_eq!(a.page, Page::Value);
            a.escape_panel();
            assert!(a.editor.is_none());
        }
    }

    #[test]
    fn stationary_rare_result_waits_for_a_drawable_frame() {
        let mut app = App::new(true);
        app.attached = true;
        app.visible = true;
        app.page = Page::Check;
        app.origin = HWND_MESSAGE;
        let now = Instant::now();
        app.outside = Some(now - Duration::from_secs(12));
        let (tx, rx) = std::sync::mpsc::channel();
        let mut price = estimate::State::Working(rx);
        tx.send(Some(estimate::Quote {
            low: 12.,
            median: 20.,
            high: 30.,
            count: 8,
        }))
        .unwrap();
        let poll = |app: &mut App, fg, dt, price: &mut estimate::State| {
            app.poll_frame_prices(fg, now + Duration::from_millis(dt), |_| price.poll())
        };
        // Synthetic handles only. No focus changes, mouse movement or timers.
        assert_eq!(poll(&mut app, HWND_BOTTOM, 0, &mut price), None);
        assert_eq!(poll(&mut app, HWND_BOTTOM, 550, &mut price), None);
        // Consume once even while suspended. Resume owes a repaint regardless
        // of whether any further notifications are available.
        assert!(matches!(price, estimate::State::Ready(_)));
        assert_eq!(poll(&mut app, HWND_MESSAGE, 575, &mut price), Some(true));
        assert!(matches!(price, estimate::State::Ready(_)));
        assert!(app.visible && app.outside.is_none());
        assert_eq!(poll(&mut app, HWND_MESSAGE, 615, &mut price), Some(false));
    }

    #[test]
    fn transient_windows_do_not_close_a_panel() {
        let mut a = App::new(true);
        a.visible = true;
        a.attached = true;
        a.origin = HWND_MESSAGE;
        let now = Instant::now();
        for secs in [0, 3, 5, 60, 86400] {
            assert!(a.pause_for_focus(null_mut(), now + Duration::from_secs(secs)));
            assert!(a.visible && !a.paused);
        }
        assert!(!a.pause_for_focus(HWND_MESSAGE, now + Duration::from_secs(86401)));
        assert!(a.visible && !a.lost_focus);
    }
    #[test]
    fn pinned_panels_and_locked_cards_have_no_expiry() {
        for seconds in [0, 1, 10, 60, 900, 3600, 86400] {
            for card in [true, false] {
                for entered in [true, false] {
                    assert!(!should_dismiss(
                        true,
                        card,
                        entered,
                        Duration::from_secs(seconds)
                    ));
                }
            }
        }
        for (card, entered, limit) in [(true, true, 3000), (false, true, 2500)] {
            assert!(!should_dismiss(
                false,
                card,
                entered,
                Duration::from_millis(limit - 1)
            ));
            assert!(should_dismiss(
                false,
                card,
                entered,
                Duration::from_millis(limit)
            ));
        }
    }
    #[test]
    fn bounded_position() {
        for &(left, top) in &[(-1920, -460), (0, 0), (1024, -1200)] {
            for n in 0..100 {
                for m in 0..50 {
                    let r = RECT {
                        left,
                        top,
                        right: left + 1366,
                        bottom: top + 728,
                    };
                    let p = POINT {
                        x: left + n * 14,
                        y: top + m * 15,
                    };
                    for (w, h) in [(488, 658), (234, 232), (540, 728)] {
                        let (x, y) = place(p, r, w, h, 30 + n * 4, 280);
                        assert!(x >= left && x + w <= r.right && y >= top && y + h <= r.bottom)
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "window_compare_tests.rs"]
mod window_compare_tests;
#[cfg(test)]
#[path = "window_timing_tests.rs"]
mod window_timing_tests;

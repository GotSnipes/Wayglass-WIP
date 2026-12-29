//! A temporary mouse target for explicit passive planning. This window
//! handles ordinary Win32 pointer messages only, with no hook or replay.
use super::*;
use std::mem::size_of;
use windows_sys::Win32::System::{SystemServices::MK_LBUTTON, Threading::GetCurrentProcessId};

// PICK carries the press in WPARAM and release in LPARAM. Each packs
// client x in the low 16 bits and y in the next 16 bits, as in WM_LBUTTONUP.
pub const PICK: u32 = WM_APP + 414;
// END_PICK carries a reason and the source HWND. A delayed cancellation
// from a prior surface must not tear down a new picker.
pub const END_PICK: u32 = WM_APP + 415;
const LOST_FOCUS: usize = 1;
const COVERED: usize = 2;
const TRACK_FAILED: usize = 3;
const SURFACE_STYLE: u32 = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_LAYERED;
const LEAVE: u32 = 0x02a3; // WM_MOUSELEAVE
const GUARD: usize = 1;
const DOWN: i32 = 0; // One pointer-sized slot in cbWndExtra. Zero means no press.

pub(super) struct Picker(HWND);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Activation {
    Wait,
    Request,
    Arm,
    Cancel(&'static str),
}

pub(super) fn activation(
    elapsed: std::time::Duration,
    requested: bool,
    pressed: bool,
    fg: HWND,
    origin: HWND,
    owner: HWND,
) -> Activation {
    if origin.is_null() || owner.is_null() || (!fg.is_null() && fg != origin && fg != owner) {
        return Activation::Cancel("Focus changed. Pick again on the tree.");
    }
    // Keep the first click on the button. Once released there is one
    // foreground request, with a separate deadline for Windows to apply it.
    if elapsed.as_millis() >= if requested { 1200 } else { 2000 } {
        return Activation::Cancel(if pressed {
            "Release the mouse and try Pick again."
        } else {
            "Wayglass needs focus. Try Pick again."
        });
    }
    if pressed || fg.is_null() {
        Activation::Wait
    } else if fg == owner {
        Activation::Arm
    } else if requested {
        Activation::Wait
    } else {
        Activation::Request
    }
}

impl App {
    pub(crate) fn picker_ended(&mut self, reason: WPARAM, source: LPARAM) -> bool {
        if self
            .hud
            .picker
            .as_ref()
            .is_none_or(|p| p.0 as isize != source)
        {
            return false;
        }
        self.end_pick();
        crate::listings::log_diag(&format!("pick: ended reason={reason}"));
        self.note = match reason {
            LOST_FOCUS => "Picking stopped. Wayglass lost focus.",
            COVERED => "Picker blocked. Check other overlays.",
            TRACK_FAILED => "Mouse tracking failed. Try Pick again.",
            _ => "",
        }
        .into();
        true
    }
}

impl Picker {
    pub(super) fn armed(&self, owner: HWND) -> bool {
        unsafe {
            GetWindowLongPtrW(self.0, GWLP_USERDATA) == owner as isize
                && IsWindowVisible(self.0) != 0
                && ready(self.0, owner)
        }
    }

    pub(super) fn new(owner: HWND, rect: (i32, i32, i32, i32)) -> Option<Self> {
        let (x, y, width, height) = rect;
        if owner.is_null() || !(1..=10240).contains(&width) || !(1..=4320).contains(&height) {
            return None;
        }
        x.checked_add(width)?;
        y.checked_add(height)?;
        unsafe {
            if GetWindowLongW(owner, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0 {
                return None;
            }
            let class = wide("Wayglass.PlanPicker");
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSW {
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                lpfnWndProc: Some(procedure),
                cbWndExtra: size_of::<isize>() as i32,
                hCursor: LoadCursorW(null_mut(), IDC_CROSS),
                hbrBackground: GetStockObject(BLACK_BRUSH) as _,
                ..Default::default()
            };
            RegisterClassW(&wc);
            // An owned popup always sits ABOVE its owner. Use an independent
            // popup directly behind the topmost HUD and all its owned badges.
            let h = CreateWindowExW(
                SURFACE_STYLE,
                class.as_ptr(),
                null(),
                WS_POPUP,
                x,
                y,
                width,
                height,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if h.is_null() {
                return None;
            }
            let picker = Self(h);
            SetWindowLongPtrW(h, GWLP_USERDATA, owner as isize);
            // Zero alpha would pass clicks through. Never show the surface
            // unless both the transparency and z-order setup have succeeded.
            let show = IsWindowVisible(owner) != 0;
            if !show && !cfg!(test) {
                return None;
            }
            let visible = if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
            if show && (GetForegroundWindow() != owner || SetTimer(h, GUARD, 120, None) == 0) {
                return None;
            }
            if SetLayeredWindowAttributes(h, 0, 1, LWA_ALPHA) == 0
                || SetWindowPos(
                    h,
                    owner,
                    x,
                    y,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER | visible,
                ) == 0
                || (show && (IsWindowVisible(h) == 0 || !ready(h, owner)))
            {
                return None;
            }
            Some(picker)
        }
    }
}

impl Drop for Picker {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.0, GUARD);
            SetWindowLongPtrW(self.0, GWLP_USERDATA, 0);
            DestroyWindow(self.0);
        }
    }
}

pub(crate) fn point(l: LPARAM) -> (i32, i32) {
    (l as i16 as i32, (l >> 16) as i16 as i32)
}

fn same_press(saved: isize, l: LPARAM) -> bool {
    if saved <= 0 {
        return false;
    }
    let (x, y) = point(saved - 1);
    let (u, v) = point(l);
    x.abs_diff(u) <= 5 && y.abs_diff(v) <= 5
}

// A topmost window on another monitor cannot receive a click on the tree.
// For overlapping windows exempt only our own directly owned marker class.
// Its known window procedure returns HTTRANSPARENT. Never send messages to
// other applications or infer click-through from a style alone.
unsafe fn obstructs(other: HWND, owner: HWND, area: &RECT) -> bool {
    let mut r = RECT::default();
    if GetWindowRect(other, &mut r) == 0 {
        return true;
    }
    if r.right <= area.left || r.left >= area.right || r.bottom <= area.top || r.top >= area.bottom
    {
        return false;
    }
    if GetWindow(other, GW_OWNER) != owner {
        return true;
    }
    let required = SURFACE_STYLE | WS_EX_TRANSPARENT;
    let mut process = 0;
    let thread = GetWindowThreadProcessId(other, &mut process);
    thread == 0
        || process != GetCurrentProcessId()
        || thread != GetWindowThreadProcessId(owner, null_mut())
        || GetWindowLongW(other, GWL_EXSTYLE) as u32 & required != required
        || GetWindowLongPtrW(other, GWLP_WNDPROC) != paint_badge as *const () as isize
}

// The HUD can have up to 90 owned badges plus temporary hidden windows.
// Bound this walk and fail closed if we cannot establish the order.
const MAX_Z_WALK: usize = 256;
unsafe fn beneath_hud(h: HWND, owner: HWND, blocks: impl Fn(HWND) -> bool) -> bool {
    let mut cursor = h;
    for _ in 0..=MAX_Z_WALK {
        cursor = GetWindow(cursor, GW_HWNDPREV);
        if cursor.is_null() {
            return false;
        }
        if cursor == owner {
            return true;
        }
        if blocks(cursor) {
            return false;
        }
    }
    false
}

// Alpha must stay nonzero to receive input. No color key, transparent
// style or opaque background is permitted on the picker itself.
unsafe fn valid_surface(h: HWND) -> bool {
    let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    let (mut alpha, mut flags) = (0, 0);
    style & (SURFACE_STYLE | WS_EX_TRANSPARENT) == SURFACE_STYLE
        && GetLayeredWindowAttributes(h, null_mut(), &mut alpha, &mut flags) != 0
        && alpha == 1
        && flags == LWA_ALPHA
}

// Disarm if the HUD loses focus or an overlapping app covers the surface.
unsafe fn ready(h: HWND, owner: HWND) -> bool {
    let mut area = RECT::default();
    !owner.is_null()
        && IsWindowVisible(owner) != 0
        && GetForegroundWindow() == owner
        && IsIconic(owner) == 0
        && GetWindowLongW(owner, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0
        && IsWindowVisible(h) != 0
        && valid_surface(h)
        && GetWindowRect(h, &mut area) != 0
        && area.left < area.right
        && area.top < area.bottom
        && beneath_hud(h, owner, |w| {
            IsWindowVisible(w) != 0 && obstructs(w, owner, &area)
        })
}

unsafe fn disarm(h: HWND, owner: HWND, reason: WPARAM) {
    KillTimer(h, GUARD);
    SetWindowLongPtrW(h, DOWN, 0);
    SetWindowLongPtrW(h, GWLP_USERDATA, 0);
    ShowWindow(h, SW_HIDE);
    if !owner.is_null() && IsWindow(owner) != 0 {
        PostMessageW(owner, END_PICK, reason, h as isize);
    }
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let owner = GetWindowLongPtrW(h, GWLP_USERDATA) as HWND;
    // The parent normally drops us synchronously. This guard also covers
    // unexpected owner loss, missed cancellation and delayed queued clicks.
    if ((msg == WM_TIMER && w == GUARD)
        || (matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONUP) && IsWindowVisible(h) != 0))
        && !ready(h, owner)
    {
        let reason =
            if owner.is_null() || IsWindowVisible(owner) == 0 || GetForegroundWindow() != owner {
                LOST_FOCUS
            } else {
                COVERED
            };
        disarm(h, owner, reason);
        return 0;
    }
    let inside = |(x, y): (i32, i32)| {
        let mut r = RECT::default();
        GetClientRect(h, &mut r) != 0 && x >= 0 && y >= 0 && x < r.right && y < r.bottom
    };
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_NCHITTEST => return HTCLIENT as isize,
        WM_LBUTTONDOWN => {
            // No capture beyond this rectangle. Moving onto the HUD, a
            // missed release or a drag must not select a later waypoint.
            SetWindowLongPtrW(h, DOWN, 0);
            if !owner.is_null() && w & MK_LBUTTON as usize != 0 && inside(point(l)) {
                SetWindowLongPtrW(h, DOWN, (l as u32 + 1) as isize);
                if IsWindowVisible(h) != 0
                    && TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    }) == 0
                {
                    disarm(h, owner, TRACK_FAILED);
                }
            }
            return 0;
        }
        WM_MOUSEMOVE => {
            let saved = GetWindowLongPtrW(h, DOWN);
            if saved != 0 && (w & MK_LBUTTON as usize == 0 || !same_press(saved, l)) {
                SetWindowLongPtrW(h, DOWN, 0);
            }
            return 0;
        }
        WM_LBUTTONUP => {
            let saved = SetWindowLongPtrW(h, DOWN, 0);
            if !owner.is_null()
                && w & MK_LBUTTON as usize == 0
                && same_press(saved, l)
                && inside(point(l))
            {
                // Keep both endpoints so the planner can reject adjacent
                // nodes even if their centres are only a few pixels apart.
                PostMessageW(owner, PICK, (saved - 1) as usize, l as u32 as isize);
            }
            return 0;
        }
        LEAVE | WM_CANCELMODE | WM_CAPTURECHANGED | WM_KILLFOCUS | WM_RBUTTONDOWN => {
            SetWindowLongPtrW(h, DOWN, 0);
            return 0;
        }
        WM_RBUTTONUP | WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_CLOSE => {
            disarm(h, owner, 0);
            return 0;
        }
        _ => (),
    }
    DefWindowProcW(h, msg, w, l)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc(x: i16, y: i16) -> LPARAM {
        ((y as u16 as isize) << 16) | x as u16 as isize
    }

    #[test]
    fn waits_for_button_release_and_an_actual_foreground_transition() {
        use Activation::*;
        let owner = std::ptr::without_provenance_mut(1);
        let game = std::ptr::without_provenance_mut(2);
        let other = std::ptr::without_provenance_mut(3);
        let step = |ms, sent, down, fg| {
            activation(
                std::time::Duration::from_millis(ms),
                sent,
                down,
                fg,
                game,
                owner,
            )
        };
        assert_eq!(step(100, false, true, game), Wait);
        assert_eq!(step(100, false, true, owner), Wait);
        assert_eq!(step(125, false, false, game), Request);
        assert_eq!(step(20, true, false, null_mut()), Wait);
        assert_eq!(step(300, true, false, game), Wait);
        assert_eq!(step(300, true, false, owner), Arm);
        assert_eq!(step(300, false, false, owner), Arm);
        for sent in [true, false] {
            assert!(matches!(step(0, sent, false, other), Cancel(_)));
            assert!(matches!(step(2100, sent, true, game), Cancel(_)));
        }
        assert!(matches!(step(1200, true, false, game), Cancel(_)));
        assert!(matches!(step(1200, true, false, owner), Cancel(_)));
    }

    #[test]
    fn cancellation_clears_the_pending_request_before_any_window_is_created() {
        let mut app = App::new(true);
        app.hud.pick_wait = Some(std::time::Instant::now());
        app.hud.pick_requested = true;
        assert!(app.end_pick());
        assert!(app.hud.pick_wait.is_none());
        assert!(!app.hud.pick_requested);
        assert!(!app.end_pick());
        assert!(!app.pick_tick());
        // A planner closed before the next tick cannot arm a late surface.
        app.hud.pick_wait = Some(std::time::Instant::now());
        assert!(app.pick_tick());
        assert!(app.hud.pick_wait.is_none());
        assert!(app.hud.picker.is_none());
        assert!(app.note.contains("Rescan"));
    }

    #[test]
    fn requires_a_matching_click_without_drag() {
        assert!(!same_press(0, loc(0, 0)));
        let down = loc(123, 321) + 1;
        assert!(same_press(down, loc(122, 325)));
        assert!(!same_press(down, loc(129, 321)));
        assert!(!same_press(down, loc(123, 313)));
        assert_eq!(point(loc(-1, -3)), (-1, -3));
    }

    #[test]
    #[ignore = "Hidden topmost tool windows and synthetic visibility only"]
    fn private_picker_ignores_hidden_gaps_only() {
        let mut panel = App::new(true);
        let mut helper = App::new(true);
        panel.init_window();
        unsafe {
            assert_eq!(IsWindowVisible(panel.hwnd), 0);
            let picker = Picker::new(panel.hwnd, (0, 0, 1280, 720)).unwrap();
            let h = picker.0;
            helper.init_window();
            assert!(!helper.hwnd.is_null());
            assert_eq!(IsWindowVisible(helper.hwnd), 0);
            // Reproduce present_click on the HUD after a separate topmost
            // helper has been created. Neither window is ever shown.
            assert_ne!(
                SetWindowPos(
                    panel.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE | SWP_HIDEWINDOW
                ),
                0
            );
            assert!(beneath_hud(h, panel.hwnd, |w| IsWindowVisible(w) != 0));
            // Model a visible intervening helper without displaying anything.
            assert!(!beneath_hud(h, panel.hwnd, |w| w == helper.hwnd
                || IsWindowVisible(w) != 0));
            assert_ne!(DestroyWindow(helper.hwnd), 0);
            assert!(beneath_hud(h, panel.hwnd, |w| IsWindowVisible(w) != 0));
            assert_eq!(IsWindowVisible(h), 0);
            drop(picker);
            assert_ne!(DestroyWindow(panel.hwnd), 0);
        }
    }

    #[test]
    #[ignore = "Exercises obstruction rules on private hidden windows"]
    fn private_picker_checks_coverage_marker_identity_and_surface_alpha() {
        let mut panel = App::new(true);
        let mut other = App::new(true);
        panel.init_window();
        other.init_window();
        unsafe {
            let surface = Picker::new(panel.hwnd, (-1280, -22, 1280, 720)).unwrap();
            let mut area = RECT::default();
            assert_ne!(GetWindowRect(surface.0, &mut area), 0);
            // Simulate visible windows by testing bounds directly. All
            // tool windows stay hidden during these checks.
            for (x, y, blocked) in [
                (0, 10, false),
                (-1, 10, true),
                (-200, 698, false),
                (-200, 697, true),
            ] {
                assert_ne!(
                    SetWindowPos(
                        other.hwnd,
                        HWND_TOPMOST,
                        x,
                        y,
                        25,
                        25,
                        SWP_NOACTIVATE | SWP_HIDEWINDOW
                    ),
                    0
                );
                assert_eq!(IsWindowVisible(other.hwnd), 0);
                assert_eq!(obstructs(other.hwnd, panel.hwnd, &area), blocked);
            }
            let class = wide("Wayglass.PickerTestMarker");
            let module = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(paint_badge),
                hInstance: module,
                lpszClassName: class.as_ptr(),
                ..Default::default()
            });
            let style = SURFACE_STYLE | WS_EX_TRANSPARENT;
            let badge = CreateWindowExW(
                style,
                class.as_ptr(),
                null(),
                WS_POPUP,
                -500,
                250,
                56,
                56,
                panel.hwnd,
                null_mut(),
                module,
                null(),
            );
            assert!(!badge.is_null());
            assert_eq!(IsWindowVisible(badge), 0);
            assert_eq!(
                SendMessageW(badge, WM_NCHITTEST, 0, 0),
                HTTRANSPARENT as isize
            );
            assert!(!obstructs(badge, panel.hwnd, &area));
            assert!(obstructs(badge, other.hwnd, &area));
            SetWindowLongPtrW(badge, GWL_EXSTYLE, SURFACE_STYLE as isize);
            assert!(obstructs(badge, panel.hwnd, &area));
            assert_ne!(DestroyWindow(badge), 0);
            // A sibling with the same styles and owner may still take
            // clicks. Only the actual badge procedure qualifies.
            let other_control = CreateWindowExW(
                style,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                -500,
                250,
                56,
                56,
                panel.hwnd,
                null_mut(),
                module,
                null(),
            );
            assert!(!other_control.is_null());
            assert_eq!(IsWindowVisible(other_control), 0);
            assert!(obstructs(other_control, panel.hwnd, &area));
            assert_ne!(DestroyWindow(other_control), 0);
            assert!(valid_surface(surface.0));
            for alpha in [0, 255] {
                assert_ne!(
                    SetLayeredWindowAttributes(surface.0, 0, alpha, LWA_ALPHA),
                    0
                );
                assert!(!valid_surface(surface.0));
            }
            assert_ne!(SetLayeredWindowAttributes(surface.0, 0, 1, LWA_ALPHA), 0);
            SetWindowLongPtrW(surface.0, GWL_EXSTYLE, style as isize);
            assert!(!valid_surface(surface.0));
            assert_eq!(IsWindowVisible(surface.0), 0);
            drop(surface);
            assert_ne!(DestroyWindow(other.hwnd), 0);
            assert_ne!(DestroyWindow(panel.hwnd), 0);
        }
    }

    #[test]
    #[ignore = "Synthetic clicks into a hidden picker and an offscreen route planner only"]
    fn private_picker_two_projected_clicks_extend_the_held_route() {
        use crate::marks::distance::{tests::example, Cmd};

        // The 703/327 projection has a negative monitor origin. Only the
        // hidden message sink has an HWND. The planner never opens a surface.
        let mut app = example(true);
        app.attached = true;
        assert!(app.test && app.hwnd.is_null());
        app.path_command(Cmd::Open);
        let (x, y) = app.hud.map.as_ref().unwrap().point(34473).unwrap();
        assert!(app.path_hover_tick(POINT { x, y }, false, false));
        app.path_command(Cmd::Hold);
        app.path_command(Cmd::Include);
        let route = |a: &App| {
            let leg = a.hud.distance.as_ref().unwrap().planned_steps().unwrap();
            (leg.start, *leg.path.last().unwrap(), leg.path.len())
        };
        assert_eq!(route(&app).1, 34473);

        let mut owner = App::new(true);
        owner.init_window();
        unsafe {
            assert!(!owner.hwnd.is_null());
            assert_eq!(IsWindowVisible(owner.hwnd), 0);
            let (left, top, width, height) = app.hud.rect;
            let picker = Picker::new(owner.hwnd, app.hud.rect).unwrap();
            assert_eq!(IsWindowVisible(picker.0), 0);
            let mut msg = MSG::default();
            for (from, to, steps) in [(34473, 26885, 6), (26885, 61601, 4)] {
                let (x, y) = app.hud.map.as_ref().unwrap().point(to).unwrap();
                let client = (x - left, y - top);
                assert!((0..width).contains(&client.0) && (0..height).contains(&client.1));
                let at = loc(client.0 as i16, client.1 as i16);
                SendMessageW(picker.0, WM_LBUTTONDOWN, MK_LBUTTON as usize, at);
                SendMessageW(picker.0, WM_LBUTTONUP, 0, at);
                assert_ne!(
                    PeekMessageW(&mut msg, owner.hwnd, PICK, END_PICK, PM_REMOVE),
                    0
                );
                assert_eq!(msg.message, PICK);
                let down = point(msg.wParam as LPARAM);
                let up = point(msg.lParam);
                assert_eq!((down, up), (client, client));
                // Start at the same post-focus-guard entry as a live pick.
                app.accept_pick(down, up);
                assert_eq!(route(&app), (from, to, steps), "{}", app.note);
                assert!(app.hwnd.is_null() && app.hud.picker.is_none());
                assert_eq!(
                    PeekMessageW(&mut msg, owner.hwnd, PICK, END_PICK, PM_REMOVE),
                    0
                );
            }
            drop(picker);
            assert_ne!(DestroyWindow(owner.hwnd), 0);
        }
    }

    #[test]
    #[ignore = "Synthetic window messages to hidden tool windows only"]
    fn private_picker_clicks_cancellation_and_teardown() {
        let mut app = App::new(true);
        app.init_window();
        unsafe {
            assert!(!app.hwnd.is_null());
            assert_eq!(IsWindowVisible(app.hwnd), 0);
            assert!(Picker::new(app.hwnd, (0, 0, 0, 720)).is_none());
            let picker = Picker::new(app.hwnd, (-1280, -22, 1280, 720)).unwrap();
            let h = picker.0;
            assert_eq!(IsWindowVisible(h), 0);
            assert!(GetWindow(h, GW_OWNER).is_null());
            assert!(beneath_hud(h, app.hwnd, |w| IsWindowVisible(w) != 0));
            let mut rect = RECT::default();
            assert_ne!(GetWindowRect(h, &mut rect), 0);
            assert_eq!(
                (rect.left, rect.top, rect.right, rect.bottom),
                (-1280, -22, 0, 698)
            );
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            let expected = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_LAYERED;
            assert_eq!(ex & (expected | WS_EX_TRANSPARENT), expected);
            let (mut key, mut alpha, mut flags) = (0, 0, 0);
            assert_ne!(
                GetLayeredWindowAttributes(h, &mut key, &mut alpha, &mut flags),
                0
            );
            assert_eq!((alpha, flags), (1, LWA_ALPHA));
            let send = |m, w, l| SendMessageW(h, m, w, l);
            assert_eq!(send(WM_MOUSEACTIVATE, 0, 0), MA_NOACTIVATE as isize);
            assert_eq!(send(WM_NCHITTEST, 0, 0), HTCLIENT as isize);
            let posted = || {
                let mut msg = MSG::default();
                (PeekMessageW(&mut msg, app.hwnd, PICK, END_PICK, PM_REMOVE) != 0).then_some((
                    msg.message,
                    msg.wParam,
                    msg.lParam,
                ))
            };
            let a = loc(87, 220);
            send(WM_LBUTTONUP, 0, a);
            assert_eq!(posted(), None);
            for (x, y) in [(0, 0), (1279, 719), (87, 220)] {
                send(WM_LBUTTONDOWN, 1, loc(x, y));
                send(WM_LBUTTONUP, 0, loc(x, y));
                assert_eq!(posted(), Some((PICK, loc(x, y) as usize, loc(x, y))));
            }
            let b = loc(91, 218);
            send(WM_LBUTTONDOWN, 1, a);
            send(WM_MOUSEMOVE, 1, b);
            send(WM_LBUTTONUP, 0, b);
            send(WM_LBUTTONUP, 0, b);
            assert_eq!(posted(), Some((PICK, a as usize, b)));
            assert_eq!(posted(), None);
            send(WM_LBUTTONDOWN, 0, a);
            send(WM_LBUTTONUP, 0, b);
            assert_eq!(posted(), None);
            for (m, w, l) in [
                (WM_MOUSEMOVE, 0, a),
                (WM_MOUSEMOVE, 1, loc(200, 220)),
                (LEAVE, 0, 0),
                (WM_CANCELMODE, 0, 0),
                (WM_CAPTURECHANGED, 0, 0),
                (WM_KILLFOCUS, 0, 0),
            ] {
                send(WM_LBUTTONDOWN, 1, a);
                send(m, w, l);
                send(WM_LBUTTONUP, 0, a);
                assert_eq!(posted(), None);
            }
            for p in [loc(-1, 0), loc(0, -1), loc(1280, 30), loc(25, 720)] {
                send(WM_LBUTTONDOWN, 1, p);
                send(WM_LBUTTONUP, 0, p);
                assert_eq!(posted(), None);
            }
            for m in [WM_RBUTTONUP, WM_MOUSEWHEEL, WM_MOUSEHWHEEL, WM_CLOSE] {
                let cancel = Picker::new(app.hwnd, (0, 0, 1280, 720)).unwrap();
                let event = |msg, w, l| SendMessageW(cancel.0, msg, w, l);
                event(WM_LBUTTONDOWN, 1, a);
                event(m, 0, a);
                event(WM_LBUTTONUP, 0, b);
                // A second complete click arriving before the owner has
                // handled END_PICK must not slip into the next plan.
                event(WM_LBUTTONDOWN, 1, a);
                event(WM_LBUTTONUP, 0, b);
                assert_eq!(posted(), Some((END_PICK, 0, cancel.0 as isize)));
                assert_eq!(posted(), None);
            }
            // Simulate the owner disappearing, without showing either
            // window or waiting for a real timer. Even a delayed up is inert.
            send(WM_LBUTTONDOWN, 1, a);
            send(WM_TIMER, GUARD, 0);
            assert_eq!(posted(), Some((END_PICK, LOST_FOCUS, h as isize)));
            send(WM_LBUTTONUP, 0, a);
            send(WM_LBUTTONDOWN, 1, a);
            send(WM_LBUTTONUP, 0, a);
            assert_eq!(posted(), None);
            assert_eq!(GetWindowLongPtrW(h, GWLP_USERDATA), 0);
            assert_eq!(IsWindowVisible(h), 0);
            assert!(!picker.armed(app.hwnd));
            app.hud.picker = Some(picker);
            assert!(!app.picker_ended(COVERED, 0));
            assert!(app.hud.picker.is_some());
            assert!(app.picker_ended(LOST_FOCUS, h as isize));
            assert!(app.note.contains("focus"));
            assert!(!app.picker_ended(0, h as isize));
            assert_eq!(IsWindow(h), 0);
            assert_ne!(DestroyWindow(app.hwnd), 0);
        }
    }
}

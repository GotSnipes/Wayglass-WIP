//! Native Windows host. All UI callbacks run on the message-pump thread.
//! No keyboard hook or clipboard listener. Only an explicit item hotkey arms
//! a short clipboard read while the game remains in the foreground.
#[path = "host/capture.rs"]
mod capture;
#[path = "host/clipboard.rs"]
mod clipboard;
#[cfg(test)]
#[path = "host/smoke.rs"]
mod smoke;
#[path = "host/tray.rs"]
mod tray;
use capture::{Capture, ReleaseGate, Route, Target};

use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicPtr, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Threading::*},
    UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Debug)]
pub enum Event {
    Ready,
    Tick,
    WaystoneKey(usize),
    Price(String, bool),
    Passives,
    PassiveReport,
    Gear,
    Stash,
    Well,
    WellLostFocus,
    Prices,
    LastCheck,
    Regex,
    Preview,
    Rating,
    Settings,
    Exit,
    ShortcutWarning(String),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub league: String,
    pub listing: String,
    pub currency: String,
    pub collapse: bool,
}

pub fn settings() -> Settings {
    Settings {
        league: "Standard".into(),
        listing: "securable".into(),
        currency: String::new(),
        collapse: true,
    }
}

const FOCUS: u32 = WM_APP + 20;
const SHORTCUTS: [(u32, u16, &str); 7] = [
    (MOD_CONTROL, VK_F, "Ctrl+F"),
    (MOD_CONTROL | MOD_ALT, VK_F, "Ctrl+Alt+F"),
    (MOD_CONTROL | MOD_ALT, VK_SPACE, "Ctrl+Alt+Space"),
    (MOD_CONTROL | MOD_ALT, VK_T, "Ctrl+Alt+T"),
    (MOD_CONTROL | MOD_ALT, VK_G, "Ctrl+Alt+G"),
    (MOD_CONTROL | MOD_ALT, VK_E, "Ctrl+Alt+E"),
    (MOD_CONTROL | MOD_ALT, VK_V, "Ctrl+Alt+V"),
];
const TREE_ID: usize = 4;
const GEAR_ID: usize = 5;
const WELL_ID: usize = 6;
const STASH_ID: usize = 7;
const FALLBACK_ID: usize = SHORTCUTS.len() + 1;
const BIND_ATTEMPTS: u8 = 3;

// Short taps can begin and end between timer ticks. Reserve only unmodified
// F6/F7 for the visible game-attached Waystone card and details. Use fresh
// IDs on each opening so a queued press cannot affect a later card.
const WAYSTONE_KEYS: [u16; 2] = [VK_F6, VK_F7];
#[derive(Clone, Copy, Default)]
struct WaystoneKeys {
    first: usize,
    armed: bool,
    registered: [bool; 2],
}
impl WaystoneKeys {
    fn update(
        &mut self,
        enabled: bool,
        mut register: impl FnMut(usize, u16) -> bool,
        mut unregister: impl FnMut(usize),
    ) {
        if enabled == self.armed {
            return;
        }
        self.armed = enabled;
        if enabled {
            // Application-owned hotkey IDs end at 0xbfff.
            self.first = if self.first == 0 || self.first + 3 > 0xbfff {
                FALLBACK_ID + 1
            } else {
                self.first + 2
            };
            self.registered = [0, 1].map(|i| register(self.first + i, WAYSTONE_KEYS[i]));
        } else {
            for (i, registered) in std::mem::take(&mut self.registered).into_iter().enumerate() {
                if registered {
                    unregister(self.first + i);
                }
            }
        }
    }
    fn route(self, id: usize, chord: LPARAM) -> Option<usize> {
        let i = id.checked_sub(self.first)?;
        let key = *WAYSTONE_KEYS.get(i)?;
        let modifiers = (chord as u32 & 0xffff) & !MOD_NOREPEAT;
        (self.armed && self.registered[i] && modifiers == 0 && (chord >> 16) as u16 == key)
            .then_some(i)
    }
}

// Keep successful registrations throughout a focus session. Another foreground
// app can release its own shortcuts a little after we receive the focus event.
#[derive(Clone, Copy)]
struct Bindings {
    missing: u8,
    attempts: u8,
    retry_at: Option<Instant>,
    fallback: bool,
}
impl Bindings {
    const EMPTY: Self = Self {
        missing: (1 << SHORTCUTS.len()) - 1,
        attempts: 0,
        retry_at: None,
        fallback: false,
    };
    fn bind(&mut self, now: Instant, mut register: impl FnMut(usize, u32, u16) -> Result<(), u32>) {
        let mut tree_busy = false;
        for (index, &(flags, key, _)) in SHORTCUTS.iter().enumerate() {
            let bit = 1 << index;
            if self.missing & bit != 0 {
                match register(index + 1, flags, key) {
                    Ok(()) => self.missing &= !bit,
                    Err(ERROR_HOTKEY_ALREADY_REGISTERED) if index + 1 == TREE_ID => {
                        tree_busy = true
                    }
                    Err(_) => {}
                }
            }
        }
        self.attempts += 1;
        self.retry_at = (self.missing != 0 && self.attempts < BIND_ATTEMPTS)
            .then(|| now + Duration::from_millis(250));
        if self.retry_at.is_none() && tree_busy {
            self.fallback = register(FALLBACK_ID, MOD_CONTROL | MOD_ALT, VK_F8).is_ok();
        }
    }
    fn route(self, id: usize) -> Option<usize> {
        if id == FALLBACK_ID {
            return self.fallback.then_some(TREE_ID);
        }
        ((1..=SHORTCUTS.len()).contains(&id) && self.missing & (1 << (id - 1)) == 0).then_some(id)
    }
    fn warning(self) -> String {
        let labels: Vec<_> = SHORTCUTS
            .iter()
            .enumerate()
            .filter(|(i, _)| self.route(i + 1).is_none())
            .map(|(i, entry)| {
                if i + 1 == TREE_ID && !self.fallback {
                    "Ctrl+Alt+T (passive shortcut)"
                } else {
                    entry.2
                }
            })
            .collect();
        let prefix = if self.fallback {
            "Use Ctrl+Alt+F8 for passives. "
        } else {
            ""
        };
        let text = format!("{prefix}Unavailable: {}.", labels.join(", "));
        if text.len() <= 57 {
            return text;
        }
        let blocked = labels.len() - usize::from(self.fallback);
        if self.fallback {
            format!("Passives use Ctrl+Alt+F8. {blocked} other shortcuts unavailable.")
        } else {
            format!("{blocked} shortcuts unavailable. Check the list in Settings.")
        }
    }
}
static WINDOW: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
static CLOSING: AtomicBool = AtomicBool::new(false);
thread_local! {
    static CALLBACK: Cell<Option<fn(Event)>> = const { Cell::new(None) };
    static ACTIVE: Cell<HWND> = const { Cell::new(null_mut()) };
    // Keep the last verified identity while the overlay has keyboard focus.
    // This is never used for shortcuts, clipboard access or game input.
    static LAST_GAME: Cell<(HWND,u32)> = const { Cell::new((null_mut(),0)) };
    static COPY_POINT: Cell<Option<(i32,i32)>> = const { Cell::new(None) };
    static CAPTURE: RefCell<Capture> = RefCell::new(Capture::default());
    static RELEASE: RefCell<ReleaseGate> = RefCell::new(ReleaseGate::default());
    static OBSERVED: Cell<HWND> = const { Cell::new(null_mut()) };
    static BINDINGS: Cell<Bindings> = const { Cell::new(Bindings::EMPTY) };
    static WAYSTONE: Cell<WaystoneKeys> = Cell::new(WaystoneKeys::default());
    static CONFLICT: Cell<(u8, bool)> = const { Cell::new((0, false)) };
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
    static RATING: Cell<bool> = const { Cell::new(true) };
    static IN_CALLBACK: Cell<bool> = const { Cell::new(false) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn emit(event: Event) {
    if CLOSING.load(Ordering::Acquire) && !matches!(event, Event::Exit) {
        return;
    }
    if let Some(callback) = CALLBACK.get() {
        // A modal dialog can pump WM_TIMER from within a callback.
        let nested = IN_CALLBACK.replace(true);
        if !nested || !matches!(event, Event::Tick) {
            callback(event);
        }
        IN_CALLBACK.set(nested);
    }
}
fn pid(hwnd: HWND) -> u32 {
    let mut id = 0;
    if !hwnd.is_null() {
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut id);
        }
    }
    id
}
// Query the title only for ambiguous legacy client names.
fn is_game_exe(path: &str, title: impl FnOnce() -> String) -> bool {
    let exe = path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let Some(stem) = exe
        .strip_prefix("pathofexile")
        .and_then(|s| s.strip_suffix(".exe"))
    else {
        return false;
    };
    let suffix = stem.strip_prefix('2').unwrap_or(stem);
    matches!(
        suffix,
        "" | "_x64"
            | "steam"
            | "_x64steam"
            | "steam_x64"
            | "epic"
            | "_x64epic"
            | "kakaogames"
            | "_x64kakaogames"
    ) && (stem.starts_with('2') || title().trim().eq_ignore_ascii_case("Path of Exile 2"))
}
unsafe fn game_pid(hwnd: HWND) -> Option<u32> {
    let id = pid(hwnd);
    if id == 0 || id == GetCurrentProcessId() {
        return None;
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
    if process.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length);
    CloseHandle(process);
    if ok == 0 || pid(hwnd) != id {
        return None;
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    if is_game_exe(&path, || {
        let mut title = [0u16; 128];
        let count = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&title[..count])
    }) {
        Some(id)
    } else {
        None
    }
}
unsafe fn game_window() -> HWND {
    let hwnd = GetForegroundWindow();
    if game_pid(hwnd).is_some() && GetForegroundWindow() == hwnd {
        hwnd
    } else {
        null_mut()
    }
}
fn stash_identity(
    prior: (HWND, u32),
    game: HWND,
    panel: HWND,
    focus: HWND,
    current: Option<u32>,
    own_panel: bool,
) -> bool {
    !game.is_null()
        && !panel.is_null()
        && game != panel
        && prior.0 == game
        && prior.1 != 0
        && current == Some(prior.1)
        && own_panel
        && (focus == game || focus == panel)
}
/// The stash preview is allowed during a Wayglass click or edit. Never
/// promote a foreground third-party window, or a recycled game handle.
pub(super) fn stash_target(panel: HWND) -> Option<HWND> {
    let game = LAST_GAME.get().0;
    stash_focus(game, panel).then_some(game)
}
pub(super) fn stash_focus(game: HWND, panel: HWND) -> bool {
    let prior = LAST_GAME.get();
    if game.is_null() || panel.is_null() || prior.0 != game || CLOSING.load(Ordering::Acquire) {
        return false;
    }
    unsafe {
        let focus = GetForegroundWindow();
        if focus != game && focus != panel {
            return false;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(panel, class.as_mut_ptr(), class.len() as i32);
        let own_panel = pid(panel) == GetCurrentProcessId()
            && GetWindowThreadProcessId(panel, null_mut()) == GetCurrentThreadId()
            && n > 0
            && class[..n as usize]
                .iter()
                .copied()
                .eq("WayglassOverlay2".encode_utf16());
        stash_identity(prior, game, panel, focus, game_pid(game), own_panel)
            && GetForegroundWindow() == focus
    }
}
/// Return the previously identified game window only while it still has focus.
/// Focus notifications can be queued behind the current UI event.
pub(super) fn foreground_game() -> Option<HWND> {
    let game = ACTIVE.get();
    (!game.is_null() && game == unsafe { GetForegroundWindow() }).then_some(game)
}
pub fn game_active() -> bool {
    foreground_game().is_some()
}
/// True entries are delivered through WM_HOTKEY. Only poll unbound keys.
pub fn waystone_keys(enabled: bool) -> [bool; 2] {
    let hwnd = WINDOW.load(Ordering::Relaxed);
    let mut keys = WAYSTONE.get();
    keys.update(
        enabled && !hwnd.is_null() && !CLOSING.load(Ordering::Acquire) && game_active(),
        |id, key| unsafe { RegisterHotKey(hwnd, id as i32, MOD_NOREPEAT, key.into()) != 0 },
        |id| unsafe {
            UnregisterHotKey(hwnd, id as i32);
        },
    );
    WAYSTONE.set(keys);
    keys.registered
}
pub fn tree_unavailable() -> bool {
    tree_shortcut() == "Unavailable"
}
fn last_bindings() -> (u8, bool) {
    let keys = BINDINGS.get();
    // Focusing the overlay releases the registrations. Keep displaying the
    // last completed result until a new session attempts to bind the keys.
    if keys.attempts == 0 {
        CONFLICT.get()
    } else {
        (keys.missing, keys.fallback)
    }
}
pub fn display_chord(chord: &'static str) -> &'static str {
    if let Some(index) = SHORTCUTS.iter().position(|(_, _, label)| *label == chord) {
        if last_bindings().0 & (1 << index) != 0 {
            return "Unavailable";
        }
    }
    chord
}
pub fn item_shortcut() -> &'static str {
    if display_chord("Ctrl+F") == "Unavailable" {
        display_chord("Ctrl+Alt+F")
    } else {
        "Ctrl+F"
    }
}
pub fn item_hint(text: &str) -> std::borrow::Cow<'_, str> {
    // A conflict report names the failed registration, not a suggested key.
    if text.contains("Unavailable: ") {
        return text.into();
    }
    if text.contains("Ctrl+F") {
        match item_shortcut() {
            "Unavailable" => return "Item shortcuts unavailable. Check Settings.".into(),
            "Ctrl+Alt+F" => return text.replace("Ctrl+F", "Ctrl+Alt+F").into(),
            _ => {}
        }
    }
    if text.contains("Ctrl+Alt+E") && display_chord("Ctrl+Alt+E") == "Unavailable" {
        return "Well shortcut unavailable. Check Settings.".into();
    }
    text.into()
}
pub fn tree_shortcut() -> &'static str {
    let (missing, fallback) = last_bindings();
    if missing & (1 << (TREE_ID - 1)) == 0 {
        SHORTCUTS[TREE_ID - 1].2
    } else if fallback {
        "Ctrl+Alt+F8"
    } else {
        "Unavailable"
    }
}

/// Navigation cancels both deferred input and pending clipboard reads.
pub(super) fn copy_point() -> Option<(i32, i32)> {
    COPY_POINT.get()
}
pub fn dismiss_item_result() {
    COPY_POINT.set(None);
    RELEASE.set(ReleaseGate::default());
    CAPTURE.set(Capture::default());
}
pub fn copy_regex(text: &str) -> Result<(), String> {
    dismiss_item_result();
    clipboard::write(WINDOW.load(Ordering::Relaxed), text).map_err(String::from)
}
pub fn quit() {
    let hwnd = WINDOW.load(Ordering::Relaxed);
    if !hwnd.is_null() && !CLOSING.swap(true, Ordering::AcqRel) {
        unsafe {
            if PostMessageW(hwnd, WM_CLOSE, 0, 0) == 0 {
                CLOSING.store(false, Ordering::Release);
            }
        }
    }
}

unsafe extern "system" fn on_foreground(
    _: HWINEVENTHOOK,
    _: u32,
    target: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let window = WINDOW.load(Ordering::Relaxed);
    if !window.is_null() {
        PostMessageW(window, FOCUS, target as usize, 0);
    }
}
unsafe fn deactivate(hwnd: HWND) {
    waystone_keys(false);
    if !ACTIVE.replace(null_mut()).is_null() {
        let keys = BINDINGS.replace(Bindings::EMPTY);
        for id in 1..=FALLBACK_ID {
            if keys.route(id).is_some() {
                UnregisterHotKey(hwnd, id as i32);
            }
        }
        dismiss_item_result();
    }
}
unsafe fn bind_missing(hwnd: HWND) {
    if !game_active() {
        deactivate(hwnd);
        OBSERVED.set(null_mut());
        return;
    }
    let mut keys = BINDINGS.get();
    keys.bind(Instant::now(), |id, flags, key| {
        if RegisterHotKey(hwnd, id as i32, MOD_NOREPEAT | flags, key.into()) != 0 {
            Ok(())
        } else {
            Err(GetLastError())
        }
    });
    BINDINGS.set(keys);
    if keys.retry_at.is_none() {
        let conflict = (keys.missing, keys.fallback);
        if CONFLICT.replace(conflict) != conflict && keys.missing != 0 {
            emit(Event::ShortcutWarning(keys.warning()));
        }
    }
}
unsafe fn update_focus(hwnd: HWND) {
    let fg = GetForegroundWindow();
    OBSERVED.set(fg);
    let game = if let Some(id) = game_pid(fg).filter(|_| GetForegroundWindow() == fg) {
        LAST_GAME.set((fg, id));
        fg
    } else {
        null_mut()
    };
    if game == ACTIVE.get() {
        return;
    }
    let was_active = !ACTIVE.get().is_null();
    deactivate(hwnd);
    if game.is_null() {
        if was_active {
            emit(Event::WellLostFocus);
        }
        return;
    }
    ACTIVE.set(game);
    dismiss_item_result();
    bind_missing(hwnd);
}

fn key(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: unsafe { MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC) as u16 },
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                ..Default::default()
            },
        },
    }
}
unsafe fn down(vk: u16) -> bool {
    GetAsyncKeyState(vk.into()) < 0
}
// Borrow held Ctrl. Never generate Alt events. Restoring synthetic Alt-down
// could leave the modifier stuck if the physical key was just released.
fn copy_plan(ctrl: bool) -> Vec<(u16, bool)> {
    let mut plan = Vec::with_capacity(4);
    if !ctrl {
        plan.push((VK_LCONTROL, false));
    }
    plan.extend([(VK_C, false), (VK_C, true)]);
    if !ctrl {
        plan.push((VK_LCONTROL, true));
    }
    plan
}
fn recovery_keys(sent: &[(u16, bool)]) -> Vec<(u16, bool)> {
    // A partially accepted batch must not leave generated C or Ctrl held.
    // Never replay a failed item tap or release a user-held Ctrl.
    let mut keys = Vec::new();
    for vk in [VK_C, VK_LCONTROL] {
        if sent
            .iter()
            .rev()
            .find(|(k, _)| *k == vk)
            .is_some_and(|(_, up)| !up)
        {
            keys.push((vk, true));
        }
    }
    keys
}
unsafe fn send(keys: &[(u16, bool)]) -> usize {
    let input: Vec<_> = keys.iter().map(|&(vk, up)| key(vk, up)).collect();
    if input.is_empty() {
        return 0;
    }
    SendInput(
        input.len() as u32,
        input.as_ptr(),
        size_of::<INPUT>() as i32,
    ) as usize
}
unsafe fn alt_state() -> u8 {
    u8::from(down(VK_LMENU)) | (u8::from(down(VK_RMENU)) << 1)
}
unsafe fn current_target() -> Option<Target> {
    let game = ACTIVE.get();
    if game.is_null()
        || game != GetForegroundWindow()
        || CLOSING.load(Ordering::Acquire)
        || [
            VK_SHIFT, VK_LWIN, VK_RWIN, VK_C, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
        ]
        .iter()
        .any(|&vk| down(vk))
    {
        return None;
    }
    let mut point = POINT::default();
    if GetCursorPos(&mut point) == 0 {
        return None;
    }
    Some(Target {
        game: game as isize,
        cursor: (point.x, point.y),
        sequence: GetClipboardSequenceNumber(),
    })
}
unsafe fn request_item(route: Route) {
    if CAPTURE.with_borrow(|c| c.busy()) {
        return;
    }
    let Some(target) = current_target() else {
        return;
    };
    let alt = alt_state();
    if RELEASE
        .with_borrow_mut(|g| g.begin(route, target, alt, Instant::now()))
        .is_some()
    {
        copy_item(target, route);
    }
}
unsafe fn copy_item(target: Target, route: Route) {
    if current_target() != Some(target) || alt_state() != 0 || down(VK_MENU) {
        return;
    }
    let plan = copy_plan(down(VK_CONTROL));
    arm_capture(target, route);
    let sent = send(&plan);
    if sent < plan.len() {
        send(&recovery_keys(&plan[..sent]));
        dismiss_item_result();
        emit(Event::Error(
            "Windows blocked the item copy. Check the game’s privilege level.".into(),
        ));
    }
}
fn arm_capture(target: Target, route: Route) {
    COPY_POINT.set(Some(target.cursor));
    CAPTURE.with_borrow_mut(|c| c.request(target.game, target.sequence, route, Instant::now()));
}
fn finish_capture(text: &str) -> Option<Route> {
    CAPTURE.with_borrow_mut(|c| c.finish(text))
}
unsafe fn poll(hwnd: HWND) {
    if RELEASE.with_borrow(|g| g.pending()) {
        let Some(target) = current_target() else {
            dismiss_item_result();
            return;
        };
        let alt = alt_state();
        if let Some(route) = RELEASE.with_borrow_mut(|g| g.observe(target, alt, Instant::now())) {
            copy_item(target, route);
        }
        return;
    }
    if !CAPTURE.with_borrow(|c| c.busy()) {
        return;
    }
    let game = ACTIVE.get();
    if game.is_null() || game != GetForegroundWindow() {
        dismiss_item_result();
        return;
    }
    let seq = GetClipboardSequenceNumber();
    if !CAPTURE.with_borrow_mut(|c| c.ready(game as isize, seq, Instant::now())) {
        if !CAPTURE.with_borrow(|c| c.busy()) && game_active() {
            tray::notice(
                hwnd,
                "No item was copied. Hover an item in PoE 2 and try again.",
            );
        }
        return;
    }
    let text = match clipboard::read(hwnd, game, seq) {
        Ok(s) => s,
        Err(clipboard::ReadError::Busy) => return,
        Err(err) => {
            let notify = CAPTURE.with_borrow(|c| c.busy()) && game_active();
            dismiss_item_result();
            if notify {
                tray::notice(hwnd, err.message());
            }
            return;
        }
    };
    // Delayed clipboard rendering can run past the deadline or change focus.
    if CLOSING.load(Ordering::Acquire)
        || seq != GetClipboardSequenceNumber()
        || foreground_game() != Some(game)
        || !CAPTURE.with_borrow_mut(|c| c.ready(game as isize, seq, Instant::now()))
    {
        dismiss_item_result();
        return;
    }
    if let Some(route) = finish_capture(&text) {
        deliver(route, text);
    }
}

fn deliver(route: Route, text: String) {
    emit(Event::Price(text, route == Route::LockedPrice));
    COPY_POINT.set(None);
}
fn dispatch(id: usize, mut request: impl FnMut(Route)) {
    if CLOSING.load(Ordering::Acquire) {
        return;
    }
    if matches!(id, 3 | TREE_ID | GEAR_ID | WELL_ID | STASH_ID) {
        dismiss_item_result();
    }
    match id {
        1 => request(Route::Price),
        2 => request(Route::LockedPrice),
        3 => emit(Event::Settings),
        TREE_ID => emit(Event::Passives),
        GEAR_ID => emit(Event::Gear),
        WELL_ID => emit(Event::Well),
        STASH_ID => emit(Event::Stash),
        _ => {}
    }
}
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_CLOSE => {
            CLOSING.store(true, Ordering::Release);
            dismiss_item_result();
            PostQuitMessage(0);
        }
        _ if CLOSING.load(Ordering::Acquire) => return DefWindowProcW(hwnd, msg, w, l),
        WM_TIMER if w == 1 => {
            if OBSERVED.get() != GetForegroundWindow() {
                update_focus(hwnd);
            }
            if BINDINGS.get().retry_at.is_some_and(|t| Instant::now() >= t) {
                bind_missing(hwnd);
            }
            poll(hwnd);
            emit(Event::Tick);
        }
        FOCUS => {
            // Re-query the actual foreground window so rapid Alt+Tab bounces
            // neither drop WellLostFocus nor spuriously cancel an active capture.
            update_focus(hwnd)
        }
        WM_HOTKEY if w > FALLBACK_ID => {
            if let Some(i) = WAYSTONE.get().route(w, l) {
                if game_active() && game_window() == ACTIVE.get() {
                    dismiss_item_result();
                    emit(Event::WaystoneKey(i));
                }
            }
        }
        WM_HOTKEY => {
            let Some(id) = BINDINGS.get().route(w) else {
                return 0;
            };
            RELEASE.set(ReleaseGate::default());
            let game = ACTIVE.get();
            if !game.is_null() && game == game_window() {
                dispatch(id, |route| request_item(route))
            }
        }
        tray::NOTIFY => match l as u32 {
            WM_LBUTTONUP => {
                dismiss_item_result();
                emit(Event::Regex);
            }
            WM_RBUTTONUP | WM_CONTEXTMENU => {
                thread_local! {
                    static IN_MENU: Cell<bool> = const { Cell::new(false) };
                }
                if IN_MENU.replace(true) {
                    return 0;
                }
                dismiss_item_result();
                let picked = tray::menu(hwnd, RATING.get());
                IN_MENU.set(false);
                if let Some(action) = picked {
                    match action {
                        Event::Exit => quit(),
                        Event::Rating => {
                            RATING.set(!RATING.get());
                            emit(Event::Rating);
                        }
                        _ => emit(action),
                    }
                }
            }
            _ => {}
        },
        _ if msg != 0 && msg == TASKBAR.get() => {
            if !tray::install(hwnd) {
                emit(Event::Error("Could not restore the tray icon.".into()));
            }
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

unsafe fn pump(hwnd: HWND) -> Result<(), String> {
    if SetTimer(hwnd, 1, 40, None) == 0 {
        return Err("Could not start the UI timer.".into());
    }
    if !tray::install(hwnd) {
        return Err("Could not add Wayglass to the system tray.".into());
    }
    let hook = SetWinEventHook(
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_FOREGROUND,
        null_mut(),
        Some(on_foreground),
        0,
        0,
        WINEVENT_OUTOFCONTEXT,
    );
    emit(Event::Ready);
    if !CLOSING.load(Ordering::Acquire) {
        update_focus(hwnd);
    }
    let mut msg = MSG::default();
    let result = loop {
        match GetMessageW(&mut msg, null_mut(), 0, 0) {
            -1 => break Err("Windows message loop failed.".into()),
            0 => break Ok(()),
            _ => {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    };
    if !hook.is_null() {
        UnhookWinEvent(hook);
    }
    result
}

pub fn run(callback: fn(Event)) -> Result<(), String> {
    unsafe {
        // Match the legacy Wayglass mutex so both listeners cannot run at once.
        let name = wide(r"Local\Wayglass.Quick");
        let lock = CreateMutexW(null(), 0, name.as_ptr());
        if lock.is_null() {
            return Err("Could not acquire the Wayglass instance lock.".into());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(lock);
            return Err("Wayglass is already running. Check the system tray.".into());
        }
        let class = wide("Wayglass.PriceCheck.Host");
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            CloseHandle(lock);
            return Err("Could not register the Wayglass host.".into());
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        let result = if hwnd.is_null() {
            Err("Could not create the Wayglass host.".into())
        } else {
            CLOSING.store(false, Ordering::Release);
            WINDOW.store(hwnd, Ordering::Release);
            CALLBACK.set(Some(callback));
            RATING.set(true);
            CONFLICT.set((0, false));
            TASKBAR.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
            let outcome = pump(hwnd);
            CLOSING.store(true, Ordering::Release);
            deactivate(hwnd);
            KillTimer(hwnd, 1);
            tray::remove(hwnd);
            WINDOW.store(null_mut(), Ordering::Relaxed);
            emit(Event::Exit);
            CALLBACK.set(None);
            TASKBAR.set(0);
            DestroyWindow(hwnd);
            outcome
        };
        UnregisterClassW(class.as_ptr(), instance);
        CloseHandle(lock);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waystone_keys_are_scoped_and_stale_or_modified_taps_are_ignored() {
        let mut keys = WaystoneKeys::default();
        let chord = |key: u16| (key as LPARAM) << 16;
        let mut registrations = Vec::new();
        for _ in 0..3 {
            keys.update(
                true,
                |id, key| {
                    registrations.push((id, key));
                    true
                },
                |_| panic!("unexpected release"),
            );
        }
        let first = keys.first;
        assert!(first > FALLBACK_ID);
        assert_eq!(registrations, [(first, VK_F6), (first + 1, VK_F7)]);
        assert_eq!(keys.route(first, chord(VK_F6)), Some(0));
        assert_eq!(keys.route(first + 1, chord(VK_F7)), Some(1));
        assert_eq!(keys.route(first, chord(VK_F7)), None);
        for modifier in [MOD_CONTROL, MOD_ALT, MOD_SHIFT, MOD_WIN] {
            assert_eq!(keys.route(first, chord(VK_F6) | modifier as LPARAM), None);
        }
        let mut released = Vec::new();
        keys.update(false, |_, _| unreachable!(), |id| released.push(id));
        assert_eq!(released, [first, first + 1]);
        assert_eq!(keys.route(first, chord(VK_F6)), None);
        keys.update(true, |_, _| true, |_| unreachable!());
        assert_eq!(keys.route(first, chord(VK_F6)), None);
        assert_eq!(keys.route(keys.first, chord(VK_F6)), Some(0));
    }
    #[test]
    fn waystone_conflict_falls_back_only_for_the_unregistered_key() {
        let mut keys = WaystoneKeys::default();
        keys.update(true, |_, key| key == VK_F7, |_| unreachable!());
        assert_eq!(keys.registered, [false, true]);
        assert_eq!(keys.route(keys.first, (VK_F6 as LPARAM) << 16), None);
        let mut released = Vec::new();
        keys.update(false, |_, _| unreachable!(), |id| released.push(id));
        assert_eq!(released, [keys.first + 1]);
        assert_eq!(keys.registered, [false, false]);
    }
    #[test]
    fn stash_focus_accepts_only_original_game_or_wayglass_panel() {
        let (game, panel, foreign) = (11usize as HWND, 12usize as HWND, 13usize as HWND);
        let allowed = |focus, current, own_panel| {
            stash_identity((game, 17), game, panel, focus, current, own_panel)
        };
        assert!(allowed(game, Some(17), true));
        assert!(allowed(panel, Some(17), true));
        assert!(!allowed(panel, Some(17), false));
        assert!(!allowed(foreign, Some(17), true));
        assert!(!allowed(null_mut(), Some(17), true));
        assert!(!allowed(panel, Some(18), true));
        assert!(!allowed(game, None, true));
        assert!(!stash_identity(
            (foreign, 17),
            game,
            panel,
            game,
            Some(17),
            true
        ));
    }
    #[test]
    fn inactive_host_cannot_claim_a_foreground_game() {
        // A new host thread has not identified a game window yet.
        assert!(ACTIVE.get().is_null());
        assert!(foreground_game().is_none());
        assert!(!game_active());
        assert_eq!(waystone_keys(true), [false, false]);
    }
    #[test]
    fn newer_navigation_cancels_deferred_input_and_pending_reads() {
        let target = Target {
            game: 44,
            cursor: (10, 25),
            sequence: 9,
        };
        for id in [None, Some(3), Some(TREE_ID), Some(GEAR_ID), Some(WELL_ID)] {
            let navigate = || {
                if let Some(id) = id {
                    dispatch(id, |_| panic!("unexpected item request"));
                } else {
                    dismiss_item_result();
                }
            };
            RELEASE.with_borrow_mut(|g| {
                g.begin(Route::LockedPrice, target, 1, Instant::now());
            });
            navigate();
            assert!(!RELEASE.with_borrow(|g| g.pending()));
            for route in [Route::Price, Route::LockedPrice] {
                arm_capture(target, route);
                navigate();
                assert!(!CAPTURE.with_borrow(|c| c.busy()));
                assert!(!CAPTURE.with_borrow_mut(|c| c.ready(44, 10, Instant::now())));
                assert_eq!(finish_capture("Item Class: Test"), None);
                arm_capture(target, route);
                assert!(CAPTURE.with_borrow_mut(|c| c.ready(44, 10, Instant::now())));
                assert_eq!(finish_capture("Item Class: New"), Some(route));
                assert_eq!(finish_capture("Item Class: New"), None);
            }
        }
    }
    #[test]
    fn dismissal_during_a_read_discards_the_result() {
        let target = Target {
            game: 55,
            cursor: (0, 0),
            sequence: 19,
        };
        arm_capture(target, Route::LockedPrice);
        assert!(CAPTURE.with_borrow_mut(|c| c.ready(55, 20, Instant::now())));
        dismiss_item_result();
        assert_eq!(finish_capture("Item Class: Test"), None);
        assert!(!CAPTURE.with_borrow(|c| c.busy()));
    }
    #[test]
    fn retry_only_missing_keys_until_recovered() {
        let mut keys = Bindings::EMPTY;
        let now = Instant::now();
        keys.bind(now, |id, _, _| {
            if id == TREE_ID {
                Err(ERROR_HOTKEY_ALREADY_REGISTERED)
            } else {
                Ok(())
            }
        });
        assert_eq!(keys.retry_at, Some(now + Duration::from_millis(250)));
        assert_eq!(keys.route(TREE_ID), None);
        assert_eq!(keys.route(FALLBACK_ID), None);
        assert_eq!(keys.route(3), Some(3));
        keys.bind(keys.retry_at.unwrap(), |id, _, key| {
            assert_eq!((id, key), (TREE_ID, VK_T));
            Ok(())
        });
        assert_eq!(keys.retry_at, None);
        assert_eq!(keys.missing, 0);
        assert_eq!(keys.route(TREE_ID), Some(TREE_ID));
        assert_eq!(keys.route(FALLBACK_ID), None);
        let saved = BINDINGS.replace(keys);
        assert_eq!(tree_shortcut(), "Ctrl+Alt+T");
        BINDINGS.set(saved);
    }
    #[test]
    fn overlay_focus_keeps_the_last_completed_passive_binding() {
        let saved = BINDINGS.replace(Bindings::EMPTY);
        let previous = CONFLICT.replace((0, false));
        let tree = 1 << (TREE_ID - 1);
        assert_eq!(tree_shortcut(), "Ctrl+Alt+T");
        CONFLICT.set((1, false));
        assert_eq!(item_hint("Press Ctrl+F"), "Press Ctrl+Alt+F");
        for report in [
            "Unavailable: Ctrl+F.",
            "Use Ctrl+Alt+F8 for passives. Unavailable: Ctrl+F.",
        ] {
            assert_eq!(item_hint(report), report);
        }
        CONFLICT.set((3 | (1 << 5), false));
        assert!(!item_hint("Press Ctrl+F").contains("Ctrl"));
        assert!(!item_hint("Press Ctrl+Alt+E").contains("Ctrl"));
        CONFLICT.set((tree, true));
        assert_eq!(tree_shortcut(), "Ctrl+Alt+F8");
        CONFLICT.set((tree, false));
        assert_eq!(tree_shortcut(), "Unavailable");
        let mut rebound = Bindings::EMPTY;
        rebound.bind(Instant::now(), |_, _, _| Ok(()));
        BINDINGS.set(rebound);
        assert_eq!(tree_shortcut(), "Ctrl+Alt+T");
        CONFLICT.set(previous);
        BINDINGS.set(saved);
    }
    #[test]
    fn unavailable_passive_shortcuts_never_suggest_a_failed_binding() {
        let mut keys = Bindings::EMPTY;
        let saved = BINDINGS.replace(keys);
        let mut fallback_attempted = false;
        for _ in 0..BIND_ATTEMPTS {
            keys.bind(Instant::now(), |id, _, _| match id {
                TREE_ID => Err(ERROR_HOTKEY_ALREADY_REGISTERED),
                FALLBACK_ID => {
                    fallback_attempted = true;
                    Err(ERROR_HOTKEY_ALREADY_REGISTERED)
                }
                _ => Ok(()),
            });
            BINDINGS.set(keys);
            assert_eq!(tree_shortcut(), "Unavailable");
        }
        BINDINGS.set(saved);
        assert!(fallback_attempted && keys.retry_at.is_none());
        assert_eq!(
            keys.warning(),
            "Unavailable: Ctrl+Alt+T (passive shortcut)."
        );
    }
    #[test]
    fn persistent_tree_conflict_gets_fallback_only_after_two_retries() {
        let mut keys = Bindings::EMPTY;
        let mut calls = Vec::new();
        let mut now = Instant::now();
        loop {
            keys.bind(now, |id, mods, key| {
                calls.push(id);
                if id == FALLBACK_ID {
                    assert_eq!((mods, key), (MOD_CONTROL | MOD_ALT, VK_F8));
                }
                if id == TREE_ID {
                    Err(ERROR_HOTKEY_ALREADY_REGISTERED)
                } else {
                    Ok(())
                }
            });
            let Some(retry) = keys.retry_at else { break };
            assert!(!keys.fallback && keys.attempts < 3);
            now = retry;
        }
        assert_eq!(
            calls,
            [1, 2, 3, 4, 5, 6, STASH_ID, TREE_ID, TREE_ID, FALLBACK_ID]
        );
        assert_eq!(keys.route(TREE_ID), None);
        assert_eq!(keys.route(FALLBACK_ID), Some(TREE_ID));
        assert!(keys.warning().contains("Ctrl+Alt+F8"));
        BINDINGS.set(keys);
        assert_eq!(tree_shortcut(), "Ctrl+Alt+F8");
        BINDINGS.set(Bindings::EMPTY);
        assert_eq!(tree_shortcut(), "Ctrl+Alt+T");
        assert_eq!(BINDINGS.get().route(FALLBACK_ID), None);
    }
    #[test]
    fn failed_or_unrelated_registrations_never_advertise_an_unbound_key() {
        for error in [ERROR_HOTKEY_ALREADY_REGISTERED, ERROR_ACCESS_DENIED] {
            let mut keys = Bindings::EMPTY;
            for _ in 0..3 {
                keys.bind(Instant::now(), |id, _, _| {
                    if id == FALLBACK_ID {
                        assert_eq!(error, ERROR_HOTKEY_ALREADY_REGISTERED);
                    }
                    Err(error)
                });
            }
            assert!(keys.retry_at.is_none());
            assert!(!keys.warning().contains("Ctrl+Alt+F8"));
            assert!(keys.warning().len() <= 57);
            for id in 0..=FALLBACK_ID + 1 {
                assert_eq!(keys.route(id), None);
            }
        }
    }
    #[test]
    fn local_defaults() {
        let s = settings();
        assert_eq!(s.league, "Standard");
        assert_eq!(s.listing, "securable");
        assert!(s.currency.is_empty() && s.collapse);
    }
    #[test]
    fn executable_and_window_gate() {
        assert!(is_game_exe(r"D:\game\PathOfExileSteam.exe", || {
            "Path of Exile 2".into()
        }));
        assert!(!is_game_exe("PathOfExile.exe", || "Path of Exile".into()));
    }
    #[test]
    fn only_ambiguous_clients_need_a_window_title() {
        let no_title = || -> String { panic!("unexpected window title lookup") };
        assert!(is_game_exe("PathOfExile2_x64.exe", no_title));
        assert!(!is_game_exe("PathOfExile2Launcher.exe", no_title));
        assert!(!is_game_exe("Notepad.exe", no_title));
    }
    #[test]
    fn invalid_regex_rejected_before_clipboard_access() {
        for s in ["", "ab\0e", &"x".repeat(251)] {
            assert!(copy_regex(s).unwrap_err().contains("250"));
        }
    }

    #[test]
    fn shortcuts_do_not_conflict_or_reserve_ctrl_c() {
        let mut seen = std::collections::HashSet::new();
        for (mods, key, _) in SHORTCUTS {
            assert!(!matches!(key, VK_A | VK_S | VK_D | VK_W | VK_C));
            assert!(seen.insert((mods, key)));
        }
        assert_eq!(SHORTCUTS[0], (MOD_CONTROL, VK_F, "Ctrl+F"));
        assert_eq!(SHORTCUTS[1], (MOD_CONTROL | MOD_ALT, VK_F, "Ctrl+Alt+F"));
        assert!(!seen.contains(&(MOD_CONTROL, VK_E)));
        assert_eq!(
            SHORTCUTS[TREE_ID - 1],
            (MOD_CONTROL | MOD_ALT, VK_T, "Ctrl+Alt+T")
        );
        assert_eq!(
            SHORTCUTS[GEAR_ID - 1],
            (MOD_CONTROL | MOD_ALT, VK_G, "Ctrl+Alt+G")
        );
        assert_eq!(
            SHORTCUTS[WELL_ID - 1],
            (MOD_CONTROL | MOD_ALT, VK_E, "Ctrl+Alt+E")
        );
        assert_eq!(
            SHORTCUTS[STASH_ID - 1],
            (MOD_CONTROL | MOD_ALT, VK_V, "Ctrl+Alt+V")
        );
        assert!(!seen.contains(&(MOD_CONTROL | MOD_ALT, VK_H)));
        assert!(seen.contains(&(MOD_CONTROL | MOD_ALT, VK_T)));
        assert!(seen.contains(&(MOD_CONTROL | MOD_ALT, VK_G)));
        assert!(seen.contains(&(MOD_CONTROL | MOD_ALT, VK_E)));
    }
}

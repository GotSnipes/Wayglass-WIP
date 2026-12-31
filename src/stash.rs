//! One selected, visible fixed-slot page. Screen pixels and counts are session only.
use super::*;
use chrono::Utc;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
};
#[path = "stash_area.rs"]
mod area;
#[path = "stash_clip.rs"]
mod clip;
#[path = "stash_panel.rs"]
mod panel;
const TABS: &[&str] = &[
    "Abyss",
    "Catalysts",
    "Expedition",
    "Runes",
    "Kalguuran",
    "Soul Cores",
    "Idols",
    "Ancient",
    "Currency",
    "Delirium",
    "Essences",
    "Ritual",
];
const POSITIONS: &str = include_str!("../data/trade/stash.tsv");
const ROWS: usize = 6;
const SIDE: i32 = 76;
static BUSY: AtomicBool = AtomicBool::new(false);
struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Cmd {
    Choose(usize),
    Tabs,
    Scan,
    Paste,
    Setup,
    Back,
    PickArea,
    SaveArea,
    Assign,
    Done,
    Reset,
    All,
    Reprice,
}
type Grid = (i32, i32, i32);
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Layout {
    tab: String,
    revision: u8,
    // Exact client dimensions. Never guess that custom positions scale after a UI change.
    area: Option<(i32, i32, Grid)>,
    edits: Vec<(i32, i32, String)>,
}
#[derive(Clone, Debug, PartialEq)]
struct Slot {
    x: i32,
    y: i32,
    name: String,
    count: Option<u32>,
    edited: bool,
    suspect: bool,
}
fn template(tab: &str) -> Vec<Slot> {
    POSITIONS
        .lines()
        .filter_map(|line| {
            let mut f = line.split('\t');
            if f.next()? != tab {
                return None;
            }
            Some(Slot {
                x: f.next()?.parse().ok()?,
                y: f.next()?.parse().ok()?,
                name: f.next()?.into(),
                count: None,
                edited: false,
                suspect: false,
            })
        })
        .collect()
}
fn shifted(tab: &str) -> bool {
    matches!(
        tab,
        "Soul Cores" | "Idols" | "Expedition" | "Kalguuran" | "Runes" | "Catalysts"
    )
}
fn apply(slots: &mut Vec<Slot>, x: i32, y: i32, name: &str) -> Option<usize> {
    if !(28..=822).contains(&x) || !(28..=822).contains(&y) || !exchange::supports(name) {
        return None;
    }
    let near = slots
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let d = (s.x - x).pow(2) + (s.y - y).pow(2);
            (d <= 46 * 46).then_some((d, i))
        })
        .min();
    if let Some((_, i)) = near {
        slots[i].name = name.into();
        return Some(i);
    }
    if slots.len() >= 128 {
        return None;
    }
    slots.push(Slot {
        x,
        y,
        name: name.into(),
        count: None,
        edited: false,
        suspect: false,
    });
    Some(slots.len() - 1)
}
fn valid_grid((x, y, d): Grid, w: i32, h: i32) -> bool {
    (450..=4320).contains(&h)
        && (450..=10240).contains(&w)
        && (h * 3 / 10..=h).contains(&d)
        && (0..=w - d).contains(&x)
        && (0..=h - d).contains(&y)
}
fn positions(slots: &[Slot], (x, y, d): Grid) -> Vec<(i32, i32, i32)> {
    slots
        .iter()
        .map(|s| {
            (
                x + (s.x * d + 425) / 850,
                y + (s.y * d + 425) / 850,
                ((SIDE * d + 425) / 850).clamp(20, 256),
            )
        })
        .collect()
}
fn hour() -> i64 {
    Utc::now().timestamp().div_euclid(3600)
}
struct Frame {
    bytes: Vec<u8>,
    w: usize,
    h: usize,
}
struct Scanned {
    grid: Grid,
    counts: Vec<Option<u32>>,
    suspect: Vec<bool>,
}
fn read(frame: Frame, slots: &[Slot], area: Option<Grid>, compact: bool) -> Response<Scanned> {
    let grid = area
        .or_else(|| {
            let centers: Vec<_> = slots.iter().map(|s| (s.x, s.y)).collect();
            if compact {
                stash_locate::find_with_radius(&frame.bytes, frame.w, frame.h, &centers, 34)
            } else {
                stash_locate::find(&frame.bytes, frame.w, frame.h, &centers)
            }
        })
        .filter(|&g| valid_grid(g, frame.w as i32, frame.h as i32))
        .ok_or("Page not found. Check the tab or choose Fix layout.")?;
    let coords = positions(slots, grid);
    let counts = stash_digits::read(&frame.bytes, frame.w, frame.h, &coords)?;
    let suspect = counts
        .iter()
        .zip(coords)
        .map(|(n, p)| n.is_none() && stash_presence::possible(&frame.bytes, frame.w, frame.h, p))
        .collect();
    Ok(Scanned {
        grid,
        counts,
        suspect,
    })
}
#[derive(Default)]
pub(super) struct Panel {
    tab: Option<usize>,
    slots: Vec<Slot>,
    report: Option<stash_market::Report>,
    grid: Option<(i32, i32, Grid)>,
    setup: bool,
    learn: bool,
    picker: Option<area::Picker>,
    picker_size: (i32, i32),
    pending_size: Option<(i32, i32)>,
    manual: bool,
    stale: bool,
    all: bool,
    confirm: bool,
    capture: Option<Instant>,
    attempts: u8,
    scan: Option<Receiver<Response<Scanned>>>,
    pricing: Option<Receiver<Response<stash_market::Report>>>,
    since: Option<Instant>,
    stamp: i64,
    info: String,
    league: String,
}
impl Panel {
    pub(super) fn cancel(&mut self) {
        self.learn = false;
        self.picker = None;
        self.setup = false;
        self.confirm = false;
        if self.capture.take().is_some() || self.scan.take().is_some() {
            self.fail("Scan cancelled. Select Rescan to try again.".into());
        }
        self.pending_size = None;
    }
    fn fail(&mut self, why: String) {
        self.stale = self.slots.iter().any(|s| s.count.is_some() || s.suspect);
        self.info = why;
    }
    pub(super) fn in_setup(&self) -> bool {
        self.setup || self.picker.is_some() || self.learn
    }
    pub(super) fn press(&mut self, p: (i32, i32)) -> bool {
        self.picker.as_mut().is_some_and(|a| a.press(p))
    }
    pub(super) fn motion(&mut self, p: (i32, i32)) -> bool {
        self.picker.as_mut().is_some_and(|a| a.motion(p))
    }
    pub(super) fn release(&mut self, p: (i32, i32)) -> bool {
        self.picker.as_mut().is_some_and(|a| a.release(p))
    }
    pub(super) fn release_capture(&mut self) {
        if let Some(a) = self.picker.as_mut().filter(|a| a.dragging()) {
            a.cancel_drag();
        }
    }
    pub(super) fn selected(&self) -> Option<usize> {
        self.tab
    }
    fn title(&self) -> &'static str {
        self.tab.and_then(|i| TABS.get(i)).copied().unwrap_or("")
    }
    fn busy(&self) -> bool {
        self.capture.is_some() || self.scan.is_some() || self.pricing.is_some()
    }
    fn ordered(&self) -> Vec<usize> {
        let mut list: Vec<_> = (0..self.slots.len())
            .filter(|&i| self.all || self.slots[i].count.is_some() || self.slots[i].suspect)
            .collect();
        if !self.all {
            list.sort_by(|&a, &b| {
                self.ex(b)
                    .unwrap_or(-1.)
                    .total_cmp(&self.ex(a).unwrap_or(-1.))
            });
        }
        list
    }
    fn ex(&self, i: usize) -> Option<f64> {
        self.report.as_ref()?.values.get(i).copied().flatten()
    }
    pub(super) fn limit(&self) -> usize {
        self.ordered().len().saturating_sub(ROWS)
    }
    pub(super) fn count_field(&self, i: usize) -> String {
        self.slots
            .get(i)
            .and_then(|s| s.count)
            .map(|n| n.to_string())
            .unwrap_or_default()
    }
    pub(super) fn help(&self) -> &'static str {
        if self.tab.is_none() {
            "Only the selected visible page is read   ·   No account required"
        } else if self.picker.is_some() {
            "Select the item grid in this preview, excluding the tab bar"
        } else if self.learn {
            "Ctrl+F saves one fixed slot   ·   Done returns to your totals"
        } else if self.setup {
            "Optional settings for this page only"
        } else if self.stale
            || !self.info.is_empty() && self.slots.iter().all(|s| s.count.is_none())
        {
            "Win+Shift+S to copy the stash   ·   Then select Paste image"
        } else if self.manual {
            "Saved scan area   ·   Check the item names and counts"
        } else {
            "Click a count to correct it   ·   Enter 0 to exclude a slot"
        }
    }
    fn populate(&mut self, idx: usize, profile: &Profile) {
        *self = Self {
            tab: Some(idx),
            league: profile.league.clone(),
            ..Default::default()
        };
        let tab = self.title();
        self.slots = template(tab);
        if let Some(layout) = profile.stash_layouts.iter().find(|l| l.tab == tab) {
            self.manual = layout.area.is_some();
            self.grid = layout.area.filter(|&(w, h, g)| valid_grid(g, w, h));
            // Earlier pages used different slot coordinates.
            if shifted(tab) && layout.revision == 0 {
                return;
            }
            for (x, y, n) in layout.edits.iter().take(128) {
                apply(&mut self.slots, *x, *y, n);
            }
        }
    }
    fn request(&mut self, test: bool) {
        self.report = None;
        self.pricing = None;
        let items: Vec<_> = self
            .slots
            .iter()
            .map(|s| match s.count {
                Some(n) if n > 0 => (s.name.clone(), n),
                _ => (String::new(), 0),
            })
            .collect();
        if !items.iter().any(|(_, q)| *q > 0) {
            self.info = if !self.slots.iter().any(|s| s.suspect) {
                "No readable stacks. Use All slots to enter counts."
            } else {
                "Check unreadable stacks. Enter counts below."
            }
            .into();
            return;
        }
        if test {
            return;
        }
        self.stamp = hour();
        self.since = Some(Instant::now());
        let league = self.league.clone();
        let (tx, rx) = mpsc::channel();
        if std::thread::Builder::new()
            .name("Stash rates".into())
            .spawn(move || {
                let _ = tx.send(stash_market::price(&league, &items));
            })
            .is_ok()
        {
            self.pricing = Some(rx);
            self.info.clear()
        } else {
            self.info = "Hourly rates unavailable. Try Rates again.".into()
        }
    }
}
impl Profile {
    fn stash_layout(&mut self, tab: &str) -> &mut Layout {
        if let Some(i) = self.stash_layouts.iter().position(|l| l.tab == tab) {
            let l = &mut self.stash_layouts[i];
            if shifted(tab) && l.revision == 0 {
                l.edits.clear();
                l.revision = 1;
            }
            return l;
        }
        self.stash_layouts.push(Layout {
            tab: tab.into(),
            revision: 1,
            ..Default::default()
        });
        self.stash_layouts.last_mut().unwrap()
    }
}
fn pointer() -> Option<(i32, i32, i32, i32)> {
    let (x, y, w, h) = marks::game_rect(host::foreground_game()?)?;
    let (a, b) = host::copy_point()?;
    let (a, b) = (a - x, b - y);
    ((0..w).contains(&a) && (0..h).contains(&b)).then_some((a, b, w, h))
}
impl App {
    fn stash_attach(&mut self) {
        if !self.attached && !self.test {
            if let Some(game) = host::stash_target(self.hwnd) {
                self.origin = game;
                self.attached = true;
                self.locked = true;
                self.dock_stash();
            }
        }
    }
    pub(super) fn stash_key(&mut self) {
        if !self.visible || self.page != Page::Stash {
            self.show(Page::Stash, true, true);
            return;
        }
        if let Some(game) = host::foreground_game() {
            if !self.attached || self.origin != game {
                self.origin = game;
                self.attached = true;
                self.locked = true;
                self.dock_stash();
            }
        }
        if self.stash.tab.is_some() && !self.stash.in_setup() {
            self.act(Act::Stash(Cmd::Scan));
        }
        self.draw();
    }
    pub(super) fn stash_back(&mut self) -> bool {
        if self.page != Page::Stash || self.stash.tab.is_none() {
            return false;
        }
        self.note.clear();
        self.stash.confirm = false;
        if self.stash.picker.take().is_some() {
            return true;
        }
        if self.stash.learn {
            self.stash.learn = false;
            if self.stash.report.is_none() {
                self.stash.request(self.test);
            }
        } else if self.stash.setup && !self.stash.slots.is_empty() {
            self.stash.setup = false;
        } else {
            self.stash = Panel::default();
            self.scroll = 0;
        }
        true
    }
    pub(super) fn stash_learning(&self) -> bool {
        self.page == Page::Stash && self.visible && self.stash.learn && !self.paused
    }
    pub(super) fn stash_learn(&mut self, s: &str) {
        let result = self.stash_add(s, pointer());
        self.note = result.unwrap_or_else(|e| e.into());
        self.draw();
    }
    fn stash_add(
        &mut self,
        s: &str,
        point: Option<(i32, i32, i32, i32)>,
    ) -> Result<String, &'static str> {
        let Some((x, y, w, h)) = point else {
            return Err("Point to the centre of a stack in game.");
        };
        let Some((sw, sh, (a, b, d))) = self.stash.grid else {
            return Err("Choose Set scan area first.");
        };
        if (sw, sh) != (w, h) || !valid_grid((a, b, d), w, h) {
            return Err("Window resized. Choose Set scan area again.");
        }
        let name = trade::parse(s)
            .ok()
            .map(|i| i.base)
            .filter(|n| exchange::supports(n))
            .ok_or("Use a fixed slot for an exchange item.")?;
        let (u, v) = (((x - a) * 850 + d / 2) / d, ((y - b) * 850 + d / 2) / d);
        let index = apply(&mut self.stash.slots, u, v, &name)
            .ok_or("Point inside the stash square, on the stack.")?;
        let slot = &mut self.stash.slots[index];
        let (u, v) = (slot.x, slot.y);
        let n = value::quantity(s);
        slot.count = (n > 0).then_some(n);
        slot.edited = true;
        slot.suspect = false;
        self.stash.report = None;
        self.stash.pricing = None;
        let layout = self.profile.stash_layout(self.stash.title());
        layout.edits.retain(|&(x, y, _)| x != u || y != v);
        layout.edits.push((u, v, name.clone()));
        self.persist();
        if !self.note.is_empty() && self.note.contains("profile") {
            return Err("Slot assigned for this session. Profile not saved.");
        }
        Ok(format!("Saved slot   ·   {name}"))
    }
    pub(super) fn stash_correct(&mut self, i: usize, text: &str) -> bool {
        let value = text
            .parse::<u32>()
            .ok()
            .filter(|n| *n <= 1_000_000 && text.bytes().all(|v| v.is_ascii_digit()));
        let (Some(n), Some(slot)) = (value, self.stash.slots.get_mut(i)) else {
            self.note = "Enter a whole count from 0 to 1,000,000.".into();
            return false;
        };
        slot.count = (n != 0).then_some(n);
        slot.edited = true;
        slot.suspect = false;
        self.stash.request(self.test);
        self.scroll = self.scroll.min(self.stash.limit());
        true
    }
    pub(super) fn stash_command(&mut self, cmd: Cmd) {
        if self.page != Page::Stash {
            return;
        }
        if cmd != Cmd::Reset {
            self.stash.confirm = false;
        }
        match cmd {
            Cmd::Choose(i) if i < TABS.len() => {
                self.stash.populate(i, &self.profile);
                self.scroll = 0;
                self.stash_command(Cmd::Scan)
            }
            Cmd::Choose(_) => {}
            Cmd::Tabs => {
                self.stash = Panel::default();
                self.scroll = 0;
            }
            Cmd::All => {
                self.stash.all = !self.stash.all;
                self.scroll = 0;
            }
            Cmd::Back => {
                self.stash_back();
            }
            Cmd::Setup => {
                self.stash.cancel();
                self.stash.setup = true;
            }
            Cmd::PickArea => {
                self.stash_attach();
                if let Err(e) = self.capture_stash(true) {
                    self.note = e;
                }
            }
            Cmd::SaveArea => {
                let Some(g) = self.stash.picker.as_ref().and_then(|p| p.selection()) else {
                    self.note = "Draw a box around the item grid first.".into();
                    return;
                };
                let (w, h) = self.stash.picker_size;
                if !valid_grid(g, w, h)
                    || (!self.test
                        && marks::game_rect(self.origin).map(|r| (r.2, r.3)) != Some((w, h)))
                {
                    self.note = "Window resized. Go back and reopen Set scan area.".into();
                    return;
                }
                self.stash.picker = None;
                self.stash.grid = Some((w, h, g));
                self.stash.manual = true;
                self.profile.stash_layout(self.stash.title()).area = self.stash.grid;
                self.persist();
                self.stash_command(Cmd::Scan);
            }
            Cmd::Assign => {
                if self.stash.grid.is_none() {
                    self.note = "Select the scan area before assigning items.".into();
                } else {
                    self.stash.learn = true;
                    self.restore_game_focus();
                }
            }
            Cmd::Done => {
                self.stash.cancel();
                self.stash.request(self.test);
            }
            Cmd::Reset if !self.stash.confirm => {
                self.stash.confirm = true;
                self.note = "Confirm to remove saved positions for this page only.".into();
            }
            Cmd::Reset => {
                if let Some(idx) = self.stash.tab {
                    self.profile.stash_layouts.retain(|l| l.tab != TABS[idx]);
                    self.stash.populate(idx, &self.profile);
                    self.scroll = 0;
                    self.persist();
                    if !self.stash.slots.is_empty() {
                        self.stash_command(Cmd::Scan)
                    }
                }
            }
            Cmd::Reprice => {
                if self.stash.scan.is_none()
                    && self.stash.capture.is_none()
                    && self.stash.pricing.is_none()
                {
                    if !self.test {
                        exchange::retry();
                    }
                    self.stash.request(self.test);
                }
            }
            Cmd::Paste => {
                if self.test || self.stash.scan.is_some() || self.stash.capture.is_some() {
                    return;
                }
                let result = clip::image(self.hwnd).and_then(|frame| {
                    if BUSY.swap(true, Ordering::AcqRel) {
                        return Err("Wait for the previous scan to finish.".into());
                    }
                    self.stash.cancel();
                    self.stash.info.clear();
                    self.stash.pricing = None;
                    self.start_reader(frame, None, None, Permit)
                });
                if let Err(why) = result {
                    self.stash.fail(why)
                }
            }
            Cmd::Scan => {
                if self.stash.scan.is_some() || self.stash.capture.is_some() {
                    return;
                }
                self.stash.cancel();
                self.stash.info.clear();
                self.stash.pricing = None;
                if self.stash.slots.is_empty() {
                    self.stash.setup = true;
                    return;
                }
                self.stash_attach();
                if self.test || !self.attached {
                    self.stash
                        .fail("Press Ctrl+Alt+V in PoE2 to connect this page.".into());
                    return;
                }
                self.stash.attempts = 0;
                self.stash.capture = Some(Instant::now());
            }
        }
    }
    fn capture_stash(&mut self, preview: bool) -> Response<()> {
        if !self.test {
            if let Some(active) = host::stash_target(self.hwnd) {
                self.origin = active;
            }
        }
        let game = self.origin;
        if self.test || !self.attached || game.is_null() {
            return Err("Press Ctrl+Alt+V in PoE2 to connect this page.".into());
        }
        if BUSY.swap(true, Ordering::AcqRel) {
            return Err("Finishing the last scan. Try again shortly.".into());
        }
        let permit = Permit;
        let saved = self
            .profile
            .stash_layouts
            .iter()
            .find(|l| l.tab == self.stash.title())
            .and_then(|l| l.area);
        let mut overlay = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut overlay);
        }
        let (frame, w, h, overlap, blocked) =
            treeview::with_stash_client(game, self.hwnd, |pixels, left, top, w, h, blocked| {
                // Keep only the left stash region and never read numbers through this overlay.
                let width = treeview::stash_width(w, h);
                let width = if preview
                    && overlay.left > left
                    && overlay.left < left + width
                    && overlay.bottom > top
                    && overlay.top < top + h
                {
                    (overlay.left - left).max(1)
                } else {
                    width
                };
                let mut bytes = Vec::with_capacity((width * h * 4) as usize);
                for line in pixels.chunks_exact(w as usize * 4) {
                    bytes.extend_from_slice(&line[..width as usize * 4]);
                }
                Some((
                    Frame {
                        bytes,
                        w: width as usize,
                        h: h as usize,
                    },
                    w,
                    h,
                    (
                        overlay.left - left,
                        overlay.top - top,
                        overlay.right - left,
                        overlay.bottom - top,
                    ),
                    blocked.to_vec(),
                ))
            })?;
        let area = saved.and_then(|(sw, sh, g)| {
            ((sw, sh) == (w, h) && valid_grid(g, frame.w as i32, h)).then_some(g)
        });
        if preview {
            if frame.w < 640 || frame.w * 10 < frame.h * 4 {
                return Err("Move Wayglass to the right of the stash first.".into());
            }
            let current = self.stash.grid.and_then(|(sw, sh, g)| {
                ((sw, sh) == (w, h) && valid_grid(g, frame.w as i32, h)).then_some(g)
            });
            self.stash.picker_size = (w, h);
            self.stash.picker = Some(area::Picker::new(frame, current));
            return Ok(());
        }
        self.stash.manual = area.is_some();
        self.start_reader(frame, area, Some(((w, h), overlap, blocked)), permit)
    }
    fn start_reader(
        &mut self,
        frame: Frame,
        area: Option<Grid>,
        screen: Option<((i32, i32), (i32, i32, i32, i32), Vec<[i32; 4]>)>,
        permit: Permit,
    ) -> Response<()> {
        let size = screen.as_ref().map(|s| s.0);
        let compact = self.stash.title() == "Essences";
        let slots = self.stash.slots.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("Stash reader".into())
            .spawn(move || {
                let result = read(frame, &slots, area, compact).and_then(|r| {
                    let Some((_, overlap, blocked)) = screen else {
                        return Ok(r);
                    };
                    let (x, y, d) = r.grid;
                    if overlap.0 < x + d && overlap.1 < y + d && overlap.2 > x && overlap.3 > y {
                        return Err("Move Wayglass clear of the stash and scan again.".into());
                    }
                    if blocked.iter().any(|&[l, t, bottom_x, bottom_y]| {
                        l < x + d && t < y + d && bottom_x > x && bottom_y > y
                    }) {
                        return Err("Part of the grid is covered. Try Paste image.".into());
                    }
                    Ok(r)
                });
                drop(permit);
                let _ = tx.send(result);
            })
            .map_err(|_| "Could not start the local reader.")?;
        self.stash.scan = Some(rx);
        self.stash.since = Some(Instant::now());
        self.stash.pending_size = size;
        Ok(())
    }
    pub(super) fn stash_tick(&mut self) {
        if self.stash.tab.is_none() {
            return;
        }
        if self.stash.league != self.profile.league {
            self.stash = Panel::default();
            self.draw();
            return;
        }
        if self.stash.capture.is_none()
            && self.stash.scan.is_none()
            && (self.stash.pricing.is_some() || self.stash.report.is_some())
        {
            if self.stash.stamp != hour() {
                self.stash.pricing = None;
                self.stash.report = None;
                self.stash.info = "Hourly rates expired. Select Rates to refresh.".into();
                self.draw();
                return;
            }
        }
        if let Some(t) = self.stash.capture {
            if t.elapsed() < Duration::from_millis(110) {
                return;
            }
            if unsafe { GetForegroundWindow() }.is_null()
                && t.elapsed() < Duration::from_millis(700)
            {
                return;
            }
            self.stash.capture = None;
            if let Err(e) = self.capture_stash(false) {
                if self.stash.attempts < 2 {
                    self.stash.attempts += 1;
                    self.stash.capture = Some(Instant::now());
                    return;
                }
                self.stash.fail(e);
            }
            self.draw();
            return;
        }
        let timed_out = self
            .stash
            .since
            .is_some_and(|t| t.elapsed() > Duration::from_secs(24));
        if let Some(rx) = &self.stash.scan {
            let next = match rx.try_recv() {
                Err(TryRecvError::Empty) if timed_out => {
                    Err("Scan timed out. Check the tab and retry.".into())
                }
                Err(TryRecvError::Empty) => return,
                Ok(v) => v,
                Err(_) => Err("Screen reader interrupted.".into()),
            };
            self.stash.scan = None;
            match next {
                Ok(r) => {
                    self.scroll = 0;
                    self.stash.all = false;
                    self.stash.stale = false;
                    if let Some((w, h)) = self.stash.pending_size.take() {
                        self.stash.grid = Some((w, h, r.grid))
                    } else {
                        self.stash.grid = None;
                        self.stash.manual = false;
                    }
                    for ((s, n), suspect) in
                        self.stash.slots.iter_mut().zip(r.counts).zip(r.suspect)
                    {
                        s.suspect = suspect;
                        s.count = n;
                        s.edited = false;
                    }
                    self.stash.request(self.test);
                    if (SIDE * r.grid.2 + 425) / 850 < 46 {
                        self.stash.info = "Small text. Enlarge the stash or type counts.".into();
                    }
                }
                Err(e) => {
                    self.stash.pending_size = None;
                    self.stash.fail(e);
                }
            }
            self.draw();
            return;
        }
        if self.editor.is_some() {
            return;
        }
        if let Some(rx) = &self.stash.pricing {
            let next = match rx.try_recv() {
                Err(TryRecvError::Empty) if timed_out => {
                    Err("Rate request timed out. Try Rates again.".into())
                }
                Err(TryRecvError::Empty) => return,
                Ok(v) => v,
                Err(_) => Err("Rate request interrupted.".into()),
            };
            self.stash.pricing = None;
            match next {
                Ok(r) => self.stash.report = Some(r),
                Err(e) => self.stash.info = e,
            }
            self.draw()
        }
    }
}

#[cfg(test)]
#[path = "stash_tests.rs"]
mod tests;

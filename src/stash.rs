//! One selected, visible fixed-slot page. Screen pixels and counts are session only.
use super::*;
use chrono::Utc;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
};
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
    "Custom 1",
    "Custom 2",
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
    Align,
    Learn,
    Reset,
    All,
    Reprice,
}
type Grid = (i32, i32, i32);
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Layout {
    tab: String,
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
        && (640..=10240).contains(&w)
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
fn read(frame: Frame, slots: &[Slot], area: Option<Grid>) -> Response<Scanned> {
    let grid = area
        .or_else(|| {
            stash_locate::find(
                &frame.bytes,
                frame.w,
                frame.h,
                &slots.iter().map(|s| (s.x, s.y)).collect::<Vec<_>>(),
            )
        })
        .filter(|&g| valid_grid(g, frame.w as i32, frame.h as i32))
        .ok_or("Layout not recognised. Check the page or use Align.")?;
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
    learn: bool,
    align: bool,
    learn_after_align: bool,
    manual: bool,
    corner: Option<(i32, i32, i32, i32)>,
    all: bool,
    confirm: bool,
    capture: Option<Instant>,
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
        self.align = false;
        self.learn_after_align = false;
        self.corner = None;
        self.confirm = false;
        self.capture = None;
        self.scan = None;
        self.pricing = None;
        self.since = None;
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
        } else if self.learn {
            "Ctrl+F over the centre of each stack   ·   Done to finish"
        } else if self.align {
            "Use the square inside the stash, excluding the tab strip"
        } else if self.manual {
            "Manual alignment   ·   Verify the page and counts before use"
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
            .map(|s| (s.name.clone(), s.count.unwrap_or_default()))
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
            return &mut self.stash_layouts[i];
        }
        self.stash_layouts.push(Layout {
            tab: tab.into(),
            ..Default::default()
        });
        self.stash_layouts.last_mut().unwrap()
    }
}
fn pointer(copy: bool) -> Option<(i32, i32, i32, i32)> {
    let game = host::foreground_game()?;
    let (x, y, w, h) = marks::game_rect(game)?;
    let mut p = POINT::default();
    if copy {
        let point = host::copy_point()?;
        p.x = point.0;
        p.y = point.1;
    } else if unsafe { GetCursorPos(&mut p) } == 0 {
        return None;
    }
    let (a, b) = (p.x - x, p.y - y);
    ((0..w).contains(&a) && (0..h).contains(&b)).then_some((a, b, w, h))
}
impl App {
    pub(super) fn stash_key(&mut self) {
        if !self.visible || self.page != Page::Stash {
            self.stash = Panel::default();
            self.show(Page::Stash, true, true);
            return;
        }
        if self.stash.align {
            self.stash_corner();
        } else if self.stash.tab.is_some() {
            self.act(Act::Stash(Cmd::Scan));
        }
        self.draw();
    }
    fn stash_corner(&mut self) {
        let Some((x, y, w, h)) = pointer(false) else {
            self.note = "Keep the pointer inside the game.".into();
            return;
        };
        self.note.clear();
        let Some((a, b, sw, sh)) = self.stash.corner else {
            self.stash.corner = Some((x, y, w, h));
            return;
        };
        let d = ((x - a) + (y - b)) / 2;
        let grid = (a, b, d);
        if (sw, sh) != (w, h) || !valid_grid(grid, w, h) || ((x - a) - (y - b)).abs() > d / 18 {
            self.stash.corner = None;
            self.note = "Choose opposite corners of the inner square. Try again.".into();
            return;
        }
        self.stash.grid = Some((w, h, grid));
        self.stash.align = false;
        self.stash.corner = None;
        self.profile.stash_layout(self.stash.title()).area = self.stash.grid;
        self.persist();
        self.stash.manual = true;
        if std::mem::take(&mut self.stash.learn_after_align) || self.stash.slots.is_empty() {
            self.stash.learn = true;
        } else {
            self.stash_command(Cmd::Scan);
        }
    }
    pub(super) fn stash_learning(&self) -> bool {
        self.page == Page::Stash && self.visible && self.stash.learn && !self.paused
    }
    pub(super) fn stash_learn(&mut self, s: &str) {
        let result = self.stash_add(s, pointer(true));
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
            return Err("Use Align before learning slots.");
        };
        if (sw, sh) != (w, h) || !valid_grid((a, b, d), w, h) {
            return Err("Window size changed. Use Align again.");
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
            return Err("Slot learned for this session. Profile not saved.");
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
                if !self.stash.slots.is_empty() {
                    self.stash_command(Cmd::Scan)
                } else {
                    self.stash_command(Cmd::Learn)
                }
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
            Cmd::Align => {
                let start = !self.stash.align;
                self.stash.cancel();
                self.stash.align = start;
                self.restore_game_focus();
            }
            Cmd::Learn => {
                let start = !self.stash.learn;
                self.stash.cancel();
                if start {
                    if self.stash.grid.is_none_or(|(w, h, g)| !valid_grid(g, w, h)) {
                        self.stash.align = true;
                        self.stash.learn_after_align = true;
                    } else {
                        self.stash.learn = true;
                    }
                } else {
                    self.stash.request(self.test);
                }
                self.restore_game_focus();
            }
            Cmd::Reset if !self.stash.confirm => {
                self.stash.confirm = true;
                self.note = "Press Reset again to forget this page’s alignment and slots.".into();
            }
            Cmd::Reset => {
                if let Some(idx) = self.stash.tab {
                    self.profile.stash_layouts.retain(|l| l.tab != TABS[idx]);
                    self.stash.populate(idx, &self.profile);
                    self.scroll = 0;
                    self.persist();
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
            Cmd::Scan => {
                if self.stash.scan.is_some() || self.stash.capture.is_some() {
                    return;
                }
                self.stash.cancel();
                self.scroll = 0;
                self.stash.info.clear();
                self.stash.report = None;
                self.stash.all = false;
                for slot in &mut self.stash.slots {
                    slot.count = None;
                    slot.edited = false;
                    slot.suspect = false;
                }
                if self.stash.slots.is_empty() {
                    self.stash_command(Cmd::Learn);
                    return;
                }
                if self.test || !self.attached {
                    self.stash.info = "Open the stash in PoE2 and press Ctrl+Alt+V.".into();
                    return;
                }
                self.restore_game_focus();
                self.stash.capture = Some(Instant::now());
            }
        }
    }
    fn capture_stash(&mut self) -> Response<()> {
        let Some(game) = host::foreground_game().filter(|&g| g == self.origin) else {
            return Err("Return to the game and scan again.".into());
        };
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
        let (frame, w, h, overlap) = treeview::with_client(|pixels, left, top, w, h| {
            // Keep only the left stash region and never read numbers through this overlay.
            let width = w.min(
                (h * 3 / 2 + (w - h * 16 / 9).max(0) / 2)
                    .max(saved.map_or(0, |(_, _, (x, _, d))| x.saturating_add(d))),
            );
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
            ))
        })
        .ok_or("No visible game frame. Try windowed mode.")?;
        if host::foreground_game() != Some(game) {
            return Err("Game focus changed. Scan again.".into());
        }
        let area = match saved {
            Some((sw, sh, g)) if (sw, sh) == (w, h) && valid_grid(g, w, h) => Some(g),
            Some(_) => return Err("Window size changed. Align again or reset this layout.".into()),
            None => None,
        };
        let slots = self.stash.slots.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("Stash reader".into())
            .spawn(move || {
                let result = read(frame, &slots, area).and_then(|r| {
                    let (x, y, d) = r.grid;
                    if overlap.0 < x + d && overlap.1 < y + d && overlap.2 > x && overlap.3 > y {
                        return Err("Move Wayglass clear of the stash and scan again.".into());
                    }
                    Ok(r)
                });
                drop(permit);
                let _ = tx.send(result);
            })
            .map_err(|_| "Could not start the local reader.")?;
        self.stash.scan = Some(rx);
        self.stash.since = Some(Instant::now());
        self.stash.grid = Some((w, h, area.unwrap_or((0, 0, 0))));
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
        if self.stash.pricing.is_some() || self.stash.report.is_some() {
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
            if host::foreground_game().is_none() && t.elapsed() < Duration::from_millis(700) {
                return;
            }
            self.stash.capture = None;
            if let Err(e) = self.capture_stash() {
                self.stash.info = e;
            }
            self.draw();
            return;
        }
        if self.stash.busy()
            && self
                .stash
                .since
                .is_some_and(|t| t.elapsed() > Duration::from_secs(24))
        {
            self.stash.cancel();
            self.stash.info = "Timed out. Check the tab and retry.".into();
            self.draw();
            return;
        }
        if let Some(rx) = &self.stash.scan {
            let next = match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(v) => v,
                Err(_) => Err("Screen reader interrupted.".into()),
            };
            self.stash.scan = None;
            match next {
                Ok(r) => {
                    if let Some((w, h, _)) = self.stash.grid {
                        self.stash.grid = Some((w, h, r.grid))
                    }
                    for ((s, n), suspect) in
                        self.stash.slots.iter_mut().zip(r.counts).zip(r.suspect)
                    {
                        s.suspect = suspect;
                        s.count = n;
                    }
                    self.stash.request(self.test);
                    if (SIDE * r.grid.2 + 425) / 850 < 46 {
                        self.stash.info = "Small text. Enlarge the stash or type counts.".into();
                    }
                }
                Err(e) => {
                    self.stash.grid = None;
                    self.stash.info = e;
                }
            }
            self.draw();
            return;
        }
        if let Some(rx) = &self.stash.pricing {
            let next = match rx.try_recv() {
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

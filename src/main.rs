#![cfg_attr(not(test), windows_subsystem = "windows")]
mod abyss;
mod attributes;
mod character;
mod craft;
mod defence;

mod estimate;
mod exchange;
mod host;
mod http;
mod listings;
mod navigation;
mod offers;

mod inventory;

#[cfg(test)]
mod compare_previews;
mod controls;
#[cfg(test)]
mod cross_checks;
#[cfg(test)]
mod frame_tests;
mod marks;
mod ninja;
mod ocr;
mod paint;
mod passives;
mod planner;
mod pob;
mod profile_storage;
mod registration;
mod roll_order;
mod rolls;
mod routes;
mod stash;
mod stash_digits;
mod stash_locate;
mod stash_market;
mod stash_presence;
#[cfg(test)]
mod state_matrix;
mod stone;
mod swap;
mod trade;
#[cfg(test)]
#[path = "estimate/trade_tests.rs"]
mod trade_tests;
mod treeview;
mod value;
mod view;
mod weapon;
mod well;
mod well_match;
mod window;
mod zoom;
use host::Event;
use paint::*;
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::path::{Path, PathBuf};
use std::{
    cell::RefCell,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
};
type Response<T> = Result<T, String>;
#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Inspect,
    Card,
    Stone,
    Regex,
    Check,
    Swap,
    Value,
    Stash,
    Craft,
    Plan,
    Abyss,
    Defence,
    Tree,
    Gear,
    Setup,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Field {
    Roll(usize, bool),
    Stat(usize),
    Min(usize),
    League,
    Stack(usize),
    ExchangeItem,
    ExchangeCount,
    Deal(bool),
    Rate(bool),
    Abyss,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Align,
    Rescan,
    TreeMap,
    MapZoom(i32),
    MapCentre,
    Extra,
    Notables,
    ConfirmTree,
    Path(marks::PathCmd),
    Stash(stash::Cmd),
    SwapSlot(usize),
    SwapMode,
    WeaponRef,
    ReturnPrice,
    Remember,
    ClearCraft,
    ClearAbyss,
    PlanSlot,
    RemovePlan(usize),
    ClearPlan,
    Tender(usize),
    ExchangeMode(bool),
    Hourly,
    PastePrices,
    LoadPrice(usize),
    ClearPrices,
    Live,
    RefreshLive,
    LivePage(i32),
    Previous,

    Page(Page),
    Close,
    Pin,
    Drag,
    Scale,
    Reset,
    Edit(Field),
    Bump(usize, i32),
    Check(usize),
    Exact,

    Official,
    Listing,
    Currency,
    Group,
    Trade(i32),

    Exclude(usize),
    Corrupt,
    Use,
    Clear,
    Copy,
    Import,
    Open,
    CI,
    ArmourAuto,
    Row(usize),
    Back,
    Scroll(i32),
    ResetFilters,
    Noop,
}
struct Editor {
    field: Field,
    text: String,
    initial: bool,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Profile {
    #[serde(skip)]
    save_blocked: bool,
    league: String,
    listing: String,
    currency: String,
    collapse: bool,
    unit: i32,
    stats: [i32; 10],
    link: String,
    updated: String,
    review: Option<passives::Review>,
    manual: bool,
    #[serde(default)]
    armour_manual: bool,
    inventory: [f64; 3],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stash_layouts: Vec<stash::Layout>,
}
fn imported_defences(report: &passives::Review) -> [i32; 10] {
    let mut stats = report.defence.unwrap_or_default();
    for (i, value) in stats.iter_mut().enumerate() {
        *value = bound(i, *value);
    }
    if report.keystones.iter().any(|k| k == "Chaos Inoculation") {
        stats[9] = 1;
    }
    stats[8] = bound(8, report.armour_shared);
    stats
}
impl Profile {
    fn refresh_manual(&mut self) {
        self.manual = self.armour_manual
            || self
                .review
                .as_ref()
                .is_none_or(|review| self.stats != imported_defences(review));
    }
}
impl Profile {
    // Never replace a readable profile with one the next launch will discard.
    const SIZE_LIMIT: u64 = 2_000_000;

    fn loaded_or(result: std::io::Result<Option<Self>>, fallback: impl FnOnce() -> Self) -> Self {
        match result {
            Ok(Some(profile)) => profile,
            Ok(None) => fallback(),
            Err(_) => Self {
                save_blocked: true,
                ..fallback()
            },
        }
    }
    fn load() -> Self {
        let old = host::settings();
        let mut prefs = Self::loaded_or(profile_storage::load(Self::SIZE_LIMIT), || Self {
            league: old.league,
            listing: old.listing,
            currency: old.currency,
            collapse: old.collapse,
            unit: 2,
            ..Default::default()
        });
        prefs.unit = prefs.unit.clamp(0, 2);
        if !matches!(
            prefs.listing.as_str(),
            "securable" | "available" | "online" | "any"
        ) {
            prefs.listing = "securable".into();
        }
        if !matches!(prefs.currency.as_str(), "" | "exalted" | "chaos" | "divine") {
            prefs.currency.clear();
        }
        if !valid_league(&prefs.league) {
            prefs.league = host::settings().league
        }
        if !prefs.link.is_empty() {
            prefs.link = ninja::profile(&prefs.link).unwrap_or_default()
        }
        for (i, n) in prefs.stats.iter_mut().enumerate() {
            *n = bound(i, *n)
        }
        prefs
    }
    fn encoded(&self) -> std::io::Result<Vec<u8>> {
        if self.save_blocked {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() as u64 >= Self::SIZE_LIMIT {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Profile exceeds the local storage limit.",
            ));
        }
        Ok(bytes)
    }
    fn save(&self) -> std::io::Result<()> {
        let bytes = self.encoded()?;
        profile_storage::save(&bytes)
    }
}
fn bound(i: usize, n: i32) -> i32 {
    match i {
        0..=2 => n.clamp(0, 10_000_000),
        3..=6 => n.clamp(-200, 90),
        7 => n.clamp(0, 90),
        8 => n.clamp(0, 1000),
        _ => n.clamp(0, 1),
    }
}
fn valid_league(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 100
        && s != "."
        && s != ".."
        && !s.contains(['/', '\\', '?', '#'])
        && !s.chars().any(char::is_control)
}

// Held only when the current tooltip cannot populate Price Check. Keep the
// last successful search editable, without showing it for the wrong item.
struct SavedCheck {
    text: String,
    item: trade::Item,
    original: Option<trade::Item>,
    strict: i32,
}

const MISSING_SWAP_SLOT: &str = "The previous slot is missing. Check the new slot.";

struct App {
    history: Vec<navigation::Location>,
    hud: marks::Hud,
    hwnd: HWND,
    page: Page,
    visible: bool,
    origin: HWND,
    locked: bool,
    attached: bool,
    hover: (i32, i32),
    moving: Option<(i32, i32)>,
    sliding: bool,
    entered: bool,
    last_front_check: Instant,
    paused: bool,
    transition_press: Option<((i32, i32), Instant)>,
    outside: Option<Instant>,
    lost_focus: bool,
    held: [bool; 3],
    scale: f64,
    paint: Option<Canvas>,
    actions: Vec<(Box4, Act)>,
    hot: Act,
    editor: Option<Editor>,
    note: String,
    profile: Profile,
    rating: bool,
    preview: bool,
    last: Option<stone::Stone>,
    saved_check: Option<Box<SavedCheck>>,
    pct: i32,

    mins: [i32; 5],
    corrupt: i32,
    avoid: Vec<usize>,
    item: Option<trade::Item>,
    original: Option<trade::Item>,
    candidate: Option<String>,
    weapon_candidate: bool,
    weapon_ref: Option<Box<passives::Review>>,
    swap_resists: bool,
    comparisons: Result<Vec<swap::Comparison>, &'static str>,
    swap_slot: usize,
    missing_swap_slot: Option<String>,
    equipped_before_reference: Option<String>,
    return_to_swap: bool,
    swap_scroll: usize,
    deal: value::Deal,
    market: value::Market,
    live: listings::State,
    refresh_pace: listings::RefreshPace,
    refresh_wait: u64,
    inspect_text: String,
    craft: craft::Memory,
    plan: planner::Plan,
    stash: stash::Panel,
    well: well::Session,
    abyss_search: String,
    item_count: u32,
    strict: i32,

    status: String,

    scroll: usize,

    detail: Option<usize>,

    test: bool,
}
impl App {
    fn new(test: bool) -> Self {
        let profile = if test {
            Profile {
                league: "Conquerors of Wraeclast".into(),
                listing: "securable".into(),
                collapse: true,
                unit: 2,
                ..Default::default()
            }
        } else {
            Profile::load()
        };
        Self {
            history: Vec::new(),
            hud: marks::Hud::default(),
            hwnd: null_mut(),
            page: Page::Setup,
            visible: false,
            origin: null_mut(),
            locked: false,
            attached: false,
            hover: (-100, -100),
            moving: None,
            sliding: false,
            entered: false,
            last_front_check: Instant::now(),
            paused: false,
            transition_press: None,
            outside: None,
            lost_focus: false,
            held: [false; 3],
            scale: 1.,
            paint: None,
            actions: vec![],
            hot: Act::Noop,
            editor: None,
            note: String::new(),
            profile,
            rating: true,
            preview: false,
            last: None,
            saved_check: None,
            pct: 100,

            mins: [0; 5],
            corrupt: 0,
            avoid: vec![],
            item: None,
            original: None,
            candidate: None,
            weapon_candidate: false,
            weapon_ref: None,
            swap_resists: false,
            comparisons: Err("Hover over equipment and press Ctrl+F."),
            swap_slot: 0,
            missing_swap_slot: None,
            equipped_before_reference: None,
            return_to_swap: false,
            swap_scroll: 0,
            deal: value::Deal::default(),
            market: value::Market::default(),
            live: listings::State::default(),
            refresh_pace: Default::default(),
            refresh_wait: 0,
            inspect_text: String::new(),
            craft: craft::Memory::default(),
            plan: planner::Plan::default(),
            stash: stash::Panel::default(),
            well: well::Session::default(),
            abyss_search: String::new(),
            item_count: 1,
            strict: 100,

            status: String::new(),

            scroll: 0,

            detail: None,

            test,
        }
    }
    fn size(&self) -> (i32, i32) {
        if self.page == Page::Inspect {
            if self.map_open() {
                return (640, 556);
            }
            return (324, 225);
        }
        if self.page == Page::Card {
            (
                234,
                // Preview always shows the sample with a risk row, independent of the last check.
                if self.rating
                    && (self.preview || self.last.as_ref().is_some_and(|s| !s.worst.is_empty()))
                {
                    232
                } else {
                    208
                },
            )
        } else {
            (488, 658)
        }
    }
    fn persist(&mut self) {
        if !self.test && self.profile.save().is_err() {
            self.note = if self.profile.save_blocked {
                "Profile unreadable. Saving paused until restart."
            } else {
                "Couldn't save the local profile."
            }
            .into()
        }
    }
    fn park_check(&mut self) {
        if let Some(item) = self.item.take() {
            self.saved_check = Some(Box::new(SavedCheck {
                item,
                original: self.original.take(),
                text: std::mem::take(&mut self.inspect_text),
                strict: self.strict,
            }));
        }
    }
    fn check_item(&mut self, text: &str) {
        // A repeat inspection must also leave any manually typed exchange item.
        self.reset_exchange_board();
        // Repeat checks of exactly the same item keep the player's filters
        // and pasted asks. Never inherit them across a tooltip change.
        if self.item.is_some() && !text.is_empty() && text == self.inspect_text {
            // Re-checking the identical item preserves filters and target hand,
            // but always starts the next comparison on item stats.
            self.swap_resists = false;
            self.swap_scroll = 0;
            return;
        }
        self.forget();
        match trade::parse(text) {
            Ok(item) => {
                self.saved_check = None;
                self.original = Some(item.clone());
                self.item = Some(item);
            }
            Err(e) => {
                self.park_check();
                self.status = e;
            }
        }
        self.set_candidate(text);
        self.strict = 100;
    }
    fn restore_check(&mut self) {
        if let Some(prev) = self.saved_check.take() {
            // Rebuild the candidate and quantity from the same tooltip. Do
            // not replay its old clipboard prices, order or hourly quote.
            self.set_candidate(&prev.text);
            self.forget();
            self.item = Some(prev.item);
            self.original = prev.original;
            self.strict = prev.strict;
        }
    }

    fn reset_swap_identity(&mut self) {
        self.comparisons = Err("Choose Compare to check this item.");
        self.swap_slot = 0;
        self.missing_swap_slot = None;
        self.equipped_before_reference = None;
        if self.note == MISSING_SWAP_SLOT {
            self.note.clear();
        }
    }
    fn set_candidate(&mut self, text: &str) {
        self.return_to_swap = false;
        self.reset_swap_identity();
        self.inspect_text.clear();
        self.abyss_search.clear();
        if text.len() <= 128 * 1024
            && text.lines().take(6).any(|s| {
                s.trim()
                    .trim_start_matches('\u{feff}')
                    .replace('\u{200b}', "")
                    .replace('\u{a0}', " ")
                    .starts_with("Rarity: ")
            })
        {
            self.inspect_text.push_str(text);
        }
        self.item_count = value::quantity(text);
        self.market.change_item();
        self.deal.reset_order(self.item_count);
        let kind = if text.len() <= 64 * 1024 {
            swap::kind(text)
        } else {
            None
        };
        self.candidate = kind.map(|_| text.to_owned());
        self.weapon_candidate = kind.is_some_and(|k| k.starts_with("weapon."));
        self.swap_resists = false;
        self.swap_scroll = 0;
    }
    fn compare_candidate(&mut self) {
        // Recomputing the rows on Back must not treat the automatic fallback
        // as a deliberate selection. A later import may restore the old slot.
        let previous = self.missing_swap_slot.take().or_else(|| {
            self.comparisons
                .as_ref()
                .ok()?
                .get(self.swap_slot)
                .map(|row| row.slot.clone())
        });
        let baseline = if self.weapon_candidate {
            self.weapon_ref.as_deref()
        } else {
            None
        };
        let updated = match (&self.candidate, baseline.or(self.profile.review.as_ref())) {
            (Some(item),Some(review)) => swap::compare(review, item),
            (None, _) => Err("Hover over equipment and press Ctrl+F."),
            (_, None) => Err("Copy your PoB2 build code from poe.ninja or Path of Building 2. Import once to compare this item against your equipped gear.")
        };
        // A new import can reorder or remove rings while Defences is open.
        let slot = previous.as_deref().and_then(|old| {
            updated
                .as_ref()
                .ok()?
                .iter()
                .position(|row| row.slot == old)
        });
        self.swap_slot = slot.unwrap_or(0);
        self.comparisons = updated;
        if previous.is_some() && slot.is_none() {
            self.swap_scroll = 0;
            self.missing_swap_slot = previous;
            // With no matches there is no fallback slot to check yet.
            if self.comparisons.is_ok() {
                self.note = MISSING_SWAP_SLOT.into();
            }
        }
    }
    fn forget(&mut self) {
        self.detail = None;
        self.live = listings::State::Inactive;
        self.clear_pasted_prices();
        self.status.clear();
    }
    fn search_query(&self) -> Option<serde_json::Value> {
        let p = &self.profile;
        self.item
            .as_ref()
            .map(|v| trade::query(v, &p.listing, &p.currency, p.collapse, self.strict))
    }

    fn browse(&mut self, url: &str) {
        if self.test {
            return;
        }
        if !(url.starts_with("https://www.pathofexile.com/trade2/search/poe2/")
            || url.starts_with("https://poe.ninja/poe2/"))
            || url.len() > 15000
            || url.chars().any(char::is_control)
        {
            self.note = "Unable to open this link.".into();
            return;
        }
        unsafe {
            if ShellExecuteW(
                self.hwnd,
                wide("open").as_ptr(),
                wide(url).as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            ) as isize
                <= 32
            {
                self.note = "Could not open the default browser.".into()
            } else if self.attached {
                self.hide()
            }
        }
    }
    fn import(&mut self, raw: &str) -> Response<()> {
        if let Some(url) = ninja::profile(raw) {
            self.profile.link = url;
            self.note = "Link saved. Import its PoB2 code to load stats.".into();
            self.persist();
            return Ok(());
        }
        let report = passives::import(raw)?;
        let stats = imported_defences(&report);
        self.profile.stats = stats;
        self.profile.manual = false;
        self.profile.armour_manual = false;
        self.profile.updated = chrono::Local::now().format("%d %b %Y, %H:%M").to_string();
        self.profile.review = Some(report);
        // Compare can be several pages back, for example through Plan and Gear.
        let keep_swap = self.page == Page::Swap || self.return_to_swap || self.has_swap_history();
        // A reference's synthetic Weapon 1 is unrelated to either equipped hand.
        if !keep_swap || self.using_reference() {
            self.reset_swap_identity();
        }
        self.weapon_ref = None;
        self.swap_scroll = 0;
        self.swap_resists = false;
        self.reset_build_locations();
        self.plan.clear();
        let mut swap_warning = false;
        if keep_swap {
            self.note.clear();
            self.compare_candidate();
            swap_warning = !self.note.is_empty();
        }
        self.scroll = 0;
        self.detail = None;
        if !swap_warning {
            self.note = if stats[0] == 0 {
                "Build imported. Enter missing values in Defences."
            } else {
                "Build imported. Check the defence values."
            }
            .into();
        }
        self.persist();
        Ok(())
    }
    fn import_result(&mut self, source: Response<String>) {
        if self.page == Page::Setup {
            self.change(Page::Gear);
        }
        self.locked = true;
        let result = source.and_then(|s| {
            let build = ninja::profile(&s).is_none();
            self.import(&s).map(|_| build)
        });
        match result {
            Err(e) => self.note = e,
            Ok(true) if self.attached && self.hud.rect.2 != 0 => {
                self.inspect_refresh();
                if self.page == Page::Inspect && self.note.starts_with("Build imported") {
                    self.note.clear();
                }
            }
            _ => (),
        }
    }
    fn event(&mut self, e: Event) {
        match e {
            Event::Ready => {
                if self.hwnd.is_null() {
                    self.init_window()
                }
            }
            Event::Tick => self.tick(),
            Event::WaystoneKey(index) => self.waystone_key(index),
            Event::Stash => self.stash_key(),
            Event::Price(s, _) if self.stash_learning() => self.stash_learn(&s),
            Event::Price(s, lock) => {
                if let Some(v) = stone::parse(&s) {
                    self.park_check();
                    self.set_candidate(&s);
                    self.forget();
                    self.last = Some(v);
                    self.preview = false;
                    self.show(Page::Card, lock, true);
                } else {
                    self.check_item(&s);
                    self.auto_exchange();
                    if self
                        .craft
                        .after_corruption(self.item.as_ref(), &self.inspect_text)
                    {
                        self.show(Page::Craft, true, true)
                    } else {
                        self.show(Page::Check, lock, true)
                    }
                }
            }

            Event::Preview => {
                self.preview = true;
                self.show(Page::Card, false, false)
            }
            Event::Regex => self.show(Page::Regex, true, false),
            Event::LastCheck => {
                self.restore_check();
                self.show(Page::Check, true, false)
            }
            Event::Prices => self.show(Page::Stone, true, false),
            Event::Settings => self.show(Page::Setup, true, host::game_active()),

            Event::Well => self.scan_well(),
            Event::WellLostFocus => self.well.clear(),
            Event::Gear => self.inspect_hotkey(false),
            Event::Passives => self.inspect_hotkey(true),
            Event::PassiveReport => self.show(Page::Tree, true, false),
            Event::Rating => {
                self.rating = !self.rating;
                if self.visible && !self.paused {
                    if self.page == Page::Card {
                        let (w, h) = self.size();
                        self.paint = Canvas::new(
                            (w as f64 * self.scale).round() as i32,
                            (h as f64 * self.scale).round() as i32,
                            self.scale,
                        );
                    }
                    self.draw();
                }
            }
            Event::ShortcutWarning(s) if self.visible && self.page != Page::Card => {
                self.note = s;
                self.draw();
            }
            Event::ShortcutWarning(s) | Event::Error(s) => {
                self.show(Page::Setup, true, false);
                self.note = s;
                self.draw()
            }
            Event::Exit => {
                self.hide();
                unsafe {
                    if !self.hwnd.is_null() {
                        DestroyWindow(self.hwnd);
                    }
                }
            }
        }
    }
    fn stash(&self) -> Response<String> {
        stone::stash(
            [self.mins[0], self.mins[1], self.mins[2], self.mins[3]],
            self.mins[4],
            self.corrupt,
            &self.avoid,
        )
    }
    fn change(&mut self, p: Page) {
        if p == self.page {
            return;
        }
        self.record_page(p);
        self.change_inner(p);
    }
    fn change_inner(&mut self, p: Page) {
        if self.page == Page::Stash {
            self.stash.cancel();
        }
        if self.page == Page::Swap {
            self.swap_scroll = self.scroll;
        }
        self.return_to_swap = matches!(p, Page::Gear | Page::Defence)
            && (self.page == Page::Swap || self.return_to_swap);
        self.page = p;
        if !self.test {
            self.sync_waystone_keys();
        }
        self.scroll = 0;
        self.detail = None;
        self.note.clear();
        self.editor = None;
        self.preview = false
    }
    fn field_value(&self, f: Field) -> String {
        match f {
            Field::Min(i) => self.mins[i].to_string(),
            Field::Stat(i) => self.profile.stats[i].to_string(),
            Field::League => self.profile.league.clone(),
            Field::Abyss => self.abyss_search.clone(),
            Field::Stack(i) => self.stash.count_field(i),
            Field::ExchangeItem => self.exchange_name().to_owned(),
            Field::ExchangeCount => self.exchange_count_text(),
            Field::Deal(count) => self.deal.input(count),
            Field::Rate(divine) => self.deal.rate_input(divine),
            Field::Roll(i, high) => self
                .item
                .as_ref()
                .and_then(|t| t.rows.get(i))
                .and_then(|r| {
                    let a = r.effective(self.strict);
                    if high {
                        a.1
                    } else {
                        a.0
                    }
                })
                .map(|x| x.to_string())
                .unwrap_or_default(),
        }
    }
    fn commit(&mut self) -> bool {
        let Some(ed) = self.editor.take() else {
            return true;
        };
        if ed.initial {
            return true;
        }
        self.note.clear();
        let txt = ed.text.trim();
        match ed.field {
            Field::Stack(i) => return self.stash_correct(i, txt),
            Field::ExchangeItem => return self.enter_exchange_item(txt),
            Field::ExchangeCount => return self.enter_exchange_count(txt),
            Field::Abyss => {
                self.abyss_search = txt.to_string();
                self.scroll = 0;
            }
            Field::Deal(count) => {
                if !self.deal.set(count, txt) {
                    self.note = if count {
                        "Enter 1 to 1,000,000 items.".into()
                    } else {
                        "Use a positive total price, e.g. 1.5. Use a decimal point.".into()
                    };
                    return false;
                }
            }
            Field::Rate(divine) => {
                self.market.manual(divine);
                if !self.deal.set_rate(divine, txt) {
                    self.note = "Enter a positive rate or clear the field.".into();
                    return false;
                }
            }
            Field::Min(i) => match stone::minimum(i, txt) {
                Ok(n) => self.mins[i] = n,
                Err(msg) => {
                    self.note = msg.into();
                    return false;
                }
            },
            Field::Stat(i) => {
                let Ok(n) = txt.parse() else {
                    self.note = "Enter a whole number.".into();
                    return false;
                };
                self.profile.stats[i] = bound(i, n);
                if i == 8 {
                    self.profile.armour_manual = true;
                }
                self.profile.refresh_manual();
                self.persist()
            }
            Field::League => {
                if valid_league(txt) {
                    if txt != self.profile.league {
                        self.stash = stash::Panel::default();
                        self.market = value::Market::default();
                        self.deal = value::Deal::new(self.item_count);
                    }
                    self.profile.league = txt.to_owned();
                    self.forget();

                    self.persist()
                } else {
                    self.note = "Enter a valid league name.".into();
                    return false;
                }
            }
            Field::Roll(i, high) => {
                let value = if txt.is_empty() {
                    None
                } else if let Some(v) = txt
                    .parse::<f64>()
                    .ok()
                    .filter(|v| !txt.contains(['e', 'E']) && v.is_finite() && v.abs() <= 1e8)
                {
                    Some(v)
                } else {
                    self.note = "Invalid limit. Enter a number or leave it blank.".into();
                    return false;
                };
                if let Some(r) = self.item.as_mut().and_then(|t| t.rows.get_mut(i)) {
                    let (a, b) = r.effective(self.strict);
                    r.min = if high { a } else { value };
                    r.max = if high { value } else { b };
                    r.enabled = true;
                    r.manual = true;
                    self.forget()
                }
            }
        }
        true
    }
    fn act(&mut self, a: Act) {
        if a == Act::Noop {
            return;
        }
        self.note.clear();
        if self.page == Page::Inspect && a != Act::Rescan {
            self.hud.clear_scan();
        }
        // A committed filter invalidates the old results. Keep the intent of
        // the control the player actually clicked before that happens.
        let had_listings =
            self.page == Page::Check && !matches!(self.live, listings::State::Inactive);
        let was_editing = self.editor.is_some();
        if !self.commit() && !matches!(a, Act::Close | Act::ResetFilters | Act::Clear) {
            self.restore_game_focus();
            return;
        }
        if was_editing && !matches!(a, Act::Edit(_)) {
            self.restore_game_focus();
        }
        match a {
            Act::Stash(cmd) => self.stash_command(cmd),
            Act::Path(command) => self.path_command(command),
            Act::SwapMode => {
                if self.page == Page::Swap && self.comparisons.is_ok() {
                    self.swap_resists = !self.swap_resists;
                    self.scroll = 0;
                    self.swap_scroll = 0;
                }
            }
            Act::WeaponRef => {
                if self.page != Page::Swap || !self.weapon_candidate {
                    return;
                }
                let clear = self.weapon_ref.take().is_some();
                if !clear {
                    let Some(reference) =
                        self.candidate.as_deref().and_then(swap::weapon_reference)
                    else {
                        self.note = "Could not read this weapon's base.".into();
                        return;
                    };
                    self.weapon_ref = Some(Box::new(reference));
                }
                // Keep a deliberate off-hand choice only across a temporary
                // preview of this same candidate against this same build.
                let hand = if clear {
                    self.equipped_before_reference.take()
                } else {
                    self.missing_swap_slot.take().or_else(|| {
                        self.comparisons
                            .as_ref()
                            .ok()
                            .and_then(|rows| rows.get(self.swap_slot))
                            .map(|row| row.slot.clone())
                    })
                };
                self.reset_swap_identity();
                if clear {
                    self.missing_swap_slot = hand;
                } else {
                    self.equipped_before_reference = hand;
                }
                self.swap_resists = false;
                self.scroll = 0;
                self.swap_scroll = 0;
                self.compare_candidate();
                self.note =
                    if clear && self.missing_swap_slot.is_some() && self.comparisons.is_ok() {
                        MISSING_SWAP_SLOT
                    } else if clear {
                        "Reference cleared."
                    } else {
                        "Saved. Check another weapon with Ctrl+F, then Compare."
                    }
                    .into();
            }
            Act::SwapSlot(i) => {
                if self.page == Page::Swap && self.comparisons.as_ref().is_ok_and(|s| i < s.len()) {
                    self.swap_slot = i;
                    self.missing_swap_slot = None;
                    self.scroll = 0;
                }
            }
            Act::ExchangeMode(on) => {
                // Both layouts share Page::Value, so a page change cannot
                // clear the hint for the button that just disappeared.
                self.hot = Act::Noop;
                self.open_value_mode(on);
            }
            Act::Hourly => self.load_rates(),
            Act::PastePrices => {
                self.locked = true;
                self.note = self.replace_prices(ninja::prices().and_then(|s| offers::parse(&s)));
            }
            Act::ClearPrices => self.clear_pasted_prices(),
            Act::LoadPrice(i) => self.select_offer(i),
            Act::Tender(i) => self.deal.currency(i),

            Act::Remember => {
                self.locked = true;
                if self.craft.has_item() {
                    self.change(Page::Craft);
                    return;
                }
                self.note = match self.craft.remember(&self.inspect_text) {
                    Ok(()) => "Snapshot saved   ·   Esc, then Ctrl+F after corruption".into(),
                    Err(e) => e,
                };
                self.scroll = 0;
            }
            Act::ClearAbyss => {
                self.abyss_search.clear();
                self.scroll = 0;
            }
            Act::ClearCraft => {
                self.craft.clear();
                self.return_to_check();
                self.note = "Snapshot cleared.".into();
            }
            Act::PlanSlot => {
                if self.page != Page::Swap
                    || self.using_reference()
                    || !self
                        .comparisons
                        .as_ref()
                        .is_ok_and(|rows| rows.get(self.swap_slot).is_some_and(|r| !r.preview_only))
                {
                    self.note = "Only matching equipped items can enter the plan.".into();
                    return;
                }
                self.change(Page::Plan);
                self.locked = true;
                self.plan_add();
                self.scroll = 0;
            }
            Act::RemovePlan(i) => {
                self.plan.remove(i);
                self.scroll = self.scroll.min(self.plan_limit());
            }
            Act::ClearPlan => {
                self.plan.clear();
                self.scroll = 0;
            }
            Act::ReturnPrice => {
                if matches!(self.page, Page::Plan | Page::Abyss) {
                    self.restore_check();
                }
                if matches!(self.page, Page::Plan | Page::Abyss)
                    && (self.inspect_text.is_empty() || self.item.is_none())
                {
                    if self.page == Page::Abyss && self.last.is_some() {
                        self.change(Page::Stone);
                    } else {
                        self.change(Page::Setup);
                    }
                } else if matches!(
                    self.page,
                    Page::Swap | Page::Value | Page::Craft | Page::Plan | Page::Abyss
                ) {
                    self.return_to_check();
                }
            }
            Act::Rescan => self.inspect_hotkey(true),
            Act::TreeMap => self.toggle_route_map(),
            Act::MapZoom(delta) => self.map_zoom(None, delta),
            Act::MapCentre => self.centre_route_map(),
            Act::Align | Act::Extra | Act::Notables | Act::ConfirmTree => self.inspect_action(a),
            Act::Page(p) => {
                if p == self.page {
                    return;
                }
                if self.page == Page::Inspect || p == Page::Inspect {
                    self.record_page(p);
                    self.inspect_change(p);
                    return;
                }

                let from_stash = self.page == Page::Stash;
                self.change(p);
                if p == Page::Stash {
                    self.dock_stash();
                }
                if matches!(p, Page::Craft | Page::Plan | Page::Abyss | Page::Stash) {
                    self.locked = true;
                }
                if p == Page::Value {
                    self.locked = true;
                    if from_stash {
                        self.open_value_mode(true);
                    } else {
                        self.open_initial_value();
                    }
                }
                if p == Page::Swap {
                    self.compare_candidate();
                    self.scroll = self.swap_scroll.min(self.swap_note_limit());
                }
            }
            Act::Close => self.hide(),
            Act::Pin => {
                self.locked = !self.locked;
                self.entered = true;
                self.outside = None;
            }
            Act::Edit(field) => {
                self.editor = Some(Editor {
                    field,
                    text: self.field_value(field),
                    initial: true,
                });
                if !self.test {
                    unsafe {
                        SetForegroundWindow(self.hwnd);
                        SetFocus(self.hwnd);
                    }
                }
            }
            Act::Check(i) => {
                if let Some(r) = self.item.as_mut().and_then(|t| t.rows.get_mut(i)) {
                    r.enabled = !r.enabled;
                    self.forget()
                }
            }
            Act::ResetFilters => {
                self.item = self.original.clone();
                self.strict = 100;
                self.forget()
            }
            Act::Exact => {
                if let Some(t) = &mut self.item {
                    if t.rarity != "Unique" && !t.category.is_empty() {
                        t.exact_base = !t.exact_base;
                        self.forget()
                    }
                }
            }

            Act::Previous | Act::Live
                if had_listings && matches!(self.live, listings::State::Inactive) =>
            {
                ()
            }
            Act::Previous => self.previous(),
            Act::Live => self.toggle_live(false),
            Act::RefreshLive if had_listings => {
                self.toggle_live(true);
            }
            Act::RefreshLive => (),
            Act::LivePage(delta) => {
                self.hot = Act::Noop;
                self.live.page(delta);
            }
            Act::Official => {
                if self.item.as_ref().is_some_and(|v| {
                    v.rows.iter().any(|r| {
                        r.enabled && matches!(r.effective(self.strict),(Some(l),Some(h)) if l>h)
                    })
                }) {
                    self.note = "A minimum exceeds its maximum.".into()
                } else if let Some(q) = self.search_query() {
                    let url = trade::url(&q, &self.profile.league);
                    self.browse(&url)
                }
            }
            Act::Listing | Act::Currency | Act::Group => {
                let p = &mut self.profile;
                if a == Act::Listing {
                    p.listing = cycle(&p.listing, &["securable", "available", "online", "any"])
                } else if a == Act::Currency {
                    p.currency = cycle(&p.currency, &["", "exalted", "chaos", "divine"])
                } else {
                    p.collapse = !p.collapse
                }
                self.persist();
                self.forget()
            }
            Act::Reset => {
                if self.page == Page::Check {
                    self.strict = 100;
                    self.forget()
                } else {
                    self.pct = 100
                }
            }
            Act::Trade(m) => {
                if let Some(s) = &self.last {
                    let url = stone::trade(s, &self.profile.league, m, self.pct);
                    self.browse(&url)
                } else {
                    self.note = "Check a Waystone with Ctrl+F in the game first.".into()
                }
            }

            Act::Exclude(i) => {
                if self.avoid.contains(&i) {
                    self.avoid.retain(|v| *v != i)
                } else {
                    self.avoid.push(i)
                }
            }
            Act::Bump(i, d) => {
                self.mins[i] = (self.mins[i] + d).clamp(0, if i == 4 { 16 } else { 999 })
            }
            Act::Corrupt => self.corrupt = (self.corrupt + 1) % 3,
            Act::Use => {
                if let Some(s) = &self.last {
                    self.mins[..4].copy_from_slice(&s.values);
                    self.mins[4] = s.tier;
                    self.corrupt = if s.corrupt { 2 } else { 1 }
                } else {
                    self.note = "Check a Waystone with Ctrl+F in the game first.".into()
                }
            }
            Act::Clear => {
                self.mins = [0; 5];
                self.corrupt = 0;
                self.avoid.clear()
            }
            Act::Copy => {
                self.note = self
                    .stash()
                    .and_then(|s| host::copy_regex(&s))
                    .map_or_else(|s| s, |_| "Regex copied.".into())
            }
            Act::Import => self.import_result(ninja::clipboard()),
            Act::Open => {
                let url = if self.profile.link.is_empty() {
                    "https://poe.ninja/poe2/builds".into()
                } else {
                    self.profile.link.clone()
                };
                self.browse(&url)
            }
            Act::ArmourAuto => {
                if let Some(review) = &self.profile.review {
                    self.profile.stats[8] = bound(8, review.armour_shared);
                    self.profile.armour_manual = false;
                    self.profile.refresh_manual();
                    self.persist();
                }
            }
            Act::CI => {
                self.profile.stats[9] ^= 1;
                self.profile.refresh_manual();
                self.persist()
            }
            Act::Row(i) => {
                self.detail = Some(i);
                self.scroll = 0;
            }
            Act::Back => {
                self.detail = None;
                if self.page != Page::Check {
                    self.scroll = 0
                }
            }
            Act::Scroll(n) => self.scroll(n),
            Act::Drag | Act::Scale | Act::Noop => (),
        }
        if self.page == Page::Swap
            && self.missing_swap_slot.is_some()
            && self.comparisons.is_ok()
            && self.note.is_empty()
        {
            self.note = MISSING_SWAP_SLOT.into();
        }
    }
    fn scroll(&mut self, delta: i32) {
        // The stationary pointer may now cover a different row or a
        // disabled pager. Keep its coordinates for subsequent wheel events.
        if self.page == Page::Check
            && delta != 0
            && matches!(
                self.hot,
                Act::LoadPrice(_) | Act::LivePage(_) | Act::Check(_)
            )
        {
            self.hot = Act::Noop;
        }
        if self.page == Page::Check
            && self.hover.1 >= 440
            && !matches!(self.live, listings::State::Inactive)
            && self.market.prices.is_empty()
        {
            self.live.page(delta);
            return;
        }
        let n = match self.page {
            Page::Inspect => self.path_scroll_limit(),
            Page::Swap => self.swap_note_limit(),
            Page::Craft => self.craft_limit(),
            Page::Abyss => self.abyss_limit(),
            Page::Plan => self.plan_limit(),
            Page::Stash => self.stash.limit(),

            Page::Check if self.hover.1 >= 406 && !self.market.prices.is_empty() => {
                self.market.scroll(delta);
                return;
            }
            Page::Check => self
                .item
                .as_ref()
                .map_or(0, |t| t.rows.len())
                .saturating_sub(5),
            Page::Stone => self
                .last
                .as_ref()
                .map_or(0, |v| v.mods.len())
                .saturating_sub(6),
            Page::Gear => self.gear_scroll_limit(),
            Page::Tree => self.tree_scroll_limit(),
            _ => 0,
        };
        self.scroll = self.scroll.saturating_add_signed(delta as isize).min(n)
    }
}
fn cycle(s: &str, items: &[&str]) -> String {
    items[items
        .iter()
        .position(|&v| v == s)
        .map_or(0, |i| (i + 1) % items.len())]
    .to_owned()
}
thread_local! {static STATE:RefCell<Option<App>>=const{RefCell::new(None)};}
fn event(e: Event) {
    STATE.with(|v| {
        if let Ok(mut app) = v.try_borrow_mut() {
            if let Some(a) = app.as_mut() {
                a.event(e)
            }
        }
    })
}
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    STATE.with(|v| *v.borrow_mut() = Some(App::new(false)));
    if let Err(e) = host::run(event) {
        unsafe {
            MessageBoxW(
                null_mut(),
                wide(&e).as_ptr(),
                wide("Wayglass").as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
}

#[cfg(test)]
mod compatibility;
#[cfg(test)]
mod integration;

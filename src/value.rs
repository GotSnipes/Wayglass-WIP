//! Stack arithmetic and optional public, hourly Currency Exchange comparisons.
use super::*;
use crate::character::forge;

#[path = "exchange_view.rs"]
mod exchange_view;

const UNITS: [&str; 3] = ["Exalted", "Chaos", "Divine"];
const SHORT: [&str; 3] = ["Ex", "Chaos", "Div"];
const MAX_ITEMS: u32 = 1_000_000;

pub(super) struct Deal {
    unit: usize,
    count: u32,
    total: Option<f64>,
    // An order loaded from a result belongs to that particular pasted list.
    // A manually entered total and conversion rates have independent lifetimes.
    pasted_total: bool,
    // Exalted per Chaos, then Exalted per Divine. None means unknown.
    rates: [Option<f64>; 2],
}

impl Default for Deal {
    fn default() -> Self {
        Self::new(1)
    }
}

/// A non-stack is one item. A malformed or duplicated stack line needs
/// explicit confirmation as a quantity, so its initial field stays blank.
pub(super) fn quantity(text: &str) -> u32 {
    let normalized = text
        .replace(['\u{200b}', '\u{feff}'], "")
        .replace(['\u{a0}', '\u{202f}'], " ");
    let mut rows = crate::craft::tooltip_lines(&normalized)
        .filter_map(|s| s.trim().strip_prefix("Stack Size:"));
    let Some(stack) = rows.next() else { return 1 };
    if rows.next().is_some() {
        return 0;
    }
    let Some((n, cap)) = stack.trim().split_once('/') else {
        return 0;
    };
    let parse = |s: &str| {
        let s = s.trim();
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    match (parse(n), parse(cap)) {
        (Some(q), Some(limit)) if q <= limit && q <= MAX_ITEMS => q,
        _ => 0,
    }
}

fn decimal(txt: &str) -> Option<f64> {
    if txt.len() > 15 || !txt.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    txt.parse::<f64>()
        .ok()
        .filter(|n| (0.00001..=100_000_000.).contains(n))
}

impl Deal {
    fn basis(&self) -> [Option<f64>; 3] {
        [Some(1.), self.rates[0], self.rates[1]]
    }

    pub(super) fn rates(&self) -> [Option<f64>; 2] {
        self.rates
    }
    pub(super) fn new(count: u32) -> Self {
        Self {
            unit: 0,
            count: if count <= MAX_ITEMS { count } else { 0 },
            total: None,
            pasted_total: false,
            rates: [None; 2],
        }
    }
    pub(super) fn reset_order(&mut self, count: u32) {
        *self = Self {
            rates: self.rates,
            ..Self::new(count)
        };
    }
    pub(super) fn input(&self, count: bool) -> String {
        if count {
            if self.count == 0 {
                return String::new();
            }
            self.count.to_string()
        } else {
            self.total.map(|n| n.to_string()).unwrap_or_default()
        }
    }
    pub(super) fn rate_input(&self, divine: bool) -> String {
        self.rates[usize::from(divine)]
            .map(|n| n.to_string())
            .unwrap_or_default()
    }
    pub(super) fn set(&mut self, count: bool, txt: &str) -> bool {
        if count {
            self.count = 0;
            if txt.len() > 7 || !txt.bytes().all(|b| b.is_ascii_digit()) {
                return false;
            }
            self.count = txt
                .parse::<u32>()
                .ok()
                .filter(|v| (1..=MAX_ITEMS).contains(v))
                .unwrap_or(0);
            self.count != 0
        } else {
            self.total = decimal(txt);
            if self.total.is_some() {
                self.pasted_total = false;
            }
            txt.is_empty() || self.total.is_some()
        }
    }
    pub(super) fn set_rate(&mut self, divine: bool, txt: &str) -> bool {
        let rate = &mut self.rates[usize::from(divine)];
        *rate = decimal(txt);
        txt.is_empty() || rate.is_some()
    }
    pub(super) fn currency(&mut self, i: usize) {
        if i < UNITS.len() {
            self.unit = i;
        }
    }
    fn factor(&self, unit: usize) -> Option<f64> {
        match unit {
            0 => Some(1.),
            1 => self.rates[0],
            2 => self.rates[1],
            _ => None,
        }
    }
    /// Convert the entire order before dividing. The selected currency
    /// needs no exchange rate and is always available for valid input.
    fn amounts(&self, unit: usize) -> Option<(f64, f64)> {
        if self.count == 0 {
            return None;
        }
        let total = if unit == self.unit {
            self.total?
        } else {
            self.total? * self.factor(self.unit)? / self.factor(unit)?
        };
        Some((total / f64::from(self.count), total))
    }
}

// Preserve small positive values. Round for display only, with a visible
// approximation mark when decimal digits have been dropped.
pub(super) fn number(v: f64) -> String {
    let text = if !(0.00001..1e9).contains(&v) {
        format!("{v:.4e}")
    } else {
        let digits = if v < 0.01 {
            8
        } else if v < 1. {
            6
        } else if v < 100. {
            4
        } else {
            2
        };
        format!("{v:.digits$}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    let rounded = text.parse::<f64>().unwrap_or(v);
    if (v - rounded).abs() > v.abs() * f64::EPSILON * 4. {
        format!("≈ {text}")
    } else {
        text
    }
}

fn fitted(c: &mut Canvas, text: &str, area: Box4, size: i32, ink: u32, style: u32) {
    let n = (11..=size)
        .rev()
        .find(|&n| c.fits(text, area, n, style))
        .unwrap_or(11);
    c.text(text, area, n, ink, style);
}

// Preserve distinguishing suffixes (gem tiers, base names, league variants)
// when both the item and league are too long to share a single line.
fn caption(c: &mut Canvas, text: &str, area: Box4, style: u32) -> String {
    if c.fits(text, area, 12, style) {
        return text.into();
    }
    let chars: Vec<_> = text.chars().collect();
    for keep in (2..chars.len().min(64)).rev() {
        let left: String = chars[..keep.div_ceil(2)].iter().collect();
        let right: String = chars[chars.len() - keep / 2..].iter().collect();
        let compact = format!("{}…{}", left.trim_end(), right.trim_start());
        if c.fits(&compact, area, 12, style) {
            return compact;
        }
    }
    "…".into()
}

fn lot_label(c: &mut Canvas, offer: &offers::Offer, area: Box4) -> String {
    // Always show the denominator. Shorten the currency before the amount.
    let unit = UNITS[offer.currency];
    let short = ["ex", "c", "div"][offer.currency];
    let total = offer.total;
    let count = offer.count;
    let full = format!("{total} {unit}  /  {count}");
    if c.fits(&full, area, 11, 4) {
        return full;
    }
    let compact = format!("{total} {short}/{count}");
    if c.fits(&compact, area, 11, 4) {
        return compact;
    }
    format!("{} {short}/{count}", number(total))
}

fn ledger_head(c: &mut Canvas, y: i32, title: &str, detail: &str) {
    c.image("frieze", (19, y, 450, 25));
    fitted(c, title, (56, y, 145, 25), 13, GOLD, 4);
    fitted(c, detail, (205, y, 227, 25), 13, FG, 2);
}

// The left flourish on the 450-wide frieze extends to x=54.
const PRICE_COUNT: Box4 = (57, 408, 88, 31);
const CLEAR_PRICES: Box4 = (150, 409, 67, 28);

// Every pasted price is a total for a lot. Compare all per-item amounts,
// including rows outside the viewport, without guessing missing conversions.
fn ask_range(prices: &[offers::Offer], deal: &Deal) -> Option<(f64, f64, usize)> {
    let first = prices.first()?.currency;
    let unit = if prices.iter().all(|o| o.currency == first) {
        first
    } else {
        0
    };
    let (mut low, mut high) = (f64::INFINITY, 0_f64);
    for p in prices {
        let each = p.total / f64::from(p.count);
        let value = if p.currency == unit {
            each
        } else {
            each * deal.factor(p.currency)?
        };
        if !value.is_finite() || value <= 0. {
            return None;
        }
        low = low.min(value);
        high = high.max(value);
    }
    Some((low, high, unit))
}

fn range_label(prices: &[offers::Offer], deal: &Deal) -> (String, u32) {
    let Some((low, high, unit)) = ask_range(prices, deal) else {
        return (
            "Set rates in Value to compare mixed currencies.".into(),
            AMBER,
        );
    };
    let (low, high, unit) = if unit == 0 {
        let preferred = preferred_unit(low, deal);
        let factor = deal.factor(preferred).unwrap_or(1.);
        (low / factor, high / factor, preferred)
    } else {
        (low, high, unit)
    };
    let (low, high) = (number(low), number(high));
    let currency = UNITS[unit];
    let text = if prices.len() == 1 {
        format!("ASK   ·   {low} {currency} per item")
    } else if low == high {
        format!("ASKS   ·   {low} {currency} per item")
    } else {
        format!("ASK RANGE   ·   {low} – {high} {currency} per item")
    };
    (text, GOLD)
}

fn count_caption(n: usize) -> String {
    if n == 1 {
        "1 PRICE".into()
    } else {
        format!("{n} PRICES")
    }
}

impl App {
    // Use the shared editor for focus, selection and the caret. At rest the
    // amounts use larger type, with room for the longest custom rate.
    fn workshop_field(&mut self, c: &mut Canvas, area: Box4, field: Field) {
        if self.editor.as_ref().is_some_and(|e| e.field == field) {
            self.field(c, area, field);
            return;
        }
        let hot = self.hot == Act::Edit(field);
        c.image(if hot { "focus" } else { "input" }, area);
        let (x, y, w, h) = area;
        let value = self.field_value(field);
        let text = if value.is_empty() { "—" } else { &value };
        fitted(
            c,
            text,
            (x + 10, y, w - 20, h),
            17,
            if hot { GOLD } else { FG },
            5,
        );
        self.actions.push((area, Act::Edit(field)));
    }

    pub(super) fn value_panel(&mut self, c: &mut Canvas) {
        // A navigation redraw may precede the next price timer tick.
        self.market.expire(&mut self.deal, hour());
        if self.exchange_open() {
            self.exchange_view(c);
            return;
        }
        let name = self
            .item
            .as_ref()
            .map(|item| {
                if item.name.is_empty() {
                    item.base.as_str()
                } else {
                    item.name.as_str()
                }
            })
            .filter(|s| !s.is_empty())
            .unwrap_or("Stack calculator");
        let league = if self.test {
            "Worked example"
        } else {
            &self.profile.league
        };
        let league_width = (110..=178)
            .step_by(4)
            .find(|&w| c.fits(league, (465 - w, 104, w, 30), 13, 2))
            .unwrap_or(178);
        let item_box = (23, 104, 434 - league_width, 30);
        let league_box = (465 - league_width, 104, league_width, 30);
        let name = caption(c, name, item_box, 4);
        let league = caption(c, league, league_box, 2);
        fitted(c, &name, item_box, 19, GOLD, 4);
        fitted(c, &league, league_box, 13, FG, 2);

        let unit = self.deal.unit;
        if self.wide_gem_filters() {
            ledger_head(c, 136, "STACK PRICE", "");
            fitted(c, "Gem rolls may vary", (225, 136, 207, 25), 13, AMBER, 6);
        } else {
            ledger_head(c, 136, "STACK PRICE", "Choose a currency");
        }
        forge::plate(c, (19, 163, 450, 61), 0);
        for (count, x, label) in [
            (true, 27, "Items in stack".to_owned()),
            (false, 255, format!("Total in {}", UNITS[unit])),
        ] {
            c.text(label, (x, 165, 206, 21), 14, DUST, 5);
            self.workshop_field(c, (x, 187, 206, 32), Field::Deal(count));
        }
        c.fill((243, 169, 1, 49), LINE);
        c.fill((244, 169, 1, 49), 0x19100c);
        for (i, label) in UNITS.iter().enumerate() {
            let x = 19 + 152 * i as i32;
            let action = Act::Tender(i);
            let area = (x, 227, 146, 40);
            let active = unit == i;
            let hot = self.hot == action;
            c.image(if active { "row2" } else { "row1" }, area);
            c.frame(area, if active || hot { LINE } else { 0x403830 });
            let icon = c.item_icon(label, (x + 14, 232, 30, 30));
            c.text(
                label,
                if icon { (x + 47, 227, 90, 40) } else { area },
                15,
                if active || hot { GOLD } else { FG },
                5,
            );
            self.actions.push((area, action));
        }

        let progress = self.market.timer.label();
        let source = if self.market.pending.is_some() {
            &progress
        } else if self.market.status.is_empty() {
            "Manual rates"
        } else {
            &self.market.status
        };
        ledger_head(c, 273, "EXCHANGE RATES", source);
        forge::plate(c, (19, 300, 450, 62), 0);
        for (divine, x, label) in [
            (false, 27, "Exalted per Chaos"),
            (true, 255, "Exalted per Divine"),
        ] {
            c.text(label, (x, 302, 206, 22), 14, DUST, 5);
            self.workshop_field(c, (x, 325, 206, 32), Field::Rate(divine));
        }
        c.fill((243, 306, 1, 49), LINE);
        c.fill((244, 306, 1, 49), 0x19100c);

        c.image("frieze", (19, 368, 450, 26));
        c.text("CURRENCY", (56, 368, 96, 26), 12, GOLD, 4);
        c.text("PER ITEM", (160, 368, 126, 26), 12, GOLD, 6);
        c.text("STACK TOTAL", (304, 368, 128, 26), 12, GOLD, 6);
        let editing = self
            .editor
            .as_ref()
            .is_some_and(|e| matches!(e.field, Field::Deal(_) | Field::Rate(_)));
        let mut partial = false;
        for (i, label) in UNITS.iter().enumerate() {
            let y = 396 + 44 * i as i32;
            let primary = i == unit;
            if primary {
                c.image("row2", (19, y, 450, 43));
            } else {
                forge::row(c, (19, y, 450, 43), i);
            }
            let icon = c.item_icon(label, (34, y + 6, 30, 30));
            for x in [148, 295] {
                c.fill((x, y + 7, 1, 29), if primary { LINE } else { 0x45505a });
            }
            c.text(
                label,
                if icon {
                    (69, y, 76, 42)
                } else {
                    (40, y, 102, 42)
                },
                15,
                if primary { GOLD } else { FG },
                4,
            );
            let values = if editing { None } else { self.deal.amounts(i) };
            partial |= values.is_none();
            for (idx, area) in [(0, (156, y, 130, 42)), (1, (304, y, 128, 42))] {
                if let Some((each, total)) = values {
                    fitted(
                        c,
                        &number(if idx == 0 { each } else { total }),
                        area,
                        if primary { 21 } else { 18 },
                        if primary { GOLD } else { FG },
                        6,
                    );
                } else {
                    c.text("—", area, 16, DUST, 2);
                }
            }
        }
        let (hint, ink) = if partial {
            (
                "Enter the missing rates to convert the other currencies.",
                DUST,
            )
        } else {
            (
                "Conversions use your rates. ≈ marks a rounded amount.",
                DUST,
            )
        };
        let (compare, tint) = self.market.compare(&self.deal);
        self.line(c, 530);
        if let Some((prompt, color)) = self.market.input_hint(&self.deal, editing) {
            fitted(c, prompt, (24, 535, 440, 30), 14, color, 1);
        } else if compare.is_empty() {
            fitted(c, hint, (24, 535, 440, 30), 14, ink, 1);
        } else {
            let area = (23, 535, 442, 30);
            if !c.fits(&compare, area, 12, 5) {
                if let Some((price, remainder)) = compare.split_once("   ·   ") {
                    fitted(c, price, (23, 534, 442, 17), 13, FG, 5);
                    fitted(c, remainder, (23, 551, 442, 18), 13, tint, 5);
                } else {
                    fitted(c, &compare, area, 15, tint, 5);
                }
            } else {
                fitted(c, &compare, area, 15, tint, 5);
            }
        }
        self.value_nav(c, false);
    }

    fn value_nav(&mut self, c: &mut Canvas, exchange: bool) {
        self.btn(
            c,
            (19, 572, 143, 36),
            "‹  Price check",
            false,
            Act::ReturnPrice,
        );
        self.btn(
            c,
            (167, 572, 142, 36),
            if exchange { "Calculator" } else { "Exchange" },
            false,
            Act::ExchangeMode(!exchange),
        );
        self.btn(c, (314, 572, 155, 36), "Hourly rates", true, Act::Hourly);
    }

    #[cfg(test)]
    pub(super) fn value_preview(&mut self, path: &Path) {
        let mut app = App::new(true);
        let input="Item Class: Socketable Items\nRarity: Currency\nGreater Body Rune\n--------\nStack Size: 5/10";
        app.item = trade::parse(input).ok();
        app.deal.reset_order(quantity(input));
        app.deal.currency(2);
        app.deal.set(false, "1");
        app.deal.set_rate(false, "8");
        app.deal.set_rate(true, "240");
        app.page = Page::Value;
        app.locked = true;
        let mut out = Canvas::new(488, 658, 1.).unwrap();
        app.render(&mut out);
        out.save(&path.join("Value.png"));
    }
}

// User-initiated exchange history and local price comparisons.
struct Digest {
    hour: i64,
    rates: Result<exchange::Rates, String>,
    quote: Option<Result<exchange::Quote, String>>,
}
// Price Check reads a tagged ask from the same tooltip. Never treat item
// modifiers, arbitrary note text or repeated price tags as a quoted price.
fn tagged_ask(text: &str) -> Option<offers::Offer> {
    let mut lines = text.lines().map(|s| {
        s.trim_matches(|c: char| c.is_whitespace() || matches!(c, '\u{200b}' | '\u{feff}'))
    });
    let is_note =
        |s: &str| s.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("note:")) || s.starts_with('~');
    let line = lines.find(|s| is_note(s))?;
    // Don't detach a wrapped denominator when extracting the note from
    // surrounding item stats. Apply the same lot guard as a pasted list.
    if lines.any(|s| is_note(s) || offers::fragment(&s.to_ascii_lowercase())) {
        return None;
    }
    let normalized = line.to_ascii_lowercase();
    let tag = normalized
        .strip_prefix("note:")
        .unwrap_or(&normalized)
        .trim();
    if !tag.starts_with("~price ") && !tag.starts_with("~b/o ") {
        return None;
    }
    let parsed = offers::parse(tag).ok()?;
    match parsed.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

fn eligible_item(item: &trade::Item) -> bool {
    matches!(
        item.rarity.as_str(),
        "Normal" | "Currency" | "Stackable Currency"
    ) && item.identified
        && !item.corrupted
        && !item.is_gem()
        && exchange::supports(&item.base)
}

// The process has one shared, hour-keyed snapshot. A visible panel never
// blocks on its mutex, nor even starts a cache reader before an explicit lookup.
use std::sync::atomic::{AtomicI64, Ordering};
static REQUEST_HOUR: AtomicI64 = AtomicI64::new(-1);

// WinHTTP timeouts apply to individual operations. Bound the entire UI
// wait independently, including time waiting for a shared snapshot.
const MAX_WAIT: u64 = 30;
const WAIT_ERROR: &str = "Timed out after 30s. Retry or use manual rates.";
#[derive(Default)]
struct RequestTimer {
    start: Option<std::time::Instant>,
    requested: i64,
    seconds: u64,
}
impl RequestTimer {
    fn begin(&mut self, now: i64) {
        *self = Self {
            start: Some(std::time::Instant::now()),
            requested: now,
            seconds: 0,
        };
    }
    fn tick(&mut self) -> bool {
        let s = self.start.map_or(0, |t| t.elapsed().as_secs());
        let changed = s != self.seconds;
        self.seconds = s;
        changed
    }
    fn label(&self) -> String {
        format!("{}  ·  {}s", crate::http::activity(), self.seconds)
    }
}
#[derive(Default)]
struct CheckPrice {
    timer: RequestTimer,
    prepared: bool,
    ask: Option<offers::Offer>,
    base: Option<String>,
    pending: Option<std::sync::mpsc::Receiver<Result<exchange::Quote, String>>>,
    explicit: bool,
    period: Option<i64>,
    quote: Option<exchange::Quote>,
    notice: String,
}

impl CheckPrice {
    fn fetch(&mut self, league: String, explicit: bool) {
        let Some(name) = self.base.clone() else {
            return;
        };
        let now = hour();
        if !explicit && REQUEST_HOUR.load(Ordering::Relaxed) != now {
            return;
        }
        if self.pending.is_some() && (self.explicit || !explicit) {
            return;
        }
        let (send, recv) = std::sync::mpsc::channel();
        self.timer.begin(now);
        self.pending = Some(recv);
        self.explicit = explicit;
        self.period = Some(now);
        self.quote = None;
        self.notice.clear();
        // A user click supersedes any pending cache read. Item and league
        // changes drop this receiver, so late replies cannot reach a new item.
        if std::thread::Builder::new()
            .name("price-reference".into())
            .spawn(move || {
                if hour() != now {
                    return;
                }
                let result = if explicit {
                    exchange::retry();
                    REQUEST_HOUR.store(now, Ordering::Relaxed);
                    exchange::quote(&league, &name)
                } else {
                    exchange::cached_item(&league, &name, now)
                };
                let _ = send.send(result);
            })
            .is_err()
        {
            self.pending = None;
            if explicit {
                self.notice = "Could not start the hourly lookup.".into();
            }
        }
    }

    fn poll(&mut self, now: i64) -> bool {
        if self.period.is_some_and(|p| p != now) {
            self.pending = None;
            self.period = None;
            self.quote = None;
            self.notice = "Previous hour expired. Check again for a newer price.".into();
            return true;
        }
        let Some(rx) = &self.pending else {
            return false;
        };
        let reply = match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                let redraw = self.timer.tick();
                if self.timer.seconds < MAX_WAIT {
                    return redraw;
                }
                Err(WAIT_ERROR.into())
            }
            Err(_) => Err("Hourly price unavailable.".into()),
            Ok(r) => r,
        };
        self.pending = None;
        match reply {
            Ok(q) => self.quote = Some(q),
            Err(e) if self.explicit => self.notice = e,
            Err(_) => {
                self.period = None;
                return false;
            }
        }
        true
    }
}

// Use the same anchor as the exchange quote. Direct markets can differ,
// so do not sum them or select a different anchor for a larger stack.
fn quote_amounts(q: &exchange::Quote, count: u32) -> [Option<f64>; 3] {
    [q.exalted, q.chaos, q.divine].map(|v| {
        v.map(|v| v * f64::from(count))
            .filter(|v| v.is_finite() && *v > 0.)
    })
}

fn reference(base: &str, mut values: [Option<f64>; 3]) -> Option<(f64, &'static str)> {
    // Showing a player the price of one Divine as one Divine isn't useful.
    if let Some(i) = ["Exalted Orb", "Chaos Orb", "Divine Orb"]
        .iter()
        .position(|name| base.trim().eq_ignore_ascii_case(name))
    {
        values[i] = None;
    }
    let i = crate::stash_market::preferred(values);
    Some((values[i]?, UNITS[i]))
}

fn unit_reference(base: &str, q: &exchange::Quote) -> Option<(f64, &'static str)> {
    reference(base, quote_amounts(q, 1))
}

fn equivalent_line(values: [Option<f64>; 3]) -> Option<String> {
    let labels: Vec<_> = values
        .into_iter()
        .zip(SHORT)
        .filter_map(|(v, unit)| {
            let n = v.filter(|n| n.is_finite() && *n > 0.)?;
            Some(format!(
                "{} {unit}",
                number(n).trim_start_matches('≈').trim()
            ))
        })
        .collect();
    (labels.len() >= 2).then(|| format!("≈ {}", labels.join("   ·   ")))
}

fn preferred_unit(ex: f64, deal: &Deal) -> usize {
    crate::stash_market::preferred(crate::stash_market::amounts(ex, deal.basis()))
}

fn ask_label(offer: offers::Offer) -> String {
    let unit = UNITS[offer.currency];
    if offer.count == 1 {
        format!("Item note   ·   {} {unit} asking price", offer.total)
    } else {
        format!(
            "Item note  ·  {} {unit} for {}  ·  {} each",
            offer.total,
            offer.count,
            number(offer.total / f64::from(offer.count))
        )
    }
}

#[derive(Default)]
pub(super) struct Market {
    check: CheckPrice,
    board: exchange_view::Board,
    timer: RequestTimer,
    estimate: estimate::State,
    pending: Option<std::sync::mpsc::Receiver<Digest>>,
    hour: Option<i64>,
    auto: [bool; 2],
    quote: Option<exchange::Quote>,
    status: String,
    pub(super) prices: Vec<offers::Offer>,
    start: usize,
}
fn hour() -> i64 {
    chrono::Utc::now().timestamp().div_euclid(3600)
}
impl Market {
    pub(super) fn manual(&mut self, divine: bool) {
        self.pending = None;
        self.start = 0;
        self.auto[usize::from(divine)] = false;
        self.quote = None;
        self.status = if self.auto.contains(&true) {
            "Custom + hourly rates"
        } else {
            self.hour = None;
            "Custom rates"
        }
        .into();
    }
    pub(super) fn clear_prices(&mut self) {
        self.prices.clear();
        self.start = 0;
    }
    pub(super) fn change_item(&mut self) {
        self.check = CheckPrice::default();
        self.board = exchange_view::Board::default();
        self.estimate = estimate::State::Inactive;
        self.pending = None;
        self.quote = None;
        self.clear_prices();
        if !self.auto.contains(&true) {
            self.hour = None;
            self.status.clear();
        }
    }
    pub(super) fn set_prices(&mut self, rows: Vec<offers::Offer>) {
        self.prices = rows;
        self.start = 0;
    }
    pub(super) fn scroll(&mut self, n: i32) {
        self.start = self
            .start
            .saturating_add_signed(n as isize)
            .min(self.prices.len().saturating_sub(4));
    }
    fn expire(&mut self, deal: &mut Deal, now: i64) -> bool {
        if self.hour.is_none_or(|h| h == now) {
            return false;
        }
        self.clear_hourly(deal);
        true
    }
    fn clear_hourly(&mut self, deal: &mut Deal) {
        if self.auto.contains(&true) {
            self.start = 0;
        }
        for (auto, rate) in self.auto.iter_mut().zip(&mut deal.rates) {
            if *auto {
                *rate = None;
                *auto = false;
            }
        }
        self.quote = None;
        self.hour = None;
        self.status = "Refresh hourly rates".into();
    }
    fn receive(&mut self, deal: &mut Deal, msg: Digest, now: i64) {
        if msg.hour != now {
            self.clear_hourly(deal);
            return;
        }
        let quote = msg.quote.and_then(Result::ok);
        let rates = match msg.rates {
            Ok(v) => v,
            Err(e) => {
                self.clear_hourly(deal);
                if let Some(q) = quote.filter(|q| q.volume.is_some()) {
                    // The reader checked the cache timestamp. Leave manual
                    // currency rates intact and expire the item next hour.
                    self.status = format!("Partial  ·  {}", q.period);
                    self.hour = Some(now);
                    self.quote = Some(q);
                } else {
                    self.status = e;
                }
                return;
            }
        };
        // A clock boundary can fall between the currency and item lookups.
        // Reject the entire result before replacing any manual conversions.
        if quote.as_ref().is_some_and(|q| q.period != rates.period) {
            self.clear_hourly(deal);
            return;
        }
        self.quote = quote;
        self.auto = [true; 2];
        deal.rates = [
            Some(rates.exalted_per_chaos),
            Some(rates.exalted_per_divine),
        ];
        self.hour = Some(now);
        self.status = rates.period;
        self.start = 0;
    }
    fn reference(&self, now: i64) -> Option<&exchange::Quote> {
        // A user-requested Price Check supersedes a previous Value reference.
        // Keep the calculator's rates and order intact on failure.
        let check = &self.check;
        if check.explicit && check.period == Some(now) {
            return check.quote.as_ref();
        }
        self.quote
            .as_ref()
            .filter(|_| self.hour == Some(now))
            .or_else(|| check.quote.as_ref().filter(|_| check.period == Some(now)))
    }
    fn input_hint(&self, d: &Deal, editing: bool) -> Option<(&'static str, u32)> {
        if editing {
            Some(("Press Enter to apply your change.", DUST))
        } else if d.count == 0 {
            Some(("Enter the number of items in this stack.", AMBER))
        } else if d.total.is_none() {
            Some(("Enter the total price for the entire stack.", FG))
        } else if self.pending.is_some() {
            Some(("Checking hourly rates…", DUST))
        } else {
            None
        }
    }
    fn compare(&self, d: &Deal) -> (String, u32) {
        // A manual edit clears Calculator's comparison. While enabled,
        // respect any newer explicit refresh, including a pending or failed one.
        let enabled_hour = self.hour.filter(|_| self.quote.is_some());
        let Some(q) = enabled_hour.and_then(|h| self.reference(h)) else {
            return (String::new(), DUST);
        };
        let rate = [q.exalted, q.chaos, q.divine][d.unit];
        let volume = q.volume.map_or_else(|| "—".into(), |v| format!("{v:.0}"));
        let Some(price) = rate.filter(|x| *x > 0.) else {
            return (
                format!("Volume {volume}   ·   No {} price", UNITS[d.unit]),
                AMBER,
            );
        };
        let (change, color) = match d.amounts(d.unit) {
            Some((each, _)) => {
                let pct = (each / price - 1.) * 100.;
                if pct.abs() < 1. {
                    ("Within 1%".into(), GREEN)
                } else if pct > 0. {
                    (format!("{}% above", number(pct.round())), AMBER)
                } else {
                    (format!("{:.0}% below", -pct), AMBER)
                }
            }
            None => ("per item".into(), DUST),
        };
        (
            format!(
                "{} {}   ·   Volume {volume}   ·   {change}",
                number(price),
                UNITS[d.unit]
            ),
            color,
        )
    }
}
impl App {
    pub(super) fn load_rates(&mut self) {
        if self.page == Page::Value && self.exchange_open() {
            self.request_exchange();
            return;
        }
        if self.market.pending.is_some() || self.test {
            return;
        }
        self.locked = true;
        let league = self.profile.league.clone();
        if self.page == Page::Check {
            // Price Check never changes the order or manual conversions.
            self.prepare_check_price();
            if self.market.check.base.is_some() {
                self.market.check.fetch(league, true);
            }
            return;
        }
        let base = self
            .item
            .as_ref()
            .filter(|item| eligible_item(item))
            .map(|v| v.base.clone());
        // The Value panel supersedes an earlier reference-only lookup.
        self.market.check.pending = None;
        self.market.check.quote = None;
        self.market.check.period = None;
        self.market.check.notice.clear();
        exchange::retry();
        self.begin_order(league, base);
    }

    fn begin_order(&mut self, league: String, base: Option<String>) {
        let (send, recv) = std::sync::mpsc::channel();
        let current = hour();
        // Never revive a previous comparison after a failed or disconnected refresh.
        self.market.quote = None;
        self.market.timer.begin(current);
        self.market.pending = Some(recv);
        if std::thread::Builder::new()
            .name("exchange".to_string())
            .spawn(move || {
                REQUEST_HOUR.store(current, Ordering::Relaxed);
                let (rates, quote) =
                    exchange::order(&league, base.as_deref()).unwrap_or_else(|e| (Err(e), None));
                let _ = send.send(Digest {
                    hour: current,
                    rates,
                    quote,
                });
            })
            .is_err()
        {
            self.market.pending = None;
            self.market.status = "Unable to start exchange lookup.".into();
        }
    }
    pub(super) fn update_rates(&mut self) -> bool {
        let wait = self.refresh_pace.remaining(Instant::now());
        let redraw = wait != self.refresh_wait && self.page == Page::Check;
        self.refresh_wait = wait;
        let priced = self.market.estimate.poll() | self.live.poll() | redraw;
        let m = &mut self.market;
        if m.hour.is_none()
            && m.pending.is_none()
            && m.check.period.is_none()
            && m.board.custom.period.is_none()
        {
            return priced;
        }
        let now = hour();
        let changed =
            priced | m.check.poll(now) | m.board.custom.poll(now) | m.expire(&mut self.deal, now);
        if m.pending.is_some() && m.timer.start.is_some() && m.timer.requested != now {
            m.pending = None;
            m.clear_hourly(&mut self.deal);
            return true;
        }
        let Some(rx) = &m.pending else { return changed };
        let msg = rx.try_recv();
        if matches!(msg, Err(std::sync::mpsc::TryRecvError::Empty)) {
            let redraw = m.timer.tick();
            if m.timer.seconds < MAX_WAIT {
                return changed || redraw;
            }
            m.pending = None;
            m.status = WAIT_ERROR.into();
            return true;
        }
        m.pending = None;
        match msg {
            Ok(v) => m.receive(&mut self.deal, v, now),
            Err(_) => m.status = "Exchange unavailable.".into(),
        }
        true
    }
    pub(super) fn clear_pasted_prices(&mut self) {
        // Replacing the list can reuse a row index for an unrelated offer.
        if matches!(
            self.hot,
            Act::PastePrices | Act::ClearPrices | Act::LoadPrice(_)
        ) {
            self.hot = Act::Noop;
        }
        self.market.clear_prices();
        if self.deal.pasted_total {
            self.deal.reset_order(self.item_count);
        }
    }
    pub(super) fn replace_prices(&mut self, result: Result<Vec<offers::Offer>, String>) -> String {
        self.clear_pasted_prices();
        match result {
            Ok(prices) => {
                self.market.set_prices(prices);
                String::new()
            }
            Err(reason) => reason,
        }
    }
    fn wide_gem_filters(&self) -> bool {
        self.item
            .as_ref()
            .is_some_and(|item| item.is_gem() && !item.gem_exact(self.strict))
    }
    fn price_heading(&self, converted: bool) -> (&'static str, u32) {
        if self.wide_gem_filters() {
            ("GEM ROLLS MAY VARY", AMBER)
        } else if converted {
            ("ASK / QTY · LOWEST FIRST", DUST)
        } else {
            ("COPIED ORDER", DUST)
        }
    }
    pub(super) fn select_offer(&mut self, i: usize) {
        if let Some(p) = self.market.prices.get(i) {
            self.hot = Act::Noop;
            self.deal.unit = p.currency;
            self.deal.count = p.count;
            self.deal.total = Some(p.total);
            self.deal.pasted_total = true;
            self.open_value_mode(false);
            self.change(Page::Value);
        }
    }
    // Only a user check starts this lookup. Rare item rolls remain local.
    // Fetch currency ratios from the shared hourly snapshot, without asking
    // for an item, forcing a cache retry, or replacing a manual conversion.
    pub(super) fn auto_exchange(&mut self) {
        if self.test || self.market.pending.is_some() {
            return;
        }
        let Some(item) = self.item.as_ref() else {
            return;
        };
        if item.rarity == "Rare"
            && item.identified
            && !item.is_gem()
            && self
                .profile
                .league
                .trim()
                .eq_ignore_ascii_case(estimate::LEAGUE)
        {
            self.market.expire(&mut self.deal, hour());
            if self.deal.rates() == [None; 2] {
                self.begin_order(self.profile.league.clone(), None);
            }
            return;
        }
        if !eligible_item(item) {
            return;
        }
        let check = &mut self.market.check;
        let now = hour();
        if (check.period == Some(now) && (check.pending.is_some() || check.quote.is_some()))
            || (self.market.hour == Some(now) && self.market.quote.is_some())
        {
            return;
        }
        check.base = self.item.as_ref().map(|t| t.base.clone());
        check.fetch(self.profile.league.clone(), true);
    }
    #[cfg(test)]
    pub(super) fn preview_estimate(&mut self) {
        self.market.estimate =
            estimate::State::begin(&self.inspect_text, &self.profile.league, true);
    }
    fn prepare_check_price(&mut self) {
        let check = &mut self.market.check;
        if check.prepared {
            return;
        }
        check.prepared = true;
        check.ask = tagged_ask(&self.inspect_text);
        if self
            .item
            .as_ref()
            .is_some_and(|item| item.rarity == "Rare" && item.identified && !item.is_gem())
            && matches!(self.market.estimate, estimate::State::Inactive)
        {
            // Fixtures can opt into a real numeric preview with preview_estimate.
            // Otherwise avoid starting workers in isolated UI tests.
            self.market.estimate = if self.test {
                estimate::State::NoMatch
            } else {
                estimate::State::begin(&self.inspect_text, &self.profile.league, false)
            };
        }
        if let Some(item) = self.item.as_ref().filter(|item| eligible_item(item)) {
            check.base = Some(item.base.clone());
            if !self.test
                && check.pending.is_none()
                && self.market.quote.is_none()
                && self.market.pending.is_none()
            {
                check.fetch(self.profile.league.clone(), false);
            }
        }
    }

    fn live_eligible(&self) -> bool {
        self.item.as_ref().is_some_and(|item| {
            item.identified
                && !item.is_gem()
                && !item.base.trim().is_empty()
                && match item.rarity.as_str() {
                    "Rare" => true,
                    "Magic" | "Unique" => {
                        matches!(
                            item.category.split('.').next(),
                            Some("weapon" | "armour" | "accessory" | "jewel" | "flask" | "charm")
                        ) && (item.rarity != "Unique" || !item.name.trim().is_empty())
                    }
                    _ => false,
                }
        })
    }

    pub(super) fn toggle_live(&mut self, refresh: bool) {
        use listings::State;
        if !refresh && !matches!(self.live, State::Inactive) {
            self.hot = Act::Noop;
            self.live = State::Inactive;
            return;
        }
        if !self.live_eligible() || matches!(self.live, State::Working(_)) {
            return;
        }
        let remaining = self.refresh_pace.remaining(Instant::now());
        if remaining > 0 {
            self.note = format!("Listings paused for {remaining}s. View matches is available.");
            return;
        }
        if self.item.as_ref().is_some_and(|v| {
            v.rows
                .iter()
                .any(|r| r.enabled && matches!(r.effective(self.strict),(Some(l),Some(h)) if l>h))
        }) {
            self.note = "A minimum exceeds its maximum.".into();
            return;
        }
        if let Some(query) = self.search_query() {
            self.market.expire(&mut self.deal, hour());
            let [chaos, divine] = self.deal.rates();
            let next = State::begin(query, self.profile.league.clone(), chaos, divine, self.test);
            // Count only a manual refresh that started a worker, including
            // a click that committed a new roll and invalidated old results.
            if refresh && matches!(next, State::Working(_)) {
                self.refresh_pace.accepted(Instant::now());
            }
            if let (State::Ready(_), State::Notice(msg)) = (&self.live, &next) {
                self.note = msg.clone();
                return;
            }
            self.hot = Act::Noop;
            self.live = next;
        }
    }

    fn live_message(c: &mut Canvas, message: &str, hint: &str, ink: u32) {
        c.image("row2", (21, 442, 446, 27));
        c.text("LIVE LISTINGS", (30, 442, 425, 27), 13, GOLD, 4);
        c.image("lens", (34, 495, 36, 36));
        let area = (81, 479, 375, 39);
        let style = if c.fits(message, area, 14, 4) { 4 } else { 20 };
        fitted(c, message, area, 14, ink, style);
        fitted(c, hint, (81, 519, 375, 25), 13, FG, 0);
    }

    fn live_row(c: &mut Canvas, i: usize, row: &listings::Listing, basis: [Option<f64>; 3]) {
        let y = 470 + i as i32 * 30;
        c.image(if i % 2 == 0 { "row0" } else { "row1" }, (21, y, 446, 30));
        // The gold ask is always the seller's. Show another useful unit
        // beside it, even when the original ask is thousands of Exalted.
        let equivalent = row.exalted.and_then(|v| {
            let mut values = crate::stash_market::amounts(v, basis);
            if let Some(index) = UNITS
                .iter()
                .position(|unit| unit.eq_ignore_ascii_case(&row.currency))
            {
                values[index] = None;
            }
            let i = crate::stash_market::preferred(values);
            let amount = values[i]?;
            if amount < 1. && row.currency == "exalted" {
                return None;
            }
            Some(format!(
                "≈ {} {}",
                number(amount).trim_start_matches('≈').trim(),
                SHORT[i]
            ))
        });
        // Keep ordinary rows on one baseline. Give the full width back to
        // long modifiers and prices instead of shrinking a whole page.
        let name = (30, y, 100, 30);
        let detail = (138, y, 165, 30);
        let converted = (314, y, 65, 30);
        let ask = (386, y, 70, 30);
        let comparison = 0xc6c2ec;
        let mod_ink = 0xd4c8b4;
        if c.fits(&row.title, name, 13, 4)
            && c.fits(&row.detail, detail, 12, 0)
            && c.fits(&row.price_label, ask, 13, 6)
            && equivalent
                .as_ref()
                .is_none_or(|s| c.fits(s, converted, 12, 2))
        {
            fitted(c, &row.title, name, 14, FG, 4);
            fitted(c, &row.detail, detail, 13, mod_ink, 0);
            c.fill((308, y + 7, 1, 16), 0x59432d);
            if let Some(ex) = equivalent {
                fitted(c, &ex, converted, 13, comparison, 2);
            }
            fitted(c, &row.price_label, ask, 14, GOLD, 6);
            return;
        }

        // The upper and lower line centres are 13 px apart, with matching
        // baselines on both sides and clearance from the horizontal rules.
        let price_w = if c.fits(&row.price_label, (332, y, 124, 30), 12, 6) {
            124
        } else {
            210
        };
        let double = equivalent.is_some() || !row.detail.is_empty();
        let h = if double { 17 } else { 30 };
        let title_area = (30, y, 414 - price_w, h);
        let title = caption(c, &row.title, (30, y, title_area.2, 30), 4);
        fitted(c, &title, title_area, 13, FG, 4);
        let area = (456 - price_w, y, price_w, h);
        fitted(c, &row.price_label, area, 13, GOLD, 6);
        if !double {
            return;
        }
        // A short conversion should not force a cut through a modifier's
        // condition. Leave ten pixels clear before the converted amount.
        let width = if let Some(ex) = equivalent {
            let w = [56, 72, 88, 104, 124]
                .into_iter()
                .find(|&w| c.fits(&ex, (456 - w, y, w, 30), 12, 2))
                .unwrap_or(124);
            fitted(c, &ex, (456 - w, y + 13, w, 17), 12, comparison, 2);
            416 - w
        } else {
            426
        };
        let area = (30, y + 13, width, 17);
        if c.fits(&row.detail, area, 11, 0) {
            fitted(c, &row.detail, area, 12, mod_ink, 0);
        } else {
            let detail = caption(c, &row.detail, (30, y, width, 30), 0);
            fitted(c, &detail, area, 12, mod_ink, 0);
        }
    }

    fn live_summary(&mut self, c: &mut Canvas) -> bool {
        use listings::State;
        match &mut self.live {
            State::Inactive => return false,
            State::Working(_) => Self::live_message(
                c,
                "Checking current asking prices…",
                "View matches opens this search in your browser.",
                FG,
            ),
            State::Notice(msg) => Self::live_message(
                c,
                msg,
                if msg == listings::COMPLEX {
                    "Uncheck a roll or open View matches to keep them all."
                } else {
                    "Refresh runs one check. No automatic retries."
                },
                AMBER,
            ),
            State::Ready(q) => {
                q.reprice(self.deal.rates());
                let pages = q.items.len().div_ceil(listings::PAGE_SIZE);
                let offset = q.page * listings::PAGE_SIZE;
                c.image("row2", (21, 442, 446, 27));
                let area = (30, 442, if pages > 1 { 302 } else { 426 }, 27);
                let median = if q.unit == "Exalted" {
                    format!(
                        "Median {}",
                        crate::stash_market::display(q.median, self.deal.basis())
                    )
                } else {
                    format!("Median {} {}", number(q.median), q.unit)
                };
                let noun = if q.priced_count == 1 { "ask" } else { "asks" };
                let headline = format!("{median}  ·  {} sampled {noun}", q.priced_count);
                fitted(c, &headline, area, 14, GOLD, 4);
                if pages > 1 {
                    for (x, step, label, enabled) in [
                        (340, -1, "‹", q.page > 0),
                        (426, 1, "›", q.page + 1 < pages),
                    ] {
                        let action = Act::LivePage(step);
                        let area = (x, 443, 34, 25);
                        if enabled {
                            self.actions.push((area, action));
                        }
                        let plate = if !enabled {
                            "input"
                        } else if self.hot == action {
                            "select"
                        } else {
                            "field"
                        };
                        c.image(plate, (x + 2, 445, 30, 21));
                        c.text(
                            label,
                            (x, 441, 34, 25),
                            20,
                            if enabled { GOLD } else { LINE },
                            5,
                        );
                    }
                    c.text(
                        format!("{} / {}", q.page + 1, pages),
                        (375, 443, 50, 25),
                        14,
                        FG,
                        1,
                    );
                }
                for (i, row) in q
                    .items
                    .iter()
                    .skip(offset)
                    .take(listings::PAGE_SIZE)
                    .enumerate()
                {
                    Self::live_row(c, i, row, self.deal.basis());
                }
            }
        }
        true
    }

    fn rare_summary(&self, c: &mut Canvas) -> bool {
        use estimate::State;
        let msg = match &self.market.estimate {
            State::Inactive => return false,
            State::OtherLeague => "Estimates cover Conquerors of Wraeclast only",
            State::NoMatch => "Too few comparable rolls for an estimate",
            State::Working(_) => "Comparing similar items…",
            State::Ready(q) => {
                let fmt = |v: f64| {
                    if !(0.01..1e9).contains(&v) {
                        number(v).trim_start_matches('≈').trim().to_string()
                    } else if v >= 100. {
                        format!("{v:.0}")
                    } else {
                        let decimals = if v >= 10. { 1 } else { 2 };
                        format!("{v:.decimals$}")
                            .trim_end_matches('0')
                            .trim_end_matches('.')
                            .to_string()
                    }
                };
                // Keep the median and both quartiles in one denomination.
                // Decide from the full-precision median, never rounded text.
                let equivalent = crate::stash_market::amounts(q.median, self.deal.basis());
                let i = crate::stash_market::preferred(equivalent);
                let factor = self.deal.factor(i).unwrap_or(1.);
                let median = format!("{} {}", fmt(q.median / factor), UNITS[i]);
                let range = format!("{} – {}", fmt(q.low / factor), fmt(q.high / factor));
                let icon = c.item_icon(UNITS[i], (36, 476, 27, 27));
                let label = if icon {
                    (70, 472, 162, 36)
                } else {
                    (34, 472, 199, 36)
                };
                c.text("ESTIMATED PRICE", (35, 448, 195, 23), 13, DUST, 4);
                fitted(c, &median, label, 21, GOLD, 4);
                c.fill((239, 453, 1, 54), LINE);
                fitted(
                    c,
                    &format!("MIDDLE 50%  ·  {}", UNITS[i].to_ascii_uppercase()),
                    (251, 448, 203, 23),
                    12,
                    DUST,
                    6,
                );
                fitted(c, &range, (251, 472, 203, 36), 19, FG, 6);
                c.fill((34, 509, 420, 1), LINE);
                let hint = if let Some(ask) = self.market.check.ask {
                    ask_label(ask)
                } else {
                    let source = if self.market.pending.is_some() {
                        "Fetching rates…"
                    } else if self.market.auto == [true; 2] {
                        "Hourly rates"
                    } else if self.deal.rates != [None; 2] {
                        "Custom rates"
                    } else {
                        "Exalted only"
                    };
                    format!("StashSage   ·   {} similar items   ·   {source}", q.count)
                };
                if let Some(line) = equivalent_line(equivalent) {
                    fitted(c, &line, (28, 510, 432, 25), 15, FG, 5);
                    fitted(c, &hint, (30, 535, 428, 22), 13, DUST, 1);
                } else {
                    fitted(c, &hint, (30, 518, 428, 34), 14, DUST, 5);
                }
                return true;
            }
        };
        c.image("lens", (35, 459, 34, 34));
        fitted(c, msg, (81, 449, 377, 32), 16, GOLD, 4);
        c.text(
            "View matches opens the official trade search.",
            (81, 480, 377, 23),
            13,
            FG,
            0,
        );
        c.fill((34, 512, 420, 1), LINE);
        let hint = self
            .market
            .check
            .ask
            .map(ask_label)
            .unwrap_or_else(|| "Select the rolls you want to match above.".to_string());
        fitted(c, &hint, (29, 518, 430, 34), 14, DUST, 1);
        true
    }
    fn price_summary(&self, c: &mut Canvas, base: &str) {
        if self.rare_summary(c) {
            return;
        }
        let check = &self.market.check;
        let now = hour();
        let quote = self.market.reference(now);
        let mut hint = "View matches for current offers, or paste prices to compare.";
        let mut breakdown = None;
        let mut warning = false;
        if let (Some(name), Some(q)) = (&check.base, quote) {
            let period = format!("{}   ·   {}", q.source, q.period);
            fitted(c, &period, (33, 445, 243, 24), 13, FG, 4);
            let units = q.volume.map_or_else(
                || "Volume unknown".into(),
                |v| format!("{v:.0} units traded"),
            );
            fitted(c, &units, (279, 445, 178, 24), 13, DUST, 2);
            if let Some((price, unit)) = unit_reference(name, q) {
                let label = format!("{} {unit} each", number(price));
                let x = if c.item_icon(unit, (32, 471, 24, 24)) {
                    62
                } else {
                    33
                };
                fitted(c, &label, (x, 469, 252 - x, 32), 18, GOLD, 4);
                let stack = quote_amounts(q, self.item_count);
                breakdown = equivalent_line(stack);
                let total = match self.item_count {
                    0 => "Stack size unclear".into(),
                    1 => "Single item".into(),
                    n => reference(name, stack).map_or_else(
                        || "—".into(),
                        |(v, unit)| format!("{} {unit} for {n}", number(v)),
                    ),
                };
                fitted(c, &total, (254, 469, 203, 32), 15, FG, 6);
            } else {
                fitted(
                    c,
                    if q.volume == Some(0.) {
                        "No units traded in this hour."
                    } else {
                        "No price in Exalted, Chaos or Divine for this hour."
                    },
                    (33, 470, 422, 30),
                    14,
                    AMBER,
                    4,
                );
            }
        } else {
            c.image("lens", (35, 457, 38, 38));
            let item = self.item.as_ref().unwrap();
            let selected = item.rows.iter().filter(|r| r.enabled).count();
            let summary = match selected {
                0 => format!("{base}   ·   No affix filters"),
                1 => format!("{base}   ·   1 affix filter"),
                n => format!("{base}   ·   {n} affix filters"),
            };
            let area = (85, 450, 370, 25);
            let summary = caption(c, &summary, area, 4);
            fitted(c, &summary, area, 16, GOLD, 4);
            let progress = if self.market.pending.is_some() {
                self.market.timer.label()
            } else {
                check.timer.label()
            };
            let info = if check.base.is_some() {
                if self.market.pending.is_some() || check.explicit && check.pending.is_some() {
                    &progress
                } else if !check.notice.is_empty() {
                    warning = true;
                    &check.notice
                } else {
                    "Hourly price checks GGG’s last complete UTC hour."
                }
            } else if self.wide_gem_filters() {
                warning = true;
                "Gem filters allow different rolls."
            } else if item.is_gem() {
                "The exchange has no hourly gem prices."
            } else if matches!(item.rarity.as_str(), "Rare" | "Magic" | "Unique")
                || self.candidate.is_some()
            {
                "No hourly exchange price for this equipment."
            } else {
                "No hourly exchange price for this item."
            };
            fitted(
                c,
                info,
                (85, 475, 370, 28),
                13,
                if warning { AMBER } else { FG },
                0,
            );
            if check.base.is_none() {
                hint = "View matches opens trade. Paste prices to compare asks.";
            }
        }
        c.fill((34, 508, 420, 1), LINE);
        if let Some(line) = breakdown {
            let label = if self.item_count > 1 { "Stack" } else { "Item" };
            let area = if check.ask.is_some() {
                (26, 509, 436, 25)
            } else {
                (26, 512, 436, 43)
            };
            fitted(c, &format!("{label}   {line}"), area, 15, FG, 5);
            if let Some(offer) = check.ask {
                fitted(c, &ask_label(offer), (26, 534, 436, 23), 13, GOLD, 5);
            }
        } else if let Some(offer) = check.ask {
            fitted(c, &ask_label(offer), (26, 514, 436, 39), 15, GOLD, 5);
        } else {
            fitted(c, hint, (25, 515, 438, 37), 13, DUST, 1);
        }
    }

    pub(super) fn price_panel(&mut self, c: &mut Canvas, base: &str) {
        self.market.expire(&mut self.deal, hour());
        self.prepare_check_price();
        let list = !self.market.prices.is_empty();
        c.image("frieze", (19, 408, 450, 31));
        if list {
            fitted(
                c,
                &count_caption(self.market.prices.len()),
                PRICE_COUNT,
                13,
                GOLD,
                4,
            );
            self.btn(c, CLEAR_PRICES, "Clear", false, Act::ClearPrices);
        } else if !matches!(self.live, listings::State::Inactive) {
            let back = if matches!(self.market.estimate, estimate::State::Inactive) {
                "‹  Search"
            } else {
                "‹  Estimate"
            };
            self.btn(c, (21, 409, 196, 28), back, false, Act::Live);
            if matches!(self.live, listings::State::Working(_)) {
                c.text("Fetching…", (221, 409, 132, 28), 13, DUST, 5);
            } else if self.refresh_pace.remaining(Instant::now()) > 0 {
                let left = self.refresh_pace.remaining(Instant::now());
                c.text(
                    format!("Refresh in {left}s"),
                    (221, 409, 132, 28),
                    13,
                    AMBER,
                    5,
                );
            } else {
                self.btn(c, (221, 409, 132, 28), "Refresh", true, Act::RefreshLive);
            }
        } else if self.live_eligible() {
            self.btn(c, (21, 409, 196, 28), "Live prices", true, Act::Live);
            if !matches!(self.market.estimate, estimate::State::Inactive) {
                c.text("Rare equipment", (221, 409, 132, 28), 13, GOLD, 5);
            }
        } else if self.market.check.base.is_some() {
            self.btn(c, (21, 409, 196, 28), "Hourly price", true, Act::Hourly);
        } else {
            c.text("TRADE SEARCH", (55, 408, 160, 30), 13, GOLD, 4);
        }
        if list
            || (matches!(self.live, listings::State::Inactive)
                && matches!(self.market.estimate, estimate::State::Inactive))
        {
            self.btn(
                c,
                (221, 409, 132, 28),
                "Paste prices",
                false,
                Act::PastePrices,
            );
        }
        self.btn(
            c,
            (357, 409, 111, 28),
            "Value",
            false,
            Act::Page(Page::Value),
        );
        c.fill((19, 441, 450, 121), DARK);
        c.frame((19, 441, 450, 121), LINE);
        if !list {
            if !self.live_summary(c) {
                self.price_summary(c, base);
            }
            return;
        }
        let mut rows: Vec<_> = self
            .market
            .prices
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let each = o.total / f64::from(o.count);
                (i, each, self.deal.factor(o.currency).map(|v| each * v))
            })
            .collect();
        let converted = rows.iter().all(|r| r.2.is_some());
        if converted {
            rows.sort_by(|a, b| a.2.unwrap().total_cmp(&b.2.unwrap()));
        }
        let (range, tint) = range_label(&self.market.prices, &self.deal);
        c.image("row2", (21, 442, 444, 20));
        fitted(c, &range, (29, 442, 425, 20), 14, tint, 5);
        let (title, ink) = self.price_heading(converted);
        fitted(c, title, (29, 462, 176, 16), 11, ink, 4);
        c.text("PER ITEM", (211, 462, 127, 16), 11, DUST, 6);
        c.text("EQUIVALENT", (346, 462, 106, 16), 11, DUST, 6);
        // The scrollbar starts at x=463. A rate update may also reorder
        // the visible offers without generating a mouse move.
        let bounds = |n: usize| (21, 478 + 20 * n as i32, 442, 20);
        let visible = rows.iter().skip(self.market.start).take(4).enumerate();
        if let Act::LoadPrice(id) = self.hot {
            if !visible
                .clone()
                .any(|(n, row)| row.0 == id && hit(bounds(n), self.hover))
            {
                self.hot = Act::Noop;
            }
        }
        for (n, (id, each, ex)) in visible {
            let o = &self.market.prices[*id];
            let act = Act::LoadPrice(*id);
            let y = bounds(n).1;
            c.image(
                if self.hot == act {
                    "row3"
                } else if n % 2 == 0 {
                    "row2"
                } else {
                    "row1"
                },
                (21, y, 444, 20),
            );
            let lot_box = if c.item_icon(UNITS[o.currency], (28, y + 1, 18, 18)) {
                (54, y, 151, 20)
            } else {
                (29, y, 176, 20)
            };
            let lot = lot_label(c, o, lot_box);
            fitted(c, &lot, lot_box, 13, FG, 4);
            fitted(
                c,
                &format!("{} {}", number(*each), UNITS[o.currency]),
                (211, y, 127, 20),
                13,
                GOLD,
                6,
            );
            fitted(
                c,
                &ex.map_or_else(
                    || "Set rates".into(),
                    |v| crate::stash_market::display(v, self.deal.basis()),
                ),
                (346, y, 106, 20),
                13,
                if ex.is_some() { FG } else { AMBER },
                6,
            );
            self.actions.push((bounds(n), act));
        }
        if rows.len() > 4 {
            c.fill(
                (
                    463,
                    478 + (60 * self.market.start / (rows.len() - 4)) as i32,
                    3,
                    20,
                ),
                GOLD,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_stack_or_blank_for_uncertain_counts() {
        for s in [
            "Stack Size: 4/20",
            "Stack\u{a0}Size:\u{202f}4 / 20",
            "Sta\u{200b}ck Size: 4/20",
            "\u{feff}Stack Size: 4/20",
        ] {
            assert_eq!(quantity(s), 4);
        }
        assert_eq!(quantity("Rarity: Normal\nAmber Amulet"), 1);
        for tag in ["N\u{200b}ote: x", "~PRICE\t10", "~B/O x"] {
            assert_eq!(quantity(&format!("{tag}\nStack Size: 4/20")), 1);
            assert_eq!(
                quantity(&format!("Stack Size: 3/10\n{tag}\nStack Size: 4/20")),
                3
            );
        }
        for s in [
            "Stack Size: 21/20",
            "Stack Size: ?/10",
            "Stack Size: 1.2/5",
            "Stack Size: 0/20",
            "Stack Size: 4",
            "Stack Size: 1/10\nStack Size: 2/4",
            "Stack Size: 1000001/2000000",
        ] {
            assert_eq!(quantity(s), 0);
        }
        assert!(Deal::new(0).input(true).is_empty());
        assert!(Deal::new(MAX_ITEMS + 1).input(true).is_empty());
    }

    #[test]
    fn conversion_requires_all_relevant_rates_only() {
        let mut d = Deal::new(5);
        assert!(d.amounts(0).is_none());
        assert!(d.set(false, "1"));
        d.currency(2);
        assert_eq!(d.amounts(2), Some((0.2, 1.0)));
        assert!(d.amounts(0).is_none() && d.amounts(1).is_none());
        assert!(d.set_rate(false, "8"));
        assert!(d.amounts(1).is_none());
        assert!(d.set_rate(true, "240"));
        assert_eq!(d.amounts(0), Some((48., 240.)));
        assert_eq!(d.amounts(1), Some((6., 30.)));
        assert!(d.set_rate(false, ""));
        assert!(d.amounts(1).is_none());
        assert_eq!(d.amounts(0), Some((48., 240.)));
        assert_eq!(d.rate_input(true), "240");
    }

    #[test]
    fn cross_rates_use_consistent_direction_and_preserve_precision() {
        let mut d = Deal::new(6);
        assert!(d.set_rate(true, "100.5"));
        assert!(d.set_rate(false, "0.5"));
        assert!(d.set(false, "201"));
        d.currency(1);
        assert_eq!(d.amounts(2), Some((1. / 6., 1.)));
        assert_eq!(d.amounts(0), Some((16.75, 100.5)));
        assert_eq!(d.amounts(1), Some((33.5, 201.)));
        assert!(number(1. / 6.).starts_with('≈'));
        assert_eq!(number(100.), "100");
        assert_eq!(number(0.125), "0.125");
        assert_ne!(number(1e-24), "0");
    }

    #[test]
    fn changing_the_item_keeps_only_manual_rates() {
        let mut d = Deal::default();
        assert_eq!(d.input(true), "1");
        d.currency(1);
        d.set(false, "10");
        d.set_rate(true, "170");
        d.set_rate(false, "1.5");
        d.reset_order(8);
        assert_eq!(d.input(true), "8");
        assert_eq!(d.input(false), "");
        assert_eq!(d.rate_input(true), "170");
        assert_eq!(d.rate_input(false), "1.5");
        assert_eq!(d.unit, 0);
        assert!(d.amounts(0).is_none());
    }

    fn digest(h: i64) -> Digest {
        Digest {
            hour: h,
            rates: Ok(exchange::Rates {
                exalted_per_divine: 250.,
                exalted_per_chaos: 10.,
                period: "hour A".into(),
            }),
            quote: Some(Ok(exchange::Quote {
                basis: [Some(1.), Some(10.), Some(250.)],
                direct: [None; 3],
                exalted: Some(5.),
                chaos: Some(0.5),
                divine: Some(0.02),
                volume: Some(77.),
                period: "hour A".into(),
                source: "fixture".into(),
            })),
        }
    }

    fn pasted_app() -> App {
        let mut a = App::new(true);
        a.set_candidate("Rarity: Currency\nChaos Orb\n--------\nStack Size: 4/20");
        let now = hour();
        a.market.receive(&mut a.deal, digest(now), now);
        let row = offers::Offer {
            total: 21.,
            currency: 2,
            count: 7,
        };
        assert!(a.replace_prices(Ok(vec![row])).is_empty());
        a.act(Act::LoadPrice(0));
        assert_eq!(a.deal.amounts(2), Some((3., 21.)));
        a
    }

    #[test]
    fn long_names_and_large_lots_keep_suffixes_and_units() {
        for scale in [1.0_f64, 1.25, 1.5] {
            let mut c = Canvas::new(
                (488.0 * scale).round() as i32,
                (658.0 * scale).round() as i32,
                scale,
            )
            .unwrap();
            let name = format!("{} (Level 20)", "Superior Éclat ".repeat(12));
            let bounds = (23, 104, 256, 30);
            let title = caption(&mut c, &name, bounds, 4);
            assert!(title.starts_with("Sup") && title.ends_with("20)"));
            assert!(c.fits(&title, bounds, 12, 4));
            for unit in UNITS {
                for amount in ["99999999.999999", "0.0000100000001", "100000000"] {
                    let raw = format!("{amount}/1000000 {unit}");
                    let row = offers::parse(&raw).unwrap()[0];
                    let area = (29, 464, 176, 24);
                    let lot = lot_label(&mut c, &row, area);
                    assert!(lot.ends_with("1000000"));
                    assert!(c.fits(&lot, area, 11, 4), "{lot} at {scale}");
                    let each = number(row.total / f64::from(row.count));
                    assert_ne!(each, "0");
                    let per_item = format!("{each} {unit}");
                    assert!(c.fits(&per_item, (211, 464, 127, 24), 11, 6), "{per_item}");
                }
            }
        }
    }

    #[test]
    fn pasted_count_clears_the_frieze_and_buttons_at_all_preview_scales() {
        assert_eq!(count_caption(1), "1 PRICE");
        assert_eq!(count_caption(100), "100 PRICES");
        for scale in [1.0_f64, 1.25, 1.5] {
            let mut c = Canvas::new(
                (488.0 * scale).round() as i32,
                (658.0 * scale).round() as i32,
                scale,
            )
            .unwrap();
            let text = c.rect(PRICE_COUNT);
            let clear = c.rect(CLEAR_PRICES);
            assert!(text.left > c.rect((19, 408, 35, 31)).right);
            assert!(text.right < clear.left);
            assert!(clear.right < c.rect((221, 409, 132, 28)).left);
            for n in 1..=100 {
                assert!(
                    c.fits(&count_caption(n), PRICE_COUNT, 11, 4),
                    "{n} at {scale}"
                );
            }
        }
    }

    #[test]
    fn price_hints_do_not_follow_replaced_rows_or_exchange_modes() {
        let mut a = App::new(true);
        a.check_item(CHECK_RUNE);
        a.page = Page::Check;
        a.hover = (280, 420);
        a.hot = Act::PastePrices;
        assert!(a.replace_prices(offers::parse("3 chaos")).is_empty());
        assert_eq!(a.hot, Act::Noop);
        a.hover = (220, 488);
        a.hot = Act::LoadPrice(0);
        assert!(a.replace_prices(offers::parse("5 exalted")).is_empty());
        assert_eq!(a.hot, Act::Noop);
        a.hot = Act::ClearPrices;
        a.act(Act::ClearPrices);
        assert_eq!(a.hot, Act::Noop);
        a.hot = Act::PastePrices;
        assert!(!a.replace_prices(Err("No valid prices".into())).is_empty());
        assert_eq!(a.hot, Act::Noop);

        a.act(Act::Page(Page::Value));
        assert!(a.exchange_open());
        for on in [false, true] {
            a.hot = Act::ExchangeMode(on);
            a.act(Act::ExchangeMode(on));
            assert_eq!(a.page, Page::Value);
            assert_eq!(a.exchange_open(), on);
            assert_eq!(a.hot, Act::Noop);
        }
    }

    #[test]
    fn conversion_cannot_move_hover_to_another_pasted_row() {
        let mut a = App::new(true);
        a.check_item(CHECK_RUNE);
        a.page = Page::Check;
        assert!(a
            .replace_prices(offers::parse("2 chaos\n5 exalted"))
            .is_empty());
        let mut c = Canvas::new(488, 658, 1.).unwrap();
        a.hover = (100, 488);
        a.hot = Act::LoadPrice(0);
        a.render(&mut c);
        assert_eq!(a.hot, Act::LoadPrice(0));
        assert!(a.deal.set_rate(false, "10"));
        a.render(&mut c);
        assert_eq!(a.hot, Act::Noop);
        assert!(a
            .actions
            .iter()
            .any(|&(bounds, action)| { action == Act::LoadPrice(1) && hit(bounds, a.hover) }));
    }

    #[test]
    fn pasted_order_cannot_outlive_the_price_list_or_filter_set() {
        for why in ["clear", "failure", "replacement", "filter", "reset"] {
            let mut a = pasted_app();
            match why {
                "clear" => a.act(Act::ClearPrices),
                "failure" => assert!(!a.replace_prices(offers::parse("no offers")).is_empty()),
                "replacement" => {
                    let row = offers::Offer {
                        total: 8.,
                        currency: 1,
                        count: 2,
                    };
                    assert!(a.replace_prices(Ok(vec![row])).is_empty());
                }
                "filter" => a.act(Act::Group),
                _ => a.act(Act::ResetFilters),
            }
            assert_eq!(a.market.prices.len(), usize::from(why == "replacement"));
            assert_eq!(a.deal.count, 4, "{why}");
            assert_eq!(a.deal.total, None, "{why}");
            assert_eq!(a.deal.unit, 0);
            assert_eq!(a.deal.rates, [Some(10.), Some(250.)]);
            assert!(a.market.quote.is_some());
        }
        let mut a = pasted_app();
        a.market.manual(false);
        a.deal.set_rate(false, "14");
        a.act(Act::ClearPrices);
        assert_eq!(a.deal.rates, [Some(14.), Some(250.)]);
        assert!(a.deal.total.is_none());
    }

    #[test]
    fn selecting_a_lot_uses_the_checked_hour_and_preserves_typed_rates() {
        let mut a = App::new(true);
        a.check_item(CHECK_RUNE);
        a.page = Page::Check;
        let now = hour();
        a.market.check.period = Some(now);
        a.market.check.explicit = true;
        a.market.check.quote = Some(digest(now).quote.unwrap().unwrap());
        let mut other = digest(now).quote.unwrap().unwrap();
        other.basis[2] = Some(999.);
        other.chaos = Some(7.);
        a.market.board.custom.base = Some("Divine Orb".into());
        a.market.board.custom.period = Some(now);
        a.market.board.custom.quote = Some(other);
        assert!(a.deal.set_rate(false, "12"));
        a.replace_prices(offers::parse("2/4 chaos"));
        a.act(Act::LoadPrice(0));
        assert_eq!(a.page, Page::Value);
        assert!(!a.exchange_open());
        assert_eq!(a.market.auto, [false, true]);
        assert_eq!(a.deal.rates(), [Some(12.), Some(250.)]);
        assert_eq!(a.deal.amounts(0), Some((6., 24.)));
        assert!(a.market.compare(&a.deal).0.ends_with("Within 1%"));
        assert!(a.market.expire(&mut a.deal, now + 1));
        assert_eq!(a.deal.rates(), [Some(12.), None]);
        assert!(a.market.compare(&a.deal).0.is_empty());
        a.clear_pasted_prices();
        assert_eq!(a.deal.count, 5);
        assert_eq!(a.deal.total, None);
    }

    #[test]
    fn changing_conversion_order_returns_to_the_first_visible_offer() {
        let mut market = Market::default();
        let mut deal = Deal::default();
        market.receive(&mut deal, digest(42), 42);
        market.set_prices(offers::parse("1 divine\n1 ex\n2 ex\n3 ex\n4 chaos").unwrap());
        market.scroll(1);
        assert_eq!(market.start, 1);
        market.manual(false);
        assert_eq!(market.start, 0);
        market.scroll(1);
        assert!(market.expire(&mut deal, 43));
        assert_eq!(market.start, 0);
    }

    #[test]
    fn manually_entered_order_stays_independent_of_pasted_rows() {
        let mut a = pasted_app();
        assert!(a.deal.set(true, "3"));
        assert!(a.deal.set(false, "18"));
        a.deal.currency(1);
        a.act(Act::ClearPrices);
        a.replace_prices(Err("No prices".into()));
        a.forget();
        assert_eq!(a.deal.amounts(1), Some((6., 18.)));
        assert_eq!(a.deal.unit, 1);
        assert_eq!(a.deal.rates, [Some(10.), Some(250.)]);
    }

    #[test]
    fn partial_hour_shows_supported_prices_and_preserves_manual_rates() {
        let mut d = Deal::new(4);
        d.set(false, "12");
        d.set_rate(false, "10");
        d.set_rate(true, "200");
        let mut m = Market::default();
        let partial = || Digest {
            hour: 12,
            rates: Err("Missing one reference pair".into()),
            quote: Some(Ok(exchange::Quote {
                basis: [Some(1.), Some(10.), Some(250.)],
                direct: [None; 3],
                exalted: Some(3.),
                chaos: None,
                divine: None,
                volume: Some(7.),
                period: "example hour".into(),
                source: "fixture".into(),
            })),
        };

        m.receive(&mut d, partial(), 12);
        assert!(m.status.starts_with("Partial"));
        assert_eq!(m.auto, [false, false]);
        assert!(m.compare(&d).0.contains("3 Exalted"));
        assert!(m.compare(&d).0.ends_with("Within 1%"));
        d.currency(1);
        assert_eq!(m.compare(&d).0, "Volume 7   ·   No Chaos price");
        assert!(!m.expire(&mut d, 12));
        assert!(m.expire(&mut d, 13));
        assert!(m.compare(&d).0.is_empty());
        m.receive(&mut d, partial(), 13);
        assert!(m.quote.is_none() && m.hour.is_none());
        assert_eq!(d.rates, [Some(10.), Some(200.)]);
        assert_eq!(d.total, Some(12.));
    }

    #[test]
    fn volume_only_is_distinct_from_no_item_data() {
        let mut d = Deal::default();
        let mut m = Market::default();
        let result = |volume| Digest {
            hour: 14,
            rates: Err("Missing reference pairs".into()),
            quote: Some(Ok(exchange::Quote {
                basis: [Some(1.), Some(10.), Some(250.)],
                direct: [None; 3],
                exalted: None,
                chaos: None,
                divine: None,
                volume,
                period: "example hour".into(),
                source: "fixture".into(),
            })),
        };
        m.receive(&mut d, result(Some(4.)), 14);
        assert_eq!(m.compare(&d).0, "Volume 4   ·   No Exalted price");
        m.receive(&mut d, result(Some(0.)), 14);
        assert_eq!(m.compare(&d).0, "Volume 0   ·   No Exalted price");
        m.receive(&mut d, result(None), 14);
        assert!(m.compare(&d).0.is_empty());
        assert_eq!(m.status, "Missing reference pairs");
        assert_eq!(d.rates, [None, None]);
    }

    #[test]
    fn broad_gem_warning_survives_a_paste() {
        let mut a = App::new(true);
        a.item =
            Some(trade::parse("Rarity: Gem\nArc\n--------\nLevel: 20\nQuality: +20%").unwrap());
        assert!(!a.wide_gem_filters());
        let level = a
            .item
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .position(|r| r.label == "Level")
            .unwrap();
        a.act(Act::Check(level));
        a.replace_prices(Ok(vec![offers::Offer {
            total: 2.,
            currency: 0,
            count: 1,
        }]));
        for converted in [false, true] {
            assert_eq!(a.price_heading(converted), ("GEM ROLLS MAY VARY", AMBER));
        }
        a.act(Act::LoadPrice(0));
        assert!(a.wide_gem_filters());
    }

    #[test]
    fn reject_mixed_hours_and_expire_only_the_automatic_parts() {
        let mut d = Deal::new(4);
        let mut m = Market::default();
        d.set_rate(true, "209");
        d.set(false, "12");
        let mut msg = digest(8);
        msg.quote.as_mut().unwrap().as_mut().unwrap().period = "hour B".into();
        m.receive(&mut d, msg, 8);
        assert_eq!(d.rates, [None, Some(209.)]);
        assert!(m.quote.is_none() && m.hour.is_none());
        m.receive(&mut d, digest(8), 9);
        assert_eq!(d.rates, [None, Some(209.)]);
        m.receive(&mut d, digest(9), 9);
        assert!(m.quote.is_some());
        assert!(!m.expire(&mut d, 9));
        m.manual(false);
        d.set_rate(false, "11");
        assert!(m.expire(&mut d, 10));
        assert!(m.quote.is_none() && m.hour.is_none());
        assert_eq!(d.rates, [Some(11.), None]);
        assert_eq!(d.amounts(0), Some((3., 12.)));
    }

    #[test]
    fn pending_worker_is_detached_on_item_and_league_changes() {
        for league_change in [false, true] {
            let mut a = App::new(true);
            let (tx, rx) = std::sync::mpsc::channel();
            a.market.pending = Some(rx);
            assert!(tx.send(digest(hour())).is_ok());
            if league_change {
                a.editor = Some(Editor {
                    field: Field::League,
                    text: "Other League".into(),
                    initial: false,
                });
                assert!(a.commit());
            } else {
                a.set_candidate("Rarity: Currency\nExalted Orb");
            }
            assert!(tx.send(digest(hour())).is_err());
            assert!(!a.update_rates());
            assert!(a.market.quote.is_none() && a.market.hour.is_none());
            assert_eq!(a.deal.rates, [None, None]);
        }
    }

    #[test]
    fn order_validation_precedes_hourly_quotes_and_refreshes() {
        let mut d = Deal::new(0);
        let mut m = Market::default();
        m.receive(&mut d, digest(8), 8);
        assert!(m.quote.is_some());
        assert_eq!(m.input_hint(&d, false).unwrap().1, AMBER);
        assert!(d.set(true, "2"));
        assert!(m.input_hint(&d, false).unwrap().0.contains("total price"));
        assert!(d.set(false, "10"));
        assert!(m.input_hint(&d, false).is_none());
        assert!(m.compare(&d).0.ends_with("Within 1%"));
        let (_tx, rx) = std::sync::mpsc::channel();
        m.pending = Some(rx);
        assert!(m.input_hint(&d, false).unwrap().0.contains("Checking"));
        assert!(m.input_hint(&d, true).unwrap().0.contains("Enter to apply"));
        d.set(true, "");
        assert_eq!(m.input_hint(&d, false).unwrap().1, AMBER);
    }

    #[test]
    fn hourly_difference_uses_unit_price_in_the_chosen_currency() {
        let mut d = Deal::new(4);
        let mut m = Market::default();
        m.receive(&mut d, digest(9), 9);
        for (unit, total, change) in [
            (0, "25", "25% above"),
            (0, "15", "25% below"),
            (0, "20", "Within 1%"),
            (1, "2.5", "25% above"),
            (2, "0.04", "50% below"),
        ] {
            d.currency(unit);
            assert!(d.set(false, total));
            let line = m.compare(&d).0;
            assert!(
                line.contains("Volume 77") && line.ends_with(change),
                "{line}"
            );
        }
        assert!(m.expire(&mut d, 10));
        assert!(m.compare(&d).0.is_empty());
    }

    #[test]
    fn malformed_edits_cannot_leave_stale_prices_visible() {
        let mut d = Deal::default();
        for bad in [
            "0",
            "-1",
            "NaN",
            "1e2",
            "inf",
            "3.4.5",
            "20/5",
            "0.000001",
            "100000001",
            "99999999999999999",
        ] {
            assert!(d.set(false, "8") && !d.set(false, bad));
            assert_eq!(d.input(false), "");
            assert!(d.set_rate(true, "20") && !d.set_rate(true, bad));
            assert_eq!(d.rate_input(true), "");
        }
        for bad in ["", "0", "1.5", "+5", "00000001", "1000001"] {
            assert!(d.set(true, "5") && !d.set(true, bad));
            assert!(d.amounts(0).is_none());
            assert_eq!(d.input(true), "");
        }
        assert!(d.set(true, "1000000") && d.set(false, "0.00001"));
        assert!(d.amounts(0).unwrap().0 > 0.);
        assert!(d.set(false, ""));
        assert!(d.amounts(0).is_none());
        d.currency(99);
        assert_eq!(d.unit, 0);
    }
    #[test]
    fn ask_ranges_use_per_item_values_and_every_pasted_row() {
        let mut d = Deal::new(999);
        let rows =
            offers::parse("~price 10/4 chaos\n3 chaos\n5 chaos\n4 chaos\n40/4 chaos").unwrap();
        assert_eq!(ask_range(&rows, &d), Some((2.5, 10., 1)));
        assert_eq!(
            range_label(&rows, &d).0,
            "ASK RANGE   ·   2.5 – 10 Chaos per item"
        );
        let mixed = offers::parse("10/4 exalted\n1 chaos\n2/4 divine").unwrap();
        assert_eq!(ask_range(&mixed, &d), None);
        assert!(d.set_rate(false, "8"));
        assert_eq!(ask_range(&mixed, &d), None);
        assert!(range_label(&mixed, &d).0.contains("Set rates"));
        assert!(d.set_rate(true, "200"));
        assert_eq!(ask_range(&mixed, &d), Some((2.5, 100., 0)));
        assert_eq!(ask_range(&rows, &d), Some((2.5, 10., 1)));
        assert!(range_label(&rows[..1], &d).0.starts_with("ASK   ·"));
        assert!(ask_range(&[], &d).is_none());
    }

    #[test]
    fn tagged_tooltip_is_distinct_from_gear_stats_or_other_notes() {
        let item = "Rarity: Rare\nJade Amulet\n--------\n+11% to Chaos Resistance\n2 Divine\n";
        assert!(tagged_ask(item).is_none());
        let tag = tagged_ask(&format!("{item}Note: ~b/o 7 divine")).unwrap();
        assert_eq!(ask_label(tag), "Item note   ·   7 Divine asking price");
        let lot = tagged_ask("Note: ~price 10/4 exalted").unwrap();
        assert_eq!((lot.total, lot.count, lot.currency), (10., 4, 0));
        assert!(ask_label(lot).contains("2.5 each"));
        for bad in [
            "Note: accept 1 divine",
            "Note: ~b/o 2 apples",
            "~price 3/0 divine",
            "Note: ~price 2 chaos\nNote: ~price 5 exalted",
            "Note: free\n~b/o 1 chaos",
            "Note: ~price 1 divine\n/20",
            "Note: ~price 1 divine\n\n\u{200b}FOR\u{a0}20 items",
            "~b/o 1 divine\n×20",
            "~b/o 1 divine\n\u{feff}Note: ~price 10 chaos",
        ] {
            assert!(tagged_ask(bad).is_none(), "{bad}");
        }
    }

    const CHECK_RUNE:&str="Item Class: Socketable Items\nRarity: Currency\nGreater Body Rune\n--------\nStack Size: 5/10";
    #[test]
    fn explicit_reference_does_not_show_previous_value_quote_while_pending_or_failed() {
        let mut market = Market::default();
        let mut deal = Deal::default();
        market.receive(&mut deal, digest(42), 42);
        assert!(deal.set(false, "5"));
        assert!(market.compare(&deal).0.ends_with("Within 1%"));
        assert!(market.reference(42).is_some());
        let (tx, rx) = std::sync::mpsc::channel();
        market.check.period = Some(42);
        market.check.explicit = true;
        market.check.pending = Some(rx);
        assert!(market.reference(42).is_none());
        assert!(market.compare(&deal).0.is_empty());
        tx.send(Err("Unavailable".into())).unwrap();
        assert!(market.check.poll(42));
        assert!(market.reference(42).is_none());
        assert!(market.compare(&deal).0.is_empty());
        let mut fresh = digest(42).quote.unwrap().unwrap();
        fresh.exalted = Some(10.);
        market.check.quote = Some(fresh);
        assert!(market.compare(&deal).0.ends_with("50% below"));
        assert_eq!(deal.rates(), [Some(10.), Some(250.)]);
        assert!(market.quote.is_some());
        market.manual(false);
        assert!(market.compare(&deal).0.is_empty());
    }

    #[test]
    fn changing_a_volume_only_item_does_not_expire_manual_rates_later() {
        let mut market = Market::default();
        let mut deal = Deal::default();
        deal.set_rate(false, "8");
        let mut partial = digest(42);
        partial.rates = Err("Partial".into());
        market.receive(&mut deal, partial, 42);
        market.change_item();
        assert!(!market.expire(&mut deal, 43));
        assert!(market.status.is_empty());
        assert_eq!(deal.rates(), [Some(8.), None]);
    }

    #[test]
    fn check_quote_keeps_custom_rates_and_drops_late_item_replies() {
        let mut a = App::new(true);
        a.check_item(CHECK_RUNE);
        a.page = Page::Check;
        a.prepare_check_price();
        assert_eq!(a.market.check.base.as_deref(), Some("Greater Body Rune"));
        assert!(a.market.check.pending.is_none());
        assert!(a.deal.set_rate(false, "7") && a.deal.set_rate(true, "88"));
        assert!(a.deal.set(false, "9"));
        let (tx, rx) = std::sync::mpsc::channel();
        a.market.check.pending = Some(rx);
        a.market.check.period = Some(89);
        let q = digest(89).quote.unwrap().unwrap();
        tx.send(Ok(q.clone())).unwrap();
        assert!(a.market.check.poll(89));
        assert_eq!(a.deal.rates, [Some(7.), Some(88.)]);
        assert_eq!(a.deal.total, Some(9.));
        assert_eq!(
            unit_reference("Greater Body Rune", &q),
            Some((5., "Exalted"))
        );
        assert_eq!(unit_reference("Exalted Orb", &q), Some((0.5, "Chaos")));
        assert!(a.market.check.poll(90));
        assert!(a.market.check.quote.is_none());
        let (tx, rx) = std::sync::mpsc::channel();
        a.market.check.pending = Some(rx);
        a.check_item("Rarity: Currency\nChaos Orb\n--------");
        assert!(tx.send(Ok(q)).is_err());
        assert!(a.market.check.quote.is_none());
    }

    #[test]
    fn a_stack_can_use_a_different_unit_without_changing_the_price_anchor() {
        let q = digest(45).quote.unwrap().unwrap();
        assert_eq!(
            unit_reference("Greater Body Rune", &q),
            Some((5., "Exalted"))
        );
        assert_eq!(
            reference("Greater Body Rune", quote_amounts(&q, 2)),
            Some((1., "Chaos"))
        );
        assert_eq!(
            reference("Greater Body Rune", quote_amounts(&q, 600)),
            Some((12., "Divine"))
        );
        assert_eq!(
            reference("Divine Orb", quote_amounts(&q, 600)),
            Some((300., "Chaos"))
        );
        assert_eq!(
            equivalent_line(quote_amounts(&q, 600)).as_deref(),
            Some("≈ 3000 Ex   ·   300 Chaos   ·   12 Div")
        );
        assert_eq!(reference("Greater Body Rune", quote_amounts(&q, 0)), None);
        assert_eq!(equivalent_line([Some(25.), None, None]), None);
        assert_eq!(reference("Exalted Orb", [Some(25.), None, None]), None);
    }

    #[test]
    fn adaptive_estimates_retain_manual_rates_and_do_not_request_in_previews() {
        let raw = "Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nItem Level: 82\n--------\n+32 to Spirit\n+46 to maximum Life\n+24% to Lightning Resistance";
        let mut app = App::new(true);
        app.profile.league = estimate::LEAGUE.into();
        app.page = Page::Check;
        app.check_item(raw);
        app.auto_exchange();
        assert!(app.market.pending.is_none() && app.market.check.pending.is_none());
        assert_eq!(preferred_unit(3000., &app.deal), 0);
        app.market.receive(&mut app.deal, digest(20), 20);
        assert_eq!(preferred_unit(3000., &app.deal), 2);
        app.market.manual(false);
        assert!(app.deal.set_rate(false, "25"));
        assert!(app.market.expire(&mut app.deal, 21));
        assert_eq!(preferred_unit(3000., &app.deal), 1);
        assert_eq!(app.deal.rates(), [Some(25.), None]);
        assert!(app.deal.set_rate(true, "400"));
        app.market.estimate = estimate::State::Ready(estimate::Quote {
            low: 2000.,
            median: 3000.,
            high: 4000.,
            count: 10,
        });
        for pct in [100, 125, 150] {
            let s = pct as f64 / 100.;
            let mut c = Canvas::new((488. * s) as i32, (658. * s) as i32, s).unwrap();
            app.scale = s;
            app.render(&mut c);
            assert!(app.market.pending.is_none() && app.market.check.pending.is_none());
            assert!(c.fits(
                "≈ 3000 Ex   ·   120 Chaos   ·   7.5 Div",
                (28, 510, 432, 25),
                15,
                5
            ));
            if let Some(dir) = std::env::var_os("WAYGLASS_TEST_PREVIEWS") {
                c.save(&Path::new(&dir).join(format!("AdaptiveRare-{pct}.png")));
            }
        }
        let prices = offers::parse("3000 exalted\n4000 exalted").unwrap();
        assert_eq!(
            range_label(&prices, &app.deal).0,
            "ASK RANGE   ·   7.5 – 10 Divine per item"
        );
        assert_eq!(app.deal.rates(), [Some(25.), Some(400.)]);
    }

    #[test]
    fn production_rare_results_arrive_after_drawing_and_are_dropped_on_league_change() {
        let raw="Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nItem Level: 82\n--------\n+32 to Spirit\n+46 to maximum Life\n+24% to Lightning Resistance";
        let mut a = App::new(true);
        a.page = Page::Check;
        a.check_item(raw);
        // Drawing can start only the local estimate worker for a rare. No HWND,
        // network, profile or clipboard interaction during this test.
        a.test = false;
        a.prepare_check_price();
        a.test = true;
        assert!(matches!(a.market.estimate, estimate::State::Working(_)));
        let start = Instant::now();
        while !a.update_rates() && start.elapsed() < Duration::from_secs(12) {
            std::thread::sleep(Duration::from_millis(12));
        }
        let estimate::State::Ready(q) = &a.market.estimate else {
            panic!("No worker quote")
        };
        assert_eq!(q.count, 10);
        assert!(q.median > 0. && q.high >= q.low);
        assert!(a.market.check.pending.is_none() && a.market.pending.is_none());
        a.act(Act::Edit(Field::League));
        let editor = a.editor.as_mut().unwrap();
        editor.initial = false;
        editor.text = "Standard".into();
        assert!(a.commit());
        assert_eq!(a.profile.league, "Standard");
        assert!(matches!(a.market.estimate, estimate::State::Inactive));
        a.preview_estimate();
        assert!(matches!(a.market.estimate, estimate::State::OtherLeague));
    }

    fn live_fixture() -> App {
        let mut a = App::new(true);
        a.page = Page::Check;
        a.profile.league = "Standard".into();
        a.check_item("Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nItem Level: 82\n--------\n+46 to maximum Life\n+24% to Lightning Resistance");
        assert!(a.live_eligible());
        a
    }

    fn live_quote(n: usize) -> listings::LiveQuote {
        let rows: Vec<_> = (1..=n)
            .map(|amount| serde_json::json!({"listing":{"price":{"amount":amount,"currency":"exalted"}}}))
            .collect();
        listings::summarize(n, &serde_json::json!({"result":rows}), None, None).unwrap()
    }

    #[test]
    fn refresh_commits_a_live_roll_edit_but_ignores_an_inactive_click() {
        use listings::State;
        let mut a = live_fixture();
        a.act(Act::RefreshLive);
        assert!(matches!(a.live, State::Inactive));
        a.live = State::Ready(live_quote(4));
        let before = a.search_query();
        let i = a
            .item
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .position(|r| r.numeric)
            .unwrap();
        a.act(Act::Edit(Field::Roll(i, false)));
        let editor = a.editor.as_mut().unwrap();
        editor.initial = false;
        editor.text = "5".into();
        a.act(Act::RefreshLive);
        assert_ne!(a.search_query(), before);
        // The preview guard stands in for the new request. No network access.
        assert!(matches!(&a.live, State::Notice(msg) if msg.contains("preview")));
        a.act(Act::Live);
        a.act(Act::RefreshLive);
        assert!(matches!(a.live, State::Inactive));
    }

    #[test]
    fn refresh_backoff_survives_item_changes_and_keeps_paging_local() {
        let mut a = live_fixture();
        let now = Instant::now();
        a.refresh_pace.accepted(now);
        a.refresh_pace.accepted(now);
        a.live = listings::State::Ready(live_quote(7));
        let mut c = Canvas::new(488, 658, 1.).unwrap();
        a.render(&mut c);
        assert!(!a.actions.iter().any(|&(_, x)| x == Act::RefreshLive));
        a.act(Act::LivePage(1));
        assert!(matches!(&a.live,listings::State::Ready(q) if q.page==1));
        a.act(Act::RefreshLive);
        assert!(a.note.contains("paused"));
        assert!(matches!(&a.live,listings::State::Ready(q) if q.page==1));
        a.set_candidate("Rarity: Currency\nExalted Orb");
        assert!(a.refresh_pace.remaining(now) > 0);
    }
    #[test]
    fn live_pages_are_local_and_refresh_waits_for_one_current_reply() {
        use listings::State;
        let mut a = live_fixture();
        let mut c = Canvas::new(488, 658, 1.).unwrap();
        let has = |app: &App, action: Act| app.actions.iter().any(|&(_, v)| v == action);
        a.live = State::Ready(live_quote(7));
        a.render(&mut c);
        assert!(has(&a, Act::RefreshLive) && has(&a, Act::LivePage(1)));
        assert!(!has(&a, Act::LivePage(-1)));
        a.hot = Act::LivePage(1);
        a.act(Act::LivePage(1));
        assert_eq!(a.hot, Act::Noop);
        a.hot = Act::LivePage(1);
        a.hover = (201, 509);
        a.scroll(1);
        assert_eq!(a.hot, Act::Noop);
        a.render(&mut c);
        assert!(matches!(&a.live, State::Ready(q) if q.page == 2 && q.items.len() == 7));
        assert!(has(&a, Act::LivePage(-1)) && !has(&a, Act::LivePage(1)));
        a.act(Act::RefreshLive);
        assert!(a.note.contains("preview"));
        assert!(matches!(&a.live, State::Ready(q) if q.page == 2));

        let (tx, rx) = std::sync::mpsc::channel();
        a.live = State::Working(listings::Pending::new(rx));
        a.render(&mut c);
        assert!(!has(&a, Act::RefreshLive) && !has(&a, Act::LivePage(-1)));
        a.act(Act::RefreshLive);
        a.act(Act::LivePage(1));
        tx.send(Ok(live_quote(2))).unwrap();
        assert!(a.update_rates());
        a.render(&mut c);
        assert!(matches!(&a.live, State::Ready(q) if q.page == 0 && q.items.len() == 2));
        assert!(has(&a, Act::RefreshLive) && !has(&a, Act::LivePage(1)));
        let (tx, rx) = std::sync::mpsc::channel();
        a.live = State::Working(listings::Pending::new(rx));
        a.act(Act::ResetFilters);
        assert!(tx.send(Ok(live_quote(7))).is_err());
        assert!(matches!(a.live, State::Inactive));
    }

    #[test]
    fn live_panel_previews_have_separate_refresh_back_and_local_pager_targets() {
        use listings::State;
        let dir = std::env::var_os("WAYGLASS_TEST_PREVIEWS")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from);
        if let Some(path) = &dir {
            std::fs::create_dir_all(path).unwrap();
        }
        for pct in [100, 125, 150] {
            let mut a = live_fixture();
            let scale = f64::from(pct) / 100.;
            a.scale = scale;
            let mut c = Canvas::new(
                (488. * scale).round() as i32,
                (658. * scale).round() as i32,
                scale,
            )
            .unwrap();
            assert!(a.deal.set_rate(false, "5"));
            assert!(a.deal.set_rate(true, "120"));
            let rows: Vec<_> = [
                ("Rune Collar", 12., "exalted", ""),
                ("Soul Charm", 16., "exalted", ""),
                ("Viper Beads", 4., "chaos", ""),
                ("Ghoul Torc", 5., "chaos", "+28% to Lightning Resistance"),
                ("Doom Locket", 30., "exalted", ""),
                ("Havoc Braid", 0.3, "divine", "+52 to maximum Life"),
                ("Rage Noose", 40., "exalted", ""),
            ]
            .into_iter()
            .map(|(name, amount, currency, detail)| {
                serde_json::json!({
                    "item": {"name":name, "ilvl":82, "explicitMods":[detail]},
                    "listing": {"price":{"amount":amount,"currency":currency}}
                })
            })
            .collect();
            let quote =
                listings::summarize(43, &serde_json::json!({"result":rows}), None, None).unwrap();
            a.live = State::Ready(quote);
            a.act(Act::LivePage(1));
            for label in ["Listings", "ListingsStress", "Notice"] {
                if label == "ListingsStress" {
                    let mut stress = rows.clone();
                    for (row, (name, amount, currency, detail)) in stress[3..].iter_mut().zip([
                        (
                            "Vaal Vanguard's Jade Amulet of the Tempest",
                            9754.125,
                            "chaos",
                            "+38% to Lightning Resistance while affected by a Herald Skill",
                        ),
                        (
                            "Havoc Pendant of the Ancient Mountain",
                            99999.25,
                            "exalted",
                            "Recover 24 Life when you Kill a Rare or Unique Enemy",
                        ),
                        (
                            "Storm Heart, Jade Amulet of the Immovable",
                            98765.4321,
                            "divine",
                            "Gain 12% of Physical Damage as Extra Lightning Damage",
                        ),
                        ("Gale Noose", 123456.0, "divine", ""),
                    ]) {
                        row["item"]["name"] = name.into();
                        row["item"]["explicitMods"][0] = detail.into();
                        row["listing"]["price"]["amount"] = amount.into();
                        row["listing"]["price"]["currency"] = currency.into();
                    }
                    a.live = State::Ready(
                        listings::summarize(
                            123456,
                            &serde_json::json!({"result":stress}),
                            None,
                            None,
                        )
                        .unwrap(),
                    );
                    a.act(Act::LivePage(1));
                }
                if label == "Notice" {
                    a.live = State::Notice("Rate limited — wait 12s or use View matches.".into());
                }
                a.render(&mut c);
                assert!(a.test && a.market.pending.is_none() && a.market.check.pending.is_none());
                if let State::Ready(q) = &a.live {
                    assert_eq!((q.page, q.priced_count), (1, 7));
                    for row in &q.items[3..6] {
                        assert!(c.fits(&row.price_label, (332, 470, 124, 17), 11, 6));
                    }
                }
                let pixel = |n: i32| ((f64::from(n) * scale).round() / scale).floor() as i32;
                for action in [
                    Act::Previous,
                    Act::Live,
                    Act::RefreshLive,
                    Act::LivePage(-1),
                    Act::LivePage(1),
                ] {
                    let mut targets = a.actions.iter().filter(|v| v.1 == action);
                    if label == "Notice" && matches!(action, Act::LivePage(_)) {
                        assert!(targets.next().is_none());
                        continue;
                    }
                    let &((x, y, w, h), _) = targets
                        .next()
                        .unwrap_or_else(|| panic!("{label} {pct}% missing {action:?}"));
                    assert!(targets.next().is_none());
                    assert!(x >= 0 && y >= 0 && w >= 24 && h >= 22 && x + w <= 488 && y + h <= 658);
                    for dx in [2, w / 2, w - 3] {
                        for dy in [2, h / 2, h - 3] {
                            let point = (pixel(x + dx), pixel(y + dy));
                            let found = a.actions.iter().rev().find(|(r, _)| hit(*r, point));
                            assert_eq!(
                                found.map(|v| v.1),
                                Some(action),
                                "{label} {pct}% {point:?}"
                            );
                        }
                    }
                }
                if let Some(path) = &dir {
                    c.save(&path.join(format!("{label}-{pct}.png")));
                }
            }
            a.act(Act::Previous);
            assert!(matches!(a.live, State::Inactive) && a.page == Page::Check);
        }
    }

    #[test]
    fn hourly_price_is_an_explicit_eligible_item_control() {
        let mut a = App::new(true);
        a.page = Page::Check;
        let mut c = Canvas::new(488, 658, 1.).unwrap();
        for (raw,button) in [(CHECK_RUNE,true),("Item Class: Amulets\nRarity: Rare\nPearl Focus\nJade Amulet\n--------\nItem Level: 80\n--------\nNote: ~b/o 7 divine",false)] {
            a.check_item(raw);
            a.render(&mut c);
            assert_eq!(a.actions.iter().any(|&(_,v)|v==Act::Hourly),button);
            assert_eq!(a.market.check.ask.is_some(),!button);
            assert!(a.market.check.pending.is_none() && a.market.pending.is_none());
            assert_eq!(a.actions.iter().any(|&(_,v)|v==Act::PastePrices),button);
            assert!(a.actions.iter().any(|&(_,v)|v==Act::Official));
        }
    }

    #[test]
    fn price_summary_and_four_offer_controls_fit_at_common_scales() {
        let raw =
            "0.00001/1000000 exalted\n99999999.999999 exalted\n7 exalted\n9 exalted\n2 exalted";
        let rows = offers::parse(raw).unwrap();
        let label = range_label(&rows, &Deal::default()).0;
        let note = ask_label(offers::parse("~price 99999999.999999/1000000 exalted").unwrap()[0]);
        for scale in [1.0_f64, 1.25, 1.5, 2.] {
            let mut c = Canvas::new(
                (488. * scale).round() as i32,
                (658. * scale).round() as i32,
                scale,
            )
            .unwrap();
            for (s, area, flags) in [
                (label.as_str(), (29, 442, 425, 20), 5),
                (note.as_str(), (26, 514, 436, 39), 5),
                ("GEM ROLLS MAY VARY", (29, 462, 176, 16), 4),
                ("GGG exchange   ·   28 Dec 03:00 UTC", (33, 445, 243, 24), 4),
                ("9007199254740992 units traded", (279, 445, 178, 24), 2),
                ("≈ 1.2222e-11 Exalted each", (62, 469, 190, 32), 4),
                ("≈ 1.2222e13 Exalted for 1000000", (254, 469, 203, 32), 6),
            ] {
                assert!(c.fits(s, area, 11, flags), "{s} at {scale}");
            }
            let mut a = App::new(true);
            a.page = Page::Check;
            a.check_item(CHECK_RUNE);
            a.market.set_prices(rows.clone());
            a.render(&mut c);
            let shown = |app: &App| {
                app.actions
                    .iter()
                    .filter_map(|(r, act)| match *act {
                        Act::LoadPrice(id) => Some((*r, id)),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            let active = shown(&a);
            assert_eq!(active.len(), 4);
            assert_eq!(active[0].1, 0);
            assert!(active
                .windows(2)
                .all(|r| r[0].0 .1 + r[0].0 .3 <= r[1].0 .1));
            assert!(active.last().unwrap().0 .1 + active.last().unwrap().0 .3 <= 562);
            for (area, _) in &active {
                assert!(hit(*area, (462, area.1 + 10)));
                for x in 463..=465 {
                    assert!(!hit(*area, (x, area.1 + 10)), "x={x} at {scale}");
                }
            }
            a.hover = (462, 488);
            a.hot = Act::LoadPrice(active[0].1);
            a.scroll(1);
            assert_eq!(a.hot, Act::Noop);
            assert_eq!(a.hover, (462, 488));
            a.render(&mut c);
            assert_eq!(shown(&a).last().unwrap().1, 1);
            a.hot = Act::LoadPrice(1);
            a.act(Act::LoadPrice(1));
            assert_eq!(a.hot, Act::Noop);
            assert_eq!(a.deal.total, Some(rows[1].total));
        }
    }
}

//! Compare two English tooltips locally. The baseline contains only displayed
//! item fields and rolls. It never captures clipboard contents on its own.
use super::*;
use regex::Regex;
use std::{
    collections::{BTreeMap, HashSet},
    sync::LazyLock,
};

const ROWS: usize = 5;
const INCOMPLETE: &str = "Copy a complete English item tooltip with Ctrl+F.";
const HIDDEN: &str = "Unidentified rolls are hidden. Earlier values cannot be inferred.";
const LIMIT: &str = "This tooltip is too long for a reliable comparison.";

pub(super) fn tooltip_lines(text: &str) -> impl Iterator<Item = &str> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take_while(|line| {
            !["Note:", "~price", "~b/o"].iter().any(|prefix| {
                line.get(..prefix.len())
                    .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
            })
        })
}

// Use the same eligibility check for the camera and the actual snapshot.
pub(super) fn snapshot_item(item: &trade::Item, text: &str) -> bool {
    let normalized;
    let text = if text.contains(['\u{200b}', '\u{feff}', '\u{a0}', '\u{202f}']) {
        normalized = text
            .replace(['\u{200b}', '\u{feff}'], "")
            .replace(['\u{a0}', '\u{202f}'], " ");
        normalized.as_str()
    } else {
        text
    };
    item.identified
        && matches!(item.rarity.as_str(), "Normal" | "Magic" | "Rare" | "Unique")
        && !item.is_gem()
        && !matches!(item.class, "SoulCore" | "Currency")
        && !matches!(item.category, "map" | "map.fragment")
        && !tooltip_lines(text).any(|s| {
            s.starts_with("Stack Size:")
                || matches!(
                    s,
                    "Item Class: Socketable Items"
                        | "Item Class: Stackable Currency"
                        | "Item Class: Currency"
                )
        })
}

#[derive(Default)]
pub(super) struct Memory {
    before: Option<Snapshot>,
    pending: bool,
}

impl Memory {
    pub(super) fn remember(&mut self, text: &str) -> Result<(), String> {
        // Do not lose a usable baseline when a replacement cannot be parsed.
        let snapshot = Snapshot::read(text)?;
        if snapshot.corruptions() >= 2 {
            return Err("Already twice corrupted.".into());
        }
        self.before = Some(snapshot);
        self.pending = true;
        Ok(())
    }

    pub(super) fn clear(&mut self) {
        self.before = None;
        self.pending = false;
    }

    // An item tooltip has no unique ID. Only interrupt pricing once, after
    // a new corruption and a conservative match. A renamed item is still
    // reviewable manually using the saved snapshot.
    pub(super) fn after_corruption(&mut self, item: Option<&trade::Item>, raw: &str) -> bool {
        if !self.pending || !item.is_some_and(|i| i.corrupted && i.identified) {
            return false;
        }
        let (Some(old), Ok(now)) = (&self.before, Snapshot::read(raw)) else {
            return false;
        };
        if old.base != now.base
            || old.title != now.title
            || old.rarity != now.rarity
            || old.level != now.level
            || now.corruptions() <= old.corruptions()
        {
            return false;
        }
        self.pending = false;
        true
    }

    pub(super) fn has_item(&self) -> bool {
        self.before.is_some()
    }
}

#[derive(Debug)]
struct Snapshot {
    title: String,
    base: String,
    level: i32,
    rarity: String,
    state: String,
    lines: Vec<Line>,
}

#[derive(Debug)]
struct Line {
    origin: &'static str,
    label: String,
    text: String,
    // The displayed roll is outside the optional parenthesized range.
    rolled: String,
    shape: String,
    // Keep adjacent fragments together only inside one modifier group.
    group: usize,
}

static NUM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([+-]?[0-9]+(?:\.[0-9]+)?)(?:\([+-]?[0-9]+(?:\.[0-9]+)?(?:-[+-]?[0-9]+(?:\.[0-9]+)?)?\))?").unwrap()
});
static TIER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\btier:\s*([0-9]{1,2})\b").unwrap());
static PATTERNS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    include_str!("../data/trade/stats.tsv")
        .lines()
        .filter_map(|s| s.split_once('\t').map(|v| v.0))
        .collect()
});

fn shape(text: &str) -> String {
    NUM.replace_all(text, "#").to_ascii_lowercase()
}

fn source(header: &str) -> &'static str {
    // Quoted affix names can themselves contain words such as "Corruption".
    let lower = header
        .split('"')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if lower.contains("soul core") {
        return "Soul core";
    }
    for word in lower.split(|c: char| !c.is_ascii_alphabetic()) {
        match word {
            "implicit" => return "Implicit",
            "enchant" | "enchantment" => return "Enchant",
            "rune" | "runic" => return "Rune",
            "fractured" => return "Fractured",
            "desecrated" => return "Desecrated",
            "crafted" => return "Crafted",
            "veiled" => return "Veiled",
            "mutated" => return "Mutated",
            "sanctum" => return "Sanctum",
            "corrupted" | "corruption" => return "Corruption",
            "bonded" => return "Bonded",
            _ => (),
        }
    }
    "Mod"
}

impl Line {
    fn new(text: String, origin: &'static str, label: String, group: usize) -> Self {
        let rolled = NUM.replace_all(&text, "$1").to_string();
        let shape = if origin == "Property" {
            text.split_once(':')
                .map_or(&*text, |v| v.0)
                .to_ascii_lowercase()
        } else {
            shape(&text)
        };
        Self {
            origin,
            label,
            text,
            rolled,
            shape,
            group,
        }
    }

    fn parse(raw: &str, header: &str, group: usize) -> Option<Self> {
        let text = raw.trim_end_matches(" (augmented)");
        let mut text = text.trim_end_matches(" — Unscalable Value");
        let mut origin = source(header);
        if let Some((body, tag)) = text.rsplit_once(" (") {
            if let Some(tag) = tag.strip_suffix(')') {
                let kind = source(tag);
                if kind != "Mod" || tag.eq_ignore_ascii_case("explicit") {
                    text = body;
                    origin = kind;
                }
            }
        }
        text = text.trim_end_matches(" — Unscalable Value");
        if let Some((key, _)) = text.split_once(':') {
            match key {
                "Sockets" | "Quality" => origin = "Property",
                x if x.starts_with("Quality (") => origin = "Property",
                "Grants Skill" => origin = "Skill",
                "Bonded" => origin = "Bonded",
                x if crate::swap::conditional(&x.to_ascii_lowercase()) && text.ends_with(':') => (),
                _ => return None, // equipment totals, requirements, notes and identifiers
            }
        }
        if text.is_empty() || text.starts_with('(') || text.contains("://") {
            return None;
        }
        let label = if origin != "Mod" {
            origin.to_string()
        } else {
            let prefix = if header.contains("Prefix") {
                "Prefix"
            } else if header.contains("Suffix") {
                "Suffix"
            } else {
                "Mod"
            };
            TIER.captures(header)
                .map_or_else(|| prefix.to_owned(), |c| format!("{prefix} T{}", &c[1]))
        };
        Some(Self::new(text.to_owned(), origin, label, group))
    }

    fn displayable(&self) -> bool {
        self.label != "Mod"
            || self.text.bytes().any(|b| b.is_ascii_digit())
            || PATTERNS.contains(self.shape.as_str())
            || [
                "Cannot ",
                "You ",
                "Your ",
                "Grants ",
                "Allocates ",
                "Gain ",
                "Lose ",
            ]
            .iter()
            .any(|s| self.text.starts_with(s))
    }

    fn change(&self, current: &Line) -> String {
        if self.origin == "Property" {
            let value = current
                .text
                .split_once(':')
                .map_or(&*current.text, |v| v.1.trim());
            return format!("{}  →  {value}", self.text);
        }
        let mut old = NUM.captures_iter(&self.text);
        NUM.replace_all(&current.text, |cap: &regex::Captures<'_>| {
            let new = &cap[0];
            match old.next() {
                Some(prev) if prev[1] != cap[1] => format!("{} → {new}", &prev[0]),
                _ => new.to_string(),
            }
        })
        .to_string()
    }
}

fn modifiers(parts: Vec<Line>) -> Result<Vec<Line>, String> {
    let mut input = parts.into_iter().peekable();
    let mut out = Vec::new();
    while let Some(mut row) = input.next() {
        // An advanced header can cover multiple independent rolls. Merge
        // only recognized continuations, never every line below a header.
        for _ in 0..2 {
            let Some(next) = input.peek() else { break };
            if next.group != row.group || next.origin != row.origin || row.origin == "Property" {
                break;
            }
            let joined = format!("{} {}", row.text, next.text);
            let prefix = crate::swap::conditional(&row.shape) && row.shape.ends_with([',', ':']);
            let suffix = crate::swap::conditional(&next.shape)
                && !next.shape.ends_with([',', ':'])
                && !next.shape.contains('#');
            if !prefix && !suffix && !PATTERNS.contains(shape(&joined).as_str()) {
                break;
            }
            input.next();
            row = Line::new(joined, row.origin, row.label, row.group);
        }
        if row.displayable() {
            if out.len() >= 64 || row.text.len() > 512 {
                return Err(LIMIT.into());
            }
            out.push(row);
        }
    }
    Ok(out)
}

impl Snapshot {
    fn corruptions(&self) -> u8 {
        if self.state.contains("Twice corrupted") {
            2
        } else if self.state.contains("Corrupted") {
            1
        } else {
            0
        }
    }

    fn read(text: &str) -> Result<Self, String> {
        if text.len() > 48 * 1024
            || text.lines().count() > 192
            || text.lines().any(|s| s.len() > 512)
        {
            return Err(LIMIT.into());
        }
        if text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            return Err(INCOMPLETE.into());
        }
        if text.trim().is_empty() {
            return Err(INCOMPLETE.into());
        }
        let item = trade::parse(text)?;
        if !item.identified {
            return Err(HIDDEN.into());
        }
        let clean = text
            .trim()
            .trim_start_matches('\u{feff}')
            .replace(['−', '–'], "-")
            .replace('\u{200b}', "")
            .replace('\u{a0}', " ");
        if !snapshot_item(&item, &clean) {
            return Err("Check identified equipment, a jewel or a tablet.".into());
        }
        let mut lines = tooltip_lines(&clean).peekable();
        if lines.peek().is_some_and(|s| s.starts_with("Item Class:")) {
            lines.next();
        }
        lines.next(); // rarity and heading already checked by trade::parse
        if lines
            .peek()
            .is_some_and(|s| s.starts_with("You cannot use this item"))
        {
            lines.next();
            lines.next_if_eq(&"--------");
        }
        let mut body = lines.skip_while(|s| *s != "--------").skip(1).peekable();
        if body.peek().is_none() {
            return Err(INCOMPLETE.into());
        }
        let mut parts = Vec::new();
        let mut header = "";
        let mut requirements = false;
        let mut pending = false;
        let mut group = 0;
        let mut status = Vec::new();
        for raw in body {
            if raw == "--------" {
                if pending {
                    return Err(INCOMPLETE.into());
                }
                header = "";
                requirements = false;
                group += 1;
                continue;
            }
            // A property or metadata line cannot complete a dangling
            // advanced modifier. Preserve the last usable snapshot instead.
            if pending
                && [
                    "Item Level:",
                    "Requirements:",
                    "Requires:",
                    "Sockets:",
                    "Quality:",
                    "Quality (",
                    "Level:",
                    "Str:",
                    "Dex:",
                    "Int:",
                ]
                .iter()
                .any(|key| raw.starts_with(*key))
            {
                return Err(INCOMPLETE.into());
            }
            if raw.starts_with("Requirements:") || raw.starts_with("Requires:") {
                requirements = true;
                continue;
            }
            if requirements {
                if matches!(
                    raw,
                    "Corrupted"
                        | "Mirrored"
                        | "Sanctified"
                        | "Split"
                        | "Twice Corrupted"
                        | "Double Corrupted"
                ) || raw.starts_with('{')
                {
                    requirements = false;
                } else {
                    continue;
                }
            }
            match raw {
                "Corrupted" | "Mirrored" | "Sanctified" | "Split" => {
                    status.push(raw);
                    continue;
                }
                "Twice Corrupted" | "Double Corrupted" => {
                    status.push("Twice corrupted");
                    continue;
                }
                _ => (),
            }
            if raw.starts_with('{') {
                if pending || !raw.ends_with('}') {
                    return Err(INCOMPLETE.into());
                }
                header = raw;
                pending = true;
                group += 1;
                continue;
            }
            let shown = trade::display_text(raw);
            if let Some(line) = Line::parse(&shown, header, group) {
                if pending && line.origin == "Property" {
                    return Err(INCOMPLETE.into());
                }
                pending = false;
                parts.push(line);
            } else if pending && shown.contains(':') {
                return Err(INCOMPLETE.into());
            }
        }
        let lines = modifiers(parts)?;
        if pending
            || (item.rarity != "Normal" && !lines.iter().any(|line| line.origin != "Property"))
            || (item.rarity == "Normal" && lines.is_empty() && item.level == 0)
        {
            return Err(INCOMPLETE.into());
        }
        let base = trade::display_text(&item.base);
        let title = trade::display_text(&item.name);
        if base.is_empty() || title.is_empty() {
            return Err(INCOMPLETE.into());
        }
        status.sort_unstable();
        status.dedup();
        Ok(Self {
            title,
            base,
            level: item.level,
            rarity: item.rarity,
            state: if status.is_empty() {
                "Uncorrupted".into()
            } else {
                status.join(" · ")
            },
            lines,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Mark {
    State,
    Added,
    Removed,
    Roll,
    Changed,
    Check,
    Same,
    Current,
}
const BRONZE: u32 = 0xc4a77d;
const CREAM: u32 = 0xe2d5be;
const SAGE: u32 = 0xa7b79a;
const CLAY: u32 = 0xd28f7a;

impl Mark {
    fn style(self) -> (&'static str, u32) {
        match self {
            Self::State => ("Status", BRONZE),
            Self::Added => ("Added", SAGE),
            Self::Removed => ("Removed", CLAY),
            Self::Roll => ("Roll", BRONZE),
            Self::Changed => ("Changed", BRONZE),
            Self::Check => ("Check", BRONZE),
            Self::Same => ("Same", DUST),
            Self::Current => ("Current", CREAM),
        }
    }
}
#[derive(Debug)]
struct Entry {
    mark: Mark,
    source: String,
    text: String,
}
impl Entry {
    fn line(mark: Mark, row: &Line) -> Self {
        Self {
            mark,
            source: row.label.clone(),
            text: row.text.clone(),
        }
    }
    fn uncertain(row: &Line, when: &str) -> Self {
        Self {
            mark: Mark::Check,
            source: row.label.clone(),
            text: format!("{when}  ·  {}", row.text),
        }
    }
}

// A copied item has no stable identity. Compare sources and visible
// templates, preserve multiplicity, and never pair ambiguous duplicates.
fn compare(before: &Snapshot, now: &Snapshot) -> Result<Vec<Entry>, &'static str> {
    if !before.base.eq_ignore_ascii_case(&now.base) {
        return Err("Different bases. Check the original item or clear the snapshot.");
    }
    if before.level > 0 && now.level > 0 && before.level != now.level {
        return Err("Item levels differ. Check the original item or clear the snapshot.");
    }
    let mut out = Vec::new();
    for (field, old, new) in [
        ("Item", &before.state, &now.state),
        ("Rarity", &before.rarity, &now.rarity),
    ] {
        if old != new {
            out.push(Entry {
                mark: Mark::State,
                source: field.into(),
                text: format!("{old}  →  {new}"),
            });
        }
    }
    if before.rarity == now.rarity && before.title != now.title {
        if before.rarity == "Unique" {
            return Err("Different unique items. Check the saved item.");
        }
        if before.rarity == "Rare" {
            out.push(Entry {
                mark: Mark::Check,
                source: "Name".into(),
                text: "Rare name changed. Confirm this is the same item.".into(),
            });
        }
    }
    #[derive(Default)]
    struct Bucket<'a> {
        old: Vec<&'a Line>,
        new: Vec<&'a Line>,
    }
    let mut groups = BTreeMap::<_, Bucket>::new();
    for line in &before.lines {
        groups
            .entry((line.origin, &line.shape))
            .or_default()
            .old
            .push(line);
    }
    for line in &now.lines {
        groups
            .entry((line.origin, &line.shape))
            .or_default()
            .new
            .push(line);
    }
    for (_, mut group) in groups {
        let repeated = group.old.len() > 1 || group.new.len() > 1;
        // Exact text first, then the same value if just one tooltip carries
        // advanced ranges. Don't turn a switch of copy format into a reroll.
        for (exact, allow_plain) in [(true, false), (false, false), (false, true)] {
            group.old.retain(|old| {
                let Some(i) = group.new.iter().position(|new| {
                    if exact {
                        return old.text == new.text && old.label == new.label;
                    }
                    let compatible = old.label == new.label
                        || (allow_plain && (old.label == "Mod" || new.label == "Mod"));
                    compatible
                        && old.rolled.eq_ignore_ascii_case(&new.rolled)
                        && (old.text == new.text
                            || old.text == old.rolled
                            || new.text == new.rolled)
                }) else {
                    return true;
                };
                let new = group.new.remove(i);
                out.push(Entry::line(
                    Mark::Same,
                    if old.text.len() > new.text.len() {
                        old
                    } else {
                        new
                    },
                ));
                false
            });
        }
        if group.old.is_empty() {
            out.extend(group.new.iter().map(|n| Entry::line(Mark::Added, n)));
        } else if group.new.is_empty() {
            out.extend(group.old.iter().map(|o| Entry::line(Mark::Removed, o)));
        } else {
            let (old, new) = (group.old[0], group.new[0]);
            let conflicting = old.label != new.label && old.label != "Mod" && new.label != "Mod";
            if repeated || conflicting || old.rolled.eq_ignore_ascii_case(&new.rolled) {
                out.extend(group.old.iter().map(|o| Entry::uncertain(o, "Before")));
                out.extend(group.new.iter().map(|n| Entry::uncertain(n, "Now")));
            } else {
                out.push(Entry {
                    mark: if new.origin == "Property" {
                        Mark::Changed
                    } else {
                        Mark::Roll
                    },
                    source: new.label.clone(),
                    text: old.change(new),
                });
            }
        }
    }
    out.sort_by_key(|v| v.mark);
    Ok(out)
}

struct Panel<'a> {
    before: Option<&'a Snapshot>,
    now: Option<Snapshot>,
    rows: Vec<Entry>,
    error: Option<String>,
}

impl Memory {
    fn panel(&self, raw: &str) -> Panel<'_> {
        let before = self.before.as_ref();
        let mut panel = Panel {
            before,
            now: None,
            rows: Vec::new(),
            error: None,
        };
        let now = match Snapshot::read(raw) {
            Ok(item) => item,
            Err(error) => {
                panel.error = Some(error);
                return panel;
            }
        };
        if let Some(old) = before {
            match compare(old, &now) {
                Ok(lines) => panel.rows = lines,
                Err(why) => panel.error = Some(why.into()),
            }
        } else {
            panel.rows = now
                .lines
                .iter()
                .map(|line| Entry::line(Mark::Current, line))
                .collect();
        }
        panel.now = Some(now);
        panel
    }
}

fn relief(c: &mut Canvas, text: &str, area: Box4, size: i32, ink: u32, style: u32) {
    let (x, y, w, h) = area;
    c.text(text, (x, y + 1, w, h), size, 0x020202, style);
    c.text(text, area, size, ink, style);
}

fn fit(c: &mut Canvas, text: &str, area: Box4, max: i32, style: u32) -> i32 {
    (12..=max)
        .rev()
        .find(|n| c.fits(text, area, *n, style))
        .unwrap_or(11)
}

fn summary(c: &mut Canvas, slot: &str, item: Option<&Snapshot>, x: i32, first: bool, wrap: bool) {
    let accent = if first { DUST } else { BRONZE };
    let rule = if wrap { 128 } else { 130 };
    relief(c, slot, (x + 19, 110, 181, rule - 111), 12, accent, 5);
    c.fill((x + 33, rule, 153, 1), 0x50412e);
    if let Some(item) = item {
        let ink = match item.rarity.as_str() {
            "Rare" => 0xd8bf93,
            "Unique" => 0xcc9c7a,
            _ => CREAM,
        };
        let title = if wrap {
            (x + 11, 129, 197, 35)
        } else {
            (x + 11, 132, 197, 25)
        };
        let multiline = wrap && !c.fits(&item.title, title, 13, 5);
        let style = if multiline { 21 } else { 5 };
        let size = fit(
            c,
            &item.title,
            title,
            if multiline { 14 } else { 19 },
            style,
        );
        relief(c, &item.title, title, size, ink, style);
        let mut description = item.rarity.clone();
        if item.level > 0 {
            description.push_str(&format!("  ·  iLvl {}", item.level));
        }
        if item.title != item.base {
            description.push_str(&format!("  ·  {}", item.base));
        }
        let area = if wrap {
            (x + 10, 164, 199, 17)
        } else {
            (x + 10, 157, 199, 19)
        };
        let size = fit(c, &description, area, 13, 1);
        c.text(description, area, size, CREAM, 1);
        let area = if wrap {
            (x + 9, 181, 201, 17)
        } else {
            (x + 9, 176, 201, 21)
        };
        let size = fit(c, &item.state, area, 13, 5);
        c.text(
            &item.state,
            area,
            size,
            if item.state.contains("Corrupted") || item.state.contains("Twice") {
                CLAY
            } else {
                DUST
            },
            5,
        );
    } else {
        c.text(
            host::item_hint(if first {
                "Save a snapshot before corrupting this item."
            } else {
                "Check a complete item with Ctrl+F."
            }),
            (x + 17, 143, 185, 53),
            13,
            DUST,
            17,
        );
    }
}

impl App {
    pub(super) fn craft_limit(&self) -> usize {
        self.craft
            .panel(&self.inspect_text)
            .rows
            .len()
            .saturating_sub(ROWS)
    }
    pub(super) fn craft_panel(&mut self, c: &mut Canvas) {
        let panel = self.craft.panel(&self.inspect_text);
        let saved = self.craft.has_item();
        let usable = panel.now.is_some();
        // A single deep tray keeps the two item states on the same baseline.
        c.fill((19, 108, 450, 94), 0x100f0d);
        for (i, (top, bottom)) in [
            (0x0b0907, 0x716046),
            (0x8c7755, 0x403627),
            (0x392f23, 0x0b0907),
            (0x070605, 0x27221b),
        ]
        .into_iter()
        .enumerate()
        {
            let d = i as i32;
            c.fill((19 + d, 108 + d, 450 - d * 2, 1), top);
            c.fill((19 + d, 109 + d, 1, 92 - d * 2), top);
            c.fill((19 + d, 201 - d, 450 - d * 2, 1), bottom);
            c.fill((468 - d, 109 + d, 1, 92 - d * 2), bottom);
        }
        // Reserve the same two-line title space on both sides when either name is long.
        let wrap = [(panel.before, 30), (panel.now.as_ref(), 261)]
            .into_iter()
            .any(|(item, x)| item.is_some_and(|s| !c.fits(&s.title, (x, 132, 197, 25), 13, 5)));
        summary(c, "BEFORE", panel.before, 19, true, wrap);
        summary(c, "CURRENT", panel.now.as_ref(), 250, false, wrap);
        for y in [117, 169] {
            c.fill((243, y, 1, 23), 0x473b29);
            c.fill((244, y, 1, 23), 0x060504);
        }
        relief(c, "→", (229, 139, 30, 30), 19, BRONZE, 5);
        let n = panel.rows.len();
        let same = panel
            .rows
            .iter()
            .filter(|line| line.mark == Mark::Same)
            .count();
        let uncertain = panel.rows.iter().any(|line| line.mark == Mark::Check);
        let offset = self.scroll.min(n.saturating_sub(ROWS));
        let detail: String = if panel.error.is_some() {
            "Check item".into()
        } else if !saved {
            "Before corruption".into()
        } else if same == n {
            "No visible changes".into()
        } else if uncertain {
            format!("{} same   ·   Review", same)
        } else {
            format!("{} changed   ·   {same} same", n - same)
        };
        self.band(
            c,
            205,
            if saved {
                "ITEM CHANGES"
            } else {
                "CURRENT ITEM"
            },
            &detail,
        );
        if let Some(msg) = &panel.error {
            relief(
                c,
                "Comparison unavailable",
                (32, 297, 424, 36),
                20,
                BRONZE,
                5,
            );
            self.line(c, 344);
            c.text(host::item_hint(msg), (45, 366, 398, 93), 15, CREAM, 17);
        } else if panel.rows.is_empty() {
            c.text(
                "No modifier lines to show.",
                (30, 317, 428, 47),
                15,
                DUST,
                1,
            );
        }
        for (i, entry) in panel.rows.iter().skip(offset).take(ROWS).enumerate() {
            let y = 232 + i as i32 * 51;
            let (label, ink) = entry.mark.style();
            if i > 0 {
                c.fill((31, y - 1, 426, 1), 0x0a0908);
                c.fill((31, y, 426, 1), 0x3b3730);
            }
            let status = (33, y + 4, 88, 23);
            let size = fit(c, label, status, 15, 4);
            relief(c, label, status, size, ink, 4);
            let source = (33, y + 25, 88, 20);
            let size = fit(c, &entry.source, source, 12, 0);
            c.text(&entry.source, source, size, DUST, 0);
            let area = (128, y, 331, 50);
            let color = match entry.mark {
                Mark::Same => DUST,
                _ => CREAM,
            };
            if c.fits(&entry.text, area, 14, 0) {
                let size = fit(c, &entry.text, area, 16, 0);
                relief(c, &entry.text, area, size, color, 0);
            } else {
                let area = (128, y + 4, 331, 43);
                let size = fit(c, &entry.text, area, 14, 16);
                relief(c, &entry.text, area, size, color, 16);
            }
        }
        let hint = if panel.error.is_some() && !usable {
            if saved {
                "Your saved item is unchanged.".into()
            } else {
                "No item saved yet.".into()
            }
        } else if n > ROWS {
            format!(
                "{}–{} of {n}   ·   Scroll for more",
                offset + 1,
                offset + ROWS
            )
        } else if !saved {
            "One snapshot per session. Clear it to start over.".into()
        } else if uncertain {
            "Check   ·   Confirm item identity and uncertain rolls".into()
        } else {
            "Verify both items. Copied text cannot prove identity.".into()
        };
        let prompt = if panel.error.is_some() {
            if usable {
                "Your snapshot is safe. Check the original item or clear the snapshot."
            } else if panel.error.as_deref() == Some(HIDDEN) {
                "Identify the item first. Hidden rolls cannot be recovered."
            } else {
                "Hover over the item and press Ctrl+F, then reopen this panel."
            }
        } else if !saved {
            "Save a snapshot before corruption, then check the item again with Ctrl+F."
        } else if n == same {
            "Press Esc, corrupt the item in game, then hover it and press Ctrl+F."
        } else {
            "Comparison uses the two copied tooltips."
        };
        self.line(c, 487);
        let area = (65, 490, 358, 28);
        let size = fit(c, &hint, area, 13, 5);
        relief(c, &hint, area, size, BRONZE, 5);
        let area = (31, 524, 426, 39);
        let prompt = host::item_hint(prompt);
        let size = fit(c, &prompt, area, 13, 17);
        c.text(prompt, area, size, CREAM, 17);
        if n > ROWS {
            self.btn(
                c,
                (19, 489, 41, 30),
                "‹",
                false,
                Act::Scroll(-(ROWS as i32)),
            );
            self.btn(c, (428, 489, 41, 30), "›", false, Act::Scroll(ROWS as i32));
        }
        self.line(c, 565);
        self.btn(
            c,
            (19, 572, 143, 36),
            "‹  Price check",
            false,
            Act::ReturnPrice,
        );
        if saved {
            self.btn(
                c,
                (288, 572, 181, 36),
                "Clear snapshot",
                false,
                Act::ClearCraft,
            );
        } else if usable {
            self.btn(
                c,
                (288, 572, 181, 36),
                "Save snapshot",
                false,
                Act::Remember,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(mods: &str) -> String {
        format!("Item Class: Rings\nRarity: Rare\nGold Song\nGold Ring\n--------\nItem Level: 82\n--------\n{mods}")
    }

    fn changes(old: &str, new: &str) -> Vec<Entry> {
        compare(&Snapshot::read(old).unwrap(), &Snapshot::read(new).unwrap()).unwrap()
    }

    #[test]
    fn auto_compare_once_after_corruption_only_and_keep_before() {
        let raw = ring("+26 to Intelligence");
        let post = ring("+27 to Intelligence\n--------\nCorrupted");
        let mut m = Memory::default();
        let check =
            |m: &mut Memory, text: &str| m.after_corruption(trade::parse(text).ok().as_ref(), text);
        m.remember(&raw).unwrap();
        for bad in [
            raw.clone(),
            ring("+29 to Intelligence"),
            post.replace("Gold Song", "Gold Band"),
            post.replace("Gold Ring", "Ruby Ring"),
            post.replace("82", "84"),
            "truncated".into(),
            post.replace("+27 to Intelligence", "Unidentified"),
        ] {
            assert!(!check(&mut m, &bad));
        }
        assert!(check(&mut m, &post));
        assert!(!check(&mut m, &post));
        assert_eq!(
            m.panel(&post)
                .rows
                .iter()
                .filter(|r| r.mark != Mark::Same)
                .count(),
            2
        );
        m.remember(&post).unwrap();
        assert!(!check(&mut m, &post));
        let twice = post.replace("Corrupted", "Twice Corrupted");
        assert!(check(&mut m, &twice));
        m.clear();
        assert!(!check(&mut m, &twice));
    }

    #[test]
    fn corruption_added_removed_rolls_and_source_kinds() {
        let before = ring("{ Implicit Modifier }\n+8(4-9)% to Fire Resistance\n--------\n{ Prefix Modifier \"Life\" (Tier: 3) }\n+50(48-55) to maximum Life\n{ Suffix Modifier }\n+8% to Fire Resistance\n+10 to Dexterity");
        let now = ring("+8% to Fire Resistance (implicit)\n--------\n+15 to Strength\n+8% to Fire Resistance\n{ Prefix Modifier \"Life\" (Tier: 3) }\n+54(48-55) to maximum Life\n--------\nCorrupted");
        let rows = changes(&before, &now);
        assert_eq!(
            rows.iter().map(|v| v.mark).collect::<Vec<_>>(),
            [
                Mark::State,
                Mark::Added,
                Mark::Removed,
                Mark::Roll,
                Mark::Same,
                Mark::Same
            ]
        );
        assert_eq!(rows[0].text, "Uncorrupted  →  Corrupted");
        assert_eq!(rows[1].text, "+15 to Strength");
        assert_eq!(rows[2].text, "+10 to Dexterity");
        assert_eq!(rows[3].source, "Prefix T3");
        assert_eq!(rows[3].text, "+50(48-55) → +54(48-55) to maximum Life");
        assert!(rows
            .iter()
            .any(|r| r.source == "Implicit" && r.mark == Mark::Same));
        let twice = changes(&now, &now.replace("Corrupted", "Double Corrupted"));
        assert_eq!(twice[0].text, "Corrupted  →  Twice corrupted");
        let implicit = changes(
            &ring("+12% to Fire Resistance (implicit)"),
            &ring("+12% to Fire Resistance (rune)"),
        );
        assert_eq!(implicit[0].source, "Rune");
        assert_eq!(implicit[1].source, "Implicit");
    }

    #[test]
    fn weapon_range_socket_quality_rune_and_implicit_changes_are_separate() {
        let old = "Item Class: Bows\nRarity: Rare\nEvening Flight\nRider Bow\n--------\nQuality: +14% (augmented)\nPhysical Damage: 36-61\nAttacks per Second: 1.2\n--------\nRequirements:\nLevel: 45\nDex: 99\n--------\nSockets: S S\n--------\nItem Level: 82\n--------\n{ Implicit Modifier }\n+5(1-6)% to Critical Hit Chance\n--------\nAdds 3(1-5) to 82(62-89) Lightning Damage\n+12% to Cold Resistance (rune)";
        let now = old
            .replace("14%", "20%")
            .replace("36-61", "45-70")
            .replace("S S\n", "S S S\n")
            .replace("5(1-6)", "6(1-6)")
            .replace("3(1-5)", "4(1-5)")
            .replace("82(62-89)", "85(62-89)")
            .replace("+12% to Cold Resistance", "+15% to Cold Resistance");
        let rows = changes(old, &now);
        assert_eq!(rows.len(), 5);
        assert!(rows
            .iter()
            .any(|r| r.mark == Mark::Changed && r.text == "Sockets: S S  →  S S S"));
        assert!(rows
            .iter()
            .any(|r| r.mark == Mark::Changed && r.text == "Quality: +14%  →  +20%"));
        assert!(rows
            .iter()
            .any(|r| r.source == "Rune" && r.mark == Mark::Roll));
        assert!(rows
            .iter()
            .any(|r| r.source == "Implicit" && r.mark == Mark::Roll));
        assert!(rows.iter().any(
            |r| r.text.contains("3(1-5) → 4(1-5)") && r.text.contains("82(62-89) → 85(62-89)")
        ));
    }

    #[test]
    fn unique_multi_line_conditions_and_plain_copy_are_order_independent() {
        let old = "Item Class: Amulets\nRarity: Unique\nAstramentis\nStellar Amulet\n--------\nItem Level: 82\n--------\n+6(5-7) to all Attributes (implicit)\n--------\nWhile on Low Life,\n+8% to [ColdResistance|Cold Resistance]\n−4(-8--2) to [Strength]\nCannot be Ignited\n--------\nNote: ~price 20 divine";
        let now = "Item Class: Amulets\nRarity: Unique\nAstramentis\nStellar Amulet\n--------\nItem Level: 82\n--------\nCannot be Ignited\n-5(-8--2) to Strength\nWhile on Low Life, +8% to Cold Resistance\n+6 to all Attributes (implicit)";
        let rows = changes(old, now);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].text, "-4(-8--2) → -5(-8--2) to Strength");
        assert!(rows[1..].iter().all(|v| v.mark == Mark::Same));
        assert!(!format!("{:?}", Snapshot::read(old).unwrap()).contains("divine"));
        assert!(changes(now, now).iter().all(|v| v.mark == Mark::Same));
    }

    #[test]
    fn duplicate_rolls_match_exact_text_first_and_never_guess_pairs() {
        let old = ring("+5 to Strength\n+7 to Strength\n+7 to Strength");
        let now = ring("+7 to Strength\n+6 to Strength\n+5 to Strength");
        let rows = changes(&old, &now);
        assert_eq!(rows.iter().filter(|r| r.mark == Mark::Same).count(), 2);
        assert_eq!(rows.iter().filter(|r| r.mark == Mark::Check).count(), 2);
        assert!(!rows.iter().any(|r| r.mark == Mark::Roll));
        let one = changes(&old, &ring("+5 to Strength\n+7 to Strength"));
        assert_eq!(one[0].mark, Mark::Removed);
        assert_eq!(one.len(), 3);
        let tiers = changes(
            &ring("{ Prefix Modifier (Tier: 2) }\n+5 to Strength"),
            &ring("{ Suffix Modifier (Tier: 1) }\n+6 to Strength"),
        );
        assert!(tiers.iter().all(|r| r.mark == Mark::Check));
    }

    #[test]
    fn malformed_hidden_and_mismatched_tooltips_preserve_baseline() {
        let mut memory = Memory::default();
        let item = ring("+30 to maximum Life");
        memory.remember(&item).unwrap();
        for bad in [
            String::new(),
            item.repeat(2),
            ring("Unidentified"),
            ring("Unidentified (Tier 4)"),
            ring("{ Prefix Modifier }"),
            ring("Note: ~price 1 divine"),
            ring(&"x".repeat(513)),
            ring(&"+1 to Strength\n".repeat(65)),
            ring(&"a\n".repeat(195)),
            ring("bad\u{0000}"),
            ring("+10 to Dexterity\n{ invalid"),
            "Item Class: Skill Gems\nRarity: Gem\nArc\n--------\nLevel: 20".to_string(),
        ] {
            assert!(memory.remember(&bad).is_err(), "{bad}");
            assert!(memory.panel(&bad).error.is_some());
            assert!(memory.has_item());
            assert_eq!(memory.panel(&item).rows[0].mark, Mark::Same);
        }
        assert!(memory
            .remember(&ring("Unidentified"))
            .unwrap_err()
            .contains("cannot be inferred"));
        let other = item.replace("Gold Ring", "Ruby Ring");
        for candidate in [&other, &item.replace("82", "83")] {
            let view = memory.panel(candidate);
            assert!(view.error.is_some() && view.rows.is_empty() && view.now.is_some());
        }
        memory.remember(&other).unwrap();
        assert!(memory.panel(&other).error.is_none());
        memory.clear();
        assert!(!memory.has_item());
        assert_eq!(memory.panel(&item).rows[0].mark, Mark::Current);
    }

    #[test]
    fn properties_cannot_complete_a_truncated_modifier_or_consume_auto_compare() {
        let original = ring("+26 to Intelligence");
        let mut memory = Memory::default();
        memory.remember(&original).unwrap();
        for metadata in [
            "Item Level: 82",
            "Sockets: S",
            "Quality: +20%",
            "Dex: 42",
            "[Quality]: +20%",
            "[Sockets]: S",
            "Armour: 125",
            "Physical Damage: 10-20",
        ] {
            let malformed = ring(&format!(
                "+27 to Intelligence\n{{ Prefix Modifier }}\n{metadata}"
            ));
            assert!(memory.remember(&malformed).is_err(), "{metadata}");
            assert_eq!(memory.panel(&original).rows[0].mark, Mark::Same);
            let post = format!("{malformed}\n--------\nCorrupted");
            assert!(!memory.after_corruption(trade::parse(&post).ok().as_ref(), &post));
        }
        let valid = ring("+27 to Intelligence\n--------\nCorrupted");
        assert!(memory.after_corruption(trade::parse(&valid).ok().as_ref(), &valid));
    }

    #[test]
    fn camera_and_snapshot_ignore_note_continuations_and_reject_runes() {
        let mut app = App::new(true);
        app.change(Page::Check);
        let mut c = Canvas::new(488, 658, 1.).unwrap();
        let base = ring("+20 to Strength");
        for note in [
            "N\u{200b}ote: test",
            "Note: test",
            "nOtE:\tprivate",
            "~PRICE\t1 divine",
            "~B/o\t2 chaos",
        ] {
            let raw =
                format!("{base}\n--------\n{note}\nStack Size: 4/20\n+50 to Dexterity\nCorrupted");
            app.check_item(&raw);
            app.render(&mut c);
            assert!(app.actions.iter().any(|r| r.1 == Act::Remember));
            let rows = changes(&base, &raw);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].mark, Mark::Same);
        }
        for body in ["Stack Size: 3/20", "Item Level: 82"] {
            let raw = format!("Item Class: Runes\nRarity: Normal\nIron Rune\n--------\n{body}");
            app.check_item(&raw);
            app.render(&mut c);
            assert!(!app.actions.iter().any(|r| r.1 == Act::Remember));
            assert!(app.craft.remember(&raw).is_err());
        }
    }

    #[test]
    fn normal_to_rare_preserves_base_and_reports_rarity() {
        let before = "Item Class: Rings\nRarity: Normal\nGold Ring\n--------\nItem Level: 82";
        let rows = changes(before, &ring("+4 to Dexterity"));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].source, "Rarity");
        assert_eq!(rows[1].mark, Mark::Added);
    }
    #[test]
    fn craft_actions_and_paging_are_local_and_guarded() {
        let mut app = App::new(true);
        app.page = Page::Craft;
        app.inspect_text = ring(&"+1 to Dexterity\n".repeat(9));
        let profile = serde_json::to_vec(&app.profile).unwrap();
        let mut c = Canvas::new(488, 658, 1.).unwrap();
        app.render(&mut c);
        assert!(app.actions.iter().any(|r| r.1 == Act::Remember));
        assert!(!app.actions.iter().any(|r| r.1 == Act::Page(Page::Abyss)));
        assert!(!app.actions.iter().any(|r| r.1 == Act::ClearCraft));
        app.act(Act::Remember);
        assert!(app.craft.has_item());
        app.inspect_text = ring(&"+2 to Dexterity\n".repeat(9));
        app.render(&mut c);
        assert!(app.craft_limit() > 0);
        app.scroll(500);
        assert_eq!(app.scroll, app.craft_limit());
        app.inspect_text = ring("Unidentified");
        app.render(&mut c);
        assert!(!app.actions.iter().any(|r| r.1 == Act::Remember));
        assert!(app.actions.iter().any(|r| r.1 == Act::ClearCraft));
        app.act(Act::ClearCraft);
        assert_eq!(app.scroll, 0);
        assert!(!app.craft.has_item());
        assert_eq!(serde_json::to_vec(&app.profile).unwrap(), profile);
    }
}

#[cfg(test)]
mod comparison_regressions {
    use super::*;
    fn ring(body: &str) -> String {
        format!("Item Class: Rings\nRarity: Rare\nWinter Coil\nGold Ring\n--------\nItem Level: 82\n--------\n{body}")
    }
    fn changes(a: &str, b: &str) -> Vec<Mark> {
        let first = Snapshot::read(&ring(a)).unwrap();
        let last = Snapshot::read(&ring(b)).unwrap();
        let rows = compare(&first, &last).unwrap();
        rows.iter().map(|r| r.mark).collect()
    }
    #[test]
    fn corruption_changes_only_one_roll() {
        assert_eq!(
            changes(
                "+12% to Fire Resistance\n+40 to maximum Life",
                "+40 to maximum Life\n+18% to Fire Resistance\n--------\nCorrupted"
            ),
            [Mark::State, Mark::Roll, Mark::Same]
        );
    }
    #[test]
    fn notes_are_not_mods() {
        assert_eq!(
            changes(
                "+12% to Fire Resistance",
                "+12% to Fire Resistance\n--------\nNote: ~price 4 chaos"
            ),
            [Mark::Same]
        );
    }
    #[test]
    fn plain_and_advanced() {
        assert_eq!(
            changes(
                "+12% to Fire Resistance",
                "{ Suffix Modifier \"of Heat\" (Tier: 2) }\n+12(10-14)% to Fire Resistance"
            ),
            [Mark::Same]
        );
    }
    #[test]
    fn rejected_replacement_preserves_original() {
        let mut m = Memory::default();
        m.remember(&ring("+12% to Fire Resistance")).unwrap();
        for raw in [
            "Unidentified",
            "",
            "{ Prefix Modifier }",
            "Mirrored",
            "--------",
        ] {
            assert!(m.remember(&ring(raw)).is_err(), "{raw}");
            assert!(m.has_item());
        }
        assert_eq!(
            m.panel(&ring("+12% to Fire Resistance")).rows[0].mark,
            Mark::Same
        );
        m.clear();
        assert!(!m.has_item());
    }
    #[test]
    fn levels_and_bases_must_agree() {
        let raw = ring("+12% to Fire Resistance");
        let mut m = Memory::default();
        m.remember(&raw).unwrap();
        for other in [
            raw.replace("82", "80"),
            raw.replace("Gold Ring", "Ruby Ring"),
        ] {
            let panel = m.panel(&other);
            assert!(panel.error.is_some() && panel.rows.is_empty());
        }
    }
    #[test]
    fn zero_width_flags() {
        assert_eq!(
            changes(
                "+12% to Fire Resistance",
                "+12% to Fire Resistance\n--------\n\u{200b}Corrupted"
            ),
            [Mark::State, Mark::Same]
        );
    }
    #[test]
    fn changed_socket_count() {
        assert_eq!(
            changes(
                "Sockets: S\n--------\n+12% to Fire Resistance",
                "Sockets: S S\n--------\n+12% to Fire Resistance"
            ),
            [Mark::Changed, Mark::Same]
        );
    }

    #[test]
    fn quoted_names_are_not_modifier_sources() {
        assert_eq!(
            source(r#"{ Suffix Modifier "of Corruption" (Tier: 2) }"#),
            "Mod"
        );
        assert_eq!(
            source(r#"{ Corrupted Implicit Modifier "Flame" }"#),
            "Corruption"
        );
    }
    #[test]
    fn rerolled_end_does_not_flag_unchanged_start() {
        let old = Line::new("Adds 1 to 5 Fire Damage".into(), "Mod", "Mod".into(), 0);
        let new = Line::new(
            "Adds 1(1-2) to 6(4-7) Fire Damage".into(),
            "Mod",
            "Mod".into(),
            0,
        );
        assert_eq!(old.change(&new), "Adds 1(1-2) to 5 → 6(4-7) Fire Damage");
    }
    #[test]
    fn same_value_named_pairs_precede_plain_fallback() {
        let old = "+10 to Strength\n{ Prefix Modifier (Tier: 1) }\n+10(8-12) to Strength";
        let a = "{ Prefix Modifier (Tier: 1) }\n+10 to Strength";
        let b = "{ Suffix Modifier (Tier: 2) }\n+10 to Strength";
        for now in [format!("{a}\n{b}"), format!("{b}\n{a}")] {
            assert_eq!(changes(old, &now), [Mark::Same, Mark::Same]);
        }
    }
    #[test]
    fn renamed_rare_warns_about_item_identity() {
        let raw = ring("+12% to Fire Resistance");
        let before = Snapshot::read(&raw).unwrap();
        let now = Snapshot::read(&raw.replace("Winter Coil", "Bramble Knot")).unwrap();
        assert!(compare(&before, &now)
            .unwrap()
            .iter()
            .any(|r| r.mark == Mark::Check));
    }
    #[test]
    fn different_uniques_on_the_same_base_do_not_compare() {
        let raw = "Item Class: Amulets\nRarity: Unique\nAstramentis\nStellar Amulet\n--------\nItem Level: 82\n--------\n+60 to all Attributes";
        let before = Snapshot::read(raw).unwrap();
        let current = Snapshot::read(&raw.replace("Astramentis", "Other Unique")).unwrap();
        assert!(compare(&before, &current)
            .unwrap_err()
            .contains("Different unique"));
    }
}

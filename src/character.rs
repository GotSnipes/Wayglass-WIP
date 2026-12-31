//! Native views over the saved build snapshot. No game state is read here.
use super::*;
use passives::{Gear, Review};
#[path = "forge.rs"]
pub(super) mod forge;
#[path = "roll_panel.rs"]
mod roll_panel;

const GEAR_LINES: usize = 11;
const TREE_ROWS: usize = 5;
// Two hands flank the helm and amulet. The flasks bookend a single
// charm rail. Retain the wider accessory layouts for extra slots.
const STANDARD: [(&str, Box4); 15] = [
    ("Weapon 1", (20, 179, 132, 109)),
    ("Helmet", (158, 179, 172, 51)),
    ("Weapon 2", (336, 179, 132, 109)),
    ("Amulet", (158, 236, 172, 52)),
    ("Ring 1", (20, 294, 132, 54)),
    ("Body Armour", (158, 294, 172, 72)),
    ("Ring 2", (336, 294, 132, 54)),
    ("Gloves", (20, 354, 132, 66)),
    ("Belt", (158, 372, 172, 48)),
    ("Boots", (336, 354, 132, 66)),
    ("Flask 1", (20, 431, 85, 77)),
    ("Charm 1", (110, 431, 86, 77)),
    ("Charm 2", (201, 431, 86, 77)),
    ("Charm 3", (292, 431, 86, 77)),
    ("Flask 2", (383, 431, 85, 77)),
];
const SLOTS: [(&str, Box4); 16] = [
    ("Weapon 1", (20, 179, 128, 93)),
    ("Helmet", (154, 179, 180, 43)),
    ("Weapon 2", (340, 179, 128, 93)),
    ("Amulet", (154, 228, 180, 44)),
    ("Gloves", (20, 278, 128, 54)),
    ("Body Armour", (154, 278, 180, 72)),
    ("Boots", (340, 278, 128, 54)),
    ("Ring 1", (20, 338, 128, 47)),
    ("Belt", (154, 356, 180, 47)),
    ("Ring 2", (340, 338, 128, 47)),
    ("Flask 1", (20, 391, 128, 63)),
    ("Ring 3", (154, 409, 180, 45)),
    ("Flask 2", (340, 391, 128, 63)),
    ("Charm 1", (20, 460, 145, 48)),
    ("Charm 2", (171, 460, 146, 48)),
    ("Charm 3", (323, 460, 145, 48)),
];
const FOUR_CHARMS: [(&str, Box4); 4] = [
    ("Charm 1", (20, 460, 108, 48)),
    ("Charm 2", (133, 460, 108, 48)),
    ("Charm 3", (246, 460, 108, 48)),
    ("Charm 4", (359, 460, 109, 48)),
];

const EXPANDED: [(&str, Box4); 19] = [
    ("Weapon 1", (20, 179, 128, 84)),
    ("Helmet", (154, 179, 180, 40)),
    ("Weapon 2", (340, 179, 128, 84)),
    ("Amulet", (154, 223, 180, 40)),
    ("Gloves", (20, 267, 128, 44)),
    ("Body Armour", (154, 267, 180, 60)),
    ("Boots", (340, 267, 128, 44)),
    ("Ring 1", (20, 315, 128, 44)),
    ("Belt", (154, 331, 180, 40)),
    ("Ring 2", (340, 315, 128, 44)),
    ("Flask 1", (20, 363, 128, 52)),
    ("Ring 3", (154, 375, 180, 40)),
    ("Flask 2", (340, 363, 128, 52)),
    ("Charm 1", (20, 419, 145, 42)),
    ("Charm 2", (171, 419, 146, 42)),
    ("Charm 3", (323, 419, 145, 42)),
    ("Charm 4", (20, 465, 145, 42)),
    ("Charm 5", (171, 465, 146, 42)),
    ("Charm 6", (323, 465, 145, 42)),
];

fn equipment_slots(n: usize) -> impl Iterator<Item = (&'static str, Box4)> {
    let charms = if n >= 5 {
        &EXPANDED[13..]
    } else if n == 4 {
        &FOUR_CHARMS[..]
    } else {
        &SLOTS[13..]
    };
    let body = if n >= 5 {
        &EXPANDED[..13]
    } else {
        &SLOTS[..13]
    };
    body.iter().chain(charms.iter()).copied()
}

fn protection(profile: &Profile) -> defence::Protection<'_> {
    let mut model = defence::Protection::from(&profile.stats);
    if let Some(review) = profile
        .review
        .as_ref()
        .filter(|r| !r.armour_source.is_empty())
    {
        if !profile.armour_manual {
            model.armour[1..=3]
                .copy_from_slice(&review.armour_by_element.map(|v| v.clamp(0, 2000)));
        }
        // A shared elemental edit has no effect on chaos damage.
        model.armour[4] = review.armour_chaos.clamp(0, 1000);
    }
    model
}

pub(super) fn number(n: i64) -> String {
    if n == i64::MAX {
        return "Immune".into();
    }
    let digits = n.to_string();
    let mut result = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            result.push(',');
        }
        result.push(ch);
    }
    result
}

fn count_label(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

const CLAY: u32 = 0xd29980;
const SAGE: u32 = 0xacc09b;
const BRONZE: u32 = 0xc5a673;
const UNUSED: &str = "Unused  ·  ";
#[derive(Clone, Copy, PartialEq, Debug)]
enum Severity {
    Normal,
    Review,
    Conflict,
}

fn jewel(c: &Canvas, x: i32, y: i32, hue: u32) {
    c.fill((x - 4, y, 9, 1), 0x80613d);
    c.fill((x - 2, y - 1, 5, 3), hue);
}
/// A polished cabochon with a dark, counter-bevelled bronze setting. Four
/// samples per display pixel preserve the thin rims at fractional DPI.
pub(super) fn passive_socket(c: &mut Canvas, x: i32, y: i32, hue: u32) {
    const KEY: u32 = 0x010101;
    let r = c.rect((x - 22, y - 14, 44, 28));
    if r.left < 0 || r.top < 0 || r.right > c.w || r.bottom > c.h {
        return;
    }
    let Some(mut tile) = Canvas::new(r.right - r.left, r.bottom - r.top, c.scale) else {
        jewel(c, x, y, hue);
        return;
    };
    let sample = |x: f32, y: f32| {
        let radius = x.hypot(y);
        let light = (-0.54 * x - 0.84 * y) / 12.;
        let tint = |rgb: u32, k: f32, glint: f32| {
            let channel = |n: u32| (((rgb >> n) & 255) as f32 * k + glint).clamp(0., 255.) as u32;
            (channel(16) << 16) | (channel(8) << 8) | channel(0)
        };
        if radius > 12.8 {
            // Two tiny bronze satellites in place of horizontal bars.
            let dot = (x.abs() - 16.).hypot(y);
            return if dot < 0.9 {
                0xf9dfae
            } else if dot < 1.9 {
                0x795537
            } else {
                KEY
            };
        }
        if radius > 11.9 {
            return 0x0a0705;
        }
        if radius > 10.8 {
            return tint(0x966c45, 0.97 + light * 0.85, 0.);
        }
        if radius > 9.5 {
            return tint(0x684124, 0.66 - light * 0.49, 0.);
        }
        if radius > 8.1 {
            let spec = (1. - (x + 4.7).hypot(y + 7.7) / 3.).max(0.);
            return tint(0xc79a5c, 0.81 + light * 0.91, spec * 126.);
        }
        if radius > 7.25 {
            return 0x140d08;
        }
        if radius > 6.45 {
            return tint(0xb6884d, 0.85 - light, 0.);
        }
        // Dark internal reflection under the rim and a pool of refracted
        // light opposite the small ivory reflection of the main light.
        let depth = (1. - (radius / 6.5).powi(2)).max(0.).sqrt();
        let glow = (1. - (x - 1.1).hypot(y - 3.4) / 5.4).max(0.);
        let sheen = (1. - (x + 2.2).hypot((y + 3.) * 1.4) / 4.8).max(0.);
        let spec = (1. - (x + 2.6).hypot(y + 3.2) / 1.75).max(0.);
        tint(
            hue,
            (0.22 + 0.95 * glow + 0.6 * sheen) * depth + 0.09,
            310. * spec + 43. * sheen + 28. * glow,
        )
    };
    let d = 0.25 / c.scale as f32;
    tile.raster(|u, v| {
        let (x, y) = (u - 22., v - 14.);
        let pixels = [
            sample(x - d, y - d),
            sample(x + d, y - d),
            sample(x - d, y + d),
            sample(x + d, y + d),
        ];
        if pixels.iter().all(|&p| p == KEY) {
            return KEY;
        }
        let avg = |shift: u32| pixels.iter().map(|p| (p >> shift) & 255).sum::<u32>() / 4;
        avg(16) << 16 | avg(8) << 8 | avg(0)
    });
    c.blit_keyed(&tile, r.left, r.top, KEY);
}

fn fitted(c: &mut Canvas, text: &str, bounds: Box4, max: i32, style: u32) -> i32 {
    (12..=max)
        .rev()
        .find(|size| c.fits(text, bounds, *size, style))
        .unwrap_or(11)
}

// Two items can share an entire prefix. Measure the rendered name with
// its final characters intact, without shortening the stored item name.
pub(super) fn fitted_name<'a>(
    c: &mut Canvas,
    name: &'a str,
    area: Box4,
    max: i32,
    style: u32,
) -> (std::borrow::Cow<'a, str>, i32) {
    let size = fitted(c, name, area, max, style);
    if size > 11 || c.fits(name, area, size, style) {
        return (name.into(), size);
    }
    let ends: Vec<_> = name.char_indices().map(|(i, _)| i).collect();
    let mut low = 2;
    let mut high = ends.len();
    let mut best = String::from("…");
    while low < high {
        let keep = (low + high) / 2;
        let left = name[..ends[keep / 2]].trim_end();
        let right = name[ends[ends.len() - keep.div_ceil(2)]..].trim_start();
        let candidate = format!("{left}…{right}");
        if c.fits(&candidate, area, size, style) {
            best = candidate;
            low = keep + 1;
        } else {
            high = keep;
        }
    }
    (best.into(), size)
}

/// Slot labels already distinguish flasks and charms. Prefer a recognizable base
/// over an ellipsis in a long magic name. The detail view retains the full text.
fn gear_name(item: &Gear) -> &str {
    let mut name = item.name.as_str();
    if !item.base.is_empty() && name.contains(&item.base) && name.chars().count() > 16 {
        name = &item.base;
    }
    if item.slot.starts_with("Flask") {
        name.strip_suffix(" Flask").unwrap_or(name)
    } else if item.slot.starts_with("Charm") {
        name.strip_suffix(" Charm").unwrap_or(name)
    } else {
        name
    }
}

/// Two readable lines per row, with complete names kept together.
fn passive_rows(review: &Review) -> Vec<(&'static str, String)> {
    let mut rows: Vec<_> = review
        .findings
        .iter()
        .map(|s| match s.strip_prefix(UNUSED) {
            Some(text) => ("Unused", text.to_owned()),
            None if s.contains("travel choice") => ("Spare", s.clone()),
            None => ("Check", s.clone()),
        })
        .collect();
    for (kind, names) in [
        ("Keystones", &review.keystones),
        ("Notables", &review.notables),
    ] {
        let mut lines = Vec::new();
        let mut line = String::new();
        for name in names {
            if !line.is_empty() && line.chars().count() + name.chars().count() + 5 > 44 {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push_str("  ·  ");
            }
            line.push_str(name);
        }
        if !line.is_empty() {
            lines.push(line);
        }
        rows.extend(lines.chunks(2).map(|pair| (kind, pair.join("\n"))));
    }
    rows.extend(review.notes.iter().map(|s| ("Note", s.clone())));
    rows
}

/// Older snapshots store the check as text. Only expand the two exact gear
/// formats from attributes::review, preserving any unrecognized notes as-is.
pub(super) fn gear_requirement(note: &str) -> Option<[String; 2]> {
    let (stats, bonus) = note.split_once(" required  ·  ")?;
    let (key, numbers) = stats.split_once(' ')?;
    let name = match key {
        "Int" => "Intelligence",
        "Dex" => "Dexterity",
        "Str" => "Strength",
        _ => return None,
    };
    let (total, required) = numbers.split_once(" / ")?;
    let total = total.parse::<u32>().ok()?;
    let required = required.parse::<u32>().ok()?;
    if required == 0 || required >= total || total > 100_000 {
        return None;
    }
    let spare = total - required;
    let (amount, partial) = if let Some((left, amount)) = bonus.split_once(" spare of +") {
        if left.parse::<u32>().ok()? != spare {
            return None;
        }
        (amount, true)
    } else {
        (
            bonus.strip_prefix('+')?.strip_suffix(" within surplus")?,
            false,
        )
    };
    let amount = amount.parse::<u32>().ok()?;
    if amount == 0 || amount > total || partial != (amount > spare) {
        return None;
    }
    Some([
        format!("{name} +{amount}"),
        format!("{total} total  /  {required} required  ·  {spare} spare"),
    ])
}

/// Divide long modifier text at word boundaries so every part can scroll into view.
fn detail_lines(item: &Gear) -> Vec<(String, Severity, bool)> {
    let mut rows = Vec::new();
    for (line, warning) in item
        .conflicts
        .iter()
        .map(|v| (v, Severity::Conflict))
        .chain(item.notes.iter().map(|v| (v, Severity::Review)))
        .chain(item.lines.iter().map(|v| (v, Severity::Normal)))
    {
        if warning == Severity::Review {
            if let Some([bonus, totals]) = gear_requirement(line) {
                rows.push((bonus, warning, true));
                rows.push((totals, warning, false));
                continue;
            }
        }
        let mut current = String::new();
        let mut first = true;
        for word in line.split_whitespace() {
            if !current.is_empty() && current.chars().count() + word.chars().count() + 1 > 54 {
                rows.push((std::mem::take(&mut current), warning, first));
                first = false;
            }
            if !current.is_empty() {
                current.push(' ');
            }
            for ch in word.chars() {
                if current.chars().count() >= 54 {
                    rows.push((std::mem::take(&mut current), warning, first));
                    first = false;
                }
                current.push(ch);
            }
        }
        if !current.is_empty() {
            rows.push((current, warning, first));
        }
    }
    rows
}

impl App {
    pub fn tree_scroll_limit(&self) -> usize {
        self.profile
            .review
            .as_ref()
            .map_or(0, |r| passive_rows(r).len().saturating_sub(TREE_ROWS))
    }

    pub fn gear_scroll_limit(&self) -> usize {
        self.profile
            .review
            .as_ref()
            .and_then(|r| self.detail.and_then(|i| r.gear.get(i)))
            .map_or(0, |g| detail_lines(g).len().saturating_sub(GEAR_LINES))
    }

    // Reserve the rest of this row for the character name or plan status.
    pub(super) fn loadout_tabs(&mut self, c: &mut Canvas) -> Box4 {
        let show_plan = self.profile.review.is_some() || self.page == Page::Plan;
        let mut x = 20;
        for (page, label, width) in [
            (Page::Gear, "Equipment", 100),
            (Page::Defence, "Defences", 90),
            (Page::Plan, "Gear plan", 85),
        ] {
            if page == Page::Plan && !show_plan {
                continue;
            }
            let bounds = (x, 112, width, 31);
            let action = Act::Page(page);
            forge::tab(c, bounds, label, self.page == page, self.hot == action);
            self.actions.push((bounds, action));
            x += width + 5;
        }
        (x, 112, 466 - x, 31)
    }

    pub fn character(&mut self, c: &mut Canvas) {
        if self.page != Page::Tree {
            let title_box = self.loadout_tabs(c);
            let title = if self.page == Page::Defence && self.profile.manual {
                "Manual values"
            } else {
                self.profile
                    .review
                    .as_ref()
                    .map_or("Local profile", |r| r.title.as_str())
            };
            let (title, size) = fitted_name(c, title, title_box, 15, 6);
            c.text(title, title_box, size, FG, 6);
        }
        match self.page {
            Page::Gear => self.gear(c),
            Page::Defence => self.defences(c),
            Page::Tree => self.passive_review(c),
            _ => return,
        }
        self.line(c, 568);
        let updated = &self.profile.updated;
        let label = if self.profile.review.is_none() && !self.profile.link.is_empty() {
            "Link saved   ·   No build yet".to_owned()
        } else if updated.is_empty() && self.profile.review.is_some() {
            "Build imported".to_owned()
        } else if updated.is_empty() {
            "No build imported".to_owned()
        } else {
            format!("Imported {updated}")
        };
        let date_box = (19, 572, 174, 36);
        let size = fitted(c, &label, date_box, 12, 0);
        c.text(label, date_box, size, DUST, 0);
        self.btn(c, (198, 572, 135, 36), "Open poe.ninja", false, Act::Open);
        self.btn(c, (338, 572, 131, 36), "Import PoB2", true, Act::Import);
    }

    fn gear(&mut self, c: &mut Canvas) {
        let Some(review) = self.profile.review.as_ref() else {
            forge::band(c, 152, "IMPORT YOUR BUILD", "Path of Building 2");
            let first = if self.profile.link.is_empty() {
                "Find your character and open the build page."
            } else {
                "Open your saved character page to copy a fresh export."
            };
            for (i, (step, title, body)) in [
                ("I", "Open poe.ninja", first),
                (
                    "II",
                    "Copy the PoB2 export code",
                    "Use Export. A link only saves a shortcut.",
                ),
                (
                    "III",
                    "Select Import PoB2 below",
                    "Wayglass reads the code from your clipboard.",
                ),
            ]
            .iter()
            .enumerate()
            {
                let y = 180 + i as i32 * 64;
                forge::row(c, (20, y, 448, 63), i);
                c.text(step, (20, y, 52, 63), 18, GOLD, 5);
                c.fill((72, y + 9, 1, 45), LINE);
                let lift = if c.fits(body, (86, y, 369, 20), 14, 0) {
                    8
                } else {
                    0
                };
                let heading = (86, y + 4 + lift, 371, 21);
                let size = fitted(c, title, heading, 15, 4);
                c.text(title, heading, size, GOLD, 4);
                let desc = (86, y + 25 + lift, 369, 36 - lift);
                let size = fitted(c, body, desc, 14, 16);
                c.text(body, desc, size, FG, 16);
            }
            forge::band(c, 382, "SHOW MARKERS", "In Path of Exile 2");
            for (i, (key, action)) in [
                (
                    host::display_chord("Ctrl+Alt+G"),
                    if host::display_chord("Ctrl+Alt+G") == "Unavailable" {
                        "Inventory shortcut unavailable. Check Settings."
                    } else {
                        "Open your inventory to inspect marked items."
                    },
                ),
                (
                    host::tree_shortcut(),
                    if host::tree_unavailable() {
                        "Shortcut unavailable. Open the tree from the tray."
                    } else {
                        "Choose Notables or Spare stats on the tree."
                    },
                ),
            ]
            .iter()
            .enumerate()
            {
                let y = 410 + i as i32 * 45;
                forge::row(c, (20, y, 448, 44), i);
                let key_box = (22, y, 106, 44);
                let key_size = fitted(c, key, key_box, 14, 5);
                c.text(key, key_box, key_size, GOLD, 5);
                c.fill((129, y + 6, 1, 32), LINE);
                let area = (142, y + 5, 316, 36);
                let size = fitted(c, action, area, 13, 16);
                let (rect, style) = if c.fits(action, area, size, 0) {
                    ((142, y, 316, 44), 0)
                } else {
                    (area, 16)
                };
                c.text(action, rect, size, FG, style);
            }
            c.image("warn", (51, 507, 23, 23));
            c.text("Likely unused bonus", (81, 506, 156, 25), 13, CLAY, 4);
            c.image("spare", (264, 507, 23, 23));
            c.text("Worth reviewing", (294, 506, 158, 25), 13, BRONZE, 4);
            c.text(
                "You can enter values manually in Defences.",
                (22, 535, 444, 24),
                13,
                DUST,
                1,
            );
            return;
        };
        if let Some(item) = self.detail.and_then(|i| review.gear.get(i)).cloned() {
            self.gear_detail(c, &item);
            return;
        }
        let gear = review.gear.as_slice();
        let strong = gear.iter().filter(|g| !g.conflicts.is_empty()).count();
        let flagged = gear
            .iter()
            .filter(|g| !g.notes.is_empty() || !g.conflicts.is_empty())
            .count();
        forge::bar(c, (19, 148, 450, 26));
        if gear.is_empty() {
            c.text("No gear in this item set", (56, 148, 376, 26), 13, FG, 1);
        } else {
            c.text(
                format!("{} EQUIPPED", gear.len()),
                (57, 148, 100, 26),
                12,
                GOLD,
                4,
            );
            c.text("Select an item to inspect", (154, 148, 277, 26), 13, FG, 2);
        }
        let n = gear
            .iter()
            .filter_map(|g| g.slot.strip_prefix("Charm ")?.parse::<usize>().ok())
            .max()
            .unwrap_or(3);
        let standard = n <= 3 && !gear.iter().any(|g| g.slot == "Ring 3");
        if standard {
            self.line(c, 425);
        }
        let normal = STANDARD.iter().copied().filter(|_| standard);
        let expanded = equipment_slots(n).filter(|_| !standard);
        let mut focused = None;
        for (name, bounds) in normal.chain(expanded) {
            let (x, y, w, h) = bounds;
            let Some((idx, item)) = gear.iter().enumerate().find(|(_, g)| g.slot == name) else {
                forge::plate(c, bounds, 0);
                c.text(name, bounds, 12, 0xb4a995, 1);
                continue;
            };
            let mut value = gear_name(item);
            let conflict = !item.conflicts.is_empty();
            let warning = conflict || !item.notes.is_empty();
            let action = Act::Row(idx);
            self.actions.push((bounds, action));
            let hovered = self.hot == action;
            forge::plate(c, bounds, if hovered { 2 } else { 1 });
            if hovered {
                focused = Some(item);
                c.frame((x + 1, y + 1, w - 2, h - 2), BRONZE);
            }
            let ink = if conflict {
                CLAY
            } else if warning {
                GOLD
            } else {
                BRONZE
            };
            let label = if conflict {
                format!("{name}  !!")
            } else if warning {
                format!("{name}  !")
            } else {
                name.to_owned()
            };
            let compact = w < 100;
            let inner = w - 14;
            let single = (x + 7, y, inner, 20);
            let wrap = h >= 64
                && !c.fits(value, single, 12, 5)
                && c.fits(value, (x + 7, y, inner, 37), 11, 21);
            // Preserve the full tooltip name for inspection. On a short tile,
            // omit magic affixes before letting the OS ellipsize a label.
            if !wrap
                && !c.fits(value, single, 11, 5)
                && !item.base.is_empty()
                && item.name.contains(&item.base)
                && c.fits(&item.base, single, 11, 5)
            {
                value = &item.base;
            }
            let (value_height, style) = if wrap { (37, 21) } else { (20, 5) };
            let base = (!compact
                && h >= value_height + 44
                && !item.base.contains(value)
                && !item.base.is_empty())
            .then_some(item.base.as_str());
            let extra = if h >= 90 { 12 } else { 0 };
            let label_h = if h <= 44 { 16 } else { 19 };
            let value_height = if h <= 44 { 17 } else { value_height };
            let y0 =
                y + (h - value_height - label_h - extra - if base.is_some() { 19 } else { 0 }) / 2;
            let label_box = (x + 7, y0, inner, label_h);
            let size = fitted(c, &label, label_box, 12, 5);
            c.text(label, label_box, size, ink, 5);
            if extra > 0 {
                c.image("rule", (x + 12, y0 + 20, w - 24, 7));
            }
            let item_box = (x + 7, y0 + label_h + extra, inner, value_height);
            let (value, size) =
                fitted_name(c, value, item_box, if compact { 13 } else { 15 }, style);
            if !wrap
                && c.fits(
                    &value,
                    (item_box.0, item_box.1 + 1, inner, value_height),
                    size,
                    style,
                )
            {
                c.text(
                    &value,
                    (item_box.0, item_box.1 + 1, inner, value_height),
                    size,
                    DARK,
                    style,
                );
            }
            c.text(
                value,
                item_box,
                size,
                if hovered { GOLD } else { FG },
                style,
            );
            if let Some(base) = base {
                let base_box = (x + 7, item_box.1 + value_height, inner, 19);
                let short = if c.fits(base, base_box, 11, 1) {
                    base
                } else {
                    base.split_whitespace().last().unwrap_or(base)
                };
                let size = fitted(c, short, base_box, 12, 1);
                c.text(short, base_box, size, DUST, 1);
            }
        }
        if let Some(item) = focused {
            let wrapped = !c.fits(&item.name, (24, 513, 440, 24), 12, 5);
            let (area, style) = if wrapped {
                ((24, 510, 440, 36), 21)
            } else {
                ((24, 513, 440, 24), 5)
            };
            let (name, size) = fitted_name(c, &item.name, area, 15, style);
            c.text(name, area, size, GOLD, style);
            let flags = item.conflicts.len() + item.notes.len();
            let requirement = item
                .notes
                .first()
                .filter(|_| item.conflicts.is_empty())
                .and_then(|note| gear_requirement(note));
            let prompt = if let Some([bonus, totals]) = requirement {
                format!("{bonus}   ·   {totals}   ·   Inspect")
            } else {
                format!(
                    "{}   ·   {}   ·   Click to inspect",
                    item.slot,
                    count_label(flags, "flag"),
                )
            };
            let area = (24, if wrapped { 546 } else { 538 }, 440, 20);
            let size = fitted(c, &prompt, area, 13, 1);
            c.text(prompt, area, size, if flags > 0 { BRONZE } else { DUST }, 1);
        } else if gear.is_empty() {
            c.text(
                "Select your equipped item set in PoB2.",
                (24, 512, 440, 24),
                14,
                FG,
                5,
            );
            c.text(
                "Copy a fresh export code and select Import PoB2.",
                (24, 536, 440, 23),
                13,
                DUST,
                1,
            );
        } else {
            let label = if strong > 0 {
                format!(
                    "{} with unused bonuses   ·   {} to review",
                    count_label(strong, "slot"),
                    flagged - strong
                )
            } else {
                match flagged {
                    0 => "No conflicts found in the supported gear checks.".into(),
                    1 => "One marked slot needs review.".into(),
                    n => format!("{n} marked slots need review."),
                }
            };
            jewel(
                c,
                30,
                525,
                if strong > 0 {
                    CLAY
                } else if flagged > 0 {
                    BRONZE
                } else {
                    SAGE
                },
            );
            let review_box = (44, 513, 422, 23);
            let size = fitted(c, &label, review_box, 14, 4);
            c.text(
                label,
                review_box,
                size,
                if strong > 0 {
                    CLAY
                } else if flagged > 0 {
                    BRONZE
                } else {
                    FG
                },
                4,
            );
            c.text(
                "Check swaps, conversions and conditional effects in your build.",
                (44, 536, 422, 23),
                12,
                DUST,
                0,
            );
        }
    }

    fn gear_detail(&mut self, c: &mut Canvas, item: &Gear) {
        self.btn(c, (20, 152, 91, 31), "All slots", false, Act::Back);
        let title_box = (119, 151, 345, 30);
        if !c.fits(&item.name, title_box, 13, 4) {
            let wrapped = (119, 146, 345, 37);
            let size = fitted(c, &item.name, wrapped, 13, 20);
            c.text(&item.name, wrapped, size, FG, 20);
        } else {
            let size = fitted(c, &item.name, title_box, 17, 4);
            c.text(&item.name, title_box, size, FG, 4);
        }
        c.text(
            format!(
                "{}   ·   {}",
                item.slot,
                if item.base.is_empty() {
                    "Unknown base"
                } else {
                    &item.base
                }
            ),
            (120, 182, 344, 21),
            12,
            DUST,
            0,
        );
        let rows = detail_lines(item);
        let title = if !item.conflicts.is_empty() {
            "Unused bonuses and modifiers"
        } else if item.notes.is_empty() {
            "Imported modifiers"
        } else {
            "Review and modifiers"
        };
        let count = format!(
            "{}   ·   {}",
            count_label(item.lines.len(), "line"),
            count_label(item.notes.len() + item.conflicts.len(), "flag")
        );
        forge::band(c, 207, title, &count);
        if rows.is_empty() {
            c.text(
                "This export has no recognized modifier lines for this slot.",
                (26, 244, 436, 53),
                14,
                DUST,
                16,
            );
        }
        let offset = self.scroll.min(rows.len().saturating_sub(GEAR_LINES));
        let visible = &rows[offset..rows.len().min(offset + GEAR_LINES)];
        let mut stripe = 0;
        let mut i = 0;
        while i < visible.len() {
            let (_, warning, first) = &visible[i];
            let y = 234 + 26 * i as i32;
            let n = 1 + visible[i + 1..]
                .iter()
                .take_while(|(_, _, start)| !*start)
                .count();
            let height = 26 * n as i32 - 1;
            let (hue, ink) = match warning {
                Severity::Conflict => (CLAY, CLAY),
                Severity::Review => (BRONZE, BRONZE),
                Severity::Normal => (BRONZE, FG),
            };
            forge::row(c, (19, y, 450, height), stripe);
            if *warning != Severity::Normal {
                c.fill((19, y, 2, height), hue);
            }
            if *first {
                jewel(c, 34, y + height / 2, hue);
            }
            let start = y + (height - 20 * n as i32) / 2;
            for (j, (text, _, _)) in visible[i..i + n].iter().enumerate() {
                let area = (49, start + 20 * j as i32, 410, 20);
                let size = fitted(c, text, area, 13, 0);
                c.text(text, area, size, ink, 0);
            }
            i += n;
            stripe += 1;
        }
        self.character_scroll(c, rows.len(), GEAR_LINES, offset, "Modifier lines");
    }

    fn character_scroll(
        &mut self,
        c: &mut Canvas,
        total: usize,
        visible: usize,
        offset: usize,
        label: &str,
    ) {
        if self.page == Page::Tree && total > visible {
            let range = format!(
                "Tree review   {}–{} of {total}",
                offset + 1,
                offset + visible
            );
            let bounds = (22, 525, 169, 34);
            let size = fitted(c, &range, bounds, 13, 0);
            c.text(range, bounds, size, 0xe1d5c0, 0);
            c.fill((195, 542, 98, 1), 0x605442);
            let span = |n: usize| (98 * n / total) as i32;
            let left = 195 + span(offset);
            let width = (span(offset + visible) - span(offset)).max(1);
            c.fill((left, 541, width, 2), 0xb4976d);
        }
        if total <= visible {
            c.text(
                "Review the build export for conditional or unrecognized effects.",
                (23, 526, 443, 33),
                12,
                DUST,
                0,
            );
        } else {
            if self.page != Page::Tree {
                c.text(
                    format!("{label}   {}–{} of {total}", offset + 1, offset + visible),
                    (23, 526, 270, 33),
                    13,
                    GOLD,
                    0,
                );
            }
            for (bounds, label, delta, available) in [
                ((304, 526, 78, 33), "Up", -1, offset > 0),
                ((388, 526, 80, 33), "Down", 1, offset + visible < total),
            ] {
                if available || self.page != Page::Tree {
                    self.btn(c, bounds, label, false, Act::Scroll(delta));
                } else {
                    crate::controls::draw(c, bounds.0, bounds.1, bounds.2, bounds.3, 0, 3);
                    c.text(label, bounds, 13, 0x998d7c, 5);
                }
            }
        }
    }

    fn passive_review(&mut self, c: &mut Canvas) {
        let Some(review) = self.profile.review.as_ref() else {
            let linked = !self.profile.link.is_empty();
            c.text(
                if linked {
                    "Import your saved build"
                } else {
                    "Import a build"
                },
                (24, 111, 440, 31),
                18,
                FG,
                5,
            );
            c.text(
                "Check your passive choices against your skills and weapons.",
                (24, 145, 440, 25),
                13,
                0xe4ded1,
                1,
            );
            c.text(
                if linked {
                    "Your saved link opens on poe.ninja."
                } else {
                    "Use an export from Path of Building 2 or poe.ninja."
                },
                (24, 173, 440, 24),
                13,
                DUST,
                1,
            );
            // The chain in atlas-tree ends at y=230. Keep it clear of the sockets.
            for (i, (title, body)) in [
                (
                    "Copy the export code",
                    "Use PoB2's export option or copy the code on poe.ninja.",
                ),
                (
                    "Choose Import PoB2",
                    "Wayglass reads the code from your clipboard.",
                ),
                (
                    "Review the active weapon set",
                    "Check flagged points, keystones and notables.",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 245 + 64 * i as i32;
                c.image("slate", (20, y, 448, 55));
                c.image("socket", (29, y + 10, 36, 36));
                c.text(title, (74, y + 5, 379, 22), 15, FG, 4);
                let detail = (74, y + 27, 379, 22);
                let size = fitted(c, body, detail, 13, 0);
                c.text(body, detail, size, 0xd4d0c7, 0);
            }
            c.text("Before refunding points", (24, 463, 440, 27), 15, FG, 5);
            c.text(
                "Check that your path stays connected and your gear",
                (24, 492, 440, 23),
                13,
                DUST,
                1,
            );
            c.text(
                "still meets its attribute requirements.",
                (24, 514, 440, 23),
                13,
                DUST,
                1,
            );
            return;
        };
        let count = review.findings.len();
        let rows = passive_rows(review);
        let total = rows.len();
        let offset = self.scroll.min(total.saturating_sub(TREE_ROWS));
        let unused = review
            .findings
            .iter()
            .filter(|s| s.starts_with(UNUSED))
            .count();
        let title = if review.matched == 0 && count == 0 {
            "Tree unavailable".into()
        } else if unused > 0 && count > unused {
            format!("{unused} unused   ·   {} to review", count - unused)
        } else if unused > 0 {
            format!("{} likely unused", count_label(unused, "point"))
        } else if count == 0 {
            if review
                .flagged_nodes
                .iter()
                .any(|(_, why)| why.starts_with("Path only"))
            {
                "Review path links".into()
            } else {
                "No points flagged".into()
            }
        } else {
            format!("{} to review", count_label(count, "finding"))
        };
        // Keep character identity separate from the longer tree and weapon text.
        let name = (26, 101, 436, 26);
        let size = fitted(c, &review.title, name, 16, 5);
        c.text(&review.title, name, size, FG, 5);
        let info = (26, 127, 436, 25);
        let size = fitted(c, &review.summary, info, 13, 1);
        c.text(&review.summary, info, size, 0xd4d0c7, 1);
        let summary = format!(
            "{}  ·  {}  ·  {}",
            title,
            count_label(review.keystones.len(), "keystone"),
            count_label(review.notables.len(), "notable")
        );
        let bounds = (26, 153, 436, 25);
        let size = fitted(c, &summary, bounds, 14, 5);
        c.text(
            summary,
            bounds,
            size,
            if review.matched == 0 {
                AMBER
            } else if count == 0 {
                GREEN
            } else {
                0xeee0c0
            },
            5,
        );
        let spare_visible = rows
            .iter()
            .skip(offset)
            .take(TREE_ROWS)
            .any(|(kind, _)| *kind == "Spare");
        let fresh = review
            .notes
            .iter()
            .any(|n| n.starts_with("Small passives · "));
        c.text(
            if review.matched == 0 {
                "No passive nodes matched this export."
            } else if spare_visible && fresh {
                "Spare attributes are shared. Check paths and scaling."
            } else if fresh {
                "Active weapon set and shared passives"
            } else {
                "Import a fresh PoB2 code to update small passive checks."
            },
            (23, 179, 442, 23),
            12,
            0xc7c3b9,
            1,
        );
        if rows.is_empty() {
            c.image("socket", (226, 305, 36, 36));
            let (heading, detail) = if review.matched == 0 {
                (
                    "No allocations to show",
                    "Check the selected tree in PoB2 and import it again.",
                )
            } else {
                (
                    "No review entries",
                    "This tree has no listed keystones, notables or notes.",
                )
            };
            c.text(heading, (24, 353, 440, 30), 17, FG, 5);
            c.text(detail, (24, 388, 440, 26), 13, DUST, 1);
            return;
        }
        // Centre short lists without moving five-row pages or scroll controls.
        let pitch = if total < TREE_ROWS { 64 } else { 56 };
        let count = total.min(TREE_ROWS) as i32;
        let start = 237 + (279 - (55 + (count - 1) * pitch)) / 2;
        for (i, (kind, line)) in rows.iter().skip(offset).take(TREE_ROWS).enumerate() {
            let y = start + pitch * i as i32;
            c.image("slate", (20, y, 448, 55));
            let accent = match *kind {
                "Unused" => RED,
                "Check" => AMBER,
                "Note" => DUST,
                "Notables" => 0xcac6bc,
                _ => 0xeee1c9,
            };
            // Give long labels (especially Keystones) the full width beside the socket.
            c.image("socket", (24, y + 12, 32, 32));
            let tag = (55, y + 14, 75, 27);
            let headline = (137, y + 6, 316, 22);
            let second = (137, y + 27, 316, 22);
            if *kind == "Spare" {
                if let Some((name, detail)) = line.split_once('\n') {
                    let mut parts = name.split('·').map(str::trim);
                    if let (Some(key), Some(values), Some(choices), None) =
                        (parts.next(), parts.next(), parts.next(), parts.next())
                    {
                        let (stat_tag, ink) = match key {
                            "Str" => ("STR", 0xf1b9a5),
                            "Dex" => ("DEX", 0xb6dbb2),
                            "Int" => ("INT", 0xa9d3ff),
                            _ => (key, FG),
                        };
                        let surplus = values
                            .strip_suffix(" required")
                            .and_then(|s| s.split_once(" / "))
                            .and_then(|(a, b)| a.parse::<i64>().ok()?.checked_sub(b.parse().ok()?))
                            .filter(|n| {
                                *n >= 0
                                    && fresh
                                    && detail == "Shared surplus. Keep paths and check scaling."
                            });
                        if let Some(amount) = surplus {
                            let spare = format!("{amount} spare");
                            let quantity = (137, y + 6, 200, 23);
                            let extra = (339, y + 6, 114, 23);
                            if c.fits(values, quantity, 15, 4)
                                && c.fits(&spare, extra, 14, 6)
                                && c.fits(choices, second, 13, 0)
                                && c.fits(stat_tag, tag, 13, 5)
                            {
                                c.text(stat_tag, tag, 13, ink, 5);
                                c.text(values, quantity, 15, FG, 4);
                                c.text(spare, extra, 14, ink, 6);
                                c.text(choices, second, 13, 0xd3d0c7, 0);
                                continue;
                            }
                        }
                    }
                }
            }
            let size = fitted(c, kind, tag, 12, 1);
            c.text(kind, tag, size, accent, 1);
            let pair = match *kind {
                "Unused" | "Check" => line.split_once(" · "),
                _ => line.split_once('\n'),
            };
            if let Some((name, detail)) = pair {
                let strong = matches!(*kind, "Unused" | "Check");
                let style = if strong { 4 } else { 0 };
                let heading_size = fitted(c, name, headline, 14, style);
                let body_size = fitted(c, detail, second, 13, 0);
                if !detail.contains('\n')
                    && c.fits(name, headline, heading_size, style)
                    && c.fits(detail, second, body_size, 0)
                {
                    let ink = if matches!(*kind, "Unused" | "Check") {
                        accent
                    } else {
                        FG
                    };
                    c.text(name, headline, heading_size, ink, style);
                    c.text(detail, second, body_size, 0xd6d0c4, 0);
                    continue;
                }
            }
            if c.fits(line, headline, 13, 0) && !line.contains('\n') {
                c.text(line, (135, y + 1, 321, 53), 13, FG, 0);
            } else {
                let area = if c.fits(line, (135, y, 321, 41), 13, 16) {
                    (135, y + 8, 321, 44)
                } else {
                    (135, y + 2, 321, 51)
                };
                let size = fitted(c, line, area, 13, 16);
                c.text(line, area, size, FG, 16);
            }
        }
        self.character_scroll(c, total, TREE_ROWS, offset, "Tree review");
    }

    pub(super) fn swap_note_limit(&self) -> usize {
        self.comparisons
            .as_ref()
            .ok()
            .and_then(|s| s.get(self.swap_slot))
            .map_or(0, |v| {
                if self.swap_resists {
                    v.notes.len().saturating_sub(1)
                } else {
                    v.rolls.len().saturating_sub(7)
                }
            })
    }
    pub(super) fn swap_panel(&mut self, c: &mut Canvas) {
        self.btn(
            c,
            (19, 572, 111, 36),
            "‹  Price check",
            false,
            Act::ReturnPrice,
        );
        if self.weapon_candidate {
            self.btn(
                c,
                (134, 572, 102, 36),
                if self.using_reference() {
                    "Clear ref."
                } else {
                    "Set reference"
                },
                self.using_reference(),
                Act::WeaponRef,
            );
        } else {
            self.btn(
                c,
                (134, 572, 102, 36),
                "Defences",
                false,
                Act::Page(Page::Defence),
            );
        }
        self.btn(
            c,
            (240, 572, 111, 36),
            "Import PoB2",
            self.profile.review.is_none(),
            Act::Import,
        );
        if self
            .comparisons
            .as_ref()
            .is_ok_and(|s| s.get(self.swap_slot).is_some_and(|r| !r.preview_only))
            && !self.using_reference()
        {
            self.btn(c, (355, 572, 114, 36), "Plan swap", true, Act::PlanSlot);
        } else {
            self.btn(
                c,
                (355, 572, 114, 36),
                "Gear plan",
                false,
                Act::Page(Page::Plan),
            );
        }
        let Some(v) = self
            .comparisons
            .as_ref()
            .ok()
            .and_then(|s| s.get(self.swap_slot))
        else {
            let needs_build = self.profile.review.is_none();
            let needs_item = self.candidate.is_none();
            let (heading, status) = if needs_item {
                ("Choose an item", "No item selected")
            } else if needs_build {
                ("Import your build", "Item selected")
            } else {
                ("No comparable slot", "Build imported")
            };
            forge::band(
                c,
                122,
                if self.weapon_candidate {
                    "WEAPON COMPARISON"
                } else {
                    "ITEM COMPARISON"
                },
                status,
            );
            forge::plate(c, (19, 173, 450, 66), 1);
            c.text(heading, (30, 174, 428, 64), 19, GOLD, 5);
            let why = if self.weapon_candidate && needs_build {
                "Import your PoB2 code to compare equipped rolls.\nOr select Set reference, then check another weapon\nwith Ctrl+F and choose Compare."
            } else if needs_item {
                "Hover over equipment and press Ctrl+F."
            } else if needs_build {
                "Copy your build code from poe.ninja or Path of Building 2.\nSelect Import PoB2 to compare your equipped item."
            } else {
                self.comparisons
                    .as_ref()
                    .err()
                    .copied()
                    .unwrap_or("No matching equipped item in this build.")
            };
            let area = (36, 258, 416, 86);
            let why = host::item_hint(why);
            let size = fitted(c, &why, area, 15, 17);
            c.text(why, area, size, FG, 17);
            if needs_build {
                self.btn(c, (148, 388, 192, 37), "Open poe.ninja", true, Act::Open);
                let hint = if needs_item {
                    "You can import a build before selecting an item."
                } else {
                    "Your selected item stays here while you import."
                };
                c.text(hint, (26, 436, 436, 30), 13, DUST, 1);
            }
            return;
        };
        let v = v.clone();
        let count = self.comparisons.as_ref().unwrap().len();
        // Match the reading order of the comparison columns. Long names can
        // use two lines without moving either the slot tabs or the table.
        for (i, (tag, title)) in [
            (
                if self.using_reference() {
                    "REFERENCE"
                } else {
                    "POB2 EQUIPPED"
                },
                &v.equipped,
            ),
            ("LAST CHECKED", &v.candidate),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 19 + i as i32 * 226;
            forge::plate(c, (x, 111, 224, 68), i + 1);
            c.image("rule", (x + 16, 122, 31, 6));
            c.image("rule", (x + 177, 122, 31, 6));
            c.text(tag, (x + 48, 116, 128, 18), 12, DUST, 5);
            let mut area = (x + 8, 132, 208, 40);
            let single = c.fits(title, area, 15, 5);
            let style = if single { 5 } else { 21 };
            let (title, size) = fitted_name(c, title, area, 18, style);
            if single {
                area.1 -= 3;
            }
            c.text(title, area, size, if i == 0 { FG } else { GOLD }, style);
        }
        let slots: Vec<_> = self
            .comparisons
            .as_ref()
            .unwrap()
            .iter()
            .map(|s| s.slot.clone())
            .collect();
        self.btn(
            c,
            (337, 186, 132, 32),
            if self.swap_resists {
                "Item stats"
            } else {
                "Resistances"
            },
            false,
            Act::SwapMode,
        );
        if count > 1 {
            let step = 318 / count as i32;
            for (i, slot) in slots.iter().enumerate() {
                let action = Act::SwapSlot(i);
                let bounds = (19 + step * i as i32, 186, step - 4, 32);
                forge::tab(c, bounds, slot, i == self.swap_slot, self.hot == action);
                self.actions.push((bounds, action));
            }
        } else {
            let title = roll_order::title(v.category);
            let text = if self.using_reference() {
                format!("{title}   ·   Saved reference")
            } else if v.slot.starts_with("Ring ") {
                v.slot.clone()
            } else if title != v.slot {
                format!("{title}   ·   {}", v.slot)
            } else {
                v.slot.clone()
            };
            c.text(text, (22, 185, 310, 31), 15, GOLD, 5);
        }
        if !self.swap_resists {
            self.roll_panel(c, &v);
            return;
        }
        forge::bar(c, (19, 224, 450, 25));
        let first = if self.using_reference() {
            "Saved"
        } else {
            "Equipped"
        };
        for (label, x, w) in [
            ("RESISTANCE", 51, 104),
            (first, 155, 88),
            ("New item", 244, 89),
            ("Change", 333, 136),
        ] {
            c.text(
                label,
                (x, 224, w, 25),
                12,
                GOLD,
                if x == 51 { 4 } else { 5 },
            );
        }
        let amount = |v: i32| {
            if v == 0 {
                "0%".to_owned()
            } else {
                format!("{v:+}%")
            }
        };
        let mut losses = Vec::new();
        for (i, element) in swap::ELEMENTS.iter().enumerate() {
            let y = 251 + 43 * i as i32;
            let partial = v.partial[i];
            let delta = v.delta[i];
            let hue = if partial {
                BRONZE
            } else if delta < 0 {
                CLAY
            } else if delta > 0 {
                SAGE
            } else {
                DUST
            };
            forge::row(c, (19, y, 450, 42), i);
            c.text(element, (51, y, 104, 42), 15, FG, 4);
            for (j, x) in [155, 244].into_iter().enumerate() {
                c.fill((x, y + 8, 1, 26), LINE);
                let n = if j == 0 { v.before[i] } else { v.after[i] };
                c.text(
                    if partial { "?".into() } else { amount(n) },
                    (x, y, 88, 42),
                    15,
                    if partial {
                        BRONZE
                    } else if j == 0 {
                        DUST
                    } else {
                        FG
                    },
                    1,
                );
            }
            c.fill((333, y + 5, 1, 32), LINE);
            c.text(
                if partial {
                    "Check".to_string()
                } else {
                    amount(delta)
                },
                (334, y, 134, 42),
                18,
                hue,
                5,
            );
            if !partial && delta < 0 {
                losses.push(format!("{}% {}", -delta, element));
            }
        }
        let impact = self
            .profile
            .review
            .as_ref()
            .filter(|_| !self.using_reference())
            .map(|r| swap::losses(r, [&v]))
            .unwrap_or([None; 4]);
        let estimated = impact.iter().any(Option::is_some);
        if estimated {
            forge::bar(c, (19, 428, 450, 25));
            c.text("PoB2 estimate", (48, 428, 110, 25), 12, GOLD, 4);
            c.text("Over cap now", (48, 454, 110, 23), 13, DUST, 0);
            c.text("Effective loss", (48, 477, 110, 24), 13, FG, 4);
            for (i, element) in swap::ELEMENTS.iter().enumerate() {
                let x = 159 + 70 * i as i32;
                let (spare, loss, ink) = if let Some(effect) = impact[i] {
                    let color = if effect.effective > 0 { CLAY } else { SAGE };
                    (
                        format!("{}%", effect.overcap),
                        format!("{}%", effect.effective),
                        color,
                    )
                } else if v.partial[i] || v.delta[i] < 0 {
                    ("—".to_owned(), "Check".to_owned(), BRONZE)
                } else {
                    ("—".to_owned(), "—".to_owned(), DUST)
                };
                c.text(element, (x, 428, 70, 25), 12, GOLD, 5);
                c.text(spare, (x, 454, 70, 23), 13, DUST, 1);
                c.text(loss, (x, 477, 70, 24), 15, ink, 5);
            }
        } else {
            forge::band(c, 428, "RESISTANCE LOSSES", "Item modifiers only");
            let text = if losses.is_empty() {
                if v.partial.iter().any(|p| *p) {
                    "Check the uncertain rolls before swapping.".to_owned()
                } else {
                    "No resistance lost from these rolls.".to_owned()
                }
            } else {
                losses.join("   ·   ")
            };
            let area = (25, 453, 438, 48);
            let size = fitted(c, &text, area, if losses.is_empty() { 15 } else { 17 }, 5);
            c.text(
                text,
                area,
                size,
                if losses.is_empty() { FG } else { GOLD },
                5,
            );
        }
        self.line(c, 503);
        let limit = self.swap_note_limit();
        let area = if limit > 0 {
            (57, 509, 374, 57)
        } else {
            (24, 509, 440, 57)
        };
        if limit > 0 {
            self.btn(c, (19, 519, 35, 32), "‹", false, Act::Scroll(-1));
            self.btn(c, (434, 519, 35, 32), "›", false, Act::Scroll(1));
        }
        let fallback = if estimated {
            "Losses use the overcap in your PoB2 import. Assumes unchanged caps and scaling."
        } else {
            "Check your uncapped resistances in game. Conditional bonuses and scaling can change the result."
        };
        let detail = v
            .notes
            .get(self.scroll.min(limit))
            .map(String::as_str)
            .unwrap_or(fallback);
        let size = fitted(c, detail, area, 13, 17);
        c.text(
            detail,
            area,
            size,
            if v.notes.is_empty() { DUST } else { BRONZE },
            17,
        );
    }
    fn imported_armour_label(review: &Review) -> (String, u32) {
        let source = &review.armour_source;
        if review.armour_partial {
            (format!("Partial armour estimate  ·  {source}"), BRONZE)
        } else if review.armour_estimated {
            (format!("Armour estimate  ·  {source}"), BRONZE)
        } else if let Some(amount) = source.strip_prefix("Export ") {
            (format!("Armour to elements   ·   {amount} from PoB2"), GOLD)
        } else {
            (format!("Imported armour  ·  {source}"), GOLD)
        }
    }
    fn armour_source(&mut self, c: &mut Canvas) {
        let review = self
            .profile
            .review
            .as_ref()
            .filter(|r| !r.armour_source.is_empty());
        let restore = self.profile.armour_manual && self.profile.review.is_some();
        let (source, ink) = if self.profile.armour_manual {
            (
                "Manual armour share applies to all three elements.".to_owned(),
                BRONZE,
            )
        } else if let Some(review) = review {
            Self::imported_armour_label(review)
        } else if self.profile.review.is_some() {
            (
                "Enter the percentage of armour that applies to elemental hits.".into(),
                BRONZE,
            )
        } else {
            (
                "Use capped resistances. Armour share applies to all three elements.".into(),
                DUST,
            )
        };
        c.fill((29, 288, 430, 1), 0x0a0c10);
        c.fill((29, 289, 430, 1), 0x42434a);
        let area = (30, 290, if restore { 331 } else { 428 }, 29);
        let size = fitted(c, &source, area, 13, 0);
        c.text(source, area, size, ink, if restore { 0 } else { 1 });
        if restore {
            self.btn(c, (365, 292, 96, 25), "Restore", false, Act::ArmourAuto);
        }
    }

    fn defences(&mut self, c: &mut Canvas) {
        let stats = self.profile.stats;
        let ci = stats[9] == 1;
        let valid = DefenceHits::local_valid(&self.profile);
        forge::plate(c, (19, 146, 450, 106), 1);
        for x in [134, 244, 354] {
            c.fill((x - 1, 152, 1, 94), 0x0b0e12);
            c.fill((x, 152, 1, 94), 0x484b50);
        }
        for (idx, label) in [
            "Life",
            "Energy shield",
            "Armour",
            "Chaos Inoculation",
            "Fire res %",
            "Cold res %",
            "Lightning res %",
            "Chaos res %",
        ]
        .iter()
        .enumerate()
        {
            let x = 28 + 110 * (idx % 4) as i32;
            let y = 148 + 50 * (idx / 4) as i32;
            if idx < 4 {
                let area = (x - 2, y, 106, 21);
                let size = fitted(c, label, area, 13, 5);
                c.text(label, (x - 2, y + 1, area.2, 21), size, DARK, 5);
                c.text(label, area, size, GOLD, 5);
            } else {
                let area = (x, y, 102, 21);
                let size = fitted(c, label, area, 13, 5);
                c.text(label, area, size, FG, 5);
            }
            let slot = (x, y + 21, 102, 28);
            if idx == 3 {
                self.btn(c, slot, if ci { "CI on" } else { "CI off" }, ci, Act::CI);
            } else if ci && (idx == 0 || idx == 7) {
                forge::plate(c, slot, 0);
                c.text(if idx == 0 { "1" } else { "Immune" }, slot, 14, GOLD, 5);
            } else {
                self.field(c, slot, Field::Stat(if idx < 3 { idx } else { idx - 1 }));
            }
        }
        forge::plate(c, (19, 254, 450, 66), 0);
        for (idx, label) in ["Extra physical DR %", "Armour to elements %"]
            .iter()
            .enumerate()
        {
            let x = 30 + 221 * idx as i32;
            let area = (x, 257, 140, 29);
            let size = fitted(c, label, area, 13, 4);
            c.text(label, area, size, FG, 4);
            self.field(c, (x + 143, 257, 67, 28), Field::Stat(7 + idx));
        }
        self.armour_source(c);
        let hits = DefenceHits::new(&self.profile);
        let imported = hits.has_pob_hits();
        let mixed = hits.mixed();
        let caption = if let Some(ehp) = hits.ehp {
            format!("PoB2 EHP   {}", DefenceHits::display(ehp))
        } else if imported {
            "PoB2 snapshot".to_owned()
        } else if !valid && ci {
            "Incomplete defences".to_owned()
        } else {
            "Red means lethal".to_owned()
        };
        forge::band(c, 323, "LOCAL LIFE + ES LOSS", &caption);
        let model = protection(&self.profile);
        forge::plate(c, (19, 348, 450, 161), 0);
        for kind in 0..5 {
            forge::row(c, (21, 373 + 27 * kind as i32, 320, 26), kind);
        }
        // One continuous raised rail keeps the survival threshold distinct
        // from the three example losses, even when all values are neutral.
        forge::plate(c, (342, 348, 127, 161), 1);
        for y in [399, 426, 453, 480] {
            c.fill((349, y, 113, 1), 0x151618);
            c.fill((349, y + 1, 113, 1), 0x414143);
        }
        // Keep each heading on the same right edge as its values.
        let columns = [
            (29, 81),
            (111, 62),
            (177, 44),
            (224, 53),
            (280, 53),
            (349, 108),
        ];
        for (idx, label) in [
            "Damage",
            "Armour %",
            "500",
            "2,000",
            "5,000",
            if mixed {
                "Max hit"
            } else if imported {
                "PoB2 max hit"
            } else {
                "Max hit survived"
            },
        ]
        .iter()
        .enumerate()
        {
            let (x, w) = columns[idx];
            let area = if idx == 5 {
                (x + 7, 348, w - 7, 24)
            } else {
                (x, 348, w, 24)
            };
            let style = if idx == 0 { 4 } else { 6 };
            let size = fitted(c, label, area, 13, style);
            c.text(label, area, size, if idx == 5 { GOLD } else { DUST }, style);
        }
        c.fill((22, 371, 317, 1), 0x52565c);
        c.fill((349, 371, 113, 1), LINE);
        for (kind, label) in ["Physical", "Fire", "Cold", "Lightning", "Chaos"]
            .iter()
            .enumerate()
        {
            let y = 373 + 27 * kind as i32;
            let (x, w) = columns[0];
            let size = fitted(c, label, (x, y, w, 26), 14, 4);
            c.text(label, (x, y, w, 26), size, FG, 4);
            let share = if kind == 4 && ci {
                "—".to_string()
            } else {
                format!("{}%", model.armour[kind])
            };
            let (x, w) = columns[1];
            c.text(share, (x, y, w, 26), 13, DUST, 2);
            c.fill((178, y + 4, 1, 18), 0x41454b);
            let max = hits.maximum[kind];
            for (column, raw) in [500, 2000, 5000].iter().enumerate() {
                let (x, w) = columns[column + 2];
                let cost = defence::taken(model, kind, *raw);
                let label = if valid {
                    number(cost.round() as i64)
                } else {
                    "—".to_owned()
                };
                let lethal = hits.lethal(kind, *raw);
                let style = if lethal { 6 } else { 2 };
                let area = (x, y, w, 26);
                let size = fitted(c, &label, area, 14, style);
                let ink = if !valid {
                    DUST
                } else if lethal {
                    CLAY
                } else {
                    FG
                };
                c.text(label, area, size, ink, style);
            }
            let value = max.map_or_else(|| "—".to_owned(), DefenceHits::display);
            let (mut x, mut w) = columns[5];
            if mixed && max.is_some() {
                let (source, ink) = if hits.from_pob[kind] {
                    ("PoB2", SAGE)
                } else {
                    ("Local", DUST)
                };
                c.text(source, (x, y, 33, 26), 11, ink, 0);
                x += 35;
                w -= 35;
            }
            let area = (x, y, w, 26);
            let size = fitted(c, &value, area, 18, 6);
            c.text(&value, (x, y + 1, w, 26), size, DARK, 6);
            let ink = if max.is_some() { GOLD } else { DUST };
            c.text(value, area, size, ink, 6);
        }
        let hint = if !valid && ci {
            "CI blocks chaos. The build lacks complete defences.\nEnter energy shield and defences to switch to local estimates."
        } else if !valid && (imported || hits.ehp.is_some()) {
            "PoB2 values use your exported build settings.\nEnter life and shield to estimate local losses. Edits switch to local."
        } else if !valid {
            "Enter available life and energy shield or import a PoB2 build. Extra physical DR excludes armour and defaults to 0."
        } else if imported {
            "PoB2 uses your exported settings. Edits switch to local estimates.\nLocal hits exclude penetration, conversion, avoidance, mana and DoT."
        } else if hits.ehp.is_some() {
            "Max hits are local estimates. Red means lethal.\nLocal hits exclude penetration, conversion, avoidance, mana and DoT."
        } else {
            if ci {
                "CI blocks chaos. Extra DR excludes armour.\nNo penetration, conversion, avoidance, mana or DoT."
            } else {
                "Chaos drains double ES. Extra DR excludes armour.\nNo penetration, conversion, avoidance, mana or DoT."
            }
        };
        let area = (28, 516, 432, 46);
        let size = fitted(c, hint, area, 12, 16);
        c.text(hint, area, size, DUST, 16);
    }
}

// PoB2 hit limits include the export's configuration. They cannot be used
// to judge individual losses computed with the simpler local model.
struct DefenceHits {
    maximum: [Option<i64>; 5],
    from_pob: [bool; 5],
    ehp: Option<i64>,
}

impl DefenceHits {
    fn local_valid(profile: &Profile) -> bool {
        // An import can restore the CI keystone even when the defence block
        // is missing. In that case zero ES is a placeholder, not a measured pool.
        profile.stats[0] > 0
            || (profile.stats[9] == 1
                && ((profile.manual && profile.stats[1] > 0)
                    || profile.review.as_ref().is_none_or(|r| r.defence.is_some())))
    }

    fn new(profile: &Profile) -> Self {
        let snapshot = profile
            .review
            .as_ref()
            .filter(|_| !profile.manual && !profile.armour_manual)
            .map(|review| &review.pob);
        let rounded = |v: f64| (v > 0. && v <= 1e10).then(|| v.round().max(1.) as i64);
        let mut maximum = snapshot
            .map(|s| s.max_hits.map(|n| n.and_then(rounded)))
            .unwrap_or_default();
        let ci = profile.stats[9] == 1;
        if ci {
            // A finite threshold would contradict the immunity shown above.
            maximum[4] = None;
        }
        let from_pob = maximum.map(|v| v.is_some());
        if ci {
            maximum[4] = Some(i64::MAX);
        }
        if Self::local_valid(profile) {
            let model = protection(profile);
            for (kind, hit) in maximum.iter_mut().enumerate() {
                hit.get_or_insert_with(|| defence::max_hit(model, kind));
            }
        }
        Self {
            maximum,
            from_pob,
            ehp: snapshot.and_then(|s| s.ehp).and_then(rounded),
        }
    }

    fn display(n: i64) -> String {
        match n {
            10_000_000..=999_999_999 => format!("{:.2}M", n as f64 / 1e6),
            1_000_000_000..=10_000_000_000 => format!("{:.2}B", n as f64 / 1e9),
            _ => number(n),
        }
    }

    fn has_pob_hits(&self) -> bool {
        self.from_pob.contains(&true)
    }

    fn mixed(&self) -> bool {
        self.has_pob_hits()
            && self
                .maximum
                .iter()
                .enumerate()
                .any(|(i, max)| max.is_some() && !self.from_pob[i])
    }

    fn lethal(&self, kind: usize, raw: i64) -> bool {
        !self.has_pob_hits() && self.maximum[kind].is_some_and(|max| raw > max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_hit_limits_do_not_recolour_local_examples() {
        let mut review = Review::default();
        review.pob.max_hits = [Some(6120.8), None, Some(2500.), None, None];
        review.pob.ehp = Some(25436.3);
        let mut profile = Profile {
            stats: [1000, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            review: Some(review),
            ..Profile::default()
        };
        let hits = DefenceHits::new(&profile);
        assert!(hits.mixed());
        assert_eq!(hits.maximum, [6121, 999, 2500, 999, 999].map(Some));
        assert_eq!(hits.from_pob, [true, false, true, false, false]);
        assert_eq!(hits.ehp, Some(25436));
        assert!(!hits.lethal(0, 7000) && !hits.lethal(1, 2000));

        for (manual, armour) in [(true, false), (false, true)] {
            profile.manual = manual;
            profile.armour_manual = armour;
            let local = DefenceHits::new(&profile);
            assert!(!local.has_pob_hits() && !local.mixed());
            assert_eq!(local.ehp, None);
            assert_eq!(local.maximum, [Some(999); 5]);
            assert!(!local.lethal(0, 999) && local.lethal(0, 1000));
        }
    }

    #[test]
    fn imported_hits_are_independent_of_incomplete_defence_inputs_and_respect_ci() {
        let mut review = Review::default();
        review.pob.max_hits = [Some(6000.), None, None, None, None];
        let mut profile = Profile {
            review: Some(review),
            ..Profile::default()
        };
        let partial = DefenceHits::new(&profile);
        assert_eq!(partial.maximum, [Some(6000), None, None, None, None]);
        assert!(!partial.mixed());
        let review = profile.review.as_mut().unwrap();
        review.keystones.push("Chaos Inoculation".into());
        profile.stats = crate::imported_defences(review);
        assert_eq!(profile.stats[9], 1);
        let partial_ci = DefenceHits::new(&profile);
        assert!(!DefenceHits::local_valid(&profile));
        assert_eq!(
            partial_ci.maximum,
            [Some(6000), None, None, None, Some(i64::MAX)]
        );
        assert_eq!(partial_ci.from_pob, [true, false, false, false, false]);
        profile.review.as_mut().unwrap().pob.max_hits = [None; 5];
        let missing = DefenceHits::new(&profile);
        assert_eq!(missing.maximum, [None, None, None, None, Some(i64::MAX)]);
        assert!(!missing.lethal(0, 500) && !missing.lethal(1, 500));
        profile.armour_manual = true;
        profile.stats[8] = 20;
        profile.refresh_manual();
        assert!(!DefenceHits::local_valid(&profile));
        let edited = DefenceHits::new(&profile);
        assert_eq!(edited.maximum, [None, None, None, None, Some(i64::MAX)]);
        assert!(!edited.lethal(0, 500));
        profile.stats[8] = 0;
        profile.armour_manual = false;
        profile.stats[1] = 7300;
        profile.refresh_manual();
        assert!(DefenceHits::local_valid(&profile));
        let manual = DefenceHits::new(&profile);
        assert_eq!(manual.maximum, [7300, 7300, 7300, 7300, i64::MAX].map(Some));
        assert!(!manual.lethal(0, 7300) && manual.lethal(0, 7301));
        let review = profile.review.as_mut().unwrap();
        review.keystones.clear();
        profile.stats = crate::imported_defences(review);
        profile.refresh_manual();
        profile.review.as_mut().unwrap().pob.max_hits = [Some(8000.); 5];
        let full = DefenceHits::new(&profile);
        assert!(full.has_pob_hits() && !full.mixed());
        profile.stats[9] = 1;
        let ci = DefenceHits::new(&profile);
        assert_eq!(ci.maximum[4], Some(i64::MAX));
        assert!(ci.mixed() && !ci.from_pob[4]);
        assert_eq!(DefenceHits::display(i64::MAX), "Immune");
        assert_eq!(DefenceHits::display(10_000_000_000), "10.00B");
    }

    #[test]
    fn first_run_import_and_manual_defences_are_accessible() {
        let mut app = App::new(true);
        app.change(Page::Gear);
        for scale in [0.8, 1., 1.25, 1.5, 2.] {
            let mut c = Canvas::new((488. * scale) as i32, (658. * scale) as i32, scale).unwrap();
            app.profile.link.clear();
            app.note.clear();
            app.render(&mut c);
            for action in [Act::Open, Act::Import, Act::Page(Page::Defence)] {
                assert_eq!(app.actions.iter().filter(|a| a.1 == action).count(), 1);
            }
            assert!(!app.actions.iter().any(|a| matches!(a.1, Act::Row(_))));
            assert!(c.fits("Import PoB2", (335, 575, 128, 34), 13, 5));
            assert!(c.fits("Ctrl+Alt+F8", (22, 455, 106, 44), 12, 5));
            app.import("https://poe.ninja/poe2/profile/Example")
                .unwrap();
            assert!(app.profile.review.is_none());
            assert!(!app.note.is_empty());
            app.render(&mut c);
            assert!(c.fits(&app.note, (23, 618, 442, 27), 12, 1));
        }
        app.act(Act::Page(Page::Defence));
        let mut c = Canvas::new(488, 658, 1.).unwrap();
        app.render(&mut c);
        assert!(app.actions.iter().any(|a| a.1 == Act::Edit(Field::Stat(0))));
    }

    #[test]
    fn restore_recovers_exported_hit_limits_without_an_armour_share_label() {
        let mut app = App::new(true);
        app.import(
            r#"<PathOfBuilding2>
            <Build className="Ranger" level="70">
                <PlayerStat stat="Life" value="1000"/>
                <PlayerStat stat="PhysicalMaximumHitTaken" value="6000"/>
            </Build>
            <Tree><Spec treeVersion="1_0" nodes="36478"/></Tree>
        </PathOfBuilding2>"#,
        )
        .unwrap();
        app.change(Page::Defence);
        app.visible = true;
        assert!(app
            .profile
            .review
            .as_ref()
            .unwrap()
            .armour_source
            .is_empty());
        assert_eq!(app.profile.stats[8], 0);
        assert_eq!(DefenceHits::new(&app.profile).maximum[0], Some(6000));
        for value in ["20", "0"] {
            app.editor = Some(Editor {
                field: Field::Stat(8),
                text: value.into(),
                initial: false,
            });
            assert!(app.commit());
            assert!(app.profile.armour_manual);
            assert!(!DefenceHits::new(&app.profile).from_pob[0]);
        }
        let mut c = Canvas::new(488, 658, 1.).unwrap();
        app.render(&mut c);
        let ((x, y, w, h), _) = *app.actions.iter().find(|a| a.1 == Act::ArmourAuto).unwrap();
        assert!(app.pressed((x + w / 2, y + h / 2)));
        assert!(!app.profile.armour_manual && !app.profile.manual);
        let restored = DefenceHits::new(&app.profile);
        assert!(restored.from_pob[0]);
        assert_eq!(restored.maximum[0], Some(6000));
        app.render(&mut c);
        assert!(!app.actions.iter().any(|a| a.1 == Act::ArmourAuto));
    }

    #[test]
    fn mixed_and_partial_armour_sources_do_not_claim_full_pob_export() {
        let mut review = Review {
            armour_source: "Export 35% · Cold +20%".into(),
            armour_estimated: true,
            ..Review::default()
        };
        let caption = App::imported_armour_label(&review).0;
        assert!(caption.starts_with("Armour estimate") && caption.contains("Cold +20%"));
        review.armour_partial = true;
        review.armour_estimated = false;
        assert!(App::imported_armour_label(&review)
            .0
            .starts_with("Partial armour estimate"));
        review.armour_partial = false;
        review.armour_source = "Export 35%".into();
        assert!(App::imported_armour_label(&review)
            .0
            .ends_with("35% from PoB2"));
    }

    #[test]
    fn per_type_armour_survives_unrelated_edits_and_reset() {
        let mut app = App::new(true);
        app.profile.stats = [1500, 800, 23400, 75, 75, 75, 20, 8, 30, 0];
        app.profile.review = Some(Review {
            armour_shared: 30,
            armour_by_element: [30, 120, 60],
            armour_chaos: 50,
            armour_source: "Gear and tree".into(),
            armour_estimated: true,
            ..Review::default()
        });
        let edit = |app: &mut App, i, value: &str| {
            app.editor = Some(Editor {
                field: Field::Stat(i),
                text: value.into(),
                initial: false,
            });
            app.commit();
        };
        edit(&mut app, 0, "2420");
        let auto = protection(&app.profile);
        assert_eq!(auto.armour, [100, 30, 120, 60, 50]);
        assert!(defence::max_hit(auto, 2) > defence::max_hit(auto, 3));
        edit(&mut app, 8, "42");
        let manual = protection(&app.profile);
        assert_eq!(manual.armour, [100, 42, 42, 42, 50]);
        assert_eq!(defence::max_hit(manual, 2), defence::max_hit(manual, 3));
        edit(&mut app, 8, "-");
        assert_eq!(app.profile.stats[8], 42);
        app.act(Act::ArmourAuto);
        assert_eq!(app.profile.stats[0], 2420);
        assert_eq!(app.profile.stats[8], 30);
        assert_eq!(protection(&app.profile).armour, [100, 30, 120, 60, 50]);
        app.profile.review.as_mut().unwrap().armour_source.clear();
        assert_eq!(protection(&app.profile).armour, [100, 30, 30, 30, 0]);
    }
    #[test]
    fn long_item_labels_keep_their_distinct_suffixes() {
        let mut c = Canvas::new(488, 658, 1.).unwrap();
        for (width, style) in [(114, 5), (251, 4)] {
            let area = (20, 100, width, 20);
            for suffix in ["1", "2"] {
                let full = format!(
                    "Thé Unbroken Covenant of the Forgotten Winter of the Last Sentinel {suffix}"
                );
                let (name, size) = fitted_name(&mut c, &full, area, 15, style);
                assert!(name.starts_with("Thé") && name.contains('…') && name.ends_with(suffix));
                assert!(c.fits(&name, area, size, style));
            }
        }
    }

    #[test]
    fn compact_slot_names_keep_magic_base() {
        let item = Gear {
            slot: "Charm 1".into(),
            name: "Everlasting Ruby Charm of Greater Enfeeblement".into(),
            base: "Ruby Charm".into(),
            ..Gear::default()
        };
        assert_eq!(gear_name(&item), "Ruby");
        assert_eq!(item.name, "Everlasting Ruby Charm of Greater Enfeeblement");
    }
    #[test]
    fn passive_checks_precede_complete_allocations() {
        let mut app = App::new(true);
        let r = Review {
            findings: vec!["Check this first".into()],
            notes: vec!["Snapshot scope".into()],
            keystones: vec!["Chaos Inoculation".into()],
            notables: (1..=54).map(|i| format!("Notable {i:02}")).collect(),
            ..Review::default()
        };
        let rows = passive_rows(&r);
        assert_eq!(rows.first().unwrap().0, "Check");
        assert_eq!(rows[1].0, "Keystones");
        assert_eq!(rows.last().unwrap().0, "Note");
        let names: Vec<_> = rows
            .iter()
            .filter(|(k, _)| *k == "Notables")
            .flat_map(|(_, s)| s.lines())
            .flat_map(|s| s.split("  ·  "))
            .collect();
        assert_eq!(names, r.notables);
        app.profile.review = Some(r);
        assert!(app.tree_scroll_limit() > 0);
        assert_eq!(app.tree_scroll_limit() + TREE_ROWS, rows.len());
    }
    #[test]
    fn character_slots_fit() {
        let expanded = (3..=6).map(|n| {
            let slots: Vec<_> = equipment_slots(n).collect();
            assert_eq!(slots.len(), if n >= 5 { 19 } else { 13 + n });
            slots
        });
        for slots in std::iter::once(STANDARD.to_vec()).chain(expanded) {
            for (i, (name, (x, y, w, h))) in slots.iter().copied().enumerate() {
                assert!(x >= 20 && x + w <= 468 && y >= 179 && y + h <= 508);
                for (other, (a, b, c, d)) in slots.iter().copied().skip(i + 1) {
                    assert!(
                        x + w <= a || x >= a + c || y + h <= b || y >= b + d,
                        "{name} overlaps {other}"
                    );
                }
            }
        }
    }
    #[test]
    fn loadout_tabs_fit_beside_the_status_before_and_after_import() {
        let mut app = App::new(true);
        let tabs = [
            (Page::Gear, "Equipment"),
            (Page::Defence, "Defences"),
            (Page::Plan, "Gear plan"),
        ];
        for scale in [0.8, 1., 1.25, 1.5, 2.] {
            let mut c = Canvas::new((488. * scale) as i32, (658. * scale) as i32, scale).unwrap();
            for (page, imported, count) in [
                (Page::Gear, false, 2),
                (Page::Defence, false, 2),
                (Page::Plan, false, 3),
                (Page::Gear, true, 3),
                (Page::Defence, true, 3),
                (Page::Plan, true, 3),
            ] {
                app.page = page;
                app.profile.review = imported.then(Review::default);
                app.actions.clear();
                let status = app.loadout_tabs(&mut c);
                assert_eq!(app.actions.len(), count);
                let mut right = 20;
                for (i, &((x, y, w, h), action)) in app.actions.iter().enumerate() {
                    let (target, label) = tabs[i];
                    assert_eq!(action, Act::Page(target));
                    assert!(x >= right && w >= 80);
                    assert!(c.fits(label, (x + 7, y + 1, w - 14, h - 2), 11, 5));
                    right = x + w + 5;
                }
                assert!(right <= status.0 && status.0 + status.2 <= 468);
                assert!(c.fits("No equipped items", status, 12, 2));
            }
        }
    }

    #[test]
    fn expanded_slot_targets_and_navigation_are_unique() {
        let mut app = App::new(true);
        for n in [3, 4, 5, 6] {
            let mut slots: Vec<_> = equipment_slots(n).collect();
            slots.reverse();
            app.profile.review = Some(Review {
                gear: slots
                    .iter()
                    .map(|(slot, _)| Gear {
                        slot: (*slot).into(),
                        name: "Everlasting Ruby Charm of Greater Enfeeblement".into(),
                        base: "Ruby Charm".into(),
                        ..Gear::default()
                    })
                    .collect(),
                ..Review::default()
            });
            let mut c = Canvas::new(488, 658, 1.).unwrap();
            for page in [Page::Gear, Page::Plan, Page::Defence] {
                app.change(page);
                app.render(&mut c);
                for target in [Page::Gear, Page::Plan, Page::Defence] {
                    assert_eq!(
                        app.actions
                            .iter()
                            .filter(|a| a.1 == Act::Page(target))
                            .count(),
                        1
                    );
                }
                if page == Page::Gear {
                    for (idx, &(_, bounds)) in slots.iter().enumerate() {
                        assert!(app.actions.contains(&(bounds, Act::Row(idx))));
                    }
                }
            }
        }
    }
    #[test]
    fn gear_requirement_explains_shared_spare_and_preserves_item_text() {
        let mut item = Gear {
            slot: "Gloves".into(),
            notes: vec!["Dex 91 / 80 required  ·  11 spare of +24".into()],
            lines: vec!["+24 to Dexterity".into()],
            ..Gear::default()
        };
        let rows = detail_lines(&item);
        assert_eq!(rows[0], ("Dexterity +24".into(), Severity::Review, true));
        assert_eq!(rows[1].0, "91 total  /  80 required  ·  11 spare");
        assert!(!rows[1].2);
        assert_eq!(rows[2], (item.lines[0].clone(), Severity::Normal, true));

        item.notes[0] = "Str 136 / 83 required  ·  +15 within surplus".into();
        assert_eq!(
            detail_lines(&item)[1].0,
            "136 total  /  83 required  ·  53 spare"
        );
        for note in [
            "Int 63 / 51 required  ·  3 spare of +22",
            "Str 76 / 55 required  ·  +25 within surplus",
            "Dex 91 / 80 required  ·  11 spare  ·  travel choice",
            "Spirit spare",
        ] {
            item.notes[0] = note.into();
            assert!(gear_requirement(note).is_none());
            // Raw modifier rendering normalizes whitespace while wrapping.
            assert_eq!(
                detail_lines(&item)[0].0,
                note.split_whitespace().collect::<Vec<_>>().join(" ")
            );
        }
    }

    #[test]
    fn detail_text_is_scrollable() {
        let item = Gear {
            lines: vec!["長".repeat(240); 24],
            notes: vec!["Review".into()],
            ..Gear::default()
        };
        let rows = detail_lines(&item);
        assert_eq!(rows.len(), 121);
        assert_eq!(rows[0].1, Severity::Review);
        assert_eq!(
            rows.iter()
                .skip(1)
                .map(|r| r.0.chars().count())
                .sum::<usize>(),
            240 * 24
        );
        assert_eq!(number(i64::MAX), "Immune");
        assert_eq!(number(1234567), "1,234,567");
    }
}

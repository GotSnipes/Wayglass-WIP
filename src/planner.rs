//! Session-only substitutions against the current PoB2 equipment set.
//! Keep the chosen slot and derived numbers. Never edit gear, manual defences,
//! search filters or the stored character, and never retain clipboard text here.
use super::*;
use crate::character::forge;
use regex::Regex;
use std::sync::LazyLock;

const VISIBLE: usize = 5;
const ATTRS: [&str; 3] = ["Strength", "Dexterity", "Intelligence"];
const NAMES: [&str; 3] = ["strength", "dexterity", "intelligence"];

#[derive(Default)]
pub(super) struct Plan {
    changes: Vec<Change>,
}

struct Change {
    item: swap::Comparison,
    stats: [Option<i32>; 3],
    // What each candidate needs before its own bonus can contribute.
    needs: [i32; 3],
    grants: [Option<i32>; 3],
}

struct Net {
    resistance: [Option<i32>; 4],
    stats: [Option<i32>; 3],
}

static ROLL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([+-][0-9]{1,4})(?:\([+-]?[0-9]+(?:-[+-]?[0-9]+)?\))? to (.+)$").unwrap()
});
static REQ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:([0-9]{1,4})\s*(str|dex|int)(?:ength|terity|elligence)?|(str|dex|int)(?:ength|terity|elligence)?\s*:\s*([0-9]{1,4}))\b").unwrap()
});

struct Stats {
    flat: [Option<i32>; 3],
    needs: [i32; 3],
}

impl Stats {
    // Accept complete flat rolls only. Never use range endpoints or an
    // attribute mentioned in a requirement as a bonus.
    fn read<'a>(lines: impl Iterator<Item = &'a str>) -> Self {
        let mut result = Self {
            flat: [Some(0); 3],
            needs: [0; 3],
        };
        let mut lines = lines
            .map(|raw| {
                trade::display_text(raw)
                    .replace(['−', '–'], "-")
                    .replace('\u{200b}', "")
                    .to_ascii_lowercase()
            })
            .peekable();
        let mut requirements = false;
        let mut conditional = false;
        while let Some(line) = lines.next() {
            let previous = conditional;
            conditional = swap::conditional(&line) && (line.ends_with(',') || line.ends_with(':'));
            if line == "--------" {
                requirements = false;
                continue;
            }
            if matches!(line.as_str(), "requirements:" | "requires:") {
                requirements = true;
                continue;
            }
            if requirements || line.starts_with("requires ") || line.starts_with("requires:") {
                for caps in REQ.captures_iter(&line) {
                    let (key, value) = if caps.get(1).is_some() {
                        (&caps[2], &caps[1])
                    } else {
                        (&caps[3], &caps[4])
                    };
                    let i = match key {
                        "str" => 0,
                        "dex" => 1,
                        _ => 2,
                    };
                    if let Ok(n) = value.parse::<i32>() {
                        result.needs[i] = result.needs[i].max(n);
                    }
                }
                continue;
            }
            if line.starts_with('{') || line.starts_with("note:") {
                continue;
            }
            let mut line = line.trim_end_matches(" — unscalable value");
            while let Some((
                raw,
                "implicit)" | "rune)" | "fractured)" | "desecrated)" | "crafted)" | "enchant)"
                | "augmented)" | "explicit)" | "mutated)" | "soul core)",
            )) = line.rsplit_once(" (")
            {
                line = raw;
            }
            let all = line.contains("attributes");
            let affected = NAMES.map(|name| all || line.contains(name));
            if !affected.contains(&true) {
                continue;
            }
            let amount = ROLL.captures(line).and_then(|caps| {
                let target = &caps[2];
                let direct =
                    target == "all attributes" || target.split(" and ").all(|s| NAMES.contains(&s));
                if direct && !previous && !lines.peek().is_some_and(|s| swap::conditional(s)) {
                    caps[1].parse::<i32>().ok()
                } else {
                    None
                }
            });
            for (i, yes) in affected.into_iter().enumerate() {
                if yes {
                    result.flat[i] = result.flat[i].zip(amount).map(|(a, b)| a + b);
                }
            }
        }
        result
    }
}

impl Plan {
    pub(super) fn clear(&mut self) {
        self.changes.clear();
    }

    pub(super) fn remove(&mut self, i: usize) {
        if i < self.changes.len() {
            self.changes.remove(i);
        }
    }

    fn put(
        &mut self,
        review: &passives::Review,
        selected: &swap::Comparison,
        raw: &str,
    ) -> Result<(), &'static str> {
        // A price check or a new import can invalidate a previously displayed
        // comparison. Confirm the slot and rolls before changing the plan.
        let stale = "Open Compare again and select the slot.";
        let item = swap::compare(review, raw)?
            .into_iter()
            .find(|fresh| {
                !fresh.preview_only
                    && !selected.preview_only
                    && fresh.category == selected.category
                    && fresh.slot == selected.slot
                    && fresh.candidate == selected.candidate
                    && fresh.equipped == selected.equipped
                    && fresh.before == selected.before
                    && fresh.after == selected.after
                    && fresh.partial == selected.partial
            })
            .ok_or(stale)?;
        let cleaned = swap::clean_tooltip(raw);
        let raw = cleaned.as_str();
        let gear = review
            .gear
            .iter()
            .find(|g| g.slot == item.slot)
            .ok_or(stale)?;
        let mut old = Stats::read(gear.lines.iter().map(String::as_str));
        if crate::passives::properties_only(&gear.lines)
            || gear.lines.len() >= 24
            || gear.lines.iter().any(|s| s.starts_with("Unidentified"))
        {
            old.flat = [None; 3];
        }
        // The warning can share the name block or precede its own divider.
        // Only skip the item heading, never the first requirements section.
        let mut lines = raw.lines().peekable();
        lines.next_if(|s| s.starts_with("Item Class:"));
        lines.next_if(|s| s.starts_with("Rarity:"));
        if lines
            .next_if(|s| s.starts_with("You cannot use this item"))
            .is_some()
        {
            lines.next_if_eq(&"--------");
        }
        let new = Stats::read(lines.skip_while(|s| *s != "--------").skip(1));
        let stats = std::array::from_fn(|i| new.flat[i].zip(old.flat[i]).map(|(a, b)| a - b));
        // Replacing the same slot always compares with the imported item.
        self.changes.retain(|change| change.item.slot != item.slot);
        self.changes.insert(
            0,
            Change {
                item,
                stats,
                needs: new.needs,
                grants: new.flat,
            },
        );
        Ok(())
    }

    fn losses(&self, review: &passives::Review) -> [Option<swap::Loss>; 4] {
        swap::losses(review, self.changes.iter().map(|change| &change.item))
    }

    fn net(&self) -> Net {
        Net {
            resistance: std::array::from_fn(|i| {
                self.changes
                    .iter()
                    .map(|s| (!s.item.partial[i]).then_some(s.item.delta[i]))
                    .sum()
            }),
            stats: std::array::from_fn(|i| self.changes.iter().map(|s| s.stats[i]).sum()),
        }
    }

    // Count the exported surplus once across all changes. Requirements may
    // change with the replaced gear. Crossing this threshold is a prompt to
    // verify the build, never evidence that a particular skill stops working.
    fn threshold(&self, i: usize, net: Option<i32>, source: Option<(i32, i32)>) -> (String, u32) {
        let Some(change) = net else {
            return ("Roll unclear".into(), AMBER);
        };
        let Some((total, floor)) =
            source.filter(|&(v, r)| (0..=100_000).contains(&v) && (0..=100_000).contains(&r))
        else {
            return ("No PoB threshold".into(), DUST);
        };
        let projected = total + change;
        for slot in &self.changes {
            let required = slot.needs[i];
            if required > 0 && slot.grants[i].is_some_and(|own| projected - own < required) {
                return (format!("Check {required} to equip"), AMBER);
            }
        }
        if projected < floor {
            return (format!("{} below PoB need", floor - projected), AMBER);
        }
        if floor == 0 {
            return ("No PoB threshold".into(), DUST);
        }
        (format!("PoB {total} / {floor} req."), DUST)
    }

    fn reminder(&self, review: &passives::Review, net: &Net) -> &'static str {
        if self.changes.is_empty() {
            return "This session starts with your last imported equipment.";
        }
        if self
            .changes
            .iter()
            .any(|s| s.item.notes.iter().any(|n| n.contains("unusable")))
        {
            return "The game flagged a planned item as unusable. Check its requirements.";
        }
        if self.changes.iter().enumerate().any(|(i, a)| {
            self.changes[..i]
                .iter()
                .any(|b| a.item.candidate == b.item.candidate && a.item.after == b.item.after)
        }) {
            return "Matching items in two slots. Confirm you have both copies.";
        }
        if (0..3).any(|i| self.threshold(i, net.stats[i], review.attributes[i]).1 == AMBER) {
            return "Check equipment and skill requirements in PoB2 before swapping.";
        }
        if net.resistance.contains(&None) || self.changes.iter().any(|s| !s.item.notes.is_empty()) {
            return "Check conditional rolls, scaling and caps on each item.";
        }
        "Direct rolls only. Check scaling, caps and skill requirements in PoB2."
    }
}

fn fitted(c: &mut Canvas, s: &str, area: Box4, max: i32, color: u32, style: u32) {
    let size = (12..=max)
        .rev()
        .find(|&n| c.fits(s, area, n, style))
        .unwrap_or(11);
    c.text(s, area, size, color, style);
}

fn delta(value: Option<i32>, units: &str) -> (String, u32) {
    match value {
        None => ("Check".into(), AMBER),
        Some(0) => (format!("0{units}"), DUST),
        Some(n) => (
            format!("{n:+}{units}"),
            if n < 0 { 0xd59b83 } else { 0xbac6a0 },
        ),
    }
}

impl App {
    pub(super) fn plan_add(&mut self) {
        if self.using_reference() {
            self.note = "Clear the weapon reference before planning a swap.".into();
            return;
        }
        let current = self
            .comparisons
            .as_ref()
            .ok()
            .and_then(|rows| rows.get(self.swap_slot));
        let result = match (&self.profile.review, current, self.candidate.as_deref()) {
            (Some(review), Some(slot), Some(raw)) if raw == self.inspect_text => {
                self.plan.put(review, slot, raw)
            }
            _ => Err("Choose a matching equipped slot in Compare."),
        };
        self.scroll = 0;
        if let Err(msg) = result {
            self.note = msg.into();
        }
    }

    pub(super) fn plan_limit(&self) -> usize {
        self.profile
            .review
            .as_ref()
            .map_or(0, |r| r.gear.len().saturating_sub(VISIBLE))
    }

    fn plan_hint(&self) -> String {
        let Some(raw) = self.candidate.as_deref() else {
            return "Hover equipment in game and press Ctrl+F to compare it.".into();
        };
        // The active tooltip can differ from every planned swap. Never label
        // the button with the first plan row or the parked price check.
        let name = self
            .item
            .as_ref()
            .filter(|_| raw == self.inspect_text)
            .map(|item| trade::display_text(&item.name))
            .or_else(|| {
                self.comparisons
                    .as_ref()
                    .ok()?
                    .first()
                    .map(|v| v.candidate.clone())
            });
        match name.filter(|s| !s.is_empty()) {
            Some(name) => format!("Last item  ·  {name}"),
            None => "Compare uses the last equipment item checked with Ctrl+F.".into(),
        }
    }

    pub(super) fn plan_panel(&mut self, c: &mut Canvas) {
        let status_area = self.loadout_tabs(c);
        let Some(review) = self.profile.review.as_ref().filter(|r| !r.gear.is_empty()) else {
            fitted(c, "No equipped items", status_area, 14, DUST, 2);
            forge::plate(c, (19, 148, 450, 413), 0);
            forge::plate(c, (212, 172, 64, 64), 1);
            c.image("spare", (223, 183, 42, 42));
            c.text(
                "Start with your equipped gear",
                (30, 247, 428, 35),
                21,
                GOLD,
                5,
            );
            fitted(
                c,
                &host::item_hint("Import a PoB2 build with equipped items.\n\nHover over a replacement and press Ctrl+F.\nChoose Compare, then Plan swap."),
                (43, 300, 402, 114),
                16,
                FG,
                17,
            );
            self.btn(c, (144, 429, 200, 38), "Import PoB2", true, Act::Import);
            return;
        };

        let count = self.plan.changes.len();
        let net = self.plan.net();
        let status = match count {
            0 => "No swaps yet".to_owned(),
            1 => "1 planned swap".to_owned(),
            n => format!("{n} planned swaps"),
        };
        fitted(c, &status, status_area, 14, DUST, 2);
        let impact = self.plan.losses(review);
        let estimated = impact.iter().any(Option::is_some);
        forge::plate(c, (19, 144, 450, 112), 0);
        for (i, name) in swap::ELEMENTS.iter().enumerate() {
            let x = 24 + 110 * i as i32;
            let (text, color) = delta(net.resistance[i], "%");
            if estimated {
                let raw = format!("{name}  {text}");
                fitted(c, &raw, (x + 2, 149, 106, 22), 14, FG, 5);
                let (caption, ink) = if let Some(loss) = impact[i] {
                    if loss.effective > 0 {
                        (format!("Loss {}%", loss.effective), 0xd59b83)
                    } else {
                        ("Loss 0%".to_owned(), 0xbac6a0)
                    }
                } else if net.resistance[i].is_none_or(|v| v < 0) {
                    ("Check PoB2".to_owned(), AMBER)
                } else {
                    ("—".to_owned(), DUST)
                };
                fitted(c, &caption, (x + 2, 171, 106, 24), 15, ink, 5);
            } else {
                c.text(name, (x, 150, 110, 20), 14, DUST, 1);
                fitted(c, &text, (x, 169, 110, 27), 18, color, 5);
            }
        }
        self.line(c, 199);
        for (i, name) in ATTRS.iter().enumerate() {
            let x = 19 + i as i32 * 150;
            if i > 0 {
                c.fill((x - 1, 209, 1, 39), 0x120e09);
                c.fill((x, 209, 1, 39), 0x664e32);
            }
            let (text, color) = delta(net.stats[i], "");
            fitted(
                c,
                &format!("{name}  {text}"),
                (x + 5, 204, 140, 25),
                15,
                color,
                5,
            );
            let (caption, hue) = self.plan.threshold(i, net.stats[i], review.attributes[i]);
            fitted(c, &caption, (x + 5, 228, 140, 23), 13, hue, 1);
        }
        let reminder = self.plan.reminder(review, &net);
        let total = review.gear.len();
        let offset = self.scroll.min(self.plan_limit());
        let end = (offset + VISIBLE).min(total);
        let title = format!("{}–{end} of {total}", offset + 1);
        forge::band(c, 260, "EQUIPMENT", &title);

        // Changed slots stay at the top. Removing one restores its original
        // worn item and moves it back into the original set order.
        let changes = self.plan.changes.iter().enumerate().map(|(i, s)| {
            (
                s.item.slot.clone(),
                s.item.candidate.clone(),
                format!("Was {}", s.item.equipped),
                Some(i),
            )
        });
        let worn = review
            .gear
            .iter()
            .filter(|g| !self.plan.changes.iter().any(|s| s.item.slot == g.slot))
            .map(|g| {
                (
                    g.slot.clone(),
                    g.name.clone(),
                    if g.name == g.base {
                        String::new()
                    } else {
                        g.base.clone()
                    },
                    None,
                )
            });
        let rows: Vec<_> = changes.chain(worn).skip(offset).take(VISIBLE).collect();
        for (i, (slot, name, detail, action)) in rows.into_iter().enumerate() {
            let y = 288 + i as i32 * 42;
            let bounds = (19, y, 450, 41);
            if action.is_some() {
                c.image("row2", bounds);
            } else {
                c.image("row0", bounds);
            }
            let slot_ink = if action.is_some() { GOLD } else { DUST };

            fitted(c, &slot, (29, y, 87, 41), 13, slot_ink, 0);
            c.fill(
                (123, y + 7, 1, 27),
                if action.is_some() { LINE } else { 0x57432f },
            );
            let title = if detail.is_empty() {
                (132, y, 251, 41)
            } else {
                (132, y + 1, 251, 21)
            };
            let (name, size) = character::fitted_name(c, &name, title, 15, 4);
            c.text(
                name,
                title,
                size,
                if action.is_some() { GOLD } else { FG },
                4,
            );
            if !detail.is_empty() {
                let area = (132, y + 21, 251, 17);
                let (detail, size) = character::fitted_name(c, &detail, area, 12, 0);
                c.text(detail, area, size, DUST, 0);
            }
            if let Some(at) = action {
                self.btn(
                    c,
                    (390, y + 6, 69, 29),
                    "Remove",
                    false,
                    Act::RemovePlan(at),
                );
            } else {
                c.text("Worn", (390, y, 69, 41), 13, DUST, 1);
            }
        }
        if offset > 0 {
            self.btn(c, (19, 499, 72, 27), "‹ Prev", false, Act::Scroll(-1));
        }
        if end < total {
            self.btn(c, (397, 499, 72, 27), "Next ›", false, Act::Scroll(1));
        }
        if estimated || self.plan_limit() > 0 {
            fitted(
                c,
                if estimated {
                    "All swaps share your PoB2 overcap."
                } else {
                    "Scroll to review all slots"
                },
                (95, 499, 298, 27),
                13,
                DUST,
                1,
            );
        } else {
            self.line(c, 512);
        }
        let hint = self.plan_hint();
        let hint = host::item_hint(&hint);
        let area = (23, 528, 442, 20);
        let (label, size) = character::fitted_name(c, &hint, area, 14, 1);
        c.text(label, area, size, FG, 1);
        fitted(
            c,
            reminder,
            (23, 549, 442, 20),
            13,
            if count > 0 { GOLD } else { DUST },
            1,
        );

        let mut actions = Vec::new();
        if self.candidate.is_some() {
            actions.push(("Compare", Act::Page(Page::Swap)));
        }
        if (self.item.is_some() && !self.inspect_text.is_empty()) || self.saved_check.is_some() {
            actions.push(("Last price", Act::ReturnPrice));
        }
        if count > 0 {
            actions.push(("Clear plan", Act::ClearPlan));
        }
        if actions.is_empty() {
            self.btn(c, (144, 573, 200, 35), "Import PoB2", false, Act::Import);
            return;
        }
        let buttons = actions.len() as i32;
        for (i, (label, action)) in actions.into_iter().enumerate() {
            let x = 454 * i as i32 / buttons;
            let next = 454 * (i as i32 + 1) / buttons;
            self.btn(c, (19 + x, 573, next - x - 4, 35), label, false, action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> passives::Review {
        let gear = [
            (
                "Ring 1",
                "Ash",
                "Ruby Ring",
                "+15% to Fire Resistance\n+6 to Dexterity",
            ),
            (
                "Ring 2",
                "Ice",
                "Sapphire Ring",
                "+12% to Cold Resistance\n+6 to Dexterity",
            ),
            (
                "Belt",
                "Rope",
                "Heavy Belt",
                "+5% to all Elemental Resistances\n+4 to all Attributes",
            ),
        ]
        .into_iter()
        .map(|(slot, name, base, mods)| passives::Gear {
            slot: slot.into(),
            name: name.into(),
            base: base.into(),
            lines: mods.lines().map(str::to_owned).collect(),
            ..Default::default()
        })
        .collect();
        passives::Review {
            gear,
            attributes: [Some((95, 85)), Some((120, 110)), None],
            ..Default::default()
        }
    }

    fn ring(name: &str, mods: &str) -> String {
        format!("Item Class: Rings\nRarity: Rare\n{name}\nGold Ring\n--------\nItem Level: 81\n--------\n{mods}")
    }

    fn add(p: &mut Plan, r: &passives::Review, raw: &str, index: usize) {
        let choices = swap::compare(r, raw).unwrap();
        p.put(r, &choices[index], raw).unwrap();
    }

    #[test]
    fn plan_reports_each_loss_after_the_shared_buffer_and_replacement() {
        let mut r = fixture();
        r.gear[0].lines = vec![
            "+9% to Fire Resistance".into(),
            "+8% to Lightning Resistance".into(),
        ];
        r.gear[1].lines = vec![
            "+7% to Fire Resistance".into(),
            "+12% to Cold Resistance".into(),
            "+11% to Chaos Resistance".into(),
        ];
        r.pob.overcap = [Some(8.), Some(4.), Some(0.), Some(3.)];
        r.defence = Some([1500, 500, 12000, 75, 75, 75, 75, 0, 0, 0]);
        let mut a = App::new(true);
        a.profile.review = Some(r);
        let add_ring = |a: &mut App, slot: usize, roll: &str| {
            a.check_item(&ring("Winter Coil", roll));
            a.change(Page::Check);
            a.act(Act::Page(Page::Swap));
            a.act(Act::SwapSlot(slot));
            a.act(Act::Page(Page::Defence));
            a.act(Act::Page(Page::Swap));
            assert_eq!(a.swap_slot, slot);
            a.act(Act::PlanSlot);
            assert_eq!(a.page, Page::Plan);
            assert!(a.note.is_empty(), "{}", a.note);
            a.plan
                .losses(a.profile.review.as_ref().unwrap())
                .map(|part| part.map(|v| v.effective))
        };
        assert_eq!(
            add_ring(&mut a, 0, "+25 to maximum Life"),
            [Some(1), None, Some(8), None]
        );
        assert_eq!(
            add_ring(&mut a, 1, "+33 to maximum Life"),
            [Some(8), Some(8), Some(8), Some(8)]
        );
        assert_eq!(
            add_ring(&mut a, 1, "+12% to Fire Resistance"),
            [Some(0), Some(8), Some(8), Some(8)]
        );
        assert_eq!(a.plan.changes.len(), 2);
        a.act(Act::ClearPlan);
        assert_eq!(a.plan.net().resistance, [Some(0); 4]);
    }

    #[test]
    fn combined_rolls_share_one_imported_attribute_surplus() {
        let r = fixture();
        let mut p = Plan::default();
        assert_eq!(p.net().resistance, [Some(0); 4]);
        add(
            &mut p,
            &r,
            &ring("One", "+8% to Cold and Chaos Resistances"),
            0,
        );
        assert_eq!(p.net().stats[1], Some(-6));
        assert_eq!(p.threshold(1, p.net().stats[1], r.attributes[1]).1, DUST);
        add(
            &mut p,
            &r,
            &ring("Two", "+11% to all Elemental Resistances"),
            1,
        );
        let net = p.net();
        assert_eq!(net.resistance, [Some(-4), Some(7), Some(11), Some(8)]);
        assert_eq!(net.stats[1], Some(-12));
        assert_eq!(
            p.threshold(1, net.stats[1], r.attributes[1]),
            ("2 below PoB need".into(), AMBER)
        );
        assert_eq!(
            p.threshold(2, net.stats[2], r.attributes[2]).0,
            "No PoB threshold"
        );
    }

    #[test]
    fn combined_losses_spend_overcap_once_and_restore_it_on_removal() {
        let mut r = fixture();
        r.defence = Some([2200, 180, 2100, 75, 75, 75, 15, 0, 0, 0]);
        r.pob.overcap = [Some(16.), Some(0.), Some(2.), None];
        let mut plan = Plan::default();
        add(&mut plan, &r, &ring("Ashes", "+15 to Dexterity"), 0);
        assert_eq!(plan.losses(&r)[0].unwrap().effective, 0);
        let belt = "Rarity: Rare\nGlory\nHeavy Belt\n--------\n+20 to Strength";
        add(&mut plan, &r, belt, 0);
        let effects = plan.losses(&r).map(|v| v.map(|n| n.effective));
        assert_eq!(effects, [Some(4), Some(5), Some(3), None]);
        add(&mut plan, &r, &ring("Ember", "+9% to Fire Resistance"), 1);
        assert_eq!(plan.losses(&r)[0].unwrap().effective, 0);
        plan.remove(0);
        assert_eq!(plan.losses(&r)[0].unwrap().effective, 4);
        add(
            &mut plan,
            &r,
            &ring("Cap", "+2% to Maximum Fire Resistance"),
            1,
        );
        assert_eq!(plan.losses(&r), [None; 4]);
        plan.remove(0);
        plan.remove(0);
        assert_eq!(plan.losses(&r)[0].unwrap().effective, 0);
        plan.clear();
        assert_eq!(plan.losses(&r), [None; 4]);
    }

    #[test]
    fn replacing_and_removing_one_slot_restore_the_others() {
        let r = fixture();
        let mut p = Plan::default();
        add(&mut p, &r, &ring("One", "+8% to Chaos Resistance"), 0);
        add(&mut p, &r, &ring("Two", "+15% to Fire Resistance"), 1);
        add(&mut p, &r, &ring("New", "-5% to Fire Resistance"), 0);
        assert_eq!(p.changes.len(), 2);
        assert_eq!(p.changes[0].item.candidate, "New");
        assert_eq!(p.net().resistance, [Some(-5), Some(-12), Some(0), Some(0)]);
        p.remove(20);
        assert_eq!(p.changes.len(), 2);
        p.remove(0);
        assert_eq!(p.net().resistance, [Some(15), Some(-12), Some(0), Some(0)]);
        p.clear();
        assert_eq!(p.net().resistance, [Some(0); 4]);
    }

    #[test]
    fn uncertain_rolls_propagate_only_for_the_affected_stats() {
        let r = fixture();
        let mut p = Plan::default();
        add(
            &mut p,
            &r,
            &ring(
                "One",
                "+8% to Chaos Resistance while on Low Life\n+20 to Strength while on Full Life",
            ),
            0,
        );
        add(&mut p, &r, &ring("Two", "+8% to Fire Resistance (rune)\n+12(10-15) to Dexterity and Intelligence (implicit)"), 1);
        assert_eq!(p.net().resistance, [Some(-7), Some(-12), Some(0), None]);
        assert_eq!(p.net().stats, [None, Some(0), Some(12)]);
        p.remove(1);
        assert_eq!(p.net().resistance[3], Some(0));
        assert_eq!(p.net().stats[0], Some(0));
    }

    #[test]
    fn blank_lines_do_not_make_conditional_attributes_permanent() {
        let r = fixture();
        for mods in [
            "While on Low Life,\n \n+20 to Strength",
            "+20 to Strength\n\nwhile on Low Life",
        ] {
            let mut p = Plan::default();
            add(&mut p, &r, &ring("Cinder", mods), 0);
            assert_eq!(p.net().stats, [None, Some(-6), Some(0)]);
        }
    }

    #[test]
    fn unusable_item_warning_preserves_requirements_with_or_without_separator() {
        let r = fixture();
        for separator in ["", "--------\n"] {
            let mut p = Plan::default();
            let raw = format!("Item Class: Belts\nRarity: Rare\nYou cannot use this item. Its stats will be ignored\n{separator}Weighted Chain\nHeavy Belt\n--------\nRequirements:\nLevel: 48\nDex: 119\nStr: 90\n--------\n+10 to all Attributes");
            add(&mut p, &r, &raw, 0);
            assert_eq!(p.changes[0].needs, [90, 119, 0]);
            assert_eq!(p.net().stats, [Some(6); 3]);
            assert_eq!(
                p.threshold(1, p.net().stats[1], r.attributes[1]).0,
                "Check 119 to equip"
            );
        }
    }

    #[test]
    fn new_item_cannot_use_its_own_bonus_to_meet_its_requirement() {
        let r = fixture();
        let mut p = Plan::default();
        let copied="Rarity: Rare\nWeighted Chain\nHeavy Belt\n--------\nRequirements:\nLevel: 48\nDex: 119\nStr: 90\n--------\n+10 to all Attributes";
        add(&mut p, &r, copied, 0);
        let net = p.net();
        assert_eq!(net.stats, [Some(6); 3]);
        assert_eq!(
            p.threshold(1, net.stats[1], r.attributes[1]),
            ("Check 119 to equip".into(), AMBER)
        );
        assert_eq!(p.threshold(0, net.stats[0], r.attributes[0]).1, DUST);
        let stats = Stats::read("Requires: Level 65, 110 Dex, 48 Int\n+8 to Dexterity".lines());
        assert_eq!(stats.needs, [0, 110, 48]);
        assert_eq!(stats.flat, [Some(0), Some(8), Some(0)]);
    }

    #[test]
    fn stale_comparison_cannot_corrupt_a_previous_plan() {
        let r = fixture();
        let mut p = Plan::default();
        let raw = ring("One", "+20% to Chaos Resistance");
        add(&mut p, &r, &raw, 1);
        let choices = swap::compare(&r, &raw).unwrap();
        assert!(p
            .put(&r, &choices[0], &ring("Two", "+20% to Cold Resistance"))
            .is_err());
        assert_eq!(p.changes.len(), 1);
        assert_eq!(p.changes[0].item.slot, "Ring 2");
    }

    #[test]
    fn last_price_restores_a_parked_check_without_selecting_it_for_a_swap() {
        let mut app = App::new(true);
        app.profile.review = Some(fixture());
        let raw = ring("Old Ring", "+15% to Fire Resistance");
        app.check_item(&raw);
        app.park_check();
        app.set_candidate("");
        app.change(Page::Plan);
        let mut c = Canvas::new(488, 658, 1.).unwrap();
        app.render(&mut c);
        assert!(app.plan_hint().contains("Ctrl+F"));
        assert!(app.actions.iter().any(|(_, a)| *a == Act::ReturnPrice));
        assert!(!app.actions.iter().any(|(_, a)| *a == Act::Page(Page::Swap)));
        app.act(Act::ReturnPrice);
        assert_eq!(app.page, Page::Check);
        assert_eq!(app.inspect_text, raw);
        assert!(app.item.is_some());
        assert!(app.plan.changes.is_empty());
    }

    #[test]
    fn standalone_plan_keeps_manual_edits_and_import_untouched() {
        let mut app = App::new(true);
        app.page = Page::Plan;
        app.profile.review = Some(fixture());
        app.profile.manual = true;
        app.profile.stats[3] = 72;
        let original = app.profile.encoded().unwrap();
        let mut canvas = Canvas::new(488, 658, 1.0).unwrap();
        app.render(&mut canvas);
        assert!(app.plan_hint().contains("Ctrl+F"));
        assert!(!app.actions.iter().any(|(_, a)| *a == Act::ReturnPrice));
        assert!(!app.actions.iter().any(|(_, a)| *a == Act::Page(Page::Swap)));
        app.check_item(&ring("Flux", "+20% to Fire Resistance"));
        app.compare_candidate();
        app.swap_slot = 1;
        app.plan_add();
        assert_eq!(app.plan.changes[0].item.slot, "Ring 2");
        app.check_item(&ring("Winter Coil", "+18% to Cold Resistance"));
        app.render(&mut canvas);
        assert_eq!(app.plan_hint(), "Last item  ·  Winter Coil");
        assert!(app.actions.iter().any(|(_, a)| *a == Act::RemovePlan(0)));
        assert!(app.actions.iter().any(|(_, a)| *a == Act::ReturnPrice));
        assert!(app.actions.iter().any(|(_, a)| *a == Act::Page(Page::Swap)));
        app.act(Act::Page(Page::Swap));
        assert_eq!(
            app.comparisons.as_ref().unwrap()[0].candidate,
            "Winter Coil"
        );
        assert_eq!(app.plan.changes[0].item.candidate, "Flux");
        app.change(Page::Plan);
        assert_eq!(app.profile.encoded().unwrap(), original);
        assert_eq!(app.plan_limit(), 0);
        app.plan.clear();
        app.profile
            .review
            .as_mut()
            .unwrap()
            .gear
            .extend((1..=6).map(|i| passives::Gear {
                slot: format!("Charm {i}"),
                name: format!("Charm {i}"),
                ..Default::default()
            }));
        assert_eq!(app.plan_limit(), 4);
        app.scroll = 4;
        app.render(&mut canvas);
    }
}

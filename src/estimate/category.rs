//! Routing and numeric properties from an English rare tooltip. The model's
//! defence and DPS inputs intentionally differ from displayed game stats.
//! See StashSage docs/PIPELINE.md §3.1 and docs/WEAPON_FEATURES.md.
use regex::Regex;
use std::sync::LazyLock;

const DAMAGE: [&str; 5] = ["physical", "fire", "cold", "lightning", "chaos"];
const ATTACKS: [&str; 11] = [
    "bow",
    "crossbow",
    "mace_one_hand_mace",
    "mace_two_hand_mace",
    "sword_one_hand_sword",
    "sword_two_hand_sword",
    "dagger",
    "trap",
    "quarterstaff",
    "spear",
    "talisman",
];

fn clean(text: &str) -> String {
    let clean = text
        .trim()
        .trim_start_matches('\u{feff}')
        .replace('\u{200b}', "")
        .replace(['\u{a0}', '\u{202f}'], " ")
        .replace(['–', '−'], "-");
    crate::trade::tooltip_body(&clean)
}

fn number(raw: &str) -> Option<f64> {
    let raw = raw.trim().trim_end_matches('%').trim_start_matches('+');
    if raw.is_empty() || !raw.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return None;
    }
    raw.parse()
        .ok()
        .filter(|x| (0.0..=100_000_000.0).contains(x))
}

fn property(text: &str, label: &str) -> Option<f64> {
    let mut found = None;
    for raw in text.lines().filter_map(|s| s.trim().strip_prefix(label)) {
        let n = raw.trim().strip_suffix("(augmented)").unwrap_or(raw).trim();
        let value = if n.contains([',', ' ']) {
            static GROUPED: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(r"^(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]{1,3}(?: [0-9]{3})+)$").unwrap()
            });
            if !GROUPED.is_match(n) {
                return None;
            }
            number(&n.replace([',', ' '], ""))?
        } else {
            number(n)?
        };
        if found.is_some_and(|old| old != value) {
            return None;
        }
        found = Some(value);
    }
    found
}

fn defences(text: &str) -> Option<[f64; 3]> {
    // An absent stat is zero. A malformed stat must not reroute a hybrid item.
    let stat = |label: &str| {
        if text.lines().any(|s| s.trim().starts_with(label)) {
            property(text, label)
        } else {
            Some(0.)
        }
    };
    let evasion = stat("Evasion Rating:")?;
    let alias = stat("Evasion:")?;
    if evasion > 0. && alias > 0. && evasion != alias {
        return None;
    }
    Some([
        stat("Armour:")?,
        evasion.max(alias),
        stat("Energy Shield:")?,
    ])
}

fn kind(class: &str, base: &str) -> Option<&'static str> {
    Some(match class {
        "Body Armours" | "Body Armour" | "armour.chest" => "body_armour",
        "Gloves" | "armour.gloves" => "gloves",
        "Boots" | "armour.boots" => "boots",
        "Helmets" | "armour.helmet" => "helmet",
        "Shields" | "Targes" | "armour.shield" => "shield",
        "Bucklers" | "armour.buckler" => "buckler",
        "Foci" | "Focuses" | "armour.focus" => "focus",
        "Quivers" | "armour.quiver" => "quiver",
        "Rings" | "accessory.ring" => "ring",
        "Amulets" | "accessory.amulet" => "amulet",
        "Belts" | "accessory.belt" => "belt",
        "Wands" | "weapon.wand" => "wand",
        "Sceptres" | "Scepters" | "weapon.sceptre" => "sceptre",
        "Staves" | "Staffs" | "weapon.staff" => "staff",
        "Bows" | "weapon.bow" => "bow",
        "Crossbows" | "weapon.crossbow" => "crossbow",
        "One Hand Maces" | "weapon.onemace" => "mace_one_hand_mace",
        "Two Hand Maces" | "weapon.twomace" => "mace_two_hand_mace",
        "One Hand Swords" | "weapon.onesword" => "sword_one_hand_sword",
        "Two Hand Swords" | "weapon.twosword" => "sword_two_hand_sword",
        "Daggers" | "weapon.dagger" => "dagger",
        "Traps" | "Trap Tools" | "weapon.trap" => "trap",
        "Quarterstaves" | "Warstaves" | "weapon.warstaff" => "quarterstaff",
        "Spears" | "weapon.spear" => "spear",
        "Talismans" | "weapon.talisman" => "talisman",
        "Jewels" | "jewel" => match base {
            "Ruby" => "ruby",
            "Emerald" => "emerald",
            "Sapphire" => "sapphire",
            "Diamond" => "diamond",
            "Time-Lost Ruby" => "time-lost_ruby",
            "Time-Lost Emerald" => "time-lost_emerald",
            "Time-Lost Sapphire" => "time-lost_sapphire",
            "Time-Lost Diamond" => "time-lost_diamond",
            _ => return None,
        },
        "Tablets" | "Precursor Tablets" | "map.tablet" => match base {
            "Abyss Tablet" => "tablet_abyss",
            "Breach Tablet" => "tablet_breach",
            "Delirium Tablet" => "tablet_delirium",
            "Expedition Tablet" => "tablet_expedition",
            "Irradiated Tablet" => "tablet_irradiated",
            "Overseer Tablet" => "tablet_overseer",
            "Ritual Tablet" => "tablet_ritual",
            "Temple Tablet" => "tablet_temple",
            _ => return None,
        },
        _ => return None,
    })
}

fn category(text: &str) -> Option<&'static str> {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .peekable();
    let first = lines.next()?;
    let class = first.strip_prefix("Item Class: ").map(str::trim);
    let rarity = if class.is_some() {
        lines.next()?
    } else {
        first
    };
    if rarity != "Rarity: Rare" {
        return None;
    }
    if lines.peek()?.starts_with("You cannot use this item.") {
        lines.next();
        lines.next_if_eq(&"--------");
    }
    let title = lines.next()?;
    let base = lines.next()?;
    if [title, base]
        .iter()
        .any(|s| s.starts_with("--------") || s.contains(':'))
        || lines.any(|line| {
            line == "Unidentified"
                || line.starts_with("Unidentified (Tier ")
                || line.starts_with("Item Class:")
                || line.starts_with("Rarity:")
        })
    {
        return None;
    }
    let class = match class {
        Some(v) => v,
        None => crate::trade::parse(text).ok()?.category,
    };
    kind(class, base)
}

fn socket_limit(category: &str) -> Option<usize> {
    Some(match category {
        "body_armour"
        | "staff"
        | "bow"
        | "crossbow"
        | "mace_two_hand_mace"
        | "sword_two_hand_sword"
        | "trap"
        | "quarterstaff"
        | "spear"
        | "talisman" => 2,
        "boots"
        | "gloves"
        | "helmet"
        | "focus"
        | "shield"
        | "wand"
        | "sceptre"
        | "mace_one_hand_mace"
        | "sword_one_hand_sword"
        | "dagger" => 1,
        _ => return None,
    })
}

pub(super) fn segment(text: &str) -> Option<String> {
    if text.len() > 128 * 1024 || text.contains('\0') {
        return None;
    }
    let text = clean(text);
    let group = category(&text)?;
    if !matches!(
        group,
        "body_armour" | "helmet" | "gloves" | "boots" | "shield" | "focus" | "buckler"
    ) {
        if ATTACKS.contains(&group) && !crate::weapon::parse(&text)?.split_known {
            return None;
        }
        return Some(group.to_owned());
    }
    // Match only segments present in the pack. A missing or unsupported
    // defence combination has no safe neighbouring category.
    let stats = defences(&text)?.map(|v| v > 0.);
    if (group == "buckler" && stats != [false, true, false])
        || (group == "focus" && stats != [false, false, true])
    {
        return None;
    }
    let suffix = match stats {
        [true, true, true] if group == "body_armour" => "all_three",
        [true, false, false] => "ar_only",
        [false, true, false] => "ev_only",
        [false, false, true] if group != "shield" => "es_only",
        [true, true, false] => "ar_ev_only",
        [true, false, true] => "ar_es_only",
        [false, true, true] if group != "shield" => "ev_es_only",
        _ => return None,
    };
    Some(format!("{group}_{suffix}"))
}

#[derive(Default)]
struct Adjustments {
    // Armour, Evasion and Energy Shield can have different local modifiers.
    defence: [f64; 3],
    defence_rune: [f64; 3],
    physical_local: f64,
    physical_rune: f64,
    flat_runes: [f64; 5],
    sockets: usize,
    skill: Option<f64>,
    uses: Option<f64>,
}

fn adjustments(text: &str) -> Adjustments {
    static ROLL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\(\d+(?:\.\d+)?-\d+(?:\.\d+)?\)").unwrap());
    let mut a = Adjustments::default();
    let mut rune_group = false;
    for raw in text.lines().map(str::trim) {
        if raw.starts_with("--------") {
            rune_group = false;
            continue;
        }
        if raw.starts_with('{') {
            let low_hdr = raw.to_ascii_lowercase();
            rune_group = low_hdr.contains("rune modifier") || low_hdr.contains("soul core");
            continue;
        }
        if let Some(raw) = raw.strip_prefix("Sockets:") {
            a.sockets = raw
                .split(|c: char| c.is_ascii_whitespace() || c == '-')
                .filter(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic())
                .count();
            continue;
        }
        if let Some(s) = raw
            .strip_prefix("Grants Skill: Level ")
            .or_else(|| raw.strip_prefix("Grants Skills: Level "))
        {
            if a.skill.is_none() {
                a.skill = s.split_whitespace().next().and_then(number);
            }
            continue;
        }
        if let Some(s) = raw
            .strip_prefix("Remaining Uses:")
            .or_else(|| raw.strip_prefix("Uses Remaining:"))
            .or_else(|| raw.strip_prefix("Uses:"))
        {
            a.uses = s.split('/').next().and_then(number);
            continue;
        }
        let low = raw.to_ascii_lowercase();
        let line = ROLL.replace_all(&low, "");
        if let Some(s) = line
            .trim_end_matches(" (implicit)")
            .strip_suffix(" uses remaining")
            .or_else(|| {
                line.trim_end_matches(" (implicit)")
                    .strip_suffix(" use remaining")
            })
        {
            if let Some(uses) = number(s) {
                a.uses = Some(uses);
            }
            continue;
        }
        let rune = rune_group || line.ends_with(" (rune)") || line.ends_with(" (soul core)");
        let mut line: &str = &line;
        loop {
            let stripped = line
                .trim_end_matches(" (rune)")
                .trim_end_matches(" (soul core)")
                .trim_end_matches(" (fractured)")
                .trim_end_matches(" (desecrated)")
                .trim_end_matches(" (implicit)")
                .trim_end_matches(" (enchant)")
                .trim_end_matches(" (crafted)")
                .trim_end_matches(" (mutated)")
                .trim_end_matches(" (corrupted)")
                .trim_end_matches(" (augmented)");
            if stripped.len() == line.len() {
                break;
            }
            line = stripped;
        }
        if let Some((value, stat)) = line.split_once("% increased ") {
            if let Some(n) = number(value) {
                let affected: &[usize] = match stat {
                    "physical damage" => {
                        if rune {
                            a.physical_rune += n
                        } else {
                            a.physical_local += n
                        }
                        continue;
                    }
                    "armour" => &[0],
                    "evasion rating" => &[1],
                    "energy shield" => &[2],
                    "armour and evasion" | "armour and evasion rating" => &[0, 1],
                    "armour and energy shield" => &[0, 2],
                    "evasion and energy shield" => &[1, 2],
                    "armour, evasion and energy shield" => &[0, 1, 2],
                    _ => continue,
                };
                let target = if rune {
                    &mut a.defence_rune
                } else {
                    &mut a.defence
                };
                for &i in affected {
                    target[i] += n;
                }
            }
        }
        if rune && line.starts_with("adds ") {
            let words: Vec<_> = line.split_whitespace().collect();
            if let ["adds", min, "to", max, kind, "damage"] = words.as_slice() {
                if let (Some(low), Some(high), Some(i)) = (
                    number(min),
                    number(max),
                    DAMAGE.iter().position(|s| s == kind),
                ) {
                    a.flat_runes[i] += (low + high) / 2.;
                }
            }
        }
    }
    a
}

// Model-only normalization. Never apply it to the trade site's item properties.
pub(super) fn derived(text: &str, names: &[String], values: &mut [Option<f64>]) {
    if text.len() > 128 * 1024 || text.contains('\0') {
        return;
    }
    let text = clean(text);
    let Some(group) = category(&text) else { return };
    let a = adjustments(&text);
    let quality = 1. + property(&text, "Quality:").unwrap_or_default() / 100.;
    let Some(stats) = defences(&text) else { return };
    let [ar, ev, es]: [f64; 3] = std::array::from_fn(|i| {
        let local = 100. + a.defence[i];
        stats[i] * (local / (local + a.defence_rune[i])) / quality
    });
    let block = property(&text, "Block Chance:")
        .or_else(|| property(&text, "Block chance:"))
        .or_else(|| property(&text, "Chance to Block:"))
        .or_else(|| property(&text, "Block:"));
    let weapon = ATTACKS
        .contains(&group)
        .then(|| crate::weapon::parse(&text))
        .flatten()
        .filter(|w| w.split_known);
    let dps = weapon.as_ref().map(|w| {
        let mut by_type = [w.physical, w.fire, w.cold, w.lightning, w.chaos];
        // Flat physical runes are scaled by quality and total local % increased physical.
        let phys_total = 1. + (a.physical_local + a.physical_rune) / 100.;
        let phys_base = (by_type[0] / quality / phys_total - a.flat_runes[0] * w.aps).max(0.);
        by_type[0] = phys_base * (1. + a.physical_local / 100.);
        for (v, flat) in by_type[1..].iter_mut().zip(&a.flat_runes[1..]) {
            *v = (*v - flat * w.aps).max(0.);
        }
        by_type
    });
    for (name, dest) in names.iter().zip(values) {
        let value = match name.as_str() {
            "ar_norm" => Some(ar),
            "ev_norm" => Some(ev),
            "es_norm" => Some(es),
            "block_norm" => block,
            "extra_sockets" => {
                socket_limit(group).map(|limit| a.sockets.saturating_sub(limit) as f64)
            }
            "skill_value" => a.skill,
            "remaining_uses" => a.uses,
            "crit_chance" => weapon.as_ref().map(|w| w.crit),
            "dps_total" => dps.map(|v| v.iter().sum()),
            v if v.starts_with("dps_") => DAMAGE
                .iter()
                .position(|kind| *kind == &v[4..])
                .and_then(|i| dps.map(|v| v[i])),
            _ => continue,
        };
        if value.is_some() {
            *dest = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(class: &str, base: &str, props: &str) -> String {
        format!("Item Class: {class}\nRarity: Rare\nCorpse Cloak\n{base}\n--------\n{props}")
    }
    fn read(text: &str, names: &[&str]) -> Vec<Option<f64>> {
        let keys: Vec<_> = names.iter().map(|s| s.to_string()).collect();
        let mut values = vec![None; names.len()];
        derived(text, &keys, &mut values);
        values
    }
    #[test]
    fn routes_use_equipment_class_and_defence_properties_only() {
        for (class, props, expected) in [
            (
                "Body Armours",
                "Armour: 1,201 (augmented)\nEvasion Rating: 480\nEnergy Shield: 93",
                "body_armour_all_three",
            ),
            (
                "Helmets",
                "Armour: 201\nEnergy Shield: 86",
                "helmet_ar_es_only",
            ),
            (
                "Gloves",
                "Evasion Rating: 102\nEnergy Shield: 51",
                "gloves_ev_es_only",
            ),
            (
                "Boots",
                "Armour: 135\n+8 to Evasion Rating",
                "boots_ar_only",
            ),
            (
                "Shields",
                "Armour: 355\nEvasion Rating: 220\nBlock Chance: 25%",
                "shield_ar_ev_only",
            ),
            ("Bucklers", "Evasion Rating: 315", "buckler_ev_only"),
            ("Foci", "Energy Shield: 418", "focus_es_only"),
            ("Rings", "+12% to all Elemental Resistances", "ring"),
            ("Staves", "Grants Skill: Level 19 Firebolt", "staff"),
        ] {
            assert_eq!(
                segment(&item(class, "Test Base", props)).as_deref(),
                Some(expected)
            );
        }
        assert_eq!(
            segment(&item("Jewels", "Time-Lost Ruby", "")).as_deref(),
            Some("time-lost_ruby")
        );
        assert_eq!(
            segment(&item("Tablets", "Abyss Tablet", "Remaining Uses: 9/10")).as_deref(),
            Some("tablet_abyss")
        );
        assert_eq!(
            segment("Rarity: Rare\nAsh Circle\nRuby Ring\n--------\n+30% to Fire Resistance")
                .as_deref(),
            Some("ring")
        );
    }
    #[test]
    fn shield_block_spellings_keep_the_same_historical_sample() {
        let mut reference = None;
        for label in ["Block Chance", "Block chance", "Chance to Block", "Block"] {
            let raw = item(
                "Shields",
                "Aged Tower Shield",
                &format!("Armour: 355\n{label}: 25% (augmented)"),
            );
            assert_eq!(
                read(&raw, &["ar_norm", "block_norm"]),
                [Some(355.), Some(25.)]
            );
            let quote = crate::estimate::evaluate(&raw).unwrap();
            let range = (quote.low, quote.median, quote.high, quote.count);
            assert_eq!(range, *reference.get_or_insert(range));
        }
    }

    #[test]
    fn no_guess_for_unsupported_or_mixed_tooltips() {
        for (class, props) in [
            ("Body Armours", "+200 to Armour"),
            ("Body Armours", "Armour: 1,5\nEvasion Rating: 465"),
            ("Helmets", "Armour: 110\nArmour: 210\nEnergy Shield: 92"),
            ("Shields", "Energy Shield: 25"),
            ("Waystones", "Waystone Tier: 15"),
            (
                "Boots",
                "Armour: 110\nEvasion Rating: 11\nEnergy Shield: 56",
            ),
            (
                "Bows",
                "Elemental Damage: 28-45, 23-31\nAttacks per Second: 1.5",
            ),
            ("Foci", "Unidentified\nEnergy Shield: 78"),
            ("Rings", "Rarity: Rare\nA second item"),
            (
                "One Hand Axes",
                "Physical Damage: 12-14\nAttacks per Second: 1.5",
            ),
        ] {
            assert!(
                segment(&item(class, "Test Base", props)).is_none(),
                "{class}"
            );
        }
        assert!(segment("Item Class: Rings\nRarity: Unique\nEmberwake\nRuby Ring").is_none());
    }
    #[test]
    fn note_text_cannot_change_routing_or_normalized_inputs() {
        let base = item(
            "Body Armours",
            "Iron Cuirass",
            "Armour: 1440\nQuality: +20%",
        );
        for note in [
            "Note: ~price 120 exalted",
            "~price 120 exalted",
            "~b/o 120 exalted",
        ] {
            let raw = format!("{base}\n--------\n{note}\nEnergy Shield: 45\nSockets: S S S\nGrants Skill: Level 19 Blink\n50% increased Armour (rune)");
            assert_eq!(segment(&raw).as_deref(), Some("body_armour_ar_only"));
            assert_eq!(
                read(&raw, &["ar_norm", "extra_sockets", "skill_value"]),
                [Some(1200.), Some(0.), None]
            );
        }
        assert!(segment(&format!("{base}\nUnidentified (Tier 3)")).is_none());
    }

    #[test]
    fn hybrid_defence_does_not_apply_armour_scaling_to_energy_shield() {
        let chest = item("Body Armours", "Test Base",
            "Armour: 210\nEnergy Shield: 110\n--------\n100% increased Armour\n10% increased Armour, Evasion and Energy Shield (rune)");
        let values = read(&chest, &["ar_norm", "es_norm"]);
        assert!((values[0].unwrap() - 200.).abs() < 1e-8);
        assert!((values[1].unwrap() - 100.).abs() < 1e-8);
    }

    #[test]
    fn defence_removes_quality_and_only_the_rune_share() {
        let chest=item("Body Armours","Paragon Cuirass",
            "Quality: +20% (augmented)\nArmour: 1,260 (augmented)\nEnergy Shield: 252\nSockets: S S S\n--------\n100(90-110)% increased Armour and Energy Shield\n10% increased Armour, Evasion and Energy Shield (rune)\nGrants Skill: Level 17 Blink");
        let values = read(
            &chest,
            &["ar_norm", "es_norm", "extra_sockets", "skill_value"],
        );
        for (actual, want) in values.iter().zip([1000., 200., 1., 17.]) {
            assert!((actual.unwrap() - want).abs() < 1e-8);
        }
        let shield = item(
            "Shields",
            "Tower Shield",
            "Armour: 150\nBlock Chance: 27% (augmented)\nSockets: S",
        );
        assert_eq!(
            read(&shield, &["block_norm", "extra_sockets"]),
            [Some(27.), Some(0.)]
        );
    }
    #[test]
    fn tablet_uses_accept_property_and_implicit_forms() {
        for raw in [
            "8 Uses Remaining",
            "8(6-10) Uses Remaining (implicit)",
            "Remaining Uses: 8/10",
        ] {
            let tablet = item("Tablets", "Breach Tablet", raw);
            assert_eq!(read(&tablet, &["remaining_uses"]), [Some(8.)]);
        }
    }
    #[test]
    fn model_dps_strips_quality_and_exact_runes_only() {
        let bow=item("Bows","Rider Bow",
            "Quality: +20% (augmented)\nPhysical Damage: 100-200 (augmented)\nElemental Damage: 12-28 (fire), 2-8 (cold)\nCritical Hit Chance: 5.5%\nAttacks per Second: 2.00\n--------\nSockets: S S S\n--------\n25% increased Physical Damage (rune)\nAdds 2 to 6 Fire Damage (rune)\nAdds 1 to 3 Cold Damage against Chilled Enemies (rune)\nAdds 5 to 10 Physical Damage");
        assert_eq!(segment(&bow).as_deref(), Some("bow"));
        let values = read(
            &bow,
            &[
                "dps_physical",
                "dps_fire",
                "dps_cold",
                "dps_lightning",
                "dps_chaos",
                "dps_total",
                "crit_chance",
                "extra_sockets",
            ],
        );
        assert_eq!(values, [200., 32., 10., 0., 0., 242., 5.5, 1.].map(Some));
    }
}

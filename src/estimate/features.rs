//! Visible English modifier lines for the local price estimate. Match the
//! model's full wording. Derived quantities, conditional effects and missing
//! rolls are never inferred from other lines.
use crate::trade::display_text;
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

// An advanced roll is e.g. 29(26-30), -8(-4--8), or 1.5(1.2-1.7).
// Capture the displayed value only. The sign belongs to the feature name,
// e.g. "# prefix modifier allowed" and "-# prefix modifier allowed".
static VALUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"([0-9]+(?:\.[0-9]+)?)(?:\s*\([+-]?[0-9]+(?:\.[0-9]+)?(?:\s*-\s*[+-]?[0-9]+(?:\.[0-9]+)?)?\))?",
    )
    .unwrap()
});

fn normalize(text: &str) -> String {
    display_text(text)
        .replace(['−', '–'], "-")
        .replace('’', "'")
        .to_ascii_lowercase()
}

fn line_body(mut text: &str) -> &str {
    loop {
        if let Some(body) = text.strip_suffix(" — unscalable value") {
            text = body;
            continue;
        }
        let Some((body, tag)) = text.rsplit_once(" (") else {
            break;
        };
        match tag {
            "implicit)" | "explicit)" | "rune)" | "soul core)" | "enchant)" | "crafted)"
            | "fractured)" | "mutated)" | "desecrated)" | "sanctum)" | "veiled)" | "corrupted)"
            | "augmented)" => text = body,
            _ => break,
        }
    }
    text
}

fn modifier(text: &str) -> Option<(String, f64)> {
    if text.is_empty() || text.contains(['#', '{', '}', '_']) || text.starts_with('(') {
        return None;
    }
    // Leading '+' isn't part of the model key. Preserve embedded signs
    // such as "Minions have +#% to Chaos Resistance".
    let text = text.strip_prefix('+').unwrap_or(text);
    let text = if let Some(rest) = text
        .strip_prefix("grants skill: ")
        .or_else(|| text.strip_prefix("grants skills: "))
    {
        if rest.starts_with("level ") {
            rest
        } else {
            text
        }
    } else {
        text
    };
    let mut pattern = String::with_capacity(text.len());
    let mut start = 0;
    let mut sum = 0.;
    let mut count = 0;
    for roll in VALUE.captures_iter(text) {
        let whole = roll.get(0)?;
        let number = roll[1].parse::<f64>().ok()?;
        if !number.is_finite() || number > 100_000_000. {
            return None;
        }
        pattern.push_str(&text[start..whole.start()]);
        pattern.push('#');
        start = whole.end();
        count += 1;
        sum += number;
    }
    pattern.push_str(&text[start..]);
    if pattern == "has # charm slot" {
        pattern.push('s');
    }
    // A line contributes its average roll (including both endpoints of
    // added damage), or one occurrence of a non-numeric property.
    let value = if count == 0 {
        1.
    } else {
        sum / f64::from(count)
    };
    Some((pattern, value))
}

pub(super) fn modifiers(text: &str, names: &[String]) -> Vec<Option<f64>> {
    let mut result = vec![None; names.len()];
    if text.len() > 128 * 1024
        || text.lines().take(513).count() > 512
        || text.lines().any(|s| s.len() > 2048)
    {
        return result;
    }
    let mut keys: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, name) in names.iter().enumerate() {
        if !name.is_empty() && !name.contains('_') {
            let key = normalize(name);
            keys.entry(key.trim_start_matches('+').to_owned())
                .or_default()
                .push(i);
        }
    }
    let mut record = |line: &str| {
        let Some((pattern, value)) = modifier(line) else {
            return false;
        };
        let Some(matches) = keys.get(&pattern) else {
            return false;
        };
        for &i in matches {
            *result[i].get_or_insert(0.) += value;
        }
        true
    };

    let clean = crate::trade::tooltip_body(&text.replace(['\u{feff}', '\u{200b}'], ""));
    let mut lines = clean
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .peekable();
    if lines
        .peek()
        .is_some_and(|s| s.starts_with("Item Class:") || s.starts_with("Rarity:"))
    {
        lines.next_if(|s| s.starts_with("Item Class:"));
        lines.next_if(|s| s.starts_with("Rarity:"));
        if lines
            .next_if(|s| s.starts_with("You cannot use this item"))
            .is_some()
        {
            lines.next_if_eq(&"--------");
        }
        // A generated name or a base can also be a non-numeric modifier.
        while lines.next_if(|s| *s != "--------").is_some() {}
    }
    let mut requirements = false;
    while let Some(raw) = lines.next() {
        if raw == "--------" {
            requirements = false;
            continue;
        }
        if raw.starts_with('{') || raw.starts_with('(') {
            continue;
        }
        let line = normalize(raw);
        if line.starts_with("note:") || line.starts_with('~') {
            break;
        }
        if line.starts_with("requirements:") || line.starts_with("requires:") {
            requirements = true;
        }
        if requirements {
            continue;
        }
        let body = line_body(&line);
        if record(body) {
            continue;
        }
        // A few item texts wrap across two physical lines. Join only a
        // complete match within the same modifier section.
        if let Some(next) = lines
            .peek()
            .filter(|s| **s != "--------" && !s.starts_with('{'))
        {
            let tail = normalize(next);
            if record(&format!("{body} {}", line_body(&tail))) {
                lines.next();
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read<const N: usize>(text: &str, names: [&str; N]) -> Vec<Option<f64>> {
        modifiers(text, &names.map(str::to_owned))
    }

    #[test]
    fn full_tooltip_sums_sources_and_excludes_property_rows_and_private_notes() {
        let item = "\u{feff}Item Class: Rings\r\nRarity: Rare\nYou cannot use this item. Its stats will be ignored\n--------\nCannot Be Frozen\nRuby Ring\n--------\nRequirements:\nLevel: 72\n+13 to Dexterity\n--------\nItem Level: 83\n--------\n{ Implicit Modifier }\n+12(10-15)% to [Resistances|Fire Resistance]\n--------\n+8% to Fire Resistance (rune)\n--------\n{ Suffix Modifier \"of Fire\" (Tier: 4) }\n+27(25-30)% to Fire Resistance (fractured)\n+16 to Dexterity (implicit)\n--------\nNote: ~price 44 divine\n+200 to Dexterity";
        assert_eq!(
            read(
                item,
                [
                    "#% to fire resistance",
                    "# to dexterity",
                    "cannot be frozen",
                    "ar_norm",
                    "dps_total",
                    "phys_dps",
                    "skill_value",
                ]
            ),
            [Some(47.), Some(16.), None, None, None, None, None]
        );
    }

    #[test]
    fn average_each_line_before_adding_repeated_rolls() {
        let lines = "Adds 5(4-6) to 18(15-20) Cold Damage to Attacks (rune)\nAdds 3 to 7 Cold Damage to Attacks\n+1.7(1.4-1.9) Life Regeneration per second\n4% increased Spell Damage per 100 maximum Mana\n# to maximum Mana";
        assert_eq!(
            read(
                lines,
                [
                    "adds # to # cold damage to attacks",
                    "# life regeneration per second",
                    "#% increased spell damage per # maximum mana",
                    "# to maximum mana",
                ]
            ),
            [Some(16.5), Some(1.7), Some(52.), None]
        );
    }

    #[test]
    fn signed_keys_boolean_and_skill_level_are_distinct() {
        let lines = "−8(−4–−8)% maximum Player Resistances\n+1 Prefix Modifier allowed\n-1 Suffix Modifier allowed\nMinions have +13(+11-+14)% to Chaos Resistance\nCannot be Frozen (desecrated)\nGrants Skill: Level 18 [ChaosBolt|Chaos Bolt] (implicit)\nHas 1 Charm Slot (implicit)";
        assert_eq!(
            read(
                lines,
                [
                    "-#% maximum player resistances",
                    "#% maximum player resistances",
                    "# prefix modifier allowed",
                    "-# suffix modifier allowed",
                    "minions have +#% to chaos resistance",
                    "#% to chaos resistance",
                    "cannot be frozen",
                    "level # chaos bolt",
                    "skill_value",
                    "has # charm slots",
                ]
            ),
            [
                Some(8.),
                None,
                Some(1.),
                Some(1.),
                Some(13.),
                None,
                Some(1.),
                Some(18.),
                None,
                Some(1.)
            ]
        );
    }

    #[test]
    fn wrapped_conditions_never_price_as_unconditional_bonuses() {
        let keys = [
            "#% to fire resistance",
            "#% to fire resistance while on low life",
        ];
        assert_eq!(
            read("+25% to Fire Resistance\nwhile on Low Life", keys),
            [None, Some(25.)]
        );
        assert_eq!(
            read("While on Low Life,\n+25% to Fire Resistance", keys),
            [None, None]
        );
        assert_eq!(
            read("+25% to Fire Resistance\n--------\nwhile on Low Life", keys),
            [Some(25.), None]
        );
    }

    #[test]
    fn folded_lines_match_exactly_and_never_cross_a_section_or_affix_heading() {
        let name = "critical hits with this weapon inflict corrupted blood on\nhit equal to #% of damage dealt";
        let first = "Critical Hits with this Weapon inflict Corrupted Blood on";
        let second = "Hit equal to 12(10-20)% of Damage dealt (implicit)";
        assert_eq!(read(&format!("{first}\n{second}"), [name]), [Some(12.)]);
        for separator in ["--------", "{ Prefix Modifier (Tier: 2) }"] {
            assert_eq!(
                read(&format!("{first}\n{separator}\n{second}"), [name]),
                [None]
            );
        }
    }

    #[test]
    fn unknown_partial_and_oversized_input_cannot_supply_values() {
        let name = "#% to fire resistance";
        for input in [
            "+30% to Fire Resistance while on Low Life",
            "Bonded: +12% to Fire Resistance",
            "+(15-20)% to Fire Resistance",
            "Rarity: Rare\n+13% to Fire Resistance",
            "Note: +10% to Fire Resistance",
            "-14% to Fire Resistance",
        ] {
            assert_eq!(read(input, [name]), [None], "{input}");
        }
        assert_eq!(
            read(&"+8% to Fire Resistance\n".repeat(513), [name]),
            [None]
        );
    }
}

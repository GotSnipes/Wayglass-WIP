//! Snapshot headroom, one slot at a time. An attribute also has a combat
//! benefit. Never infer that the entire item can be removed.
use super::passives::{Gear, Review};
use std::collections::HashMap;
const KEYS: [(&str, &str, &str); 3] = [
    ("Str", "ReqStr", "Strength"),
    ("Dex", "ReqDex", "Dexterity"),
    ("Int", "ReqInt", "Intelligence"),
];

fn roll(text: &str, name: &str) -> i32 {
    let Some((value, attr)) = text.strip_prefix('+').and_then(|s| s.split_once(" to ")) else {
        return 0;
    };
    if attr != name
        && attr != "all Attributes"
        && !(attr.split(" and ").all(|s| KEYS.iter().any(|k| s == k.2))
            && attr.split(" and ").any(|a| a == name))
    {
        return 0;
    }
    value
        .parse::<i32>()
        .ok()
        .filter(|n| (1..=1000).contains(n))
        .unwrap_or(0)
}
fn slack(stats: &HashMap<&str, i32>, key: &str, req: &str) -> Option<(i32, i32)> {
    let (&total, &floor) = (stats.get(key)?, stats.get(req)?);
    (total > floor && floor > 0 && total <= 100_000).then_some((total, floor))
}
pub fn review(stats: &HashMap<&str, i32>, gear: &mut [Gear]) {
    for (key, req, name) in KEYS {
        let Some((total, floor)) = slack(stats, key, req) else {
            continue;
        };
        let room = total - floor;
        for g in gear.iter_mut() {
            if g.slot.starts_with("Flask")
                || g.slot.starts_with("Charm")
                || g.lines.len() >= 24
                || g.lines.iter().any(|s| s == "Unidentified")
            {
                continue;
            }
            // PoB can put a condition on the preceding or following line.
            // Do not recommend removing an attribute which may not have
            // contributed to this exported total in the first place.
            let mut amount = 0;
            let mut split = false;
            for (i, line) in g.lines.iter().enumerate() {
                let n = roll(line, name);
                if n == 0 {
                    continue;
                }
                let conditional = |s: &String| crate::swap::conditional(&s.to_ascii_lowercase());
                if i > 0 && conditional(&g.lines[i - 1])
                    || g.lines.get(i + 1).is_some_and(conditional)
                {
                    split = true;
                    break;
                }
                amount += n;
            }
            if split || amount == 0 || amount > total {
                continue;
            }
            let note = if amount <= room {
                format!("{key} {total} / {floor} required  ·  +{amount} within surplus")
            } else {
                format!("{key} {total} / {floor} required  ·  {room} spare of +{amount}")
            };
            g.notes.insert(0, note);
        }
    }
}
pub fn travel(spec: roxmltree::Node<'_, '_>, stats: &HashMap<&str, i32>, r: &mut Review) {
    let groups: Vec<_> = spec
        .children()
        .filter(|v| v.has_tag_name("AttributeOverride"))
        .chain(
            spec.children()
                .filter(|g| g.has_tag_name("Overrides"))
                .flat_map(|g| g.children())
                .filter(|v| v.has_tag_name("AttributeOverride")),
        )
        .collect();
    if groups.is_empty() {
        return;
    }
    // A travel node may occur in multiple sections of a legacy export.
    // Keep unambiguous assignments only, independent of row order.
    let active: std::collections::BTreeSet<_> = r.active_nodes.iter().map(|v| v.0).collect();
    let mut choices = std::collections::BTreeMap::<u32, Option<&str>>::new();
    for group in groups {
        for source in ["strNodes", "dexNodes", "intNodes"] {
            let Some(ids) = group.attribute(source) else {
                continue;
            };
            for id in ids.split(',').filter_map(|s| s.trim().parse::<u32>().ok()) {
                if !active.contains(&id) {
                    continue;
                }
                choices
                    .entry(id)
                    .and_modify(|old| {
                        if *old != Some(source) {
                            *old = None;
                        }
                    })
                    .or_insert(Some(source));
            }
        }
    }
    for (key, req, _) in KEYS {
        let Some((total, floor)) = slack(stats, key, req) else {
            continue;
        };
        // PoE 2 travel choices normally grant +5. This is a prompt for a
        // possible change of attribute, never a recommendation to break a path.
        if total - floor < 5 {
            continue;
        }
        let source = match key {
            "Str" => "strNodes",
            "Dex" => "dexNodes",
            _ => "intNodes",
        };
        let reason = format!(
            "{key} {total} / {floor} required  ·  {} spare  ·  travel choice",
            total - floor
        );
        let mut count = 0;
        for (&id, &choice) in &choices {
            if choice != Some(source) || r.flagged_nodes.iter().any(|v| v.0 == id) {
                continue;
            }
            r.flagged_nodes.push((id, reason.clone()));
            count += 1;
        }
        if count > 0 {
            r.findings.push(format!("{key}  ·  {total} / {floor} required   ·   {count} travel {}\nShared surplus. Keep paths and check scaling.",if count==1{"choice"}else{"choices"}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn gear(line: &str) -> Gear {
        Gear {
            slot: "Ring 1".into(),
            lines: vec![line.into()],
            ..Default::default()
        }
    }
    #[test]
    fn ten_spare_is_shared_across_slots() {
        let mut g = [
            gear("+20 to Dexterity"),
            gear("+8 to Dexterity"),
            gear("+15 to all Attributes"),
        ];
        review(&HashMap::from([("Dex", 120), ("ReqDex", 110)]), &mut g);
        assert!(g[0].notes[0].contains("10 spare of +20"));
        assert!(g[1].notes[0].contains("+8 within surplus"));
        assert!(g[2].notes[0].contains("10 spare of +15"));
    }
    #[test]
    fn conditional_scaled_unknown_or_absent_is_not_a_suggestion() {
        for t in [
            "+50 to Dexterity while in Demon Form",
            "(20–36) to Dexterity",
            "8% increased Dexterity",
            "+10 to Strength",
        ] {
            let mut g = [gear(t)];
            review(&HashMap::from([("Dex", 120), ("ReqDex", 110)]), &mut g);
            assert!(g[0].notes.is_empty());
        }
        for m in [
            HashMap::from([("Dex", 120)]),
            HashMap::from([("Dex", 100), ("ReqDex", 110)]),
        ] {
            let mut g = [gear("+8 to Dexterity")];
            review(&m, &mut g);
            assert!(g[0].notes.is_empty());
        }
    }
    #[test]
    fn split_or_clipped_attribute_lines_cannot_suggest_a_surplus() {
        let mut g = [
            gear("+10 to Dexterity"),
            gear("+10 to Dexterity"),
            gear("+10 to Dexterity"),
            gear("+10 to Dexterity"),
        ];
        g[0].lines.insert(0, "While on Low Life,".into());
        g[1].lines.push("if stationary".into());
        g[2].lines.resize(24, "+10 to Armour".into());
        g[3].lines.push("Unidentified".into());
        review(&HashMap::from([("Dex", 120), ("ReqDex", 110)]), &mut g);
        assert!(g.iter().all(|item| item.notes.is_empty()));
    }
    #[test]
    fn travel_does_not_guess_conflicting_or_duplicate_assignments() {
        let doc = roxmltree::Document::parse(
            r#"<Spec><AttributeOverride strNodes="2"/>
            <Overrides><AttributeOverride dexNodes="2,3,3"/></Overrides></Spec>"#,
        )
        .unwrap();
        let mut r = Review {
            active_nodes: vec![(2, "Attribute".into()), (3, "Attribute".into())],
            ..Review::default()
        };
        travel(
            doc.root_element(),
            &HashMap::from([("Dex", 120), ("ReqDex", 110), ("Str", 120), ("ReqStr", 110)]),
            &mut r,
        );
        assert_eq!(r.flagged_nodes.len(), 1);
        assert_eq!(r.flagged_nodes[0].0, 3);
        assert!(r.flagged_nodes[0].1.starts_with("Dex "));
    }
    #[test]
    fn travel_requires_an_active_allocation() {
        let doc = roxmltree::Document::parse(
            r#"<Spec><AttributeOverride dexNodes="1,2" strNodes="3"/></Spec>"#,
        )
        .unwrap();
        let mut r = Review {
            active_nodes: vec![(2, "Attribute".into()), (3, "Attribute".into())],
            ..Default::default()
        };
        travel(
            doc.root_element(),
            &HashMap::from([("Dex", 120), ("ReqDex", 110), ("Str", 107), ("ReqStr", 106)]),
            &mut r,
        );
        assert_eq!(r.flagged_nodes.len(), 1);
        assert_eq!(r.flagged_nodes[0].0, 2);
    }
}

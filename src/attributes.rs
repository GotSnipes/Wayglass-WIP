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
            if g.slot.starts_with("Flask") || g.slot.starts_with("Charm") {
                continue;
            }
            let amount = g.lines.iter().map(|s| roll(s, name)).sum::<i32>();
            if amount == 0 || amount > total {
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
    let Some(overrides) = spec
        .descendants()
        .find(|v| v.has_tag_name("AttributeOverride"))
    else {
        return;
    };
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
        let Some(ids) = overrides.attribute(source) else {
            continue;
        };
        let reason = format!(
            "{key} {total} / {floor} required  ·  {} spare  ·  travel choice",
            total - floor
        );
        let mut count = 0;
        for id in ids.split(',').filter_map(|s| s.trim().parse::<u32>().ok()) {
            if !r.active_nodes.iter().any(|v| v.0 == id)
                || r.flagged_nodes.iter().any(|v| v.0 == id)
            {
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

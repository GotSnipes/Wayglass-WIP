//! Offline Ctrl+F dispatch and View matches. A test App has no live HWND,
//! reads no profile, skips the hourly lookup and never launches a browser.
use super::{trade, Act, App, Canvas, Event, Field, Page};
use serde_json::{json, Value};

const RARE: &str = "Item Class: Amulets\nRarity: Rare\nSampleOnly Crest\nJade Amulet\n--------\nItem Level: 82\n--------\n+32 to Spirit\n+46 to maximum Life\n+24% to Lightning Resistance\n--------\nNote: SampleOnly private note";
const LEAGUE: &str = "Conquerors%20of%20Wraeclast";

fn check(text: &str) -> App {
    let mut app = App::new(true);
    app.profile.link = "https://poe.ninja/poe2/profile/SampleOnly".into();
    // show() returns early without an HWND. Set the page for the slider.
    app.change(Page::Check);
    app.event(Event::Price(text.into(), false));
    assert!(app.item.is_some(), "{}", app.status);
    app
}

fn edit(app: &mut App, field: Field, text: &str) {
    app.act(Act::Edit(field));
    let editor = app.editor.as_mut().unwrap();
    editor.initial = false;
    editor.text = text.into();
    assert!(app.commit(), "{}", app.note);
}

// Exercise the actual validation/commit action, then inspect the arguments
// to the browser using the production URL builder. Decode independently.
fn matches(app: &mut App, league: &str) -> Value {
    app.act(Act::Official);
    assert!(app.note.is_empty(), "{}", app.note);
    let query = app.search_query().unwrap();
    let url = trade::url(&query, &app.profile.league);
    let prefix = format!("https://www.pathofexile.com/trade2/search/poe2/{league}?q=");
    let mut encoded = url.strip_prefix(&prefix).unwrap();
    assert!(url.is_ascii() && url.len() < 15000);
    let mut bytes = Vec::new();
    while let Some(&b) = encoded.as_bytes().first() {
        if b == b'%' {
            bytes.push(u8::from_str_radix(&encoded[1..3], 16).unwrap());
            encoded = &encoded[3..];
        } else {
            assert!(b.is_ascii_alphanumeric() || b"-._~".contains(&b));
            bytes.push(b);
            encoded = &encoded[1..];
        }
    }
    let decoded: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(decoded, query);
    let body = decoded.to_string();
    for private in ["SampleOnly", "Note:", "poe.ninja", "Item Class:"] {
        assert!(!body.contains(private));
    }
    assert_eq!(decoded["sort"], json!({"price":"asc"}));
    decoded["query"].clone()
}

fn stat<'a>(query: &'a Value, id: &str) -> Option<&'a Value> {
    query["stats"][0]["filters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .map(|v| &v["value"])
}

#[test]
fn official_league_status_currency_and_group_controls_round_trip() {
    let mut app = check(RARE);
    let mut canvas = Canvas::new(488, 658, 1.).unwrap();
    app.render(&mut canvas);
    for action in [
        Act::Official,
        Act::Exact,
        Act::Listing,
        Act::Currency,
        Act::Group,
        Act::Scale,
    ] {
        assert!(app.actions.iter().any(|(_, a)| *a == action), "{action:?}");
    }
    for (league, segment) in [
        ("Conquerors of Wraeclast", LEAGUE),
        ("Trial + É & A", "Trial%20%2B%20%C3%89%20%26%20A"),
    ] {
        edit(&mut app, Field::League, league);
        for listing in ["securable", "available", "online", "any"] {
            for currency in ["", "exalted", "chaos", "divine"] {
                for grouped in [true, false] {
                    let query = matches(&mut app, segment);
                    assert_eq!(query["status"]["option"], listing);
                    let trade = &query["filters"]["trade_filters"]["filters"];
                    if currency.is_empty() {
                        assert!(trade.get("price").is_none());
                    } else {
                        assert_eq!(trade["price"], json!({"option":currency}));
                    }
                    if grouped {
                        assert_eq!(trade["collapse"], json!({"option":"true"}));
                    } else {
                        assert!(trade.get("collapse").is_none());
                    }
                    app.act(Act::Group);
                }
                app.act(Act::Currency);
            }
            app.act(Act::Listing);
        }
    }
}

#[test]
fn official_rare_base_affix_selection_and_manual_bounds_follow_the_panel() {
    let mut app = check(RARE);
    let query = matches(&mut app, LEAGUE);
    let type_filters = &query["filters"]["type_filters"]["filters"];
    assert_eq!(type_filters["category"]["option"], "accessory.amulet");
    assert_eq!(type_filters["rarity"]["option"], "nonunique");
    assert!(query.get("name").is_none() && query.get("type").is_none());
    assert_eq!(query["stats"][0]["filters"].as_array().unwrap().len(), 3);
    let resistance = "pseudo.pseudo_total_elemental_resistance";
    let lightning = "explicit.stat_1671376347";
    let spirit = "explicit.stat_3981240776";
    assert_eq!(stat(&query, resistance), Some(&json!({"min":21})));
    assert_eq!(
        stat(&query, "pseudo.pseudo_total_life"),
        Some(&json!({"min":41}))
    );
    assert!(stat(&query, lightning).is_none());

    let rows = &app.item.as_ref().unwrap().rows;
    let total = rows
        .iter()
        .position(|r| r.label == "Total elemental resistance")
        .unwrap();
    let direct = rows
        .iter()
        .position(|r| r.label.contains("Lightning Resistance"))
        .unwrap();
    app.act(Act::Exact);
    app.act(Act::Check(total));
    edit(&mut app, Field::Roll(direct, false), "23");
    edit(&mut app, Field::Roll(direct, true), "29");
    for (strict, minimum, life) in [(50, 14, 20), (75, 21, 30), (100, 28, 41), (125, 35, 51)] {
        app.strict = strict;
        let query = matches(&mut app, LEAGUE);
        assert_eq!(query["type"], "Jade Amulet");
        assert!(query["filters"]["type_filters"]["filters"]
            .get("category")
            .is_none());
        assert_eq!(stat(&query, spirit), Some(&json!({"min":minimum})));
        assert_eq!(
            stat(&query, "pseudo.pseudo_total_life"),
            Some(&json!({"min":life}))
        );
        assert_eq!(stat(&query, lightning), Some(&json!({"min":23,"max":29})));
        assert!(stat(&query, resistance).is_none());
    }
    app.act(Act::Reset);
    assert_eq!(app.strict, 100);
    assert_eq!(
        stat(&matches(&mut app, LEAGUE), lightning),
        Some(&json!({"min":23,"max":29}))
    );
    app.act(Act::ResetFilters);
    assert_eq!(matches(&mut app, LEAGUE), query);
}

#[test]
fn note_continuations_never_change_identity_or_clear_a_manual_filter() {
    let mut app = check(&format!(
        "{RARE}\nCorrupted\n+70 to Strength\n+20 to Spirit\n+30% to Chaos Resistance"
    ));
    let spirit = app
        .item
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .position(|r| r.label.contains("Spirit"))
        .unwrap();
    edit(&mut app, Field::Roll(spirit, false), "31");
    app.strict = 50;
    let query = matches(&mut app, LEAGUE);
    assert_eq!(
        query["filters"]["misc_filters"]["filters"]["corrupted"]["option"],
        "false"
    );
    assert_eq!(
        stat(&query, "explicit.stat_3981240776"),
        Some(&json!({"min":31}))
    );
    assert_eq!(
        stat(&query, "pseudo.pseudo_total_life"),
        Some(&json!({"min":20}))
    );
    assert_eq!(query["stats"][0]["filters"].as_array().unwrap().len(), 3);
}

#[test]
fn official_unique_only_sends_a_known_identity_and_exact_base() {
    for (heading, suffix, identified) in [
        ("Astramentis\nStellar Amulet", "+96 to all Attributes", true),
        ("Stellar Amulet", "Unidentified", false),
    ] {
        let mut app = check(&format!(
            "Item Class: Amulets\nRarity: Unique\n{heading}\n--------\nItem Level: 82\n--------\n{suffix}"
        ));
        app.act(Act::Exact);
        let query = matches(&mut app, LEAGUE);
        assert_eq!(query["type"], "Stellar Amulet");
        if identified {
            assert_eq!(query["name"], "Astramentis");
        } else {
            assert!(query.get("name").is_none());
            assert_eq!(
                query["filters"]["type_filters"]["filters"]["rarity"]["option"],
                "unique"
            );
            assert_eq!(
                query["filters"]["misc_filters"]["filters"]["identified"]["option"],
                "false"
            );
        }
    }
}

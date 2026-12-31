use super::*;
fn app(i: usize) -> App {
    let mut a = App::new(true);
    a.page = Page::Stash;
    a.visible = true;
    a.locked = true;
    a.stash.populate(i, &a.profile);
    a
}
const SAMPLE:&str="Item Class: Stackable Currency\nRarity: Currency\nExalted Orb\n--------\nStack Size: 13/20\n--------\nNote: hidden";
#[test]
fn mapping_in_bounds_and_unambiguous() {
    let mut n = 0;
    for t in TABS {
        let slots = template(t);
        assert!(!slots.is_empty());
        let mut names = std::collections::HashSet::new();
        for (i, s) in slots.iter().enumerate() {
            assert!(exchange::stash_id(&s.name).is_some(), "{t} {}", s.name);
            assert!(names.insert(&s.name), "{t} {}", s.name);
            assert!((38..=812).contains(&s.x) && (38..=812).contains(&s.y));
            assert!(
                slots
                    .iter()
                    .take(i)
                    .all(|p| (p.x - s.x).abs().max((p.y - s.y).abs()) >= 65),
                "{t} {:?}",
                s
            );
            n += 1;
        }
    }
    assert_eq!(n, 482);
    assert_eq!(template("Essences").len(), 84);
    let souls = template("Soul Cores");
    assert_eq!(souls.len(), 48);
    assert_eq!(souls[15].name, "Soul Core of Vizoma");
    assert_eq!((souls[15].x, souls[15].y), (741, 241));
    assert_eq!(TABS.len(), 12);
    assert_eq!(
        template("Abyss")
            .iter()
            .find(|s| s.x == 294 && s.y > 700)
            .unwrap()
            .name,
        "Omen of the Liege"
    );
    assert!(template("Expedition")
        .iter()
        .any(|s| s.name == "Verisium" && s.x == 291));
}
#[test]
fn teach_replaces_by_position_and_does_not_store_balance_or_notes() {
    let mut a = app(10);
    let area = Some((1920, 1080, (35, 168, 850)));
    a.stash.grid = area;
    a.profile.stash_layout(TABS[10]).area = area;
    assert!(a.stash_add(SAMPLE, Some((0, 0, 1920, 1080))).is_err());
    a.stash_add(SAMPLE, Some((110, 230, 1920, 1080))).unwrap();
    assert_eq!(a.stash.slots.len(), 84);
    assert_eq!(a.stash.slots[0].count, Some(13));
    a.stash_add(
        &SAMPLE.replace("Exalted", "Chaos"),
        Some((111, 231, 1920, 1080)),
    )
    .unwrap();
    let data = serde_json::to_string(&a.profile.stash_layouts).unwrap();
    assert!(
        !data.contains("13/20")
            && !data.contains("hidden")
            && !data.contains("Exalted")
            && !data.contains("count")
    );
    a.stash.populate(10, &a.profile);
    assert_eq!(a.stash.slots.len(), 84);
    assert_eq!(a.stash.slots[0].name, "Chaos Orb");
    assert!(a.stash.slots[0].count.is_none());
    a.stash_command(Cmd::Reset);
    assert_eq!(a.stash.slots[0].name, "Chaos Orb");
    a.stash_command(Cmd::Reset);
    assert_eq!(a.stash.slots, template("Essences"));
}
#[test]
fn old_core_edits_cannot_change_the_new_layout() {
    let mut a = app(5);
    a.profile.stash_layouts.push(Layout {
        tab: "Soul Cores".to_string(),
        edits: vec![(111, 296, "Chaos Orb".to_string())],
        ..Default::default()
    });
    a.stash.populate(5, &a.profile);
    assert_eq!(a.stash.slots, template("Soul Cores"));
    let layout = a.profile.stash_layout("Soul Cores");
    assert!(layout.edits.is_empty());
    layout.edits.push((111, 151, "Chaos Orb".to_string()));
    a.stash.populate(5, &a.profile);
    assert_eq!(a.stash.slots[0].name, "Chaos Orb");
}
#[test]
fn new_scan_discards_late_results_and_edits_never_change_other_rows() {
    let mut a = app(0);
    a.stash_correct(1, "90");
    assert!(!a.stash_correct(1, "1.5"));
    assert_eq!(a.stash.slots[1].count, Some(90));
    a.stash_correct(0, "42");
    a.stash_correct(1, "0");
    assert_eq!(a.stash.ordered(), vec![0]);
    let (tx, rx) = mpsc::channel();
    a.stash.pricing = Some(rx);
    a.stash_command(Cmd::Scan);
    assert!(tx.send(Err("stale".into())).is_err());
    assert_eq!(a.stash.ordered(), vec![0]);
    assert!(a.stash.stale);
    a.stash_command(Cmd::Choose(2));
    assert_eq!(a.stash.title(), "Expedition");
    assert!(a.stash.slots.iter().all(|s| s.count.is_none()));
}
#[test]
fn unknowns_are_reviewable_without_inflating_values() {
    let mut a = app(0);
    a.stash.slots[5].suspect = true;
    assert_eq!(a.stash.ordered(), vec![5]);
    assert_eq!(a.stash.count_field(5), "");
    assert!(a.stash_correct(5, "0"));
    assert!(a.stash.ordered().is_empty());
    a.stash_command(Cmd::Setup);
    a.stash_command(Cmd::Assign);
    assert!(!a.stash.learn);
    a.previous();
    assert!(!a.stash.setup);
    a.act(Act::Page(Page::Value));
    assert!(a.exchange_open());
}
#[test]
fn request_scope_expiry_and_navigation() {
    let mut a = app(0);
    a.stash.report = Some(sample(a.stash.slots.len()));
    a.stash.stamp = hour() - 1;
    a.stash_tick();
    assert!(a.stash.report.is_none());
    a.stash.learn = true;
    a.change(Page::Value);
    assert!(!a.stash.learn);
    a.previous();
    assert_eq!(a.page, Page::Stash);
    a.profile.league = "Other".into();
    a.stash_tick();
    assert!(a.stash.tab.is_none());
}
fn sample_picker() -> area::Picker {
    let mut bytes = vec![0; 850 * 850 * 4];
    for y in 60..790 {
        for x in 60..790 {
            let at = 4 * (850 * y + x);
            let rgb = if (x - 60) % 73 < 2 || (y - 60) % 73 < 2 {
                [34, 50, 72]
            } else {
                [16, 20, 25]
            };
            bytes[at..at + 3].copy_from_slice(&rgb);
        }
    }
    area::Picker::new(
        Frame {
            w: 850,
            h: 850,
            bytes,
        },
        None,
    )
}
#[test]
fn back_unwinds_each_page_without_losing_edits_or_prices() {
    let mut a = app(0);
    a.stash_correct(1, "17");
    a.stash.stamp = hour();
    a.stash.report = Some(sample(a.stash.slots.len()));
    a.stash.grid = Some((1920, 1080, (40, 120, 850)));
    a.stash.all = true;
    a.scroll = 2;
    a.stash_command(Cmd::Setup);
    a.stash_command(Cmd::Assign);
    assert!(a.stash.learn);
    a.previous();
    assert!(a.stash.setup && !a.stash.learn);
    a.stash.picker = Some(sample_picker());
    a.stash_command(Cmd::Back);
    assert!(a.stash.picker.is_none() && a.stash.setup);
    a.previous();
    assert!(!a.stash.in_setup());
    assert_eq!(a.stash.tab, Some(0));
    assert!(a.stash.report.is_some() && a.stash.all);
    assert_eq!(a.stash.slots[1].count, Some(17));
    assert_eq!(a.scroll, 2);
    a.previous();
    assert!(a.stash.tab.is_none());
    a.stash_command(Cmd::Choose(TABS.len() - 1));
    assert!(!a.stash.setup);
    assert_eq!(a.stash.title(), "Ritual");
    a.previous();
    assert!(a.stash.tab.is_none());
}
#[test]
fn ready_rates_survive_a_delayed_ui_tick() {
    let mut a = app(0);
    a.stash.stamp = hour();
    a.stash.since = Some(Instant::now() - Duration::from_secs(30));
    let (tx, rx) = mpsc::channel();
    a.stash.pricing = Some(rx);
    tx.send(Ok(sample(a.stash.slots.len()))).unwrap();
    a.stash_tick();
    assert!(a.stash.report.is_some());
}
#[test]
fn failed_scan_preserves_last_report_until_success() {
    let mut a = app(0);
    a.stash_correct(0, "17");
    let n = a.stash.slots.len();
    a.stash.stamp = hour();
    a.stash.report = Some(sample(n));
    let (tx, rx) = mpsc::channel();
    a.stash.scan = Some(rx);
    tx.send(Err("Covered".into())).unwrap();
    a.stash_tick();
    assert!(a.stash.stale && a.stash.report.is_some());
    assert_eq!(a.stash.slots[0].count, Some(17));
    a.stash_correct(1, "3");
    assert!(a.stash.stale);
    let (tx, rx) = mpsc::channel();
    a.stash.scan = Some(rx);
    assert!(tx
        .send(Ok(Scanned {
            grid: (40, 120, 850),
            counts: vec![Some(2); n],
            suspect: vec![false; n]
        }))
        .is_ok());
    a.stash_tick();
    assert!(!a.stash.stale && a.stash.report.is_none());
    assert_eq!(a.stash.slots[0].count, Some(2));
}
fn sample(n: usize) -> stash_market::Report {
    let mut values = vec![None; n];
    let vs = [2800., 75., 500., 0.7, 4.1, 14., 57.];
    for (i, &v) in vs.iter().enumerate() {
        values[i] = Some(v);
    }
    stash_market::Report {
        values,
        total: Some(vs.iter().sum()),
        basis: [Some(1.), Some(25.6), Some(378.4)],
        period: "Sample rates".into(),
    }
}
#[test]
#[ignore = "Offscreen synthetic stash and adaptive price overlays"]
fn private_stash_panels() {
    let out = std::env::var_os("WAYGLASS_TEST_PREVIEWS").map(PathBuf::from);
    for scale in [100, 125, 150] {
        let f = scale as f64 / 100.;
        let mut c = Canvas::new((488. * f).round() as i32, (658. * f).round() as i32, f).unwrap();
        let mut a = app(0);
        a.stash.stamp = hour();
        for (i, s) in a.stash.slots.iter_mut().take(8).enumerate() {
            s.count = Some([700, 83, 477, 1, 10, 28, 20, 3][i])
        }
        a.stash.report = Some(sample(a.stash.slots.len()));
        a.stash.slots[8].suspect = true;
        for id in 0..TABS.len() {
            let mut a = app(id);
            for (s, n) in a.stash.slots.iter_mut().zip([7, 12, 33, 1, 4, 6, 5, 3]) {
                s.count = Some(n);
            }
            if a.stash.slots.len() > 8 {
                a.stash.slots[8].suspect = true;
                a.stash.stamp = hour();
                a.stash.report = Some(sample(a.stash.slots.len()));
            } else {
                a.stash.setup = true;
            }
            a.render(&mut c);
            if let Some(dir) = &out {
                c.save(&dir.join(format!("Vault-Theme-{id}-{scale}.png")));
            }
        }
        a.stash.tab = Some(0);
        for label in ["Stash", "All", "Assign", "Layout", "Area", "Pages", "Setup"] {
            match label {
                "All" => a.stash.all = true,
                "Assign" => {
                    a.stash.setup = true;
                    a.stash.learn = true;
                }
                "Layout" => {
                    a.stash.learn = false;
                    a.stash.setup = true;
                }
                "Area" => {
                    a.stash.picker = Some(sample_picker());
                    assert!(a.stash.press((111, 226)));
                    a.stash.motion((376, 491));
                    assert!(a.stash.release((376, 491)));
                    assert!(a.stash.picker.as_ref().unwrap().selection().is_some());
                }
                "Pages" => a.stash = Panel::default(),
                "Setup" => a.page = Page::Setup,
                _ => {}
            }
            a.render(&mut c);
            if label == "Pages" {
                for id in 0..TABS.len() {
                    assert_eq!(
                        a.actions
                            .iter()
                            .filter(|(_, act)| *act == Act::Stash(Cmd::Choose(id)))
                            .count(),
                        1
                    );
                }
            }
            for &(b, act) in &a.actions {
                if matches!(act, Act::Stash(_) | Act::Edit(Field::Stack(_))) {
                    assert!(b.0 > 0 && b.0 + b.2 <= 488 && b.1 > 0 && b.1 + b.3 < 616);
                    assert!(
                        !a.actions.iter().any(|&(q, t)| t != act
                            && b.0 < q.0 + q.2
                            && b.0 + b.2 > q.0
                            && b.1 < q.1 + q.3
                            && b.1 + b.3 > q.1),
                        "{label} {act:?}"
                    );
                }
            }
            if let Some(dir) = &out {
                c.save(&dir.join(format!("Vault-{label}-{scale}.png")));
            }
        }
    }
}

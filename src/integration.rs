use super::*;

#[test]
fn stored_profile_always_fits_the_next_launch_read_limit() {
    let mut profile = Profile::default();
    let available = Profile::SIZE_LIMIT as usize - profile.encoded().unwrap().len();
    profile.updated = "x".repeat(available - 1);
    let data = profile.encoded().unwrap();
    assert_eq!(data.len() as u64, Profile::SIZE_LIMIT - 1);
    assert!(serde_json::from_slice::<Profile>(&data).is_ok());
    profile.updated.push('x');
    assert_eq!(
        profile.encoded().unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
}

#[test]
#[ignore = "Creates a private hidden Win32 overlay window"]
fn private_overlay() {
    STATE.with(|state| *state.borrow_mut() = Some(example()));
    event(Event::Ready);
    let hwnd = STATE.with(|v| v.borrow().as_ref().unwrap().hwnd);
    assert!(!hwnd.is_null());
    let check = |p: Page| {
        STATE.with(|v| {
            let v = v.borrow();
            let a = v.as_ref().unwrap();
            assert_eq!(a.page, p);
            assert!(a.visible);
            assert!(a.paint.is_some());
        });
        unsafe {
            assert_eq!(IsWindowVisible(hwnd), 0);
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            assert_ne!(style & WS_EX_TOOLWINDOW, 0);
            assert_ne!(style & WS_EX_TOPMOST, 0);
            assert_eq!(style & WS_EX_TRANSPARENT != 0, p == Page::Card);
        }
    };
    for _ in 0..3 {
        event(Event::Price(stone_text(), false));
        check(Page::Card);
        event(Event::Prices);
        check(Page::Stone);
        event(Event::Regex);
        check(Page::Regex);
        event(Event::Price(JADE.into(), true));
        check(Page::Check);
        event(Event::Price(SWORD.into(), true));
        check(Page::Check);
        event(Event::Gear);
        check(Page::Gear);
        event(Event::PassiveReport);
        check(Page::Tree);
        STATE.with(|v| assert!(!v.borrow().as_ref().unwrap().attached));
        event(Event::Settings);
        check(Page::Setup);
        unsafe {
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        STATE.with(|v| assert!(!v.borrow().as_ref().unwrap().visible));
    }
    event(Event::Exit);
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
}
fn example() -> App {
    App::new(true)
}
// Synthetic compressed PoB2 export. Exercise the same import path as the
// clipboard action while keeping the desktop, clipboard and file system out of it.
fn snapshot(life: i32, name: &str) -> String {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write;
    let xml = format!(
        r#"<PathOfBuilding2>
        <Build className="Ranger" level="84">
          <PlayerStat stat="Life" value="{life}"/>
          <PlayerStat stat="EnergyShield" value="110"/>
          <PlayerStat stat="Armour" value="4250"/>
          <PlayerStat stat="FireResist" value="75"/>
          <PlayerStat stat="ColdResist" value="73"/>
          <PlayerStat stat="LightningResist" value="75"/>
          <PlayerStat stat="ChaosResist" value="29"/>
          <PlayerStat stat="BasePhysicalDamageReductionWhenHit" value="4"/>
          <PlayerStat stat="ArmourAppliesToElementalDamageTaken" value="25"/>
        </Build>
        <Tree><Spec treeVersion="1_0" nodes="62804,58149,36365,36478"/></Tree>
        <Items activeItemSet="1">
          <Item id="1">
Rarity: RARE
{name}
Recurve Bow
+21 to Dexterity
          </Item>
          <ItemSet id="1"><Slot name="Weapon 1" itemId="1"/></ItemSet>
        </Items>
        <Notes>snapshot-test-private-notes</Notes>
    </PathOfBuilding2>"#
    );
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(xml.as_bytes()).unwrap();
    URL_SAFE_NO_PAD.encode(encoder.finish().unwrap())
}
#[test]
fn imported_snapshot_survives_navigation_edits_and_bad_reimports() {
    let mut app = example();
    let code = snapshot(2450, "First Flight");
    app.import_result(Ok(code.clone()));
    assert_eq!(app.page, Page::Gear);
    assert!(app.locked && !app.profile.manual);
    assert_eq!(
        app.profile.stats,
        [2450, 110, 4250, 75, 73, 75, 29, 4, 25, 0]
    );
    let review = app.profile.review.as_ref().unwrap();
    assert_eq!(review.gear[0].name, "First Flight");
    assert!(!review.active_nodes.is_empty());
    let original = serde_json::to_value(review).unwrap();
    app.act(Act::Page(Page::Defence));
    for (index, value) in [(0, "2540"), (8, "35")] {
        app.act(Act::Edit(Field::Stat(index)));
        let editor = app.editor.as_mut().unwrap();
        editor.text = value.into();
        editor.initial = false;
    }
    // Changing pages must commit the last edit, even without Enter.
    app.act(Act::Page(Page::Gear));
    assert_eq!((app.profile.stats[0], app.profile.stats[8]), (2540, 35));
    assert!(app.profile.manual && app.profile.armour_manual);
    let saved = serde_json::to_string(&app.profile).unwrap();
    assert!(!saved.contains(&code) && !saved.contains("snapshot-test-private-notes"));
    // Simulate a restart without loading a real user profile.
    let mut app = example();
    app.profile = serde_json::from_str(&saved).unwrap();
    for page in [Page::Gear, Page::Tree, Page::Defence, Page::Setup] {
        app.act(Act::Page(page));
        assert_eq!(serde_json::to_value(&app.profile.review).unwrap(), original);
        assert_eq!((app.profile.stats[0], app.profile.stats[8]), (2540, 35));
    }
    for bad in [Err("No code".into()), Ok("malformed".into())] {
        app.import_result(bad);
        assert!(!app.note.is_empty());
        assert_eq!(app.page, Page::Gear);
        assert_eq!(serde_json::to_string(&app.profile).unwrap(), saved);
    }
    app.detail = Some(0);
    app.scroll = 5;
    app.import_result(Ok(snapshot(2600, "Second Flight")));
    assert_eq!(app.detail, None);
    assert_eq!(app.scroll, 0);
    assert_eq!(
        app.profile.review.as_ref().unwrap().gear[0].name,
        "Second Flight"
    );
    assert_eq!((app.profile.stats[0], app.profile.stats[8]), (2600, 25));
    assert!(!app.profile.manual && !app.profile.armour_manual);
}

// Synthetic PoB2 calculations only. No clipboard, saved profile or game window.
mod damage_navigation {
    use super::*;

    const CALCULATED: &str = r#"
        <PlayerStat stat="FullDPS" value="2600.5"/>
        <PlayerStat stat="CombinedDPS" value="1000.5"/>
        <PlayerStat stat="AverageHit" value="250.125"/>
        <PlayerStat stat="TotalEHP" value="18250"/>
        <PlayerStat stat="PhysicalMaximumHitTaken" value="5184"/>
        <PlayerStat stat="FireResistOverCap" value="8"/>
        <FullDPSSkill stat="Arrow" value="1000.5"/>
        <FullDPSSkill stat="Wave" value="800"/>
        <FullDPSSkill stat="Blast" value="500"/>
        <FullDPSSkill stat="Impact" value="200"/>
        <FullDPSSkill stat="Pulse" value="100"/>"#;

    fn export(life: i32, calculations: &str) -> String {
        format!(
            r#"<PathOfBuilding2><Build className="Ranger" level="84">
            <PlayerStat stat="Life" value="{life}"/>
            <PlayerStat stat="EnergyShield" value="110"/>
            <PlayerStat stat="Armour" value="4250"/>
            <PlayerStat stat="FireResist" value="75"/>
            <PlayerStat stat="ColdResist" value="73"/>
            <PlayerStat stat="LightningResist" value="75"/>
            <PlayerStat stat="ChaosResist" value="29"/>
            <PlayerStat stat="ArmourAppliesToElementalDamageTaken" value="25"/>
            {calculations}</Build>
            <Tree><Spec treeVersion="1_0" nodes="62804,58149,36365,36478"/></Tree>
            </PathOfBuilding2>"#
        )
    }

    fn saved(app: &App) -> &pob::Snapshot {
        &app.profile.review.as_ref().expect("imported build").pob
    }

    fn action(app: &mut App, target: Act) -> bool {
        app.render(&mut Canvas::new(488, 658, 1.).unwrap());
        app.actions.iter().any(|(_, a)| *a == target)
    }

    #[test]
    fn fresh_profile_hides_damage_and_legacy_build_offers_reimport() {
        let mut app = example();
        app.profile = serde_json::from_str("{}").unwrap();
        for page in [Page::Gear, Page::Defence] {
            app.change(page);
            assert!(!action(&mut app, Act::Page(Page::Damage)));
            assert!(action(&mut app, Act::Import));
        }

        // Simulate reopening a saved build from before calculation imports.
        app.import_result(Ok(snapshot(2460, "Old Flight")));
        let mut legacy = serde_json::to_value(&app.profile).unwrap();
        legacy["review"].as_object_mut().unwrap().remove("pob");
        let mut app = example();
        app.profile = serde_json::from_value(legacy).unwrap();
        let original = app.profile.encoded().unwrap();
        app.change(Page::Gear);
        for page in [Page::Damage, Page::Defence, Page::Damage, Page::Gear] {
            assert!(action(&mut app, Act::Page(page)));
            app.act(Act::Page(page));
            assert_eq!(app.page, page);
            assert!(action(&mut app, Act::Import));
            assert_eq!(saved(&app), &pob::Snapshot::default());
        }
        assert_eq!(app.profile.encoded().unwrap(), original);
    }

    #[test]
    fn damage_reimport_replaces_calculations_and_resets_the_breakdown() {
        let mut app = example();
        app.import_result(Ok(export(2450, CALCULATED)));
        app.act(Act::Page(Page::Damage));
        let first = saved(&app).clone();
        assert_eq!(first.full_dps, Some(2600.5));
        assert_eq!(first.average_hit, Some(250.125));
        assert_eq!(first.skills.len(), 5);
        assert_eq!(first.max_hits[0], Some(5184.));
        assert_eq!(first.overcap[0], Some(8.));
        assert!(action(&mut app, Act::Scroll(1)));
        app.act(Act::Scroll(1));
        assert_eq!(app.scroll, 1);
        app.import_result(Ok("bad export".into()));
        assert!(!app.note.is_empty());
        assert_eq!(saved(&app), &first);
        assert_eq!(app.scroll, 1);

        let next = r#"<PlayerStat stat="CombinedDPS" value="980.75"/>
            <PlayerStat stat="ColdMaximumHitTaken" value="4002"/>
            <PlayerStat stat="FireResistOverCap" value="0"/>"#;
        app.import_result(Ok(export(3100, next)));
        assert_eq!(app.page, Page::Damage);
        assert_eq!(app.scroll, 0);
        assert_eq!(app.profile.stats[0], 3100);
        assert!(!action(&mut app, Act::Scroll(1)));
        let second = pob::Snapshot {
            combined_dps: Some(980.75),
            max_hits: [None, None, Some(4002.), None, None],
            overcap: [Some(0.), None, None, None],
            ..Default::default()
        };
        assert_eq!(saved(&app), &second);
        let restored: Profile = serde_json::from_slice(&app.profile.encoded().unwrap()).unwrap();
        assert_eq!(restored.review.unwrap().pob, second);
        app.import_result(Ok(snapshot(2400, "New Flight")));
        assert_eq!(saved(&app), &pob::Snapshot::default());
    }

    #[test]
    fn manual_defences_stop_only_when_every_input_and_armour_source_match() {
        let mut app = example();
        app.import_result(Ok(export(2450, CALCULATED)));
        let original = app.profile.encoded().unwrap();
        let data = saved(&app).clone();
        let edit = |app: &mut App, i, value: &str| {
            app.act(Act::Edit(Field::Stat(i)));
            let editor = app.editor.as_mut().unwrap();
            editor.text = value.into();
            editor.initial = false;
            assert!(app.commit());
        };
        app.act(Act::Page(Page::Defence));
        app.act(Act::CI);
        assert!(app.profile.manual);
        app.act(Act::CI);
        assert!(!app.profile.manual);
        edit(&mut app, 0, "2800");
        edit(&mut app, 8, "40");
        assert!(app.profile.manual && app.profile.armour_manual);
        assert!(action(&mut app, Act::ArmourAuto));
        app.act(Act::ArmourAuto);
        assert_eq!((app.profile.stats[0], app.profile.stats[8]), (2800, 25));
        assert!(app.profile.manual && !app.profile.armour_manual);
        app.act(Act::Page(Page::Damage));
        assert_eq!(saved(&app), &data);
        app.act(Act::Page(Page::Defence));
        edit(&mut app, 0, "2450");
        assert!(!app.profile.manual);

        // Typing the same shared value still overrides per-element armour.
        edit(&mut app, 8, "25");
        assert!(app.profile.manual && app.profile.armour_manual);
        app.act(Act::ArmourAuto);
        assert!(!app.profile.manual && !app.profile.armour_manual);
        assert!(!action(&mut app, Act::ArmourAuto));
        assert_eq!(app.profile.encoded().unwrap(), original);
    }

    #[test]
    #[ignore = "Sends clicks only to a private hidden Win32 window"]
    fn private_damage_tabs() {
        let mut app = example();
        app.import_result(Ok(export(2450, CALCULATED)));
        let original = app.profile.encoded().unwrap();
        STATE.with_borrow_mut(|s| *s = Some(app));
        event(Event::Ready);
        let hwnd = STATE.with_borrow_mut(|s| {
            let app = s.as_mut().unwrap();
            app.show(Page::Gear, true, false);
            app.hwnd
        });
        click_page(hwnd, Page::Gear, Page::Damage);
        click_control(hwnd, Page::Damage, Act::Scroll(1));
        STATE.with_borrow(|s| assert_eq!(s.as_ref().unwrap().scroll, 1));
        click_page(hwnd, Page::Damage, Page::Defence);
        click_control(hwnd, Page::Defence, Act::CI);
        click_page(hwnd, Page::Defence, Page::Damage);
        STATE.with_borrow(|s| {
            let app = s.as_ref().unwrap();
            assert_eq!(app.scroll, 0);
            assert!(app.profile.manual);
            assert_eq!(saved(app).full_dps, Some(2600.5));
        });
        click_page(hwnd, Page::Damage, Page::Gear);
        click_page(hwnd, Page::Gear, Page::Defence);
        click_control(hwnd, Page::Defence, Act::CI);
        STATE.with_borrow(|s| assert_eq!(s.as_ref().unwrap().profile.encoded().unwrap(), original));
        event(Event::Exit);
        assert_eq!(unsafe { IsWindow(hwnd) }, 0);
    }
}

fn click_control(hwnd: HWND, from: Page, action: Act) {
    let pos = STATE.with(|s| {
        let app = s.borrow();
        let app = app.as_ref().unwrap();
        assert!(app.test && app.visible && app.hwnd == hwnd);
        assert_eq!(app.page, from);
        let &(rect, _) = app
            .actions
            .iter()
            .find(|(_, a)| *a == action)
            .unwrap_or_else(|| panic!("Missing {action:?} on {from:?}"));
        let px = |n: i32| (n as f64 * app.scale).round() as isize;
        px(rect.0 + rect.2 / 2) | (px(rect.1 + rect.3 / 2) << 16)
    });
    unsafe {
        assert_eq!(IsWindowVisible(hwnd), 0);
        assert_eq!(
            SendMessageW(hwnd, WM_MOUSEACTIVATE, 0, 0),
            MA_NOACTIVATE as isize
        );
        SendMessageW(hwnd, WM_MOUSEMOVE, 0, pos);
        STATE.with(|s| assert_eq!(s.borrow().as_ref().unwrap().hot, action));
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, pos);
        SendMessageW(hwnd, WM_LBUTTONUP, 0, pos);
        assert_eq!(IsWindowVisible(hwnd), 0);
    }
}

fn click_page(hwnd: HWND, from: Page, to: Page) {
    click_control(hwnd, from, Act::Page(to));
    STATE.with(|s| {
        let app = s.borrow();
        let app = app.as_ref().unwrap();
        assert_eq!(app.page, to);
        assert!(app.visible && app.locked && app.paint.is_some());
        assert!(app.moving.is_none() && !app.sliding && app.editor.is_none());
    });
}

#[test]
#[ignore = "Private native crafting, catalogue keyboard entry, and repeated two-ring plans"]
fn private_craft_ranges_and_gear_plan() {
    let mut app = example();
    let xml = r#"<PathOfBuilding2><Build className="Witch" level="84"/><Tree><Spec treeVersion="1_0" nodes="36478"/></Tree><Items activeItemSet="1">
<Item id="1">
Rarity: RARE
Ash Loop
Ruby Ring
+30% to Fire Resistance
</Item>
<Item id="2">
Rarity: RARE
Ice Loop
Sapphire Ring
+10% to Cold Resistance
</Item>
<ItemSet id="1"><Slot name="Ring 1" itemId="1"/><Slot name="Ring 2" itemId="2"/></ItemSet></Items></PathOfBuilding2>"#;
    app.import_result(Ok(xml.into()));
    let original = serde_json::to_vec(&app.profile).unwrap();
    STATE.with(|s| *s.borrow_mut() = Some(app));
    event(Event::Ready);
    let hwnd = STATE.with_borrow(|s| s.as_ref().unwrap().hwnd);
    let press = |page, action| click_control(hwnd, page, action);
    let raw="Item Class: Rings\nRarity: Rare\nWinter Coil\nSapphire Ring\n--------\nItem Level: 82\n--------\n+25% to Cold Resistance\n+5% to Fire Resistance";
    for _ in 0..5 {
        event(Event::Price(raw.into(), false));
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert!(!a
                .actions
                .iter()
                .any(|(_, act)| matches!(act, Act::Page(Page::Craft | Page::Abyss))));
        });
        press(Page::Check, Act::Remember);
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert!(a.visible && a.locked && a.craft.has_item() && a.page == Page::Check);
            assert!(a.note.contains("Snapshot saved"));
        });
        event(Event::Price(
            raw.replace("Winter Coil", "Another Ring"),
            false,
        ));
        click_page(hwnd, Page::Check, Page::Craft);
        press(Page::Craft, Act::ReturnPrice);
        // Exercise the optional panel in isolation. No route to it from Price Check.
        STATE.with_borrow_mut(|s| {
            let a = s.as_mut().unwrap();
            a.show(Page::Abyss, true, false);
        });
        press(Page::Abyss, Act::Edit(Field::Abyss));
        unsafe {
            for ch in "cooldown".encode_utf16().chain([13]) {
                SendMessageW(hwnd, WM_CHAR, ch as usize, 0);
            }
        }
        press(Page::Abyss, Act::Scroll(3));
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert_eq!(a.abyss_search, "cooldown");
            assert_eq!(a.scroll, 3);
            assert!(a.visible && a.locked && a.craft.has_item());
        });
        press(Page::Abyss, Act::ClearAbyss);
        press(Page::Abyss, Act::ReturnPrice);
        press(Page::Check, Act::Page(Page::Swap));
        press(Page::Swap, Act::PlanSlot);
        press(Page::Plan, Act::Page(Page::Gear));
        press(Page::Gear, Act::Page(Page::Plan));
        event(Event::Price(format!("{raw}\n--------\nCorrupted"), false));
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert!(a.visible && a.locked && a.page == Page::Craft);
            assert!(!a
                .actions
                .iter()
                .any(|(_, act)| matches!(act, Act::Page(Page::Abyss))));
        });
        press(Page::Craft, Act::ReturnPrice);
        event(Event::Price(format!("{raw}\n--------\nCorrupted"), false));
        click_page(hwnd, Page::Check, Page::Craft);
        press(Page::Craft, Act::ClearCraft);
        event(Event::Price(
            raw.replace("Winter Coil", "Spiral Knot"),
            false,
        ));
        press(Page::Check, Act::Page(Page::Swap));
        press(Page::Swap, Act::SwapSlot(1));
        press(Page::Swap, Act::PlanSlot);
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert_eq!(
                a.actions
                    .iter()
                    .filter(|(_, act)| matches!(act, Act::RemovePlan(_)))
                    .count(),
                2
            );
            assert!(a.abyss_search.is_empty() && !a.craft.has_item());
            assert_eq!(serde_json::to_vec(&a.profile).unwrap(), original);
        });
        press(Page::Plan, Act::RemovePlan(0));
        press(Page::Plan, Act::ClearPlan);
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert!(a.visible && a.locked && a.page == Page::Plan);
            assert!(!a
                .actions
                .iter()
                .any(|(_, act)| matches!(act, Act::RemovePlan(_))));
        });
    }
    event(Event::Exit);
}
#[test]
#[ignore = "Private native trade screen, filters, quantity, totals and slot navigation"]
fn private_value_and_swap() {
    let mut app = example();
    let xml = r#"<PathOfBuilding2><Build className="Witch" level="80"/><Tree><Spec treeVersion="1_0" nodes="36478"/></Tree><Items activeItemSet="1">
<Item id="1">
Rarity: RARE
Ash Loop
Ruby Ring
+30% to Fire Resistance
</Item>
<Item id="2">
Rarity: RARE
Ice Loop
Sapphire Ring
+10% to Cold Resistance
</Item>
<ItemSet id="1"><Slot name="Ring 1" itemId="1"/><Slot name="Ring 2" itemId="2"/></ItemSet></Items></PathOfBuilding2>"#;
    app.import_result(Ok(xml.into()));
    let original = serde_json::to_vec(&app.profile).unwrap();
    STATE.with(|s| *s.borrow_mut() = Some(app));
    event(Event::Ready);
    let hwnd = STATE.with_borrow(|s| s.as_ref().unwrap().hwnd);
    let press = |page, action| click_control(hwnd, page, action);
    let enter = |quantity: bool, text: &str| {
        press(Page::Value, Act::Edit(Field::Deal(quantity)));
        unsafe {
            for ch in text.encode_utf16().chain([13]) {
                SendMessageW(hwnd, WM_CHAR, ch as usize, 0);
            }
        }
    };
    for _ in 0..5 {
        event(Event::Price("Item Class: Rings\nRarity: Rare\nWinter Coil\nSapphire Ring\n--------\nItem Level: 82\n--------\n+25% to Cold Resistance\n+5% to Fire Resistance".into(),false));
        press(Page::Check, Act::Page(Page::Swap));
        press(Page::Swap, Act::SwapSlot(1));
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert!(!a.locked && a.visible);
            let v = a.comparisons.as_ref().unwrap();
            assert_eq!(v[0].delta[0], -25);
            assert_eq!(v[a.swap_slot].delta[1], 15);
        });
        let candidate = STATE.with_borrow(|s| s.as_ref().unwrap().candidate.clone());
        press(Page::Swap, Act::Page(Page::Defence));
        press(Page::Defence, Act::Page(Page::Gear));
        press(Page::Gear, Act::Page(Page::Swap));
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert_eq!(a.swap_slot, 1);
            assert_eq!(a.candidate, candidate);
        });
        press(Page::Swap, Act::ReturnPrice);
        event(Event::Price("Item Class: Socketable Items\nRarity: Currency\nGreater Body Rune\n--------\nStack Size: 4/20".into(),false));
        press(Page::Check, Act::Page(Page::Value));
        STATE.with_borrow(|s| assert_eq!(s.as_ref().unwrap().deal.input(true), "4"));
        press(Page::Value, Act::ExchangeMode(false));
        for (qty, txt) in [
            (true, "1.5"),
            (true, "−2"),
            (false, "1,5"),
            (false, "1.2.3"),
            (false, "0"),
        ] {
            enter(qty, txt);
            STATE.with_borrow(|s| {
                let a = s.as_ref().unwrap();
                assert_eq!(a.deal.input(qty), "");
                assert!(!a.note.is_empty());
            });
        }
        enter(true, "6");
        enter(false, "1.5");
        press(Page::Value, Act::Tender(2));

        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert!(a.visible && a.locked);
            assert_eq!(a.deal.input(true), "6");
            assert_eq!(a.deal.input(false), "1.5");
            assert_eq!(serde_json::to_vec(&a.profile).unwrap(), original);
        });
        press(Page::Value, Act::ReturnPrice);
    }
    event(Event::Exit);
}
#[test]
#[ignore = "Private Win32 passive route planning, step paging and undo"]
fn private_passive_route_plan() {
    use marks::PathCmd;
    let mut a = example();
    a.import_result(Ok(snapshot(2420, "Test Flight")));
    a.hud.tree = true;
    a.hud.rect = (0, 0, 1920, 1080);
    a.hud.prepare(&a.profile);
    STATE.with(|s| *s.borrow_mut() = Some(a));
    event(Event::Ready);
    let hwnd = STATE.with_borrow_mut(|s| {
        let a = s.as_mut().unwrap();
        a.inspect_page(Page::Inspect);
        a.hwnd
    });
    let press = |action| click_control(hwnd, Page::Inspect, Act::Path(action));
    // Supply the same IDs a node click would return, without opening a picker
    // or capturing the desktop. Navigate through the rendered HUD controls.
    let select = |id| {
        STATE.with_borrow_mut(|s| {
            let a = s.as_mut().unwrap();
            assert!(a.test && a.visible && a.hwnd == hwnd);
            a.act(Act::Path(PathCmd::Select(id)));
            a.draw();
            assert!(a.note.is_empty(), "{}", a.note);
        });
    };
    for _ in 0..3 {
        press(PathCmd::Open);
        press(PathCmd::Plan);
        select(1207);
        select(6544);
        press(PathCmd::Leg);
        click_control(hwnd, Page::Inspect, Act::Scroll(4));
        STATE.with_borrow(|s| assert_eq!(s.as_ref().unwrap().scroll, 2));
        press(PathCmd::Back);
        press(PathCmd::Undo);
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert_eq!(a.scroll, 0);
            assert!(!a.actions.iter().any(|v| v.1 == Act::Path(PathCmd::Leg)));
            assert!(a.visible && a.locked && a.editor.is_none());
            assert_eq!(a.profile.stats[0], 2420);
        });
        press(PathCmd::Reset);
        press(PathCmd::Back);
        press(PathCmd::Marks);
    }
    event(Event::Exit);
}
#[test]
#[ignore = "Repeated hover and click messages to one private hidden Win32 window"]
fn private_navigation_stress() {
    let mut app = example();
    app.import_result(Ok(snapshot(2610, "Test Flight")));
    STATE.with(|s| *s.borrow_mut() = Some(app));
    event(Event::Ready);
    let hwnd = STATE.with(|s| s.borrow().as_ref().unwrap().hwnd);
    assert!(!hwnd.is_null());
    let check = |page, locked, detail| {
        STATE.with(|s| {
            let state = s.borrow();
            let app = state.as_ref().unwrap();
            assert_eq!((app.page, app.locked, app.detail), (page, locked, detail));
            assert!(app.visible && app.paint.is_some() && !app.sliding && app.moving.is_none());
            assert_eq!(app.profile.stats[0], 2610);
        });
    };
    // Twelve passes, eleven hover/down/up cycles per pass. Derive every
    // target from the current draw, including after switching panel sizes.
    for _ in 0..12 {
        STATE.with(|s| {
            let mut state = s.borrow_mut();
            let app = state.as_mut().unwrap();
            // No tree scan, user profile, or live marker windows.
            app.hud = marks::Hud::default();
            app.hud.rect = (0, 0, 1920, 1080);
            app.hud.tree = true;
            app.hud.prepare(&app.profile);
            app.inspect_page(Page::Inspect);
        });
        click_page(hwnd, Page::Inspect, Page::Tree);
        click_page(hwnd, Page::Tree, Page::Inspect);
        event(Event::Settings);
        click_page(hwnd, Page::Setup, Page::Gear);
        click_control(hwnd, Page::Gear, Act::Row(0));
        check(Page::Gear, true, Some(0));
        click_control(hwnd, Page::Gear, Act::Back);
        check(Page::Gear, true, None);
        click_page(hwnd, Page::Gear, Page::Defence);
        click_page(hwnd, Page::Defence, Page::Gear);

        event(Event::Price(JADE.into(), false));
        check(Page::Check, false, None);
        let index = STATE.with(|s| {
            s.borrow()
                .as_ref()
                .unwrap()
                .actions
                .iter()
                .find_map(|(_, act)| match act {
                    Act::Edit(Field::Roll(i, false)) => Some(*i),
                    _ => None,
                })
                .unwrap()
        });
        click_control(hwnd, Page::Check, Act::Edit(Field::Roll(index, false)));
        check(Page::Check, true, None);
        unsafe {
            SendMessageW(hwnd, WM_CHAR, b'7' as usize, 0);
            SendMessageW(hwnd, WM_CHAR, VK_RETURN as usize, 0);
        }
        STATE.with(|s| {
            let mut state = s.borrow_mut();
            let app = state.as_mut().unwrap();
            assert!(app.editor.is_none());
            let row = &app.item.as_ref().unwrap().rows[index];
            assert_eq!(row.effective(app.strict).0, Some(7.0));

            app.draw();
        });
        click_control(hwnd, Page::Check, Act::Page(Page::Value));
        check(Page::Value, true, None);
        click_control(hwnd, Page::Value, Act::ReturnPrice);
        check(Page::Check, true, None);
    }
    event(Event::Exit);
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
}

#[test]
#[ignore = "Sends click messages only to a private hidden Win32 window"]
fn private_character_navigation() {
    STATE.with(|state| *state.borrow_mut() = Some(example()));
    event(Event::Ready);
    let hwnd = STATE.with(|s| s.borrow().as_ref().unwrap().hwnd);
    assert!(!hwnd.is_null());
    for cycle in 0..24 {
        if cycle == 8 || cycle == 16 {
            STATE.with(|s| {
                s.borrow_mut()
                    .as_mut()
                    .unwrap()
                    .import_result(Ok(snapshot(2400 + cycle, "Test Flight")));
            });
        }
        let attached = cycle % 2 == 1;
        if attached {
            STATE.with(|s| {
                let mut state = s.borrow_mut();
                let app = state.as_mut().unwrap();
                app.show(Page::Setup, true, true);
                // Model a foreground gap on a never-shown HWND.
                app.origin = hwnd;
                assert!(app.pause_for_focus(null_mut(), Instant::now()));
                assert!(app.visible && app.lost_focus && !app.paused);
                assert!(!app.pause_for_focus(hwnd, Instant::now()));
            });
        } else {
            event(Event::Settings);
        }
        click_page(hwnd, Page::Setup, Page::Gear);
        click_page(hwnd, Page::Gear, Page::Defence);
        click_page(hwnd, Page::Defence, Page::Gear);
        STATE.with(|s| {
            let app = s.borrow();
            let app = app.as_ref().unwrap();
            assert_eq!(app.profile.stats[0], [0, 2408, 2416][cycle as usize / 8]);
        });
        if attached {
            STATE.with_borrow_mut(|s| {
                let a = s.as_mut().unwrap();
                let t = Instant::now();
                assert!(a.pause_for_focus(HWND_BOTTOM, t));
                assert!(a.visible && a.paused);
                assert!(!a.pause_for_focus(hwnd, t + Duration::from_secs(90)));
                assert!(a.visible && !a.paused);
                assert_eq!(a.page, Page::Gear);
            });
        }
        unsafe {
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        STATE.with(|s| assert!(!s.borrow().as_ref().unwrap().visible));
    }
    event(Event::Exit);
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
}

#[test]
#[ignore = "Real-clock persistence check on private hidden windows"]
fn private_pinned_panels_outlast_timeout() {
    // Each thread owns a separate hidden HWND and thread-local App. Both run
    // for more than the longest hover timeout, using the host's 40 ms cadence.
    std::thread::scope(|scope| {
        for page in [Page::Gear, Page::Defence] {
            scope.spawn(move || {
                let mut app = example();
                app.import_result(Ok(snapshot(2470, "Hidden Flight")));
                STATE.with(|s| *s.borrow_mut() = Some(app));
                event(Event::Ready);
                event(Event::Settings);
                let hwnd = STATE.with(|s| s.borrow().as_ref().unwrap().hwnd);
                assert!(!hwnd.is_null());
                unsafe {
                    assert_eq!(IsWindowVisible(hwnd), 0);
                    // Put the hidden rectangle off all monitors. The actual
                    // pointer must remain untouched throughout the test.
                    assert_ne!(
                        SetWindowPos(
                            hwnd,
                            null_mut(),
                            GetSystemMetrics(SM_XVIRTUALSCREEN) - 4096,
                            0,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW
                        ),
                        0
                    );
                }
                click_page(hwnd, Page::Setup, Page::Gear);
                if page == Page::Defence {
                    click_page(hwnd, Page::Gear, Page::Defence);
                }
                let start = Instant::now();
                let mut warned = false;
                loop {
                    std::thread::sleep(Duration::from_millis(40));
                    if !warned && start.elapsed() >= Duration::from_millis(560) {
                        event(Event::ShortcutWarning(
                            "Use Ctrl+Alt+F8 for passives.".into(),
                        ));
                        warned = true;
                    }
                    event(Event::Tick);
                    STATE.with(|s| {
                        let state = s.borrow();
                        let app = state.as_ref().unwrap();
                        assert_eq!(app.page, page);
                        assert!(app.visible && app.locked && !app.entered && app.paint.is_some());
                        assert_eq!(app.profile.stats[0], 2470);
                        if warned {
                            assert!(app.note.contains("Ctrl+Alt+F8"));
                        }
                    });
                    assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
                    if start.elapsed() >= Duration::from_millis(12_300) {
                        break;
                    }
                }
                let back = if page == Page::Gear {
                    Page::Defence
                } else {
                    Page::Gear
                };
                click_page(hwnd, page, back);
                event(Event::Exit);
                assert_eq!(unsafe { IsWindow(hwnd) }, 0);
            });
        }
    });
}
const SWORD:&str="Item Class: Bows\nRarity: Rare\nOblivion Strike\nRider Bow\n--------\nPhysical Damage: 36-61\nElemental Damage: 27-36 (fire), 9-13 (cold), 5-82 (lightning)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.20\n--------\nItem Level: 80\n--------\nAdds 5(1-5) to 82(62-89) Lightning Damage";
const JADE:&str="Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nItem Level: 82\n--------\n+32 to Spirit\n+46 to maximum Life\n+24% to Lightning Resistance";
fn stone_text() -> String {
    let f: serde_json::Value =
        serde_json::from_str(include_str!("../data/stone/fixtures.json")).unwrap();
    f[0]["text"].as_str().unwrap().to_owned()
}
#[test]
fn routed_items_clear_previous_details() {
    let mut a = example();
    a.event(Event::Price(SWORD.into(), false));
    assert_eq!(a.item.as_ref().unwrap().base,"Rider Bow");
    assert!(a.item.is_some());

    a.event(Event::Price(stone_text(), false));
    assert!(a.last.is_some());
    assert!(a.item.is_none());

    a.event(Event::Price(JADE.into(), false));
    assert_eq!(a.item.as_ref().unwrap().base, "Jade Amulet");

    a.event(Event::Price(SWORD.into(), true));
    assert_eq!(a.item.as_ref().unwrap().base,"Rider Bow");
    a.event(Event::Price("not an item".to_string(), false));
    assert!(a.item.is_none());
}
#[test]
fn backing_out_of_listings_during_edit_preserves_the_previous_page() {
    for action in [Act::Previous, Act::Live] {
        let mut a = example();
        a.check_item(JADE);
        a.change(Page::Check);
        let history = a.history.len();
        assert!(history > 0);
        a.live = listings::State::Notice("Offline".to_owned());
        let i = a.item.as_ref().unwrap().rows.iter().position(|row| row.numeric).unwrap();
        a.act(Act::Edit(Field::Roll(i, false)));
        let edit = a.editor.as_mut().unwrap();
        edit.initial = false;
        edit.text = "8".into();
        a.act(action);
        assert!(matches!(a.live, listings::State::Inactive));
        assert_eq!(a.page, Page::Check);
        assert_eq!(a.history.len(), history);
        assert_eq!(a.item.as_ref().unwrap().rows[i].effective(a.strict).0, Some(8.));
        a.act(Act::Previous);
        assert_eq!(a.page, Page::Setup);
    }
}
#[test]
fn manual_edit_and_reset() {
    let mut a = example();
    a.event(Event::Price(JADE.into(), false));
    a.change(Page::Check);
    let i = a
        .item
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .position(|r| r.numeric)
        .unwrap();
    a.act(Act::Edit(Field::Roll(i, false)));
    let e = a.editor.as_mut().unwrap();
    e.initial = false;
    e.text = "17".into();
    a.commit();
    a.strict = 50;
    assert_eq!(a.item.as_ref().unwrap().rows[i].effective(50).0, Some(17.0));
    a.act(Act::ResetFilters);
    assert_eq!(a.strict, 100);
    assert!(!a.item.as_ref().unwrap().rows[i].manual);
    a.event(Event::Price(stone_text(), true));

    a.act(Act::Use);
    assert_eq!(a.mins[4], 15);
    assert_eq!(a.corrupt, 2);
    assert!(a.stash().unwrap().contains("corrupted"));
    a.act(Act::Clear);
    assert_eq!(a.stash().unwrap(), "");
}
#[test]
fn waystone_preview_height_is_independent_of_last_check() {
    let mut a = example();
    a.change(Page::Card);
    a.rating = true;
    let risky = stone::parse(&stone_text()).unwrap();
    assert!(!risky.worst.is_empty());
    for (last, height) in [
        (None, 208),
        (Some(stone::Stone::default()), 208),
        (Some(risky), 232),
    ] {
        a.last = last;
        a.event(Event::Preview);
        assert_eq!(a.size(), (234, 232));
        a.rating = false;
        assert_eq!(a.size(), (234, 208));
        a.rating = true;
        // Opening the current page is intentionally idempotent.
        a.change(Page::Card);
        assert!(a.preview);
        a.change(Page::Stone);
        a.change(Page::Card);
        assert!(!a.preview);
        assert_eq!(a.size(), (234, height));
    }
}

#[test]
fn panel_actions_are_inside_and_do_not_overlap() {
    let mut a = example();
    a.event(Event::Price(stone_text(), false));
    a.event(Event::Price(SWORD.into(), false));
    a.act(Act::Use);
    for p in [
        Page::Card,
        Page::Stone,
        Page::Check,
        Page::Tree,
        Page::Gear,
        Page::Defence,
        Page::Regex,
        Page::Setup,
    ] {
        a.change(p);
        let (w, h) = a.size();
        for scale in [1.0, 1.25, 1.5] {
            let mut canvas =
                Canvas::new((w as f64 * scale) as i32, (h as f64 * scale) as i32, scale).unwrap();
            a.render(&mut canvas);
            for (i, ((x, y, b, d), action)) in a.actions.iter().enumerate() {
                assert!(
                    *x >= 0 && *y >= 0 && x + b <= w && y + d <= h && *b > 0 && *d > 0,
                    "{p:?} {action:?}"
                );
                if *action == Act::Drag {
                    continue;
                }
                for ((l, t, r, s), other) in &a.actions[..i] {
                    if *other != Act::Drag {
                        assert!(
                            x + b <= *l || l + r <= *x || y + d <= *t || t + s <= *y,
                            "{p:?} {action:?} vs {other:?}"
                        )
                    }
                }
            }
        }
    }
}
#[test]
fn public_search_keeps_private_text_out_of_the_url() {
    let mut a = example();
    a.event(Event::Price(
        format!("{JADE}\n--------\nNote: PRIVATE_MARKER"),
        false,
    ));
    let url = trade::url(&a.search_query().unwrap(), "League Name");
    assert!(url.starts_with("https://www.pathofexile.com/trade2/search/poe2/League%20Name?q="));
    assert!(!url.contains("PRIVATE_MARKER"));
}
#[test]
fn malformed_filter_limits_never_submit_prior_values() {
    let mut a = example();
    a.event(Event::Price(JADE.into(), false));
    for input in ["-", "1..2", "1000000000"] {
        a.editor = Some(Editor {
            field: Field::Roll(0, false),
            text: input.into(),
            initial: false,
        });
        a.act(Act::Official);
        assert!(a.note.contains("Invalid limit"));

        assert!(!a.item.as_ref().unwrap().rows[0].manual);
    }
    a.editor = Some(Editor {
        field: Field::Roll(0, true),
        text: "1".into(),
        initial: false,
    });

    a.act(Act::Official);
    assert!(a.note.contains("minimum exceeds"));
}
#[test]
fn invalid_character_inputs_retain_old_values() {
    let mut a = example();
    a.profile.stats[0] = 2300;
    a.act(Act::Edit(Field::Stat(0)));
    let e = a.editor.as_mut().unwrap();
    e.text = "-".into();
    e.initial = false;
    a.commit();
    assert_eq!(a.profile.stats[0], 2300);
    assert!(a.import("junk").is_err());
    assert_eq!(a.profile.stats[0], 2300);
    assert!(!valid_league("../invalid"));
    assert!(!valid_league(""));
    assert!(valid_league("Standard"));
}

// Pure dispatch tests. No windows, clipboard, browser, files or network.
#[test]
fn offer_review_failed_price_retains_editable_last_check() {
    let mut a = example();
    a.event(Event::Price(JADE.into(), false));
    let i = a
        .item
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .position(|r| r.numeric)
        .unwrap();
    a.strict = 75;
    a.act(Act::Edit(Field::Roll(i, false)));
    let e = a.editor.as_mut().unwrap();
    e.initial = false;
    e.text = "17".into();
    assert!(a.commit());
    let before = a.search_query();
    let candidate = a.candidate.clone();

    a.event(Event::Price("not an item".into(), false));
    assert!(a.item.is_none() && !a.status.is_empty());
    a.event(Event::LastCheck);
    assert_eq!(
        a.item.as_ref().map(|v| v.base.as_str()),
        Some("Jade Amulet")
    );
    assert_eq!(a.inspect_text, JADE);
    assert_eq!(a.candidate, candidate);
    assert_eq!(a.strict, 75);
    assert!(a.status.is_empty());
    assert_eq!(a.search_query(), before);
    assert!(a.item.as_ref().unwrap().rows[i].manual);
    a.act(Act::ResetFilters);
    assert!(!a.item.as_ref().unwrap().rows[i].manual);
}

#[test]
fn offer_review_waystone_and_repeated_failures_do_not_displace_last_item() {
    let mut a = example();
    a.event(Event::LastCheck);
    assert!(a.item.is_none());
    a.event(Event::Price(JADE.into(), true));
    a.event(Event::Price(SWORD.into(), true));
    let before = a.search_query();
    for s in [stone_text(), String::new(), stone_text()] {
        a.event(Event::Price(s, false));
        assert!(a.item.is_none());
    }
    assert!(a.last.is_some());
    a.event(Event::LastCheck);
    assert_eq!(a.inspect_text, SWORD);
    assert_eq!(a.search_query(), before);
    assert!(a.item.is_some() && a.last.is_some());
    a.event(Event::Price(JADE.into(), false));
    a.event(Event::LastCheck);
    assert_eq!(a.item.as_ref().unwrap().base, "Jade Amulet");
    assert_eq!(a.inspect_text,JADE);
}

#[test]
fn offer_review_selection_has_correct_lot_after_sort_and_no_stale_prices() {
    let mut a = example();
    a.event(Event::Price(JADE.into(), false));
    a.change(Page::Check);
    a.market
        .set_prices(offers::parse("1 divine\n10/4 exalted\n4 chaos").unwrap());
    let order = |a: &mut App| {
        let mut canvas = Canvas::new(488, 658, 1.0).unwrap();
        a.render(&mut canvas);
        a.actions
            .iter()
            .filter_map(|(_, act)| match act {
                Act::LoadPrice(i) => Some(*i),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&mut a), [0, 1, 2]);
    assert!(a.deal.set_rate(true, "120"));
    assert_eq!(order(&mut a), [0, 1, 2]);
    assert!(a.deal.set_rate(false, "8"));
    assert_eq!(order(&mut a), [1, 2, 0]);
    a.act(Act::LoadPrice(1));
    assert_eq!(a.page, Page::Value);
    assert_eq!(a.deal.input(true), "4");
    assert_eq!(a.deal.input(false), "10");
    a.act(Act::ReturnPrice);
    a.event(Event::LastCheck);
    assert_eq!(a.market.prices.len(), 3);
    a.act(Act::ClearPrices);
    assert!(a.market.prices.is_empty());
    a.market.set_prices(offers::parse("5 chaos").unwrap());
    a.event(Event::Price(SWORD.into(), false));
    assert!(a.market.prices.is_empty());
    assert_eq!(a.deal.input(false), "");
    assert_eq!(a.deal.rate_input(false), "8");
    assert_eq!(a.deal.rate_input(true), "120");
    assert!(a.hwnd.is_null());
}

#[test]
fn price_state_and_empty_stone_controls_are_truthful() {
    let mut app = App::new(true);
    app.change(Page::Stone);
    let mut canvas = Canvas::new(488, 658, 1.).unwrap();
    app.render(&mut canvas);
    assert!(!app.actions.iter().any(|(_, a)| matches!(a, Act::Trade(_))));
    let raw="Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nItem Level: 82\n--------\n+32 to Spirit";
    for (suffix, label) in [
        ("Mirrored", "Mirrored"),
        ("Sanctified", "Sanctified"),
        ("Corrupted", "Corrupted"),
        ("Twice Corrupted", "Twice corrupted"),
        ("", "Uncorrupted"),
    ] {
        let item = trade::parse(&format!("{raw}\n--------\n{suffix}")).unwrap();
        assert_eq!(item.state_label(), label);
    }
}

#[test]
fn disabled_control_preserves_pending_edits_and_feedback() {
    let mut app = App::new(true);
    app.change(Page::Setup);
    let old = app.profile.league.clone();
    app.act(Act::Edit(Field::League));
    app.editor.as_mut().unwrap().text = "Hardcore".into();
    app.note = "Editing".into();
    app.act(Act::Noop);
    assert_eq!(app.profile.league, old);
    assert_eq!(app.editor.unwrap().text, "Hardcore");
    assert_eq!(app.note, "Editing");
}

#[test]
fn pasted_range_survives_identical_check_only() {
    let mut a = example();
    a.event(Event::Price(JADE.into(), false));
    a.change(Page::Check);
    a.strict = 91;
    a.replace_prices(offers::parse("2 ex\n5 ex"));
    a.act(Act::LoadPrice(0));
    a.event(Event::Price(JADE.into(), false));
    assert_eq!(a.market.prices.len(), 2);
    assert_eq!(a.strict, 91);
    assert_eq!(a.deal.input(false), "2");
    a.event(Event::Price(format!("{JADE}\n--------\nCorrupted"), false));
    assert!(a.market.prices.is_empty());
    assert_eq!(a.strict, 100);
    assert_eq!(a.deal.input(false), "");
}

#[test]
fn bom_and_nbsp_keep_original_tooltip_for_snapshot() {
    for raw in ["\u{feff}Rarity: Rare\nAmber Band\nGold Ring\n--------\nItem Level: 83\n--------\n+37 to Strength",
        "Item Class: Rings\nRa\u{200b}rity:\u{a0}Rare\nAmber Band\nGold Ring\n--------\nItem Level: 83\n--------\n+37 to Strength"] {
        let mut a=example();
        a.check_item(raw);
        assert!(a.item.is_some());
        assert_eq!(a.inspect_text,raw);
        a.act(Act::Remember);
        assert!(a.craft.has_item());
        a.check_item("");
        a.change(Page::Craft);
        a.act(Act::ReturnPrice);
        assert_eq!(a.page,Page::Check);
    }
}

#[test]
#[ignore = "Offscreen native typography, estimate and click zones at five DPIs"]
fn private_snapshot_review() {
    let raw="Item Class: Body Armours\nRarity: Rare\nAsh Carapace\nIron Cuirass\n--------\nQuality: +20% (augmented)\nArmour: 1440 (augmented)\n--------\nItem Level: 82\n--------\n+144 to maximum Life\n+36% to Cold Resistance\n+35% to Fire Resistance\n+27 to Strength";
    let after = format!(
        "{}\n--------\nCorrupted",
        raw.replace("+144", "+166")
            .replace("+27 to Strength", "+31% to Lightning Resistance")
    );
    let dir = std::env::var_os("WAYGLASS_TEST_PREVIEWS").map(PathBuf::from);
    let mut a = example();
    a.check_item(raw);
    assert!(a.item.is_some(), "{}", a.status);
    a.change(Page::Check);
    a.preview_estimate();
    let draw = |a: &mut App, label: &str, expected: Act| {
        for scale in [1.0_f64, 1.25, 1.5, 1.75, 2.] {
            let mut c = Canvas::new(
                (488. * scale).round() as i32,
                (658. * scale).round() as i32,
                scale,
            )
            .unwrap();
            a.render(&mut c);
            let at = |p| {
                a.actions
                    .iter()
                    .rev()
                    .find(|(r, _)| hit(*r, p))
                    .map(|v| v.1)
            };
            assert!(!a.actions.iter().any(|v| v.1 == Act::Page(Page::Abyss)));
            if a.page == Page::Check {
                assert_eq!(at((32, 28)), Some(expected));
                assert_eq!(at((415, 28)), Some(Act::Pin));
                assert_eq!(at((454, 28)), Some(Act::Close));
                assert!(a.actions.iter().any(|v| v.1 == Act::Official));
                assert!(!a.actions.iter().any(|v| v.1 == Act::PastePrices));
            }
            for &(rect, action) in &a.actions {
                let (x, y, w, h) = rect;
                assert!(
                    x >= 0 && y >= 0 && w > 0 && h > 0 && x + w <= 488 && y + h <= 658,
                    "{action:?}"
                );
                if action != Act::Drag
                    && matches!(
                        action,
                        Act::Remember
                            | Act::Page(Page::Craft)
                            | Act::ClearCraft
                            | Act::ReturnPrice
                            | Act::Official
                    )
                {
                    for dx in [2, w / 2, w - 3] {
                        for dy in [2, h / 2, h - 3] {
                            assert_eq!(at((x + dx, y + dy)), Some(action));
                        }
                    }
                }
            }
            if let Some(path) = &dir {
                c.save(&path.join(format!("{}-{}.png", label, (scale * 100.) as i32)));
            }
        }
    };
    draw(&mut a, "Price", Act::Remember);
    a.act(Act::Remember);
    assert!(a.craft.has_item());
    draw(&mut a, "Saved", Act::Page(Page::Craft));
    a.check_item(&after);
    assert!(a.craft.after_corruption(a.item.as_ref(), &after));
    a.change(Page::Craft);
    draw(&mut a, "Corruption", Act::ClearCraft);
    a.act(Act::ClearCraft);
    assert_eq!(a.page, Page::Check);
    a.preview_estimate();
    draw(&mut a, "Cleared", Act::Remember);
}

include!("navigation_tests.rs");

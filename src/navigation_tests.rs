// Included by integration.rs. Everything here is synthetic, including the
// build, tooltip and hidden Win32 click sequence.
mod navigation_history {
    use super::*;

    fn previous(a: &mut App, page: Page) {
        let (w, h) = a.size();
        let mut canvas = Canvas::new(w, h, 1.).unwrap();
        a.render(&mut canvas);
        let controls: Vec<_> = a
            .actions
            .iter()
            .filter(|(_, act)| *act == Act::Previous)
            .collect();
        assert_eq!(controls.len(), 1, "Back arrow on {:?}", a.page);
        let (x, y, width, height) = controls[0].0;
        assert!(x >= 0 && y >= 0 && x + width <= w && y + height <= h);
        for &((u, v, b, d), other) in &a.actions {
            if !matches!(other, Act::Drag | Act::Previous) {
                assert!(
                    x + width <= u || u + b <= x || y + height <= v || v + d <= y,
                    "Back overlaps {other:?} on {:?}",
                    a.page
                );
            }
        }
        assert!(a.pressed((x + width / 2, y + height / 2)));
        assert_eq!(a.page, page);
    }

    #[test]
    fn revisiting_waystone_removes_the_regex_loop() {
        let mut a = example();
        a.visible = true;
        for _ in 0..3 {
            a.act(Act::Page(Page::Stone));
            a.act(Act::Page(Page::Regex));
            a.act(Act::Page(Page::Stone));
            assert_eq!(a.history.len(), 1);
            previous(&mut a, Page::Setup);
            assert!(a.history.is_empty());
        }
    }

    #[test]
    fn back_restores_equipment_selection_then_all_slots_then_settings() {
        let mut a = example();
        a.visible = true;
        a.import(&snapshot(2400, "First Flight")).unwrap();
        a.act(Act::Page(Page::Gear));
        a.act(Act::Row(0));
        a.act(Act::Page(Page::Defence));
        previous(&mut a, Page::Gear);
        assert_eq!(a.detail, Some(0));
        previous(&mut a, Page::Gear);
        assert_eq!(a.detail, None);
        previous(&mut a, Page::Setup);
        assert!(a.history.is_empty());
    }

    #[test]
    fn bow_comparison_survives_plan_equipment_and_defence_navigation() {
        let mut a = example();
        a.visible = true;
        a.import(&snapshot(2400, "First Flight")).unwrap();
        let original = a.profile.encoded().unwrap();
        a.check_item(SWORD);
        a.page = Page::Check;
        a.paint = Canvas::new(488, 658, 1.);
        a.draw();
        for (action, destination) in [
            (Act::Page(Page::Swap), Page::Swap),
            (Act::PlanSlot, Page::Plan),
            (Act::Page(Page::Gear), Page::Gear),
            (Act::Page(Page::Defence), Page::Defence),
        ] {
            let (x, y, w, h) = a
                .actions
                .iter()
                .find(|(_, act)| *act == action)
                .unwrap_or_else(|| panic!("Missing {action:?} on {:?}", a.page))
                .0;
            assert!(a.pressed((x + w / 2, y + h / 2)));
            assert_eq!(a.page, destination);
        }
        previous(&mut a, Page::Gear);
        previous(&mut a, Page::Plan);
        assert!(a.actions.iter().any(|(_, act)| *act == Act::RemovePlan(0)));
        previous(&mut a, Page::Swap);
        let row = &a.comparisons.as_ref().unwrap()[a.swap_slot];
        assert_eq!(row.slot, "Weapon 1");
        assert_eq!(row.category, "weapon.bow");
        assert_eq!(row.equipped, "First Flight");
        assert!(!row.preview_only);
        assert!(a.actions.iter().any(|(_, act)| *act == Act::WeaponRef));
        previous(&mut a, Page::Check);
        assert_eq!(a.inspect_text, SWORD);
        assert_eq!(a.profile.encoded().unwrap(), original);
    }

    #[test]
    fn planned_ring_returns_to_the_selected_comparison_and_original_price() {
        let mut a = example();
        a.import(r#"<PathOfBuilding2><Build className="Witch" level="80"/>
        <Tree><Spec treeVersion="1_0" nodes="36478"/></Tree><Items activeItemSet="1">
        <Item id="1">
Rarity: RARE
Ash Loop
Ruby Ring
+30% to Fire Resistance
        </Item><Item id="2">
Rarity: RARE
Ice Loop
Sapphire Ring
+10% to Cold Resistance
        </Item>
        <ItemSet id="1"><Slot name="Ring 1" itemId="1"/><Slot name="Ring 2" itemId="2"/></ItemSet></Items></PathOfBuilding2>"#).unwrap();
        let item = "Item Class: Rings\nRarity: Rare\nWinter Coil\nSapphire Ring\n--------\nItem Level: 82\n--------\n+25% to Cold Resistance\n+5% to Fire Resistance";
        a.check_item(item);
        a.page = Page::Check;
        a.visible = true;
        a.locked = false;
        let rows: Vec<_> = (1..=9)
            .map(|amount| serde_json::json!({"listing":{"price":{"amount":amount,"currency":"exalted"}}}))
            .collect();
        a.live = listings::State::Ready(
            listings::summarize(9, &serde_json::json!({"result":rows}), None, None).unwrap(),
        );
        a.act(Act::LivePage(1));
        a.strict = 85;
        a.act(Act::Page(Page::Swap));
        a.act(Act::SwapSlot(1));
        previous(&mut a, Page::Check);
        assert!(!a.locked);
        assert!(matches!(&a.live, listings::State::Ready(q) if q.page == 1));
        assert!(a.history.is_empty());
        a.act(Act::Page(Page::Value));
        previous(&mut a, Page::Check);
        assert!(matches!(&a.live, listings::State::Ready(q) if q.page == 1));
        a.act(Act::Page(Page::Swap));
        assert_eq!(a.swap_slot, 1);
        a.act(Act::PlanSlot);
        assert_eq!(a.page, Page::Plan);
        previous(&mut a, Page::Swap);
        assert_eq!(a.swap_slot, 1);
        assert_eq!(a.comparisons.as_ref().unwrap()[a.swap_slot].delta[1], 15);
        let mut canvas = Canvas::new(488, 658, 1.).unwrap();
        a.render(&mut canvas);
        let (x, y, w, h) = a
            .actions
            .iter()
            .find(|(_, act)| *act == Act::ReturnPrice)
            .unwrap()
            .0;
        let prices = (x + w / 2, y + h / 2);
        assert!(a.pressed(prices));
        assert_eq!(a.page, Page::Check);
        a.render(&mut canvas);
        assert!(a
            .actions
            .iter()
            .any(|(r, act)| hit(*r, prices) && *act == Act::ResetFilters));
        let (guarded, instant) = a.transition_press.as_mut().expect("return click guarded");
        assert_eq!(*guarded, prices);
        *instant = std::time::Instant::now();
        assert!(!a.pressed(prices));
        assert_eq!(a.inspect_text, item);
        assert_eq!(a.strict, 85);
        assert!(a.history.is_empty());
        assert!(matches!(&a.live, listings::State::Ready(q) if q.page == 1));
        previous(&mut a, Page::Check);
        assert!(matches!(a.live, listings::State::Inactive));
        a.render(&mut canvas);
        assert!(!a.actions.iter().any(|(_, act)| *act == Act::Previous));
    }

    #[test]
    #[ignore = "Synthetic equipment and clicks in one private hidden Win32 window"]
    fn private_history_returns_to_equipment_markers_and_resets_on_a_new_launch() {
        let mut a = example();
        a.import(&snapshot(2250, "Test Flight")).unwrap();
        a.hud.rect = (0, 0, 1920, 1080);
        a.hud.prepare(&a.profile);
        STATE.with_borrow_mut(|s| *s = Some(a));
        event(Event::Ready);
        let hwnd = STATE.with_borrow_mut(|s| {
            let a = s.as_mut().unwrap();
            a.inspect_page(Page::Inspect);
            a.hwnd
        });
        click_page(hwnd, Page::Inspect, Page::Gear);
        click_page(hwnd, Page::Gear, Page::Plan);
        click_control(hwnd, Page::Plan, Act::Previous);
        click_control(hwnd, Page::Gear, Act::Previous);
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert_eq!(a.page, Page::Inspect);
            assert_eq!(a.size(), (324, 225));
            assert_eq!(a.hud.rect, (0, 0, 1920, 1080));
            assert!(a.history.is_empty() && a.attached && a.visible);
        });
        click_page(hwnd, Page::Inspect, Page::Gear);
        event(Event::Regex);
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert_eq!(a.page, Page::Regex);
            assert!(a.history.is_empty());
            assert!(!a.actions.iter().any(|e| e.1 == Act::Previous));
        });
        event(Event::Exit);
        assert_eq!(unsafe { IsWindow(hwnd) }, 0);
    }
}

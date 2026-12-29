//! Regression for the first click from Ctrl+F into Compare. Input is sent
//! directly to the test-only hidden HWND, never to a game or desktop control.
use super::*;

const BOW: &str = "Item Class: Bows\nRarity: Rare\nStorm Song\nRider Bow\n--------\nPhysical Damage: 36-61\nAttacks per Second: 1.20\n--------\nItem Level: 80\n--------\n+18% to Fire Resistance\n+11% to Cold Resistance";

#[test]
fn compare_reference_double_click_pin_and_passive_roll_hover() {
    for sticky in [false, true] {
        let mut a = App::new(true);
        a.check_item(BOW);
        a.page = Page::Check;
        a.visible = true;
        a.locked = sticky;
        a.scale = 1.;
        a.paint = Canvas::new(488, 658, 1.);
        a.act(Act::Page(Page::Swap));
        a.draw();
        let centre = |a: &App, action: Act| {
            let ((x, y, w, h), _) = *a.actions.iter().find(|e| e.1 == action).unwrap();
            (x + w / 2, y + h / 2)
        };
        let pin = centre(&a, Act::WeaponRef);
        assert!(a.pressed(pin));
        assert!(a.using_reference());
        assert_eq!(a.locked, sticky);
        a.transition_press.as_mut().unwrap().1 = Instant::now();
        assert!(!a.pressed(pin));
        assert!(a.using_reference());

        let mode = centre(&a, Act::SwapMode);
        assert!(a.pressed(mode));
        assert!(a.swap_resists);
        assert_eq!(a.locked, sticky);
        assert!(a.pressed(mode));
        assert!(!a.swap_resists);
        assert_eq!(a.locked, sticky);

        // Both rows and the gap above them have the same Noop hit target.
        // The highlight and full label must change even without a button.
        let pixels = |a: &App| a.paint.as_ref().unwrap().fixture_pixels();
        let plain = pixels(&a);
        a.motion((80, 260));
        assert_eq!(a.hot, Act::Noop);
        let first = pixels(&a);
        assert!(first != plain);
        a.motion((80, 307));
        assert!(pixels(&a) != first);
        a.pointer_leave();
        assert!(pixels(&a) == plain);
        assert!(a.pressed(pin));
        assert!(!a.using_reference());
        assert_eq!(a.locked, sticky);
    }
}

#[test]
fn compare_returns_to_same_filters_only_for_the_original_tooltip() {
    for action in [Act::ReturnPrice, Act::Previous] {
        let mut a = App::new(true);
        a.check_item(BOW);
        a.page = Page::Check;
        let expand = |app: &mut App| {
            let rows = &mut app.item.as_mut().unwrap().rows;
            rows.resize(12, rows[0].clone());
        };
        expand(&mut a);
        a.scroll = 5;
        a.act(Act::Page(Page::Swap));
        a.act(action);
        assert_eq!(a.page, Page::Check);
        assert_eq!(a.scroll, 5);
        assert!(a.history.is_empty());
        a.act(Act::Page(Page::Swap));
        a.check_item(&BOW.replace("+18%", "+27%"));
        expand(&mut a);
        a.act(action);
        assert_eq!(a.page, Page::Check);
        assert_eq!(a.scroll, 0);
    }
}

#[test]
#[ignore = "Private hidden Win32 first-click, focus and duplicate-click checks"]
fn private_first_compare_click() {
    let mut app = App::new(true);
    app.import(
        r#"<PathOfBuilding2><Build className="Ranger" level="84"/>
        <Tree><Spec treeVersion="1_0" nodes="36478"/></Tree>
        <Items activeItemSet="1">
        <Item id="1">Rarity: RARE
First Loop
Ruby Ring
+20% to Fire Resistance</Item>
        <Item id="2">Rarity: RARE
Second Loop
Sapphire Ring
+12% to Cold Resistance</Item>
        <ItemSet id="1"><Slot name="Ring 1" itemId="1"/>
        <Slot name="Ring 2" itemId="2"/></ItemSet></Items></PathOfBuilding2>"#,
    )
    .unwrap();
    let raw = "Item Class: Rings\nRarity: Rare\nWinter Coil\nGold Ring\n--------\nItem Level: 82\n--------\n+15% to Fire Resistance\n+25% to Cold Resistance";
    STATE.with_borrow_mut(|s| *s = Some(app));
    event(Event::Ready);
    let hwnd = STATE.with_borrow(|s| s.as_ref().unwrap().hwnd);
    assert!(!hwnd.is_null());
    let centre = |a: &App, action: Act| {
        let &(r, _) = a
            .actions
            .iter()
            .find(|(_, act)| *act == action)
            .unwrap_or_else(|| panic!("Missing {action:?} on {:?}", a.page));
        let px = |n: i32| (n as f64 * a.scale).round() as isize;
        px(r.0 + r.2 / 2) | (px(r.1 + r.3 / 2) << 16)
    };
    let click = |pos| unsafe {
        assert_eq!(IsWindowVisible(hwnd), 0);
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, pos);
        SendMessageW(hwnd, WM_LBUTTONUP, 0, pos);
        assert_eq!(IsWindowVisible(hwnd), 0);
    };

    for (sticky, duplicate) in [(false, false), (false, true), (true, false)] {
        event(Event::Price(raw.into(), sticky));
        let compare = STATE.with_borrow_mut(|s| {
            let a = s.as_mut().unwrap();
            assert!(a.test && a.visible && a.attached && a.page == Page::Check);
            assert_eq!(a.locked, sticky);
            a.origin = hwnd;
            a.entered = true;
            a.outside = Some(Instant::now() - Duration::from_secs(15));
            a.lost_focus = true;
            centre(a, Act::Page(Page::Swap))
        });
        unsafe {
            assert_eq!(
                SendMessageW(hwnd, WM_MOUSEACTIVATE, 0, 0),
                MA_NOACTIVATE as isize
            );
        }
        // No prior interaction that could have pinned the price check.
        click(compare);
        let second_ring = STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert_eq!(a.page, Page::Swap);
            assert!(a.visible && a.paint.is_some());
            assert_eq!(a.locked, sticky);
            assert_eq!(a.outside, None);
            assert_eq!(a.swap_slot, 0);
            let rows = a.comparisons.as_ref().unwrap();
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].delta, [-5, 25, 0, 0]);
            if duplicate {
                // A second unguarded click would navigate away immediately.
                let p = a.point(compare);
                assert!(a.actions.iter().any(|(r, act)| {
                    hit(*r, p) && matches!(act, Act::Page(Page::Defence) | Act::ReturnPrice)
                }));
            }
            centre(a, Act::SwapSlot(1))
        });
        if duplicate {
            click(compare);
        }
        // The first and sticky cases need no second click or pointer motion.
        unsafe {
            SendMessageW(hwnd, LEAVE, 0, 0);
            SendMessageW(hwnd, WM_TIMER, CHECK_FRONT, 0);
        }
        let verify = |a: &App| {
            assert!(a.visible && a.paint.is_some());
            assert_eq!(a.page, Page::Swap);
            assert_eq!(a.locked, sticky);
            assert_eq!(a.swap_slot, 0);
        };
        let t = Instant::now();
        STATE.with_borrow_mut(|s| {
            let a = s.as_mut().unwrap();
            verify(a);
            for elapsed in [90, 900] {
                a.pause_for_focus(null_mut(), t + Duration::from_millis(elapsed));
                verify(a);
            }
            assert!(!a.pause_for_focus(hwnd, t + Duration::from_millis(1100)));
            assert!(!a.paused && !a.lost_focus);
            // Use the actual scaled Compare pixel and a synthetic window rect.
            let canvas = a.paint.as_ref().unwrap();
            let bounds = RECT {
                left: 100,
                top: 80,
                right: 100 + canvas.w,
                bottom: 80 + canvas.h,
            };
            let p = POINT {
                x: bounds.left + (compare & 0xffff) as i32,
                y: bounds.top + ((compare >> 16) & 0xffff) as i32,
            };
            assert!(!a.pointer_left(p, &bounds, t + Duration::from_secs(2)));
            // Five minutes with no pointer movement must not change the page.
            assert!(!a.pause_for_focus(hwnd, t + Duration::from_secs(300)));
            assert!(!a.pointer_left(p, &bounds, t + Duration::from_secs(300)));
            verify(a);

            // A prolonged NULL foreground is not evidence of a lost owner.
            for elapsed in [301, 601] {
                a.pause_for_focus(null_mut(), t + Duration::from_secs(elapsed));
                verify(a);
            }
            assert!(!a.pause_for_focus(hwnd, t + Duration::from_secs(602)));
            assert!(!a.paused && !a.lost_focus);

            // Simulate another application without activating any window.
            for elapsed in [603, 604, 904] {
                assert!(a.pause_for_focus(HWND_BOTTOM, t + Duration::from_secs(elapsed)));
                verify(a);
            }
            assert!(a.paused);
        });
        click(second_ring);
        STATE.with_borrow_mut(|s| {
            let a = s.as_mut().unwrap();
            verify(a);
            assert!(a.paused);
            assert!(!a.pause_for_focus(hwnd, t + Duration::from_secs(905)));
            assert!(!a.paused && !a.lost_focus);
            verify(a);

            // Only a continuous deliberate excursion starts the countdown.
            let b = RECT {
                left: 100,
                top: 80,
                right: 588,
                bottom: 738,
            };
            let edge = POINT {
                x: b.right + 2,
                y: 300,
            };
            let far = POINT {
                x: b.right + 2048,
                y: 300,
            };
            let start = t + Duration::from_secs(906);
            assert!(!a.pointer_left(POINT { x: 150, y: 100 }, &b, start));
            assert!(!a.pointer_left(edge, &b, start));
            assert!(!a.pointer_left(edge, &b, start + Duration::from_secs(180)));
            let leave = start + Duration::from_secs(181);
            assert!(!a.pointer_left(far, &b, leave));
            assert!(!a.pointer_left(far, &b, leave + Duration::from_millis(2499)));
            assert!(!a.pointer_left(edge, &b, leave + Duration::from_millis(2500)));
            let again = leave + Duration::from_secs(3);
            assert!(!a.pointer_left(far, &b, again));
            assert!(!a.pointer_left(far, &b, again + Duration::from_millis(2499)));
            assert_eq!(
                a.pointer_left(far, &b, again + Duration::from_millis(2501)),
                !sticky
            );
        });
        unsafe {
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        // A delayed click and timer must neither switch rings nor reopen it.
        click(second_ring);
        unsafe {
            SendMessageW(hwnd, WM_TIMER, CHECK_FRONT, 0);
            assert_eq!(IsWindowVisible(hwnd), 0);
        }
        STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert!(!a.visible && a.paint.is_none());
            assert_eq!(a.swap_slot, 0);
        });
    }
    event(Event::Exit);
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
}

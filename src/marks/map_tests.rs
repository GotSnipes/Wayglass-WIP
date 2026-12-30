// Included in distance::tests. Drive only the in-process saved-tree panel.
fn open_map(a: &mut App) {
    assert!(a.test && a.hwnd.is_null());
    a.act(Act::Path(Cmd::Open));
    a.act(Act::Path(Cmd::Plan));
    a.act(Act::TreeMap);
    assert!(a.map_open());
    assert!(a.hud.picker.is_none());
}

fn map_click(a: &mut App, p: (i32, i32)) {
    a.map_motion(p);
    assert!(a.map_press(p));
    a.map_release(p);
    assert!(a.map_open() && a.hud.picker.is_none());
    assert!(a.note.is_empty(), "{p:?}: {}", a.note);
}

fn map_leg(a: &App) -> Option<&Route> {
    a.hud.distance.as_ref().unwrap().plan.step_route()
}

#[test]
fn saved_map_rejects_drags_and_keeps_the_chain_when_switching_views() {
    for aligned in [false, true] {
        let mut a = example(aligned);
        let profile = serde_json::to_vec(&a.profile).unwrap();
        open_map(&mut a);
        assert!(!a.map_press((8, 8)));
        // A wheel event between down and up cancels the selection.
        let centre = (320, 256);
        assert!(a.map_press(centre));
        a.map_zoom(None, 1);
        a.map_release(centre);
        a.map_zoom(None, -1);
        assert!(!a.hud.distance.as_ref().unwrap().plan.ready());
        // Start a pan directly on the central allocated node. Even though
        // the same node is under the released cursor, it is not a pick.
        assert!(a.map_press(centre));
        assert!(a.map_motion((334, 237)));
        assert!(a.map_motion((354, 219)));
        a.map_release((354, 219));
        assert!(!a.hud.distance.as_ref().unwrap().plan.ready());

        // Fixed logical coordinates on the panned 1.0 tree centred at #327.
        map_click(&mut a, (313, 348)); // Spaghettification
        assert!(a.hud.distance.as_ref().unwrap().plan.ready());
        assert!(map_leg(&a).is_none());
        map_click(&mut a, (267, 322)); // Chaos Damage
        let first = map_leg(&a).unwrap();
        assert_eq!(
            (first.start, first.path.last(), first.path.len()),
            (34473, Some(&26885), 6)
        );
        map_click(&mut a, (207, 384)); // Finish the Job
        let second = map_leg(&a).unwrap();
        assert_eq!(
            (second.start, second.path.last(), second.path.len()),
            (26885, Some(&61601), 4)
        );

        // Branching back to a point on the trunk is free. Undo, then
        // chain to the same point from the actual end of the second leg.
        a.act(Act::Path(Cmd::Branch));
        map_click(&mut a, (314, 330)); // #54883 on the first leg
        let branch = map_leg(&a).unwrap();
        assert_eq!(branch.start, 54883);
        assert!(branch.path.is_empty());
        a.act(Act::Path(Cmd::Undo));
        assert_eq!(map_leg(&a).unwrap().path.last(), Some(&61601));
        a.act(Act::Path(Cmd::Branch));
        map_click(&mut a, (314, 330));
        assert_eq!(map_leg(&a).unwrap().start, 61601);
        assert_eq!(map_leg(&a).unwrap().path.last(), Some(&54883));
        a.act(Act::Path(Cmd::Undo));

        a.act(Act::TreeMap);
        assert!(!a.map_open());
        assert_eq!(a.hud.distance.as_ref().unwrap().mode, Mode::Plan);
        assert_eq!(map_leg(&a).unwrap().path.last(), Some(&61601));
        assert!(!a.map_press(centre));
        a.act(Act::TreeMap);
        assert!(a.map_open());
        a.act(Act::Path(Cmd::Undo));
        assert_eq!(map_leg(&a).unwrap().path.last(), Some(&26885));
        a.act(Act::TreeMap);
        assert!(!a.map_open());
        assert_eq!(serde_json::to_vec(&a.profile).unwrap(), profile);
    }
}

#[test]
fn saved_map_multileg_previews_use_real_links_and_keep_controls_clear() {
    let mut a = example(false);
    // Synthetic starting cluster near Brutal. All links and coordinates
    // come from the bundled 1.0 passive graph.
    let r = a.profile.review.as_mut().unwrap();
    r.active_nodes = [
        1207, 38323, 6015, 35426, 8406, 5692, 35708, 2863, 5710, 6529, 32416, 27726, 7721, 53443,
        59767, 20645,
    ]
    .into_iter()
    .map(|id| (id, routes::name("1_0", id).unwrap().into()))
    .collect();
    a.hud.prepare(&a.profile);
    let profile = serde_json::to_vec(&a.profile).unwrap();
    open_map(&mut a);
    a.map_zoom(None, 1);
    a.map_zoom(None, 1);
    assert!(a.map_press((320, 256)));
    assert!(a.map_motion((434, 220)));
    a.map_release((434, 220));

    // A chain to Burning Strikes, then branches to Grit and Barbaric Strength.
    for (p, id) in [
        ((519, 221), 1207),
        ((144, 329), 6544),
        ((220, 111), 20416),
        ((78, 312), 50562),
    ] {
        if id == 20416 {
            a.act(Act::Path(Cmd::Branch));
        }
        map_click(&mut a, p);
        if id != 1207 {
            assert_eq!(map_leg(&a).unwrap().path.last(), Some(&id));
        }
    }
    a.map_motion((0, 0));
    let plan = &a.hud.distance.as_ref().unwrap().plan;
    assert_eq!(plan.total(a.profile.review.as_ref().unwrap()), 15);
    assert_eq!(map_leg(&a).unwrap().start, 22616);
    assert!(a.hud.map.is_none() && a.hud.picker.is_none());

    render_map_previews(&mut a, "RouteMap", false);
    // Follow the middle stop and return to the default zoom so all three
    // destinations fit. The two enabled arrows flank the leg count.
    a.act(Act::Path(Cmd::Shift(-1)));
    a.act(Act::MapZoom(-1));
    a.act(Act::MapZoom(-1));
    a.act(Act::MapCentre);
    assert_eq!(map_leg(&a).unwrap().path.last(), Some(&20416));
    let plan = &a.hud.distance.as_ref().unwrap().plan;
    assert_eq!(plan.total(a.profile.review.as_ref().unwrap()), 15);
    render_map_previews(&mut a, "MapFocus", true);
    assert_eq!(serde_json::to_vec(&a.profile).unwrap(), profile);
}

fn render_map_previews(a: &mut App, label: &str, next: bool) {
    for pct in [100, 125, 150] {
        let scale = f64::from(pct) / 100.;
        a.scale = scale;
        let mut canvas = Canvas::new(
            (640. * scale).round() as i32,
            (556. * scale).round() as i32,
            scale,
        )
        .unwrap();
        a.render(&mut canvas);
        assert_eq!(
            a.actions.iter().any(|v| v.1 == Act::Path(Cmd::Shift(1))),
            next,
            "next leg state in {label} at {pct}%"
        );
        for action in [
            Act::TreeMap,
            Act::MapCentre,
            Act::MapZoom(-1),
            Act::MapZoom(1),
            Act::Path(Cmd::Shift(-1)),
            Act::Path(Cmd::Branch),
            Act::Path(Cmd::Undo),
            Act::Path(Cmd::Reset),
        ] {
            assert!(
                a.actions.iter().any(|v| v.1 == action),
                "{action:?} missing at {pct}%"
            );
        }
        let (mx, my, mw, mh) = crate::marks::chart::AREA;
        for (i, &((x, y, w, h), action)) in a.actions.iter().enumerate() {
            assert!(
                x >= 0 && y >= 0 && x + w <= 640 && y + h <= 556,
                "{action:?} clipped"
            );
            assert!(
                x + w <= mx || mx + mw <= x || y + h <= my || my + mh <= y,
                "{action:?} covers the map"
            );
            for &((u, v, b, d), other) in &a.actions[..i] {
                assert!(
                    x + w <= u || u + b <= x || y + h <= v || v + d <= y,
                    "{action:?} overlaps {other:?}"
                );
            }
        }
        if let Some(dir) = std::env::var_os("WAYGLASS_TEST_PREVIEWS").filter(|v| !v.is_empty()) {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            canvas.save(&dir.join(format!("{label}-{pct}.png")));
        }
    }
}

#[test]
fn no_match_saved_actions_drop_stale_projection_and_keep_live_pick_disabled() {
    for action in [Act::ConfirmTree, Act::TreeMap] {
        let mut a = example(true);
        a.attached = true;
        a.hud.confirm = true;
        assert!(a.hud.map.is_some() && a.hud.view.is_some());
        assert!(a.origin.is_null());
        press_route_control(&mut a, action);
        assert!(!a.hud.confirm);
        assert!(a.hud.view.is_none() && a.hud.map.is_none() && a.hud.spots.is_empty());
        assert_eq!(a.map_open(), action == Act::TreeMap);
        if a.map_open() {
            a.act(Act::TreeMap);
        }
        assert_controls(&mut a);
        assert!(!a.actions.iter().any(|e| e.1 == Act::Path(Cmd::Pick)));
        assert!(a.hud.picker.is_none() && a.hud.pick_wait.is_none());
    }
}

#[test]
fn no_screen_match_opens_planning_map_directly_then_returns_to_route() {
    let mut a = example(false);
    a.hud.confirm = true;
    a.attached = true;
    let mut c = Canvas::new(324, 225, 1.).unwrap();
    a.render(&mut c);
    assert!(a.actions.iter().any(|e| e.1 == Act::TreeMap));
    assert!(a.actions.iter().any(|e| e.1 == Act::Page(Page::Tree)));
    if let Some(dir) = std::env::var_os("WAYGLASS_TEST_PREVIEWS") {
        c.save(&std::path::PathBuf::from(dir).join("NoMatch-100.png"));
    }
    a.act(Act::TreeMap);
    assert!(a.map_open() && !a.hud.confirm && a.hud.map.is_none());
    a.act(Act::Path(Cmd::Owned));
    a.act(Act::Path(Cmd::Select(34473)));
    let route = map_leg(&a).unwrap().path.clone();
    a.act(Act::TreeMap);
    assert!(!a.map_open());
    assert_eq!(map_leg(&a).unwrap().path, route);
    assert!(a.hud.picker.is_none());
}

#[test]
#[ignore = "Synthetic messages to a private hidden planning map only"]
fn private_no_match_three_node_clicks_follow_windows_dispatch() {
    let mut a = example(false);
    a.attached = true;
    a.hud.confirm = true;
    STATE.with(|s| *s.borrow_mut() = Some(a));
    event(Event::Ready);
    let hwnd = STATE.with_borrow_mut(|s| {
        let a = s.as_mut().unwrap();
        a.inspect_page(Page::Inspect);
        assert!(a.test && !a.hwnd.is_null());
        a.hwnd
    });
    let click = |x, y| {
        let pos = STATE.with_borrow(|s| {
            let a = s.as_ref().unwrap();
            assert!(a.test && a.visible && a.hwnd == hwnd);
            let px = |coord: i32| ((coord as f64 + 0.5) * a.scale).floor() as isize;
            px(x) | (px(y) << 16)
        });
        unsafe {
            assert_eq!(IsWindowVisible(hwnd), 0);
            SendMessageW(hwnd, WM_MOUSEMOVE, 0, pos);
            SendMessageW(hwnd, WM_LBUTTONDOWN, 1, pos);
            SendMessageW(hwnd, WM_LBUTTONUP, 0, pos);
            assert_eq!(IsWindowVisible(hwnd), 0);
        }
    };
    click(174, 161);
    STATE.with_borrow_mut(|s| {
        let app = s.as_mut().unwrap();
        assert_eq!(app.page, Page::Tree);
        assert!(app.hud.confirm && app.hud.map.is_none());
        app.act(Act::Previous);
        assert_eq!(app.page, Page::Inspect);
        assert!(app.hud.confirm && app.hud.picker.is_none());
    });
    click(165, 195);
    STATE.with_borrow(|s| assert!(s.as_ref().unwrap().map_open()));
    click(279, 385);
    for (x, y, from, to) in [(233, 359, 34473, 26885), (173, 421, 26885, 61601)] {
        click(x, y);
        STATE.with_borrow(|s| {
            let app = s.as_ref().unwrap();
            let leg = map_leg(app).expect("click failed to add a leg");
            assert_eq!((leg.start, leg.path.last()), (from, Some(&to)));
            assert!(app.note.is_empty());
        });
    }
    click(72, 520);
    STATE.with_borrow(|s| {
        let app = s.as_ref().unwrap();
        assert!(!app.map_open());
        assert_eq!(map_leg(app).unwrap().path.last(), Some(&61601));
    });
    event(Event::Exit);
}

#[test]
fn paused_rings_offer_direct_map_while_matched_tree_keeps_notables() {
    for aligned in [false, true] {
        let mut app = example(aligned);
        let mut c = Canvas::new(324, 225, 1.).unwrap();
        app.render(&mut c);
        assert_eq!(app.actions.iter().any(|e| e.1 == Act::TreeMap), !aligned);
        assert_eq!(app.actions.iter().any(|e| e.1 == Act::Notables), aligned);
        if !aligned {
            app.act(Act::TreeMap);
            assert!(app.map_open() && app.hud.picker.is_none());
        }
    }
}

#[test]
fn saved_map_tracks_shifted_leg_and_fits_leg_label() {
    let mut a = example(false);
    open_map(&mut a);
    assert!(a.map_press((320, 256)));
    assert!(a.map_motion((334, 237)));
    // Windows may coalesce the final mouse move into button-up.
    a.map_release((354, 219));
    map_click(&mut a, (313, 348));
    map_click(&mut a, (267, 322));
    map_click(&mut a, (207, 384));
    a.act(Act::Path(Cmd::Shift(-1)));
    let leg = map_leg(&a).unwrap();
    assert_eq!(
        (leg.start, leg.path.last(), leg.path.len()),
        (34473, Some(&26885), 6)
    );
    for pct in [100, 125, 150] {
        let scale = f64::from(pct) / 100.;
        a.scale = scale;
        let mut canvas = Canvas::new(
            (640. * scale).round() as i32,
            (556. * scale).round() as i32,
            scale,
        )
        .unwrap();
        a.render(&mut canvas);
        assert!(canvas.fits("Leg 63/64  48", (15 + 153, 442, 151, 29), 14, 5));
        assert!(canvas.fits("Leg 10/64  100", (15 + 153, 442, 151, 29), 14, 5));
    }
}

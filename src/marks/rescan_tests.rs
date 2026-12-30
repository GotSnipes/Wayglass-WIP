// Included in distance::tests. The synthetic panel uses only a private DIB.
// Never dispatch the timer that would read the foreground client.
fn press_route_control(app: &mut App, action: Act) {
    assert!(app.test && app.hwnd.is_null());
    assert_controls(app);
    let &(bounds, _) = app
        .actions
        .iter()
        .find(|entry| entry.1 == action)
        .unwrap_or_else(|| panic!("missing {action:?}"));
    let point = (bounds.0 + bounds.2 / 2, bounds.1 + bounds.3 / 2);
    let resolved = app
        .actions
        .iter()
        .rev()
        .find(|(r, _)| crate::paint::hit(*r, point))
        .unwrap()
        .1;
    assert_eq!(resolved, action);
    app.act(resolved);
    assert!(app.hwnd.is_null() && app.hud.picker.is_none() && app.hud.pick_wait.is_none());
}

fn route_header_pixels(app: &mut App) -> Vec<u32> {
    let mut canvas = Canvas::new(324, 225, 1.).unwrap();
    app.render(&mut canvas);
    assert!(app.actions.iter().any(|(_, act)| *act == Act::Close));
    let mut pixels = Vec::new();
    for y in 13..39 {
        for x in 48..276 {
            pixels.push(unsafe { GetPixel(canvas.dc, x, y) });
        }
    }
    pixels
}

#[test]
fn held_hover_starts_a_plan_with_the_measured_points_and_two_more_stops() {
    let mut app = example(true);
    app.attached = true;
    let before = serde_json::to_vec(&app.profile).unwrap();
    app.act(Act::Path(Cmd::Open));
    let position = |id| {
        let (_, x, y) = *app
            .hud
            .distance
            .as_ref()
            .unwrap()
            .visible
            .iter()
            .find(|p| p.0 == id)
            .expect("visible synthetic notable");
        POINT { x, y }
    };
    let start = position(34473);
    let other = position(61601);
    assert!(app.path_hover(start));
    assert_eq!(at(&app), 34473);
    let measured = app.hud.distance.as_ref().unwrap().steps().unwrap().clone();
    assert_eq!(measured.path.last(), Some(&34473));
    assert!(!measured.path.is_empty());
    press_route_control(&mut app, Act::Path(Cmd::Hold));
    assert!(!app.path_hover(other));
    assert_eq!(at(&app), 34473);
    press_route_control(&mut app, Act::Path(Cmd::Include));
    let review = app.profile.review.clone().unwrap();
    let mut unique = measured
        .path
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    let plan = &app.hud.distance.as_ref().unwrap().plan;
    assert_eq!(plan.step_route().unwrap().path, measured.path);
    assert_eq!(plan.step_route().unwrap().start, measured.start);
    assert_eq!(plan.total(&review), measured.path.len());
    assert_controls(&mut app);
    assert!(app.actions.iter().any(|(_, a)| *a == Act::Path(Cmd::Pick)));
    assert!(app.actions.iter().any(|(_, a)| *a == Act::TreeMap));

    // These are the same two short, visible segments as the plan preview.
    // Include any overlap with the first leg only once in the point total.
    for (from, to, length) in [(34473, 26885, 6), (26885, 61601, 4)] {
        app.act(Act::Path(Cmd::Select(to)));
        let d = app.hud.distance.as_ref().unwrap();
        assert_eq!(d.mode, Mode::Plan);
        let leg = d.plan.step_route().unwrap();
        assert_eq!(
            (leg.start, leg.path.last(), leg.path.len()),
            (from, Some(&to), length)
        );
        unique.extend(leg.path.iter().copied());
        unique.retain(|id| !review.active_nodes.iter().any(|p| p.0 == *id));
        assert_eq!(d.plan.total(&review), unique.len());
        assert!(app.hud.picker.is_none() && app.hud.pick_wait.is_none());
    }
    for destination in [26885, 34473] {
        press_route_control(&mut app, Act::Path(Cmd::Shift(-1)));
        let d = app.hud.distance.as_ref().unwrap();
        assert_eq!(d.plan.step_route().unwrap().path.last(), Some(&destination));
        assert_eq!(d.plan.total(&review), unique.len());
    }
    assert!(app.tree_moved());
    press_route_control(&mut app, Act::Rescan);
    assert!(app.hud.scan.heading().unwrap().contains("SCANNING"));
    let mut restored = example(false);
    restored.hud.pending = app.tree_choices();
    restored.resume_tree_choices();
    let d = restored.hud.distance.as_ref().unwrap();
    assert_eq!(d.plan.total(&review), unique.len());
    assert_eq!(d.plan.step_route().unwrap().path, measured.path);
    assert!(restored.hud.spots.is_empty() && restored.hud.picker.is_none());
    // The original measurement is still held. Returning to it must not
    // append a fourth leg or lose the leg selected before the scan.
    press_route_control(&mut restored, Act::Path(Cmd::Shift(1)));
    press_route_control(&mut restored, Act::Path(Cmd::Back));
    press_route_control(&mut restored, Act::Path(Cmd::Plan));
    let stop = |a: &App| {
        let d = a.hud.distance.as_ref().unwrap();
        *d.plan.step_route().unwrap().path.last().unwrap()
    };
    assert_eq!(stop(&restored), 26885);
    press_route_control(&mut restored, Act::Path(Cmd::Shift(1)));
    assert_eq!(stop(&restored), 61601);
    assert_controls(&mut restored);
    assert!(!restored
        .actions
        .iter()
        .any(|(_, act)| *act == Act::Path(Cmd::Shift(1))));
    assert_eq!(serde_json::to_vec(&app.profile).unwrap(), before);
}

#[test]
fn planner_rescan_shows_a_new_attempt_with_or_without_a_match() {
    for aligned in [false, true] {
        let mut app = example(aligned);
        app.attached = true;
        app.act(Act::Path(Cmd::Open));
        press_route_control(&mut app, Act::Path(Cmd::Plan));
        let mut previous = route_header_pixels(&mut app);
        assert!(app.hud.scan.heading().is_none());
        for attempt in 1..=2 {
            assert!(app.actions.iter().any(|(_, a)| *a == Act::TreeMap));
            assert_eq!(
                app.actions.iter().any(|(_, a)| *a == Act::Path(Cmd::Pick)),
                aligned
            );
            press_route_control(&mut app, Act::Rescan);
            let heading = app
                .hud
                .scan
                .heading()
                .expect("pending scan must be visible");
            assert!(
                heading.starts_with(&format!("SCAN {attempt} ")),
                "{heading}"
            );
            assert!(heading.contains("SCANNING"));
            let current = route_header_pixels(&mut app);
            assert_ne!(current, previous, "unchanged header for {heading}");
            previous = current;
            assert_eq!(app.hud.distance.as_ref().unwrap().mode, Mode::Plan);
            assert_eq!(app.hud.map.is_some(), aligned);
        }
        // Abort changes the label only for an actually queued request.
        app.hud.scan.abort();
        assert!(app.hud.scan.heading().unwrap().contains("PAUSED"));
        press_route_control(&mut app, Act::Path(Cmd::Back));
        assert!(app.hud.scan.heading().is_none());
    }
}

#[test]
fn repeat_click_on_plan_plus_does_not_clear_the_new_route() {
    let mut app = example(true);
    app.attached = true;
    app.act(Act::Path(Cmd::Open));
    let (x, y) = app.hud.map.as_ref().unwrap().point(34473).unwrap();
    assert!(app.path_hover(POINT { x, y }));
    let route = app.hud.distance.as_ref().unwrap().steps().unwrap().clone();
    assert_eq!(route.path.last(), Some(&34473));
    app.paint = Canvas::new(324, 225, 1.);
    app.draw();
    let &((x, y, w, h), _) = app
        .actions
        .iter()
        .find(|(_, a)| *a == Act::Path(Cmd::Include))
        .expect("Plan + available on the hover result");
    let p = (x + w / 2, y + h / 2);

    // Press through the same hit testing as WM_LBUTTONDOWN. The first
    // redraw puts Clear underneath the pointer before a second click.
    assert!(app.pressed(p));
    let underneath = app
        .actions
        .iter()
        .rev()
        .find(|(r, _)| crate::paint::hit(*r, p))
        .map(|e| e.1);
    app.pressed(p);
    assert_eq!(underneath, Some(Act::Path(Cmd::Reset)));
    let d = app.hud.distance.as_ref().unwrap();
    assert_eq!(d.mode, Mode::Plan);
    let first = d.plan.step_route().expect("second click cleared the plan");
    assert_eq!(first.start, route.start);
    assert_eq!(first.path, route.path);
    assert_eq!(
        d.plan.total(app.profile.review.as_ref().unwrap()),
        route.path.len()
    );
    assert!(app.hwnd.is_null() && app.hud.picker.is_none());
}

// Verify both overlapping targets through the normal button dispatcher.
// Restart the repeat interval after painting so a slow test renderer is harmless.
fn repeat_route_press(app: &mut App, p: (i32, i32), first: Act, underneath: Act) {
    assert!(app.test && app.hwnd.is_null());
    app.attached = true;
    app.paint = Canvas::new(324, 225, 1.);
    app.draw();
    let target = |a: &App| {
        a.actions.iter().rev().find(|(r, _)| crate::paint::hit(*r, p)).map(|e| e.1)
    };
    assert_eq!(target(app), Some(first));
    assert!(app.pressed(p));
    assert_eq!(target(app), Some(underneath));
    let (point, time) = app.transition_press.as_mut().expect("missing repeat guard");
    assert_eq!(*point, p);
    *time = std::time::Instant::now();
    assert!(!app.pressed(p));
}

#[test]
fn repeat_back_from_steps_does_not_undo_the_last_leg() {
    let mut app = example(true);
    for cmd in [Cmd::Open, Cmd::Plan, Cmd::Select(1207), Cmd::Select(38323), Cmd::Leg] {
        app.act(Act::Path(cmd));
    }
    repeat_route_press(&mut app, (94, 195), Act::Path(Cmd::Back), Act::Path(Cmd::Undo));
    let d = app.hud.distance.as_ref().unwrap();
    assert_eq!(d.mode, Mode::Plan);
    assert_eq!(d.plan.step_route().unwrap().path, [38323]);
}

#[test]
fn repeat_open_distance_does_not_queue_a_scan() {
    let mut app = example(true);
    repeat_route_press(&mut app, (157, 197), Act::Path(Cmd::Open), Act::Rescan);
    assert!(app.hud.distance.is_some());
    assert!(app.hud.scan.heading().is_none());
}

// Included inside distance::tests. Use mapped synthetic coordinates only.
// The PICK window and all game-facing input remain disabled.
#[test]
fn mapped_plan_previews_have_distinct_controls_and_two_visible_legs() {
    fn render_plan(app: &mut App, pct: i32, label: &str, expected: &[Cmd]) {
        let scale = f64::from(pct) / 100.;
        app.scale = scale;
        let mut canvas = Canvas::new(
            (324. * scale).round() as i32,
            (225. * scale).round() as i32,
            scale,
        )
        .unwrap();
        app.render(&mut canvas);
        assert!(app.hud.picker.is_none());
        assert!(app.actions.iter().any(|(_, a)| *a == Act::Close));
        for &cmd in expected {
            assert_eq!(
                app.actions
                    .iter()
                    .filter(|(_, a)| *a == Act::Path(cmd))
                    .count(),
                1,
                "{label} {pct}% missing or repeated {cmd:?}"
            );
        }
        for (i, &((x, y, w, h), action)) in app.actions.iter().enumerate() {
            if action == Act::Drag {
                continue;
            }
            assert!(
                x >= 0 && y >= 0 && x + w <= 324 && y + h <= 225,
                "{label} {pct}% clipped {action:?}"
            );
            assert!(w >= 24 && h >= 22, "{label} {pct}% undersized {action:?}");
            // Resolve the centre after the same physical pixel rounding
            // and reverse-z hit test used by the window.
            let centre = |p: i32| ((f64::from(p) * scale).round() / scale).floor() as i32;
            let point = (centre(x + w / 2), centre(y + h / 2));
            let found = app
                .actions
                .iter()
                .rev()
                .find(|(b, _)| crate::paint::hit(*b, point));
            assert_eq!(found.map(|e| e.1), Some(action), "{label} {pct}% {point:?}");
            for &((u, v, a, b), other) in &app.actions[..i] {
                if other != Act::Drag {
                    assert!(
                        x + w <= u || u + a <= x || y + h <= v || v + b <= y,
                        "{label} {pct}% overlap between {action:?} and {other:?}"
                    );
                }
            }
        }
        if let Some(dir) = std::env::var_os("WAYGLASS_TEST_PREVIEWS").filter(|p| !p.is_empty()) {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            canvas.save(&dir.join(format!("{label}-{pct}.png")));
        }
    }

    for pct in [100, 125, 150] {
        let mut app = example(true);
        app.act(Act::Path(Cmd::Open));
        app.act(Act::Path(Cmd::Plan));
        render_plan(
            &mut app,
            pct,
            "PlanStart",
            &[Cmd::Owned, Cmd::Pick, Cmd::Back],
        );

        // Spaghettification -> Chaos Damage -> Finish the Job. The second
        // leg has one attribute, two small passives and its final notable.
        let mut visited = std::collections::HashSet::from([34473]);
        app.act(Act::Path(Cmd::Select(34473)));
        for (from, to, count) in [(34473, 26885, 6), (26885, 61601, 4)] {
            app.act(Act::Path(Cmd::Select(to)));
            let leg = app
                .hud
                .distance
                .as_ref()
                .unwrap()
                .plan
                .step_route()
                .unwrap();
            assert_eq!(
                (leg.start, leg.path.last(), leg.path.len()),
                (from, Some(&to), count)
            );
            for &node in &leg.path {
                assert!(visited.insert(node), "route retraced {node}");
            }
        }
        let map = app.hud.map.as_ref().unwrap();
        assert_eq!(app.hud.spots.len(), visited.len());
        for id in visited {
            let p = map
                .point(id)
                .expect("route must stay in the synthetic client");
            assert!(
                app.hud.spots.iter().any(|spot| (spot.x, spot.y) == p),
                "missing marker {id}"
            );
        }
        render_plan(
            &mut app,
            pct,
            "PlanClicks",
            &[
                Cmd::Pick,
                Cmd::Branch,
                Cmd::Undo,
                Cmd::Reset,
                Cmd::Shift(-1),
                Cmd::Leg,
                Cmd::Back,
            ],
        );
        app.act(Act::Path(Cmd::Leg));
        assert_eq!(app.path_scroll_limit(), 0);
        render_plan(&mut app, pct, "PlanSteps", &[Cmd::Back]);
        let route = app.hud.distance.as_ref().unwrap().steps().unwrap();
        assert_eq!(route.path, [3463, 28021, 44420, 61601]);
        assert_eq!((route.travel, route.small), (1, 2));
    }
}

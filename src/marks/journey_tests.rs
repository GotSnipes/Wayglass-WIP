use super::*;

const TREES: [&str; 2] = ["1_0", "0_5"];

fn build(tree: &str, allocated: &[u32]) -> Review {
    Review {
        tree: tree.to_owned(),
        active_nodes: allocated
            .iter()
            .map(|&id| (id, "Imported label".into()))
            .collect(),
        ..Review::default()
    }
}

fn planner(r: &Review) -> Measure {
    let mut d = Measure::new(&r.tree, None);
    d.plan_cmd(r, Cmd::Plan).unwrap();
    d
}

#[test]
fn detached_start_and_retraced_chain_count_each_new_node_once() {
    for tree in TREES {
        let r = build(tree, &[22928, 56061]);
        let mut d = planner(&r);
        assert!(d.plan_cmd(&r, Cmd::Select(54447)).is_err());
        assert!(!d.plan.ready());
        d.plan_cmd(&r, Cmd::Select(1207)).unwrap();
        assert_eq!(d.mode, Mode::Plan);
        assert_eq!(d.plan.origin, Some(1207));
        assert_eq!(d.plan.total(&r), 0);
        assert!(d.plan_cmd(&r, Cmd::Select(1207)).is_err());
        assert!(d.plan.legs.is_empty());

        // The chain must walk the full six edges even with two owned steps.
        d.plan_cmd(&r, Cmd::Select(6544)).unwrap();
        let first = d.plan.step_route().unwrap();
        assert_eq!(first.start, 1207);
        assert_eq!(first.path, [38323, 22928, 27373, 51369, 56061, 6544]);
        assert_eq!(
            (first.travel, first.allocated(&r), d.plan.total(&r)),
            (3, 2, 4)
        );

        // Return in two stages. The detached origin stays free on re-entry.
        for to in [27373, 1207] {
            d.plan_cmd(&r, Cmd::Select(to)).unwrap();
            assert_eq!(d.plan.step_route().unwrap().path.len(), 3);
            assert_eq!(d.plan.total(&r), 4);
        }
        let mut marked = HashSet::new();
        d.plan
            .spots(|id, _| assert!(marked.insert(id), "duplicate marker for {id}"));
        assert_eq!(marked.len(), 7);
        assert_eq!(r.active_nodes.len(), 2);
        for expected in [4, 4, 0] {
            d.plan_cmd(&r, Cmd::Undo).unwrap();
            assert_eq!(d.plan.total(&r), expected);
        }
        assert_eq!(d.plan.tail(), Some(1207));
        d.plan_cmd(&r, Cmd::Undo).unwrap();
        assert!(!d.plan.ready());
        assert!(d.plan.step_route().is_none());
    }
}

#[test]
fn build_branches_share_a_trunk_and_chain_resumes_from_the_last_stop() {
    for tree in TREES {
        let r = build(tree, &[1207]);
        let mut d = planner(&r);
        d.plan_cmd(&r, Cmd::Owned).unwrap();
        assert!(d.plan.build && d.plan.branch);
        d.plan_cmd(&r, Cmd::Select(6544)).unwrap();
        assert_eq!(d.plan.step_route().unwrap().start, 1207);
        assert_eq!(d.plan.total(&r), 6);

        d.plan_cmd(&r, Cmd::Select(16725)).unwrap();
        let branch = d.plan.step_route().unwrap();
        assert_eq!(branch.start, 27373);
        assert_eq!(branch.path, [16725]);
        assert_eq!(d.plan.total(&r), 7);

        // Looking at an older leg must not silently choose a new chain origin.
        d.plan_cmd(&r, Cmd::Shift(-1)).unwrap();
        assert_eq!(d.plan.index, 0);
        d.plan_cmd(&r, Cmd::Branch).unwrap();
        d.plan_cmd(&r, Cmd::Select(53405)).unwrap();
        assert!(!d.plan.legs[2].branch);
        assert_eq!(d.plan.index, 2);
        let chain = d.plan.step_route().unwrap();
        assert_eq!(chain.start, 16725);
        assert_eq!(chain.path, [27373, 53405]);
        assert_eq!(d.plan.total(&r), 8);

        d.plan_cmd(&r, Cmd::Branch).unwrap();
        d.plan_cmd(&r, Cmd::Select(13397)).unwrap();
        assert!(d.plan.legs[3].branch);
        assert_eq!(d.plan.step_route().unwrap().start, 1207);
        assert_eq!(d.plan.total(&r), 9);

        // Inspect the earlier branch, then undo the most recent addition.
        d.plan_cmd(&r, Cmd::Shift(-2)).unwrap();
        d.plan_cmd(&r, Cmd::Leg).unwrap();
        assert_eq!(d.mode, Mode::Leg);
        assert_eq!(d.steps().unwrap().path, [16725]);
        d.plan_cmd(&r, Cmd::Back).unwrap();
        assert_eq!(d.mode, Mode::Plan);
        d.plan_cmd(&r, Cmd::Undo).unwrap();
        assert_eq!(
            (d.plan.index, d.plan.tail(), d.plan.total(&r)),
            (2, Some(53405), 8)
        );
        d.plan_cmd(&r, Cmd::Reset).unwrap();
        assert!(!d.plan.ready());
        assert_eq!((d.plan.index, d.plan.total(&r)), (0, 0));
    }
}

#[test]
fn waypoint_limit_keeps_the_current_leg_intact_until_undo() {
    let r = build("1_0", &[]);
    let mut d = planner(&r);
    d.plan_cmd(&r, Cmd::Select(1207)).unwrap();
    for i in 0..64 {
        let id = if i % 2 == 0 { 38323 } else { 1207 };
        d.plan_cmd(&r, Cmd::Select(id)).unwrap();
        assert_eq!((d.plan.index, d.plan.legs.len()), (i, i + 1));
    }
    assert_eq!(d.plan.total(&r), 1);
    d.plan_cmd(&r, Cmd::Shift(-100)).unwrap();
    assert_eq!(d.plan.index, 0);
    d.plan_cmd(&r, Cmd::Shift(100)).unwrap();
    assert_eq!(d.plan.index, 63);
    d.plan_cmd(&r, Cmd::Shift(-1)).unwrap();
    assert!(d.plan_cmd(&r, Cmd::Select(22928)).is_err());
    assert_eq!(
        (d.plan.index, d.plan.legs.len(), d.plan.tail()),
        (62, 64, Some(1207))
    );
    assert_eq!(d.plan.step_route().unwrap().path, [38323]);
    d.plan_cmd(&r, Cmd::Undo).unwrap();
    d.plan_cmd(&r, Cmd::Select(22928)).unwrap();
    assert_eq!(
        (d.plan.index, d.plan.legs.len(), d.plan.total(&r)),
        (63, 64, 2)
    );
    assert_eq!(d.plan.step_route().unwrap().path, [22928]);
}

#[test]
fn long_chains_keep_their_destination_travel_count_and_full_steps() {
    for (tree, start, end, length, travel) in
        [("1_0", 1466, 42747, 48, 34), ("0_5", 4423, 48014, 47, 30)]
    {
        let r = build(tree, &[]);
        let mut d = planner(&r);
        d.plan_cmd(&r, Cmd::Select(start)).unwrap();
        d.plan_cmd(&r, Cmd::Select(end)).unwrap();
        d.plan_cmd(&r, Cmd::Leg).unwrap();
        let route = d.steps().unwrap();
        assert_eq!(route.start, start);
        assert_eq!(route.path.last(), Some(&end));
        assert_eq!((route.path.len(), route.travel), (length, travel));
        assert_eq!(d.plan.total(&r), length);
        let mut spots = Vec::new();
        d.plan.spots(|id, level| spots.push((id, level)));
        assert_eq!(spots.first(), Some(&(end, 4)));
        assert_eq!(spots.len(), length + 1);
    }
}

#[test]
fn synthetic_pick_distinguishes_same_name_nodes_and_rejects_their_gap() {
    for tree in TREES {
        // Entirely synthetic screen coordinates on a negative-origin display.
        let view = registration::View::manual_only((-1920, -180, 1920, 1080));
        let anchor = |id| {
            let (x, y) = registration::position(tree, id).unwrap();
            (
                id,
                -960 + (x * 0.037).round() as i32,
                360 + (y * 0.037).round() as i32,
            )
        };
        let map = view.manual(tree, anchor(703), anchor(327)).unwrap();
        assert_eq!(routes::name(tree, 51369), routes::name(tree, 56061));
        for id in [1207, 51369, 56061, 6544, 56349] {
            assert_eq!(pick_at(tree, &map, map.point(id).unwrap()), Some(id));
        }
        let a = map.point(51369).unwrap();
        let b = map.point(56061).unwrap();
        let gap = ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
        let distance2 = |(x, y): (i32, i32)| (gap.0 - x).pow(2) + (gap.1 - y).pow(2);
        assert_eq!(distance2(a), distance2(b));
        assert!(distance2(a) <= map.pick_radius().pow(2));
        assert_eq!(pick_at(tree, &map, gap), None);
        assert_eq!(pick_at(tree, &map, (100, 100)), None);
    }
}

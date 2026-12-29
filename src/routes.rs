//! Point distances in the selected PoB2 snapshot. Every linked, allocatable
//! main-tree node costs one point. No jewel jumps, ascendancy links, anoints
//! or class-start shortcuts are inferred. Searching from the build uses all
//! allocations as free origins. Measuring between nodes uses only the chosen
//! origin and counts every edge, including steps on the imported build.
use crate::passives::Review;
use flate2::read::ZlibDecoder;
use serde::Deserialize;
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
    io::Read,
    sync::{LazyLock, OnceLock},
};

#[derive(Debug, Clone)]
pub struct Route {
    pub start: u32,
    /// IDs entered in order. Excludes the start and ends at the destination.
    /// Empty when the start is the destination.
    pub path: Vec<u32>,
    pub travel: usize,
    pub small: usize,
}

impl Route {
    /// Count already allocated steps, ignoring the start and duplicate imports.
    pub fn allocated(&self, review: &Review) -> usize {
        self.path
            .iter()
            .filter(|&&id| review.active_nodes.iter().any(|&(owned, _)| owned == id))
            .count()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Bypass {
    Unknown,
    /// The known neighbours remain connected on this tree. This does not
    /// verify a refund, class requirements or a different weapon set.
    Connected,
    /// Disconnects the tree. No short ordinary replacement was verified.
    Required,
    /// New IDs that would reconnect both sides if allocated first.
    Alternative(Vec<u32>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Travel,
    Small,
    Notable,
    Keystone,
    Socket,
}

#[derive(Deserialize)]
struct Packed {
    nodes: HashMap<u32, Entry>,
}
#[derive(Deserialize)]
struct Entry(String, Vec<String>, Vec<u32>, u8);

impl Entry {
    // positions.cjs packs notable=1, keystone=2, artwork or start=4,
    // ascendancy=8. pack.cjs uses kind zero for several different reasons,
    // including normal travel, sockets and class-specific starter bonuses.
    fn classify(&self, flags: u8) -> Option<Kind> {
        if self.2.is_empty() || self.0.trim().is_empty() {
            return None;
        }
        match (flags, self.3, self.0.as_str()) {
            (0, 0, "Attribute") if self.1 == ["+5 to any Attribute"] => Some(Kind::Travel),
            (0, 0, "Jewel Socket") => Some(Kind::Socket),
            (0, 1, _) => Some(Kind::Small),
            (1, 2, _) => Some(Kind::Notable),
            (2, 3, _) => Some(Kind::Keystone),
            // Linked switchable passives use the default name for that ID.
            (0 | 1, 0, label) if !self.1.is_empty() && !label.ends_with("Mastery") => {
                Some(if flags == 1 {
                    Kind::Notable
                } else {
                    Kind::Small
                })
            }
            _ => None,
        }
    }
}

struct Node {
    id: u32,
    label: String,
    kind: Kind,
    edges: Vec<usize>,
    anchor: bool,
    switchable: bool,
}
struct Graph {
    nodes: Vec<Node>,
    targets: Vec<(u32, String)>,
    selectable: OnceLock<Vec<(u32, String)>>,
}

impl Graph {
    fn load(compressed: &[u8], positions: &[u8]) -> Option<Self> {
        let mut json = Vec::new();
        ZlibDecoder::new(compressed).read_to_end(&mut json).ok()?;
        let mut packed: Packed = serde_json::from_slice(&json).ok()?;
        let mut graph = Self {
            nodes: Vec::new(),
            targets: Vec::new(),
            selectable: OnceLock::new(),
        };
        let mut guards = HashSet::new();
        let mut links = Vec::new();
        for row in positions.as_chunks::<11>().0 {
            let id = u16::from_le_bytes([row[0], row[1]]) as u32;
            let entry = packed.nodes.remove(&id)?;
            let flags = row[10];
            if flags & 8 != 0 || (flags & 4 != 0 && !entry.0.ends_with("Mastery")) {
                guards.insert(id);
            }
            let Some(kind) = entry.classify(flags) else {
                continue;
            };
            let label = entry.0.trim().to_owned();
            if kind == Kind::Notable {
                graph.targets.push((id, label.clone()));
            }
            graph.nodes.push(Node {
                id,
                label,
                kind,
                edges: Vec::new(),
                anchor: false,
                switchable: entry.3 == 0 && matches!(kind, Kind::Small | Kind::Notable),
            });
            links.push(entry.2);
        }
        if !packed.nodes.is_empty() || !graph.nodes.windows(2).all(|w| w[0].id < w[1].id) {
            return None;
        }
        for (i, ids) in links.into_iter().enumerate() {
            graph.nodes[i].anchor = ids.iter().any(|id| guards.contains(id));
            let mut edges: Vec<_> = ids
                .into_iter()
                .filter_map(|id| graph.index(id))
                .filter(|&j| j != i)
                .collect();
            edges.sort_unstable();
            edges.dedup();
            graph.nodes[i].edges = edges;
        }
        graph
            .targets
            .sort_by_cached_key(|(id, label)| (label.to_ascii_lowercase(), *id));
        Some(graph)
    }

    fn index(&self, id: u32) -> Option<usize> {
        self.nodes.binary_search_by_key(&id, |n| n.id).ok()
    }

    // Multi-source Dijkstra with lexicographic cost. The final heap key is
    // the sorted node index, making exact ties independent of input order.
    fn search(
        &self,
        starts: impl Iterator<Item = usize>,
        goal: impl Fn(usize) -> bool,
        allowed: impl Fn(usize) -> bool,
        limit: usize,
    ) -> Option<Route> {
        let mut cost = vec![(usize::MAX, usize::MAX); self.nodes.len()];
        let mut parent = vec![usize::MAX; self.nodes.len()];
        let mut queue = BinaryHeap::new();
        for index in starts {
            if cost[index].0 != 0 {
                cost[index] = (0, 0);
                queue.push(Reverse((0, 0, index)));
            }
        }
        while let Some(Reverse((points, travel, index))) = queue.pop() {
            if cost[index] != (points, travel) {
                continue;
            }
            if goal(index) {
                let mut cursor = index;
                let mut path = Vec::with_capacity(points);
                let mut small = 0;
                while parent[cursor] != usize::MAX {
                    path.push(self.nodes[cursor].id);
                    small += usize::from(self.nodes[cursor].kind == Kind::Small);
                    cursor = parent[cursor];
                }
                path.reverse();
                return Some(Route {
                    start: self.nodes[cursor].id,
                    path,
                    travel,
                    small,
                });
            }
            if points >= limit {
                continue;
            }
            for &next in &self.nodes[index].edges {
                let extra = usize::from(self.nodes[next].kind == Kind::Travel);
                let candidate = (points + 1, travel + extra);
                if candidate < cost[next] && allowed(next) {
                    cost[next] = candidate;
                    parent[next] = index;
                    queue.push(Reverse((candidate.0, candidate.1, next)));
                }
            }
        }
        None
    }

    fn bypass(&self, active: &[(u32, String)], id: u32) -> Bypass {
        let Some(skip) = self.index(id) else {
            return Bypass::Unknown;
        };
        let node = &self.nodes[skip];
        if node.anchor || !matches!(node.kind, Kind::Small | Kind::Travel) {
            return Bypass::Unknown;
        }
        // Mark the components touching the omitted node. Other disconnected
        // allocations cannot provide bridges between these components.
        const FREE: u8 = 0;
        const ACTIVE: u8 = 1;
        const FIRST: u8 = 2;
        const SECOND: u8 = 3;
        const OMIT: u8 = 4;
        let mut side = vec![FREE; self.nodes.len()];
        for (key, _) in active {
            if let Some(i) = self.index(*key) {
                side[i] = ACTIVE;
            }
        }
        if side[skip] != ACTIVE {
            return Bypass::Unknown;
        }
        side[skip] = OMIT;
        let mut group = ACTIVE;
        let mut stack = Vec::new();
        for &seed in &node.edges {
            if side[seed] != ACTIVE {
                continue;
            }
            if group == SECOND {
                return Bypass::Required;
            }
            group += 1;
            side[seed] = group;
            stack.push(seed);
            while let Some(here) = stack.pop() {
                for &next in &self.nodes[here].edges {
                    if side[next] == ACTIVE {
                        side[next] = group;
                        stack.push(next);
                    }
                }
            }
        }
        match group {
            ACTIVE => return Bypass::Unknown,
            FIRST => return Bypass::Connected,
            _ => {}
        }
        let seeds = (0..self.nodes.len()).filter(|&i| side[i] == FIRST);
        let connects =
            |i: usize| side[i] == FREE && self.nodes[i].edges.iter().any(|&n| side[n] == SECOND);
        let ordinary = |i: usize| {
            let n = &self.nodes[i];
            side[i] == FREE
                && !n.anchor
                && !n.switchable
                && !matches!(n.kind, Kind::Keystone | Kind::Socket)
        };
        match self.search(seeds, connects, ordinary, 5) {
            Some(route) => Bypass::Alternative(route.path),
            None => Bypass::Required,
        }
    }
}

fn graph(tree: &str) -> Option<&'static Graph> {
    static CURRENT: LazyLock<Option<Graph>> = LazyLock::new(|| {
        Graph::load(
            include_bytes!("../data/passives/1_0.z"),
            include_bytes!("../data/passives/positions-1_0.bin"),
        )
    });
    static PREVIOUS: LazyLock<Option<Graph>> = LazyLock::new(|| {
        Graph::load(
            include_bytes!("../data/passives/0_5.z"),
            include_bytes!("../data/passives/positions-0_5.bin"),
        )
    });
    match tree {
        "1_0" => CURRENT.as_ref(),
        "0_5" => PREVIOUS.as_ref(),
        _ => None,
    }
}

pub fn notables(tree: &str) -> &'static [(u32, String)] {
    graph(tree).map_or(&[], |g| g.targets.as_slice())
}

/// All linked main-tree nodes. Repeated labels retain their distinct IDs.
pub fn selectable(tree: &str) -> &'static [(u32, String)] {
    let Some(g) = graph(tree) else {
        return &[];
    };
    g.selectable
        .get_or_init(|| {
            let mut nodes: Vec<_> = g.nodes.iter().map(|n| (n.id, n.label.clone())).collect();
            nodes.sort_by_cached_key(|(id, label)| (label.to_ascii_lowercase(), *id));
            nodes
        })
        .as_slice()
}

/// Direct, distinct neighbours on the ordinary main tree in ascending ID order.
/// A renderer can draw each undirected connection once by keeping IDs above id.
pub fn linked(tree: &str, id: u32) -> impl Iterator<Item = u32> + 'static {
    let source = graph(tree).and_then(|g| g.index(id).map(|i| (g, i)));
    source.into_iter().flat_map(|(g, i)| {
        g.nodes[i]
            .edges
            .iter()
            // Both snapshots include a raw self-link on Grenade Damage.
            .filter(move |&&j| j != i)
            .map(move |&j| g.nodes[j].id)
    })
}

fn lookup(tree: &str, id: u32) -> Option<&'static Node> {
    let g = graph(tree)?;
    g.nodes.get(g.index(id)?)
}

pub fn name(tree: &str, id: u32) -> Option<&'static str> {
    Some(&lookup(tree, id)?.label)
}

pub fn kind(tree: &str, id: u32) -> &'static str {
    match lookup(tree, id).map(|n| n.kind) {
        Some(Kind::Travel) => "Travel",
        Some(Kind::Small) => "Small",
        Some(Kind::Notable) => "Notable",
        Some(Kind::Keystone) => "Keystone",
        Some(Kind::Socket) => "Socket",
        None => "Other",
    }
}

/// Shortest ordinary path from one specific ID to another. Owned nodes on
/// the way count as steps. Prefer fewer travel nodes among equal distances.
pub fn between(review: &Review, start: u32, target: u32) -> Result<Route, &'static str> {
    let g = graph(&review.tree).ok_or("Unsupported passive tree version.")?;
    let source = g
        .index(start)
        .ok_or("Choose a connected main-tree start node.")?;
    let end = g
        .index(target)
        .ok_or("Choose a connected main-tree destination.")?;
    g.search(std::iter::once(source), |i| i == end, |_| true, usize::MAX)
        .ok_or("No ordinary path between these nodes.")
}

pub fn find(review: &Review, target: u32) -> Result<Route, &'static str> {
    from_allocations(review, &[], target, true)
}

/// Add a waypoint to a hypothetical build. Pass the IDs from every previous
/// path in this plan. Only the returned steps need to be added to the plan.
pub fn extend(review: &Review, planned: &[u32], target: u32) -> Result<Route, &'static str> {
    from_allocations(review, planned, target, false)
}

fn from_allocations(
    review: &Review,
    planned: &[u32],
    target: u32,
    notable_only: bool,
) -> Result<Route, &'static str> {
    let g = graph(&review.tree).ok_or("Unsupported passive tree version.")?;
    let end = if notable_only {
        g.index(target)
            .filter(|&i| g.nodes[i].kind == Kind::Notable)
            .ok_or("Choose a connected main-tree notable.")?
    } else {
        g.index(target)
            .ok_or("Choose a connected main-tree destination.")?
    };
    let mut starts = review
        .active_nodes
        .iter()
        .map(|(id, _)| *id)
        .chain(planned.iter().copied())
        .filter_map(|id| g.index(id))
        .peekable();
    if starts.peek().is_none() {
        return Err("Import a build with allocated main-tree passives.");
    }
    g.search(starts, |i| i == end, |_| true, usize::MAX)
        .ok_or(if notable_only {
            "No ordinary path to this notable."
        } else {
            "No ordinary path to this node."
        })
}

pub fn bypass(tree: &str, active: &[(u32, String)], id: u32) -> Bypass {
    graph(tree).map_or(Bypass::Unknown, |g| g.bypass(active, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSIONS: [&str; 2] = ["1_0", "0_5"];

    fn build(tree: &str, ids: &[u32]) -> Review {
        Review {
            tree: tree.to_owned(),
            // Labels can change in a class variant. Only canonical IDs matter.
            active_nodes: ids.iter().map(|&id| (id, "Saved label".into())).collect(),
            ..Review::default()
        }
    }

    #[test]
    fn map_links_are_bidirectional_sorted_unique_and_between_selectable_nodes() {
        for (tree, edge_count) in [("1_0", 5187), ("0_5", 4737)] {
            let ids: HashSet<_> = selectable(tree).iter().map(|n| n.0).collect();
            let mut edges = 0;
            for &id in &ids {
                let adjacent: Vec<_> = linked(tree, id).collect();
                assert!(!adjacent.is_empty());
                assert!(adjacent.windows(2).all(|w| w[0] < w[1]));
                for other in adjacent {
                    assert_ne!(other, id);
                    assert!(ids.contains(&other));
                    assert!(linked(tree, other).any(|back| back == id));
                    edges += usize::from(other > id);
                }
            }
            assert_eq!(edges, edge_count);
            let g = graph(tree).unwrap();
            assert!(g.nodes.iter().enumerate().all(|(i, n)| !n.edges.contains(&i)));
        }
    }

    #[test]
    fn map_links_skip_artwork_starts_and_self_loops_and_follow_the_selected_version() {
        for tree in VERSIONS {
            let adjacent = |id| linked(tree, id).collect::<Vec<_>>();
            assert_eq!(adjacent(9896), [40006]); // No Life Mastery image.
            assert_eq!(adjacent(44871), [30346, 56216]); // No class start.
            assert_eq!(adjacent(35653), [3717, 65468]); // No self-link.
            assert_eq!(adjacent(56349), [61403]); // A connected keystone.
            for invalid in [292, 54447, 12795, 23710, 3663, 23960, 7855, u32::MAX] {
                assert!(adjacent(invalid).is_empty());
            }
        }
        assert_eq!(linked("1_0", 344).collect::<Vec<_>>(), [34617, 64770]);
        assert_eq!(linked("0_5", 344).next(), None);
        assert_eq!(linked("unknown", 1207).next(), None);
    }

    #[test]
    fn fixed_origin_counts_edges_and_already_allocated_steps_separately() {
        for tree in VERSIONS {
            let review = build(tree, &[1207, 38323, 38323, 27373, 6544]);
            let r = between(&review, 1207, 6544).unwrap();
            assert_eq!(r.start, 1207);
            assert_eq!(r.path, [38323, 22928, 27373, 51369, 56061, 6544]);
            assert_eq!((r.travel, r.small, r.allocated(&review)), (3, 2, 3));
            assert!(find(&review, 6544).unwrap().path.is_empty());
            let empty = build(tree, &[]);
            assert_eq!(between(&empty, 1207, 6544).unwrap().path, r.path);
            assert_eq!(r.allocated(&empty), 0);
            let reverse = between(&review, 6544, 1207).unwrap();
            assert_eq!(reverse.path.len(), r.path.len());
            assert_eq!(reverse.path.last(), Some(&1207));
            let same = between(&review, 56349, 56349).unwrap();
            assert_eq!(same.start, 56349);
            assert!(same.path.is_empty());
            assert_eq!(
                (same.travel, same.small, same.allocated(&review)),
                (0, 0, 0)
            );
        }
    }

    #[test]
    fn selectable_ids_cover_all_kinds_and_keep_repeated_names() {
        for tree in VERSIONS {
            let g = graph(tree).unwrap();
            let choices = selectable(tree);
            let ids: HashSet<_> = choices.iter().map(|(id, _)| *id).collect();
            assert_eq!(choices.len(), g.nodes.len());
            assert_eq!(ids.len(), g.nodes.len());
            assert!(choices
                .iter()
                .map(|(id, s)| (s.to_ascii_lowercase(), *id))
                .is_sorted());
            for (id, label) in choices {
                assert_eq!(name(tree, *id), Some(label.as_str()));
            }
            let review = build(tree, &[]);
            for kind in [
                Kind::Small,
                Kind::Travel,
                Kind::Notable,
                Kind::Keystone,
                Kind::Socket,
            ] {
                let dest = g.nodes.iter().find(|n| n.kind == kind).unwrap();
                let start = g.nodes[dest.edges[0]].id;
                let r = between(&review, start, dest.id).unwrap();
                assert_eq!(r.path, [dest.id]);
                assert_eq!(r.travel, usize::from(kind == Kind::Travel));
                assert_eq!(r.small, usize::from(kind == Kind::Small));
            }
        }
        assert!(selectable("unknown").is_empty());
    }

    #[test]
    fn fixed_endpoints_stay_on_ordinary_links_of_the_selected_tree() {
        for tree in VERSIONS {
            let review = build(tree, &[292, 54447]);
            for id in [292, 54447, 12795, 23710, 3663, 23960, 7855, u32::MAX] {
                assert!(between(&review, id, 1207).is_err());
                assert!(between(&review, 1207, id).is_err());
                assert!(between(&review, id, id).is_err());
            }
            let around_mastery = between(&review, 9896, 58215).unwrap();
            assert_eq!(
                around_mastery.path,
                [40006, 24325, 23825, 11572, 32923, 58215]
            );
            let around_start = between(&review, 44871, 51184).unwrap();
            assert_eq!(around_start.path.len(), 8);
            assert_eq!(around_start.allocated(&review), 0);
        }
        assert_eq!(
            between(&build("1_0", &[]), 64770, 34617).unwrap().path,
            [344, 34617]
        );
        assert_eq!(
            between(&build("0_5", &[]), 64770, 34617)
                .unwrap()
                .path
                .len(),
            6
        );
        assert!(between(&build("unknown", &[]), 64770, 34617).is_err());
    }

    #[test]
    fn waypoint_branches_reuse_the_trunk_and_do_not_change_the_build() {
        for tree in VERSIONS {
            let review = build(tree, &[1207]);
            let mut planned = extend(&review, &[], 6544).unwrap().path;
            assert_eq!(planned, find(&review, 6544).unwrap().path);
            for owned in [1207, 27373, 6544] {
                let r = extend(&review, &planned, owned).unwrap();
                assert_eq!(r.start, owned);
                assert!(r.path.is_empty());
                assert_eq!((r.small, r.travel), (0, 0));
            }
            for branch in [16725, 53405] {
                let r = extend(&review, &planned, branch).unwrap();
                assert_eq!(r.start, 27373);
                assert_eq!(r.path, [branch]);
                assert_eq!(r.allocated(&review), 0);
                planned.extend(r.path);
            }
            assert_eq!(planned.len(), 8);
            assert_eq!(planned.iter().collect::<HashSet<_>>().len(), 8);
            assert_eq!(review.active_nodes.len(), 1);
            assert_eq!(extend(&review, &[], 27373).unwrap().path.len(), 3);
        }
    }

    #[test]
    fn waypoint_sources_include_the_build_and_ignore_unknown_or_forbidden_ids() {
        for tree in VERSIONS {
            let review = build(tree, &[32597]);
            let branch = extend(&review, &[6744, 6744, 54447, u32::MAX], 28950).unwrap();
            assert_eq!(branch.start, 32597);
            assert_eq!(branch.path, [12777, 28950]);
            let empty = build(tree, &[]);
            assert_eq!(extend(&empty, &[1207], 38323).unwrap().path, [38323]);
            assert!(extend(&empty, &[54447, 292, u32::MAX], 6544).is_err());
            assert!(extend(&review, &[1207], 54447).is_err());
        }
        assert!(extend(&build("unknown", &[1207]), &[38323], 6544).is_err());
    }

    #[test]
    fn bundled_main_trees_are_single_undirected_graphs() {
        for (tree, size, targets, travel) in [("1_0", 4467, 1052, 305), ("0_5", 4087, 968, 293)] {
            let g = graph(tree).unwrap();
            assert_eq!(g.nodes.len(), size);
            assert_eq!(notables(tree).len(), targets);
            assert_eq!(
                g.nodes.iter().filter(|n| n.kind == Kind::Travel).count(),
                travel
            );
            let mut seen = HashSet::new();
            let mut stack = vec![0];
            while let Some(i) = stack.pop() {
                if seen.insert(i) {
                    for &other in &g.nodes[i].edges {
                        assert!(g.nodes[other].edges.contains(&i));
                        stack.push(other);
                    }
                }
            }
            assert_eq!(seen.len(), size);
            for (id, label) in notables(tree) {
                assert_eq!(kind(tree, *id), "Notable");
                assert_eq!(name(tree, *id), Some(label.as_str()));
            }
        }
    }

    #[test]
    fn secondary_cost_only_breaks_ties_between_equal_point_routes() {
        for tree in VERSIONS {
            let via_travel = find(&build(tree, &[6744]), 28950).unwrap();
            assert_eq!(via_travel.path, [10156, 28950]);
            assert_eq!(via_travel.travel, 1);
            for ids in [&[6744, 32597][..], &[32597, 6744, 32597][..]] {
                let r = find(&build(tree, ids), 28950).unwrap();
                assert_eq!(r.start, 32597);
                assert_eq!(r.path, [12777, 28950]);
                assert_eq!((r.travel, r.small), (0, 1));
            }
            let shorter = find(&build(tree, &[6744, 50626]), 28950).unwrap();
            assert_eq!(shorter.path, via_travel.path);
        }
    }

    #[test]
    fn count_new_points_only_and_distinguish_attribute_bonuses() {
        for tree in VERSIONS {
            let r = find(&build(tree, &[1207]), 6544).unwrap();
            assert_eq!(r.path, [38323, 22928, 27373, 51369, 56061, 6544]);
            assert_eq!((r.travel, r.small), (3, 2));
            assert_eq!(kind(tree, 364), "Small");
            assert_eq!(name(tree, 364), Some("All Attributes"));
            assert_eq!(kind(tree, 56349), "Keystone");
            let r = find(&build(tree, &[1207, 38323, 22928, 27373]), 6544).unwrap();
            assert_eq!(r.start, 27373);
            assert_eq!(r.path, [51369, 56061, 6544]);
            assert_eq!((r.travel, r.small), (0, 2));
            let done = find(&build(tree, &[56061, 6544]), 6544).unwrap();
            assert_eq!(done.start, 6544);
            assert!(done.path.is_empty());
            assert_eq!((done.travel, done.small), (0, 0));
        }
    }

    #[test]
    fn class_starts_ascendancies_masteries_and_isolated_nodes_are_never_bridges() {
        let invalid = [292, 54447, 12795, 23710, 3663, 23960, 7855, u32::MAX];
        for tree in VERSIONS {
            for id in invalid {
                assert_eq!(kind(tree, id), "Other");
                assert!(name(tree, id).is_none());
                assert!(find(&build(tree, &[1207]), id).is_err());
            }
            assert!(find(&build(tree, &invalid), 6544).is_err());
            assert!(find(&build(tree, &[]), 6544).is_err());
            // The Life Mastery image links both endpoints in the raw graph.
            let r = find(&build(tree, &[9896, 292]), 58215).unwrap();
            assert_eq!(r.path, [40006, 24325, 23825, 11572, 32923, 58215]);
            // The actual notable Temporal Mastery is a valid destination.
            assert_eq!(find(&build(tree, &[17796]), 12412).unwrap().path, [12412]);
            let r = find(&build(tree, &[44871, 54447]), 51184).unwrap();
            assert_eq!(r.start, 44871);
            assert_eq!(r.path.len(), 8);
            assert!(!r.path.contains(&54447));
            for id in [1207, 56349, 65] {
                assert!(find(&build(tree, &[id]), id).is_err());
            }
        }
        assert!(notables("unknown").is_empty());
        assert!(find(&build("unknown", &[1207]), 6544).is_err());
    }

    #[test]
    fn sockets_have_a_real_cost_and_links_are_version_specific() {
        let active = [64770];
        let r = find(&build("1_0", &active), 34617).unwrap();
        assert_eq!(r.path, [344, 34617]);
        assert_eq!(kind("1_0", 344), "Socket");
        assert_eq!((r.travel, r.small), (0, 0));
        let older = find(&build("0_5", &active), 34617).unwrap();
        assert_eq!(older.path, [23039, 7554, 40377, 46318, 32964, 34617]);
        assert_eq!((older.travel, older.small), (0, 5));
    }

    #[test]
    fn identical_display_names_keep_distinct_targets() {
        let matches: Vec<_> = notables("1_0")
            .iter()
            .filter(|(_, label)| label == "Devastation")
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(matches, [1155, 48006]);
        let r = find(&build("1_0", &[1155]), 48006).unwrap();
        assert_eq!(r.path.last(), Some(&48006));
    }

    #[test]
    fn no_bypass_claim_for_an_anchor_an_unallocated_node_or_three_branches() {
        for tree in VERSIONS {
            let check = |ids: &[u32], id| bypass(tree, &build(tree, ids).active_nodes, id);
            assert_eq!(check(&[4739, 18845, 22419], 4739), Bypass::Unknown);
            assert_eq!(check(&[15698, 36504], 65), Bypass::Unknown);
            assert_eq!(check(&[65], 65), Bypass::Unknown);
            assert_eq!(check(&[65, 15698], 65), Bypass::Connected);
            assert_eq!(check(&[51369, 27373, 56061], 51369), Bypass::Required);
            assert_eq!(
                check(&[27373, 16725, 22928, 53405], 27373),
                Bypass::Required
            );
        }
    }

    #[test]
    fn restoring_a_split_needs_the_entire_alternative_first() {
        for tree in VERSIONS {
            let mut ids = vec![65, 15698, 36504];
            let check = |ids: &[u32]| bypass(tree, &build(tree, ids).active_nodes, 65);
            assert_eq!(check(&ids), Bypass::Alternative(vec![55260, 19751, 35618]));
            ids.extend([55260, 19751]);
            assert_eq!(check(&ids), Bypass::Alternative(vec![35618]));
            ids.push(35618);
            assert_eq!(check(&ids), Bypass::Connected);
        }
    }

    // Read the source links and flags directly. This oracle does not use
    // Graph::load, Entry::classify, the production adjacency lists or a heap.
    fn compare_with_breadth_first(tree: &str, bytes: &[u8], coordinates: &[u8], count: usize) {
        use std::collections::VecDeque;
        use std::io::BufReader;

        let data: Packed =
            serde_json::from_reader(BufReader::new(ZlibDecoder::new(bytes))).unwrap();
        let mut flags = vec![u8::MAX; 65536];
        let mut targets = Vec::new();
        for row in coordinates.as_chunks::<11>().0 {
            let id = u16::from_le_bytes([row[0], row[1]]) as u32;
            if row[10] & 12 == 0 && !data.nodes[&id].2.is_empty() {
                flags[id as usize] = row[10];
                if row[10] & 1 != 0 {
                    targets.push(id);
                }
            }
        }
        assert_eq!(targets.len(), count);

        // A FIFO queue finishes the entire preceding layer before visiting
        // the next. Track the full min/max range of travel at minimum depth.
        let roots = [6744_u32, 32597];
        let mut queue = VecDeque::from(roots);
        let mut costs = vec![None; 65536];
        for id in roots {
            costs[id as usize] = Some((0_usize, 0_usize, 0_usize));
        }
        while let Some(id) = queue.pop_front() {
            let (points, lo, hi) = costs[id as usize].unwrap();
            for &next in &data.nodes[&id].2 {
                if flags[next as usize] == u8::MAX {
                    continue;
                }
                let step = usize::from(data.nodes[&next].0 == "Attribute");
                let cost = &mut costs[next as usize];
                if let Some((distance, min, max)) = cost {
                    if *distance == points + 1 {
                        *min = (*min).min(lo + step);
                        *max = (*max).max(hi + step);
                    }
                } else {
                    *cost = Some((points + 1, lo + step, hi + step));
                    queue.push_back(next);
                }
            }
        }
        // Devoted Protector has two equal-length approaches from these
        // allocations, one through a travel node and one through a small.
        assert_eq!(costs[28950], Some((2, 0, 1)));
        let review = build(tree, &roots);
        for target in targets {
            let route = find(&review, target).unwrap();
            let (points, best, _) = costs[target as usize].unwrap();
            assert_eq!(route.path.len(), points, "{tree} to {target}");
            assert_eq!(route.travel, best, "{tree} to {target}");
            assert!(roots.contains(&route.start));
            let mut previous = route.start;
            let (mut small, mut travel) = (0, 0);
            for (offset, &id) in route.path.iter().enumerate() {
                assert!(data.nodes[&previous].2.contains(&id));
                assert!(data.nodes[&id].2.contains(&previous));
                assert_ne!(flags[id as usize], u8::MAX);
                // Every prefix must be shortest and cannot revisit a node.
                assert_eq!(costs[id as usize].unwrap().0, offset + 1);
                match data.nodes[&id].0.as_str() {
                    "Attribute" => travel += 1,
                    "Jewel Socket" => {}
                    _ if flags[id as usize] == 0 => small += 1,
                    _ => {}
                }
                previous = id;
            }
            assert_eq!(previous, target);
            assert_eq!((route.small, route.travel), (small, travel));
        }
    }

    #[test]
    fn compare_all_main_tree_notables_against_unweighted_distances() {
        compare_with_breadth_first(
            "1_0",
            include_bytes!("../data/passives/1_0.z"),
            include_bytes!("../data/passives/positions-1_0.bin"),
            1052,
        );
        compare_with_breadth_first(
            "0_5",
            include_bytes!("../data/passives/0_5.z"),
            include_bytes!("../data/passives/positions-0_5.bin"),
            968,
        );
    }

    #[test]
    fn sampled_two_sided_bypasses_match_bounded_flood_fill() {
        use std::collections::VecDeque;

        for tree in VERSIONS {
            let g = graph(tree).unwrap();
            let mut checked = 0;
            for (skip, node) in g
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.kind == Kind::Small && n.edges.len() == 2 && !n.anchor)
                .step_by(11)
            {
                checked += 1;
                let (a, b) = (node.edges[0], node.edges[1]);
                let active = build(tree, &[g.nodes[a].id, node.id, g.nodes[b].id]);
                let ordinary = |i: usize| {
                    let n = &g.nodes[i];
                    i != skip
                        && i != a
                        && i != b
                        && !n.anchor
                        && !n.switchable
                        && matches!(n.kind, Kind::Small | Kind::Travel | Kind::Notable)
                };
                let mut seen = HashSet::from([a]);
                let mut queue = VecDeque::from([(a, 0)]);
                let mut best = None;
                while let Some((here, steps)) = queue.pop_front() {
                    if g.nodes[here].edges.contains(&b) {
                        best = Some(steps);
                        break;
                    }
                    if steps < 5 {
                        for &next in &g.nodes[here].edges {
                            if ordinary(next) && seen.insert(next) {
                                queue.push_back((next, steps + 1));
                            }
                        }
                    }
                }
                match bypass(tree, &active.active_nodes, node.id) {
                    Bypass::Unknown => panic!("Unrecognised connector {}", node.id),
                    Bypass::Connected => assert_eq!(best, Some(0)),
                    Bypass::Required => assert!(best.is_none()),
                    Bypass::Alternative(path) => {
                        assert_eq!(Some(path.len()), best);
                        let mut previous = a;
                        for id in path {
                            let i = g.index(id).unwrap();
                            assert!(ordinary(i) && g.nodes[previous].edges.contains(&i));
                            previous = i;
                        }
                        assert!(g.nodes[previous].edges.contains(&b));
                    }
                }
            }
            assert!(checked > 100);
        }
    }
}

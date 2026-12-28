//! Each explicit price or DPS shortcut owns at most one game clipboard read.
use std::time::{Duration, Instant};
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) enum Route {
    Price(bool),
    Weapon,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Target {
    pub game: isize,
    pub cursor: (i32, i32),
    pub sequence: u32,
}

// Only the original Alt keys may transition from down to up. A replacement
// modifier, clipboard change, or movement invalidates the gesture permanently.
#[derive(Clone, Copy)]
struct Waiting {
    target: Target,
    held_alt: u8,
    route: Route,
    deadline: Instant,
}
#[derive(Default)]
pub(super) struct ReleaseGate(Option<Waiting>);
impl ReleaseGate {
    pub fn pending(&self) -> bool {
        self.0.is_some()
    }
    pub fn begin(&mut self, route: Route, target: Target, alt: u8, now: Instant) -> Option<Route> {
        self.0 = None;
        if alt == 0 {
            return Some(route);
        }
        if route != Route::Price(false) {
            self.0 = Some(Waiting {
                target,
                held_alt: alt,
                route,
                deadline: now + Duration::from_millis(1200),
            });
        }
        None
    }
    pub fn observe(&mut self, target: Target, alt: u8, now: Instant) -> Option<Route> {
        let mut waiting = self.0.take()?;
        if target != waiting.target || now >= waiting.deadline || alt & !waiting.held_alt != 0 {
            return None;
        }
        if alt == 0 {
            return Some(waiting.route);
        }
        waiting.held_alt = alt;
        self.0 = Some(waiting);
        None
    }
}

struct Request {
    origin: isize,
    baseline: u32,
    route: Route,
    deadline: Instant,
    previous: Option<String>,
}

#[derive(Default)]
pub(super) struct Capture(Option<Request>);
impl Capture {
    pub fn busy(&self) -> bool {
        self.0.is_some()
    }
    pub fn request(
        &mut self,
        origin: isize,
        baseline: u32,
        route: Route,
        previous: Option<String>,
        now: Instant,
    ) {
        self.0 = Some(Request {
            origin,
            baseline,
            route,
            deadline: now + Duration::from_millis(650),
            previous,
        });
    }
    pub fn ready(&mut self, origin: isize, seq: u32, now: Instant) -> bool {
        let Some(p) = self.0.as_ref() else {
            return false;
        };
        if origin == 0 || origin != p.origin || now >= p.deadline {
            self.0 = None;
            return false;
        }
        seq != p.baseline
    }
    pub fn finish(&mut self, text: &str) -> Option<(Route, Option<String>)> {
        let p = self.0.take()?;
        let item = text.trim_start_matches('\u{feff}');
        (item.starts_with("Item Class: ") || item.starts_with("Rarity: "))
            .then_some((p.route, p.previous))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const STONE: &str = "Item Class: Waystones\r\nRarity: Rare\r\nWaystone (Tier 15)";
    #[test]
    fn alt_release_is_one_gesture_at_the_original_item() {
        let t = Target {
            game: 7,
            cursor: (-101, 300),
            sequence: 41,
        };
        let mut gate = ReleaseGate::default();
        let now = Instant::now();
        assert_eq!(
            gate.begin(Route::Price(false), t, 0, now),
            Some(Route::Price(false))
        );
        assert!(!gate.pending());
        for route in [Route::Price(true), Route::Weapon] {
            for held in [1, 2, 3] {
                assert_eq!(gate.begin(route, t, held, now), None);
                assert!(gate.pending());
                assert_eq!(gate.observe(t, held, now), None);
                if held == 3 {
                    assert_eq!(gate.observe(t, 2, now), None);
                }
                assert_eq!(gate.observe(t, 0, now), Some(route));
                assert_eq!(gate.observe(t, 0, now), None);
                assert_eq!(gate.begin(route, t, 0, now), Some(route));
            }
            for (sample, alt, ms) in [
                (Target { game: 17, ..t }, 0, 10),
                (
                    Target {
                        cursor: (-100, 300),
                        ..t
                    },
                    1,
                    10,
                ),
                (Target { sequence: 42, ..t }, 0, 20),
                (t, 2, 20),
                (t, 0, 1200),
            ] {
                gate.begin(route, t, 1, now);
                assert_eq!(
                    gate.observe(sample, alt, now + Duration::from_millis(ms)),
                    None
                );
                assert!(!gate.pending());
                assert_eq!(gate.observe(t, 0, now), None);
            }
        }
    }
    #[test]
    fn ordinary_ctrl_c_never_arms_a_read() {
        let mut c = Capture::default();
        for seq in 0..200 {
            assert!(!c.ready(1, seq, Instant::now()));
        }
        assert!(c.finish(STONE).is_none());
    }
    #[test]
    fn one_result_per_press_after_busy_clipboard() {
        let now = Instant::now();
        for route in [Route::Price(false), Route::Price(true), Route::Weapon] {
            let mut c = Capture::default();
            c.request(17, u32::MAX, route, Some("previous".into()), now);
            assert!(!c.ready(17, u32::MAX, now));
            for ms in (0..300).step_by(40) {
                assert!(c.ready(17, 0, now + Duration::from_millis(ms)));
            }
            assert_eq!(c.finish(STONE), Some((route, Some("previous".into()))));
            assert!(!c.ready(17, 0, now));
            assert!(!c.ready(17, 1, now));
            assert!(c.finish(STONE).is_none());
        }
    }
    #[test]
    fn focus_and_timeout_cancel_stale_copies() {
        let now = Instant::now();
        for (origin, ms) in [(0, 0), (4, 0), (1, 700)] {
            let mut c = Capture::default();
            c.request(1, 10, Route::Price(false), None, now);
            assert!(!c.ready(origin, 11, now + Duration::from_millis(ms)));
            assert!(!c.busy());
            assert!(c.finish(STONE).is_none());
        }
    }
    #[test]
    fn non_item_text_consumes_the_request() {
        let mut c = Capture::default();
        let now = Instant::now();
        c.request(1, 1, Route::Weapon, None, now);
        assert!(c.ready(1, 2, now));
        assert!(c.finish("chat").is_none());
        assert!(!c.ready(1, 3, now));
    }
}

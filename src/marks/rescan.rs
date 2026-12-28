//! Explicit tree rescans run on the existing 40 ms UI timer. A mouse press
//! may arrive while the click surface owns focus. Neither a stale HWND nor an
//! empty foreground during activation is evidence that the sample is ready.
use super::*;

#[link(name = "dwmapi")]
extern "system" {
    fn DwmFlush() -> i32;
}

#[derive(Default)]
pub(super) struct Scan {
    attempt: u32,
    waiting: Option<Instant>,
    status: String,
}
impl Scan {
    pub(super) fn abort(&mut self) {
        if self.waiting.take().is_some() {
            self.status = "PAUSED".into();
        }
    }
    pub(super) fn reset_label(&mut self) {
        self.status.clear();
        self.waiting = None;
    }
    pub(super) fn heading(&self) -> Option<String> {
        if self.status.is_empty() {
            return None;
        }
        Some(format!("SCAN {}  ·  {}", self.attempt, self.status))
    }
    fn begin(&mut self, now: Instant) {
        self.attempt = self.attempt.saturating_add(1);
        self.waiting = Some(now);
        self.status = "SCANNING…".into();
    }
    fn advance(&mut self, now: Instant, eligible: bool, focused: bool, released: bool) -> bool {
        let Some(t) = self.waiting else {
            return false;
        };
        let elapsed = now.saturating_duration_since(t);
        if !eligible {
            self.abort();
            return false;
        }
        if elapsed > Duration::from_millis(1600) {
            self.waiting = None;
            self.status = if !released {
                "RELEASE MOUSE"
            } else {
                "FOCUS LOST"
            }
            .into();
            return false;
        }
        if elapsed < Duration::from_millis(95) || !focused || !released {
            return false;
        }
        self.waiting = None;
        true
    }
}
impl App {
    pub(super) fn request_tree_scan(&mut self) {
        self.end_pick();
        self.note.clear();
        self.hud.scan.begin(Instant::now());
        self.draw();
        self.restore_game_focus();
    }
    pub(crate) fn rescan_tick(&mut self, fg: HWND) -> bool {
        if self.hud.scan.waiting.is_none() {
            return false;
        }
        let eligible = self.visible
            && self.attached
            && self.hud.tree
            && !self.paused
            && self.page == Page::Inspect
            && (fg.is_null() || fg == self.hwnd || fg == self.origin);
        let ready = fg == self.origin && host::game_active();
        let released = unsafe {
            GetAsyncKeyState(i32::from(VK_LBUTTON)) >= 0
                && GetAsyncKeyState(i32::from(VK_RBUTTON)) >= 0
        };
        if !self
            .hud
            .scan
            .advance(Instant::now(), eligible, ready, released)
        {
            if self.hud.scan.waiting.is_none() {
                self.draw();
                return false;
            }
            // Keep the old projection suspended while the sample settles.
            // Re-read the game rectangle when the scan is ready.
            return true;
        }
        let Some(rect) = game_rect(self.origin) else {
            self.hud.scan.status = "WINDOW LOST".into();
            self.draw();
            return true;
        };
        self.scan_passives(self.origin, rect, true);
        true
    }
    pub(super) fn scan_passives(
        &mut self,
        origin: HWND,
        rect: (i32, i32, i32, i32),
        refresh: bool,
    ) {
        let resume = if refresh { self.tree_choices() } else { None };
        let attempt = if refresh { self.hud.scan.attempt } else { 1 };
        let had_plan = refresh && self.hud.tree && !self.hud.confirm && self.hud.distance.is_some();
        if refresh {
            // Keep the old session until a verified replacement is ready.
            self.hud.badges.clear();
            if !self.hwnd.is_null() {
                unsafe {
                    ShowWindow(self.hwnd, SW_HIDE);
                }
            }
        } else {
            self.hide();
        }
        // Wait for the compositor to remove the panel and all old rings.
        // No screenshots are taken on the timer outside a requested scan.
        unsafe {
            DwmFlush();
        }
        let read = treeview::scan();
        let mut replacement = Hud {
            tree: true,
            rect,
            ..Hud::default()
        };
        replacement.scan.attempt = attempt;
        let failure = match read {
            Ok(v) => {
                replacement.view = Some(v);
                ""
            }
            Err(reason) => reason,
        };
        replacement.confirm = replacement.view.is_none() && !had_plan;
        replacement.prepare(&self.profile);
        if !host::game_active()
            || unsafe { GetForegroundWindow() } != origin
            || game_rect(origin) != Some(rect)
        {
            if refresh {
                self.tree_moved();
                self.hud.scan.status = "INTERRUPTED".into();
                if !self.hwnd.is_null() && unsafe { GetForegroundWindow() } == origin {
                    self.draw();
                    unsafe {
                        ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    }
                } else {
                    self.paused = true;
                    self.lost_focus = true;
                }
            }
            return;
        }
        if attempt > 1 {
            replacement.scan.status = if !failure.is_empty() {
                failure
            } else if self.profile.review.is_none() {
                "IMPORT BUILD"
            } else if replacement.map.is_some() {
                "TREE MATCHED"
            } else if self
                .profile
                .review
                .as_ref()
                .is_some_and(|r| r.active_nodes.len() < 9)
            {
                "TOO FEW NODES"
            } else {
                "NO MATCH"
            }
            .into();
        }
        self.hud = replacement;
        self.hud.pending = resume;
        let scroll = self.resume_tree_choices();
        self.inspect_page(Page::Inspect);
        if scroll > 0 {
            self.scroll = scroll.min(self.path_scroll_limit());
            self.draw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_and_delayed_foreground_are_both_required_once() {
        let mut s = Scan::default();
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        s.begin(t);
        assert!(!s.advance(at(5), true, true, true));
        assert!(!s.advance(at(140), true, true, false));
        assert!(!s.advance(at(210), true, false, true));
        assert!(s.advance(at(370), true, true, true));
        assert!(!s.advance(at(420), true, true, true));
        s.begin(at(500));
        assert!(s.heading().unwrap().contains("2"));
        assert!(s.advance(at(720), true, true, true));
    }
    #[test]
    fn aborted_scans_never_capture_after_unrelated_focus_or_timeout() {
        let mut s = Scan::default();
        let t = Instant::now();
        for (eligible, focus, released, message) in [
            (false, true, true, "PAUSED"),
            (true, false, true, "FOCUS LOST"),
            (true, true, false, "RELEASE MOUSE"),
        ] {
            s.begin(t);
            assert!(!s.advance(t + Duration::from_secs(2), eligible, focus, released));
            assert!(s.heading().unwrap().contains(message));
            assert!(!s.advance(t + Duration::from_secs(3), true, true, true));
        }
    }
}

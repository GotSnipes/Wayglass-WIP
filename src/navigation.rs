//! One history per opening. Revisiting an ancestor removes the loop.
use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};
#[derive(Clone, Copy)]
pub(super) struct Location {
    page: Page,
    detail: Option<usize>,
    scroll: usize,
    swap: bool,
    price_key: Option<u64>,
}
impl App {
    // Repeated names and bases can have different modifier lists. Identify
    // the tooltip without retaining another copy of the clipboard payload.
    fn price_key(&self) -> Option<u64> {
        let item = self.item.as_ref()?;
        let mut key = DefaultHasher::new();
        (&self.inspect_text, &item.name, &item.base).hash(&mut key);
        Some(key.finish())
    }
    fn restore_price_scroll(&mut self, location: Location) {
        // scroll(0) also routes to offers or listings based on the mouse.
        // Restore only the filter list, leaving any live results untouched.
        self.scroll = match &self.item {
            Some(item) if location.price_key == self.price_key() => {
                location.scroll.min(item.rows.len().saturating_sub(5))
            }
            _ => 0,
        };
    }
    pub(super) fn return_to_check(&mut self) {
        let previous = self
            .history
            .iter()
            .find(|loc| loc.page == Page::Check)
            .copied();
        self.change(Page::Check);
        if let Some(location) = previous {
            self.restore_price_scroll(location);
        }
    }
    pub(super) fn record_page(&mut self, next: Page) {
        if let Some(i) = self.history.iter().position(|x| x.page == next) {
            self.history.truncate(i);
        } else if next != self.page && self.page != Page::Card {
            self.history.push(Location {
                page: self.page,
                detail: self.detail,
                scroll: self.scroll,
                swap: self.return_to_swap,
                price_key: if self.page == Page::Check {
                    self.price_key()
                } else {
                    None
                },
            });
        }
    }
    pub(super) fn has_swap_history(&self) -> bool {
        self.history.iter().any(|loc| loc.page == Page::Swap)
    }
    pub(super) fn reset_build_locations(&mut self) {
        for loc in &mut self.history {
            if matches!(
                loc.page,
                Page::Gear | Page::Swap | Page::Tree | Page::Plan | Page::Defence
            ) {
                loc.detail = None;
                loc.scroll = 0;
            }
        }
    }
    pub(super) fn inspect_change(&mut self, page: Page) {
        // show() deliberately starts a new shortcut session. Retain navigation
        // only across a deliberate in-panel resize to/from the compact overlay.
        let history = std::mem::take(&mut self.history);
        self.inspect_page(page);
        self.history = history;
        self.draw();
    }
    pub(super) fn previous(&mut self) {
        if self.stash_back() {
            return;
        }
        if self.page == Page::Check && !matches!(self.live, listings::State::Inactive) {
            self.toggle_live(false);
            return;
        }
        if self.page == Page::Gear && self.detail.take().is_some() {
            self.scroll = 0;
            return;
        }
        let Some(prev) = self.history.pop() else {
            return;
        };
        if prev.page == Page::Inspect || self.page == Page::Inspect {
            self.inspect_change(prev.page);
        } else {
            self.change_inner(prev.page);
        }
        self.return_to_swap = prev.swap && self.candidate.is_some();
        if prev.page == Page::Swap {
            self.compare_candidate();
        }
        self.detail = prev.detail;
        self.scroll = prev.scroll;
        // Clamp old scroll offsets to the current list (plan entries can change).
        if self.page == Page::Check {
            self.restore_price_scroll(prev);
        } else {
            self.scroll(0);
        }
        self.hot = Act::Noop;
    }
}

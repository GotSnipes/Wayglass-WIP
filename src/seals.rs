//! Alpha-composited buttons and distinct hover states.
use crate::paint::Canvas;
pub fn pin(locked: bool, hover: bool) -> &'static str {
    match (locked, hover) {
        (true, true) => "pinnedhot",
        (true, false) => "pinned",
        (false, true) => "pinhot",
        _ => "pin",
    }
}
pub fn draw(c: &Canvas, x: i32, y: i32, w: i32, h: i32, kind: usize, state: usize) {
    let sprite = match (kind, state) {
        (3, 2) => "pinpressed",
        (3, 3) => "pindisabled",
        (3, _) => pin(false, state == 1),
        (4, 1) => "closehover",
        (4, 2) => "closepressed",
        (4, 3) => "closedisabled",
        (4, _) => "cross",
        _ => return,
    };
    c.image(sprite, (x, y, w, h))
}

//! Select the stash square on a frozen, local game frame. All pointer input
//! uses logical panel coordinates. Only a completed grid leaves the picker.
use super::*;

const WELL: Box4 = (19, 204, 450, 310);
type Point = (i32, i32);

pub(super) struct Picker {
    frame: Frame,
    image: Box4,
    selected: Option<Grid>,
    anchor: Option<Point>,
    down: bool,
    cursor: Option<Point>,
}

impl Picker {
    pub(super) fn new(frame: Frame, old: Option<Grid>) -> Self {
        let (x, y, width, height) = WELL;
        let mut image = (x, y, 0, 0);
        let mut selected = None;
        // Bound both the GDI read and all later coordinate products.
        if (640..=10240).contains(&frame.w)
            && (450..=4320).contains(&frame.h)
            && frame.bytes.len() == frame.w * frame.h * 4
        {
            let (w, h) = (frame.w as i32, frame.h as i32);
            let dx = width.min((height * w + h / 2) / h);
            let dy = height.min((width * h + w / 2) / w);
            image = (x + (width - dx) / 2, y + (height - dy) / 2, dx, dy);
            selected = old.filter(|&g| valid_grid(g, w, h));
        }
        Self {
            frame,
            image,
            selected,
            anchor: None,
            down: false,
            cursor: None,
        }
    }

    pub(super) fn dragging(&self) -> bool {
        self.down
    }

    pub(super) fn selection(&self) -> Option<Grid> {
        self.selected.filter(|_| self.anchor.is_none())
    }

    pub(super) fn cancel_drag(&mut self) {
        self.down = false;
        self.anchor = None;
        self.cursor = None;
    }

    pub(super) fn press(&mut self, p: Point) -> bool {
        if self.down || !hit(self.image, p) {
            return false;
        }
        self.anchor.get_or_insert(p);
        self.cursor = Some(p);
        self.down = true;
        true
    }

    pub(super) fn motion(&mut self, p: Point) -> bool {
        if self.anchor.is_none() {
            return false;
        }
        let next = hit(self.image, p).then_some(p);
        let changed = next != self.cursor;
        self.cursor = next;
        changed
    }

    pub(super) fn release(&mut self, p: Point) -> bool {
        if !self.down {
            return false;
        }
        self.down = false;
        if !hit(self.image, p) {
            self.cancel_drag();
            return true;
        }
        self.cursor = Some(p);
        if let Some((x, y)) = self.anchor {
            if (p.0 - x).abs().max((p.1 - y).abs()) <= 3 {
                // A stationary press marks the first corner for two-click selection.
                return true;
            }
            self.selected = self.square((x, y), p).filter(|&g| self.valid(g, (x, y), p));
        }
        self.cancel_drag();
        true
    }

    // Map the last on-image pixel to the far boundary. This also lets a
    // square flush with the left or bottom edge be selected without overshoot.
    fn source(&self, p: Point) -> Point {
        let (x, y, w, h) = self.image;
        (
            ((p.0 - x) * self.frame.w as i32 + (w - 1) / 2) / (w - 1),
            ((p.1 - y) * self.frame.h as i32 + (h - 1) / 2) / (h - 1),
        )
    }

    fn square(&self, a: Point, b: Point) -> Option<Grid> {
        let (x, y) = self.source(a);
        let (u, v) = self.source(b);
        let dx = (x - u).abs();
        let dy = (y - v).abs();
        let d = ((dx + dy + 1) / 2)
            .min(if u < x { x } else { self.frame.w as i32 - x })
            .min(if v < y { y } else { self.frame.h as i32 - y });
        (d > 0).then_some((
            if u < x { x - d } else { x },
            if v < y { y - d } else { y },
            d,
        ))
    }

    fn valid(&self, g: Grid, a: Point, b: Point) -> bool {
        let (x, y) = self.source(a);
        let (u, v) = self.source(b);
        valid_grid(g, self.frame.w as i32, self.frame.h as i32)
            && ((x - u).abs() - (y - v).abs()).abs() <= g.2 / 12
    }

    pub(super) fn draw(&self, c: &mut Canvas) {
        c.fill(WELL, 0x080706);
        let (left, top, width, height) = self.image;
        if width == 0 {
            return;
        }
        let (w, h) = (self.frame.w as i32, self.frame.h as i32);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let r = c.rect(self.image);
        // SAFETY: new validated this exact top-down 32-bit buffer. Its owner
        // outlives this synchronous copy to the existing offscreen canvas.
        unsafe {
            StretchDIBits(
                c.dc,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                0,
                0,
                w,
                h,
                self.frame.bytes.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
        let (grid, color) = if let Some((x, y)) = self.anchor {
            let a = (x, y);
            let b = self.cursor.unwrap_or(a);
            let Some(g) = self.square(a, b) else {
                let (x, y) = (
                    x.clamp(left + 3, left + width - 4),
                    y.clamp(top + 3, top + height - 4),
                );
                c.fill((x - 3, y - 3, 7, 7), DARK);
                c.frame((x - 2, y - 2, 5, 5), GOLD);
                return;
            };
            (g, if self.valid(g, a, b) { GOLD } else { RED })
        } else if let Some(g) = self.selected {
            (g, GREEN)
        } else {
            return;
        };
        let (x, y, d) = grid;
        let px = |i| left + (i * (width - 1) + w / 2) / w;
        let py = |i| top + (i * (height - 1) + h / 2) / h;
        let (l, t, r, b) = (px(x), py(y), px(x + d), py(y + d));
        if r - l < 7 || b - t < 7 {
            c.frame((l, t, r - l + 1, b - t + 1), color);
            return;
        }
        c.frame((l, t, r - l + 1, b - t + 1), DARK);
        c.frame((l + 1, t + 1, r - l - 1, b - t - 1), color);
        c.frame((l + 2, t + 2, r - l - 3, b - t - 3), DARK);
        for x in [l, r - 4] {
            for y in [t, b - 4] {
                c.fill((x, y, 5, 5), DARK);
                c.fill((x + 1, y + 1, 3, 3), color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker(old: Option<Grid>) -> Picker {
        Picker::new(
            Frame {
                w: 900,
                h: 600,
                bytes: vec![0; 900 * 600 * 4],
            },
            old,
        )
    }

    #[test]
    fn drag_in_each_direction_or_click_twice() {
        let mut p = picker(None);
        assert_eq!(p.image, (19, 209, 450, 300));
        let mut expected = None;
        for (a, b) in [
            ((29, 249), (209, 429)),
            ((209, 429), (29, 249)),
            ((209, 249), (29, 429)),
            ((29, 429), (209, 249)),
        ] {
            for click in [false, true] {
                assert!(p.press(a));
                assert!(p.dragging());
                assert_eq!(p.selection(), None);
                if click {
                    assert!(p.release(a));
                    assert!(!p.dragging());
                    assert!(p.motion(b));
                    assert!(p.press(b));
                }
                assert!(p.release(b));
                let (x, y, d) = p.selection().unwrap();
                assert!((x - 20).abs() <= 1 && (y - 80).abs() <= 1 && (d - 360).abs() <= 1);
                assert_eq!(*expected.get_or_insert((x, y, d)), (x, y, d));
            }
        }
    }

    #[test]
    fn excludes_letterboxing_bad_dimensions_and_pointer_outliers() {
        let old = Some((10, 15, 400));
        let mut p = picker(old);
        for point in [(20, 205), (19, 509), (469, 300), (i32::MIN, i32::MAX)] {
            assert!(!p.press(point));
            assert!(p.press((100, 300)));
            assert!(p.release(point));
            assert_eq!(p.selection(), old);
        }
        assert!(p.press((30, 220)));
        p.cancel_drag();
        assert!(!p.release((200, 390)));
        assert_eq!(p.selection(), old);
        assert!(p.press((30, 220)));
        assert!(p.release((280, 230)));
        assert_eq!(p.selection(), None);
        assert!(p.press((30, 220)));
        assert!(p.release((60, 250)));
        assert_eq!(p.selection(), None);
        for w in [900, usize::MAX] {
            let mut p = Picker::new(
                Frame {
                    w,
                    h: 600,
                    bytes: vec![],
                },
                old,
            );
            assert!(!p.press((50, 250)));
            assert_eq!(p.selection(), None);
        }
    }

    #[test]
    fn selection_at_frame_edge_replaces_old_grid() {
        let mut p = picker(Some((10, 15, 400)));
        assert!(p.press((468, 508)));
        assert!(p.motion((338, 378)));
        assert!(p.release((338, 378)));
        let (x, y, d) = p.selection().unwrap();
        assert_eq!((x + d, y + d), (900, 600));
        assert!(valid_grid((x, y, d), 900, 600));
    }
}

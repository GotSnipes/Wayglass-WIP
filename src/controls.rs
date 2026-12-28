// Shared plates. The texture sheet contains four rows of 320 x 64 RGB pixels.
// Only the middle stretches. Each corner is scaled uniformly in both axes.
use crate::paint::Canvas;
use std::{cell::RefCell, collections::HashMap};
use windows_sys::Win32::Graphics::Gdi::*;
#[path = "seals.rs"]
pub mod seals;
const W: usize = 320;
const H: usize = 64;
type Key = (usize, usize, usize, usize, usize);
thread_local! {
 static TILES:RefCell<HashMap<Key,Vec<u8>>>=RefCell::new(HashMap::new());
 static SHEET:Vec<u8>={
 let mut r=png::Decoder::new(&include_bytes!("../art/Plates.png")[..]).read_info().unwrap();
 let mut v=vec![0;r.output_buffer_size()];
 let f=r.next_frame(&mut v).unwrap();
 assert_eq!((f.width,f.height,f.color_type),(320,256,png::ColorType::Rgb));
 v
 };
}
fn axis(i: usize, n: usize, m: usize, cap: usize, factor: f64) -> f64 {
    let a = cap as f64 * factor;
    let x = i as f64;
    if x <= a {
        x / factor
    } else if x >= n as f64 - a {
        m as f64 - (n - i) as f64 / factor
    } else {
        cap as f64 + (x - a) * (m - 2 * cap) as f64 / (n as f64 - 2. * a)
    }
}
fn raster((w, h, kind, state, dpi): Key, sheet: &[u8]) -> Vec<u8> {
    let row = match (kind, state) {
        (0, 1) => 1,
        (1, _) => 2,
        (2, _) => 3,
        _ => 0,
    };
    let scale = (dpi as f64 / 1000.).min(h as f64 / 22.).min(w as f64 / 36.) * 0.44;
    let mut dst = vec![0; w * h * 4];
    let map = |count, len, cap| {
        (0..=count)
            .map(|i| axis(i, count, len, cap, scale).clamp(0., len as f64))
            .collect::<Vec<_>>()
    };
    let xs = map(w, W, 32);
    let ys = map(h, H, 14);
    for y in 0..h {
        for x in 0..w {
            let (l, r, t, b) = (xs[x], xs[x + 1], ys[y], ys[y + 1]);
            let mut rgb = [0.; 3];
            for j in t.floor() as usize..b.ceil() as usize {
                let dy = b.min((j + 1) as f64) - t.max(j as f64);
                for i in l.floor() as usize..r.ceil() as usize {
                    let k = ((row * H + j) * W + i) * 3;
                    let weight = dy * (r.min((i + 1) as f64) - l.max(i as f64));
                    for c in 0..3 {
                        rgb[c] += weight * sheet[k + c] as f64;
                    }
                }
            }
            for v in &mut rgb {
                *v /= (r - l) * (b - t);
            }
            let edge = x.min(w - 1 - x).min(y.min(h - 1 - y)) as f64 * 1000. / dpi as f64;
            let gray = (rgb[0] + 2. * rgb[1] + rgb[2]) / 4.;
            for c in 0..3 {
                let val = match (kind, state) {
                    (2, 1 | 2) if edge < 2. => {
                        rgb[c] * 1.20
                            + if state == 2 {
                                [83., 58., 24.][c]
                            } else {
                                [38., 28., 12.][c]
                            }
                    }
                    (1, 1) => rgb[c] * 1.17 + 5.,
                    (_, 2) if kind != 2 => {
                        rgb[c] * 0.67 + if y > h / 2 && edge < 2. { 32. } else { 0. }
                    }
                    (_, 3) => gray * 0.44 + rgb[c] * 0.13 + 4.,
                    _ => rgb[c],
                };
                dst[4 * (y * w + x) + 2 - c] = val.round() as u8;
            }
        }
    }
    dst
}
pub fn draw(c: &Canvas, x: i32, y: i32, w: i32, h: i32, kind: usize, state: usize) {
    if kind >= 3 {
        return seals::draw(c, x, y, w, h, kind, state);
    }
    let r = c.rect((x, y, w, h));
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if !(1..=2048).contains(&w) || !(1..=256).contains(&h) {
        return;
    }
    let key = (
        w as usize,
        h as usize,
        kind,
        state,
        (c.scale * 1000.).round().max(1.) as usize,
    );
    TILES.with(|cache| {
        let mut tiles = cache.borrow_mut();
        if tiles.len() >= 128 && !tiles.contains_key(&key) {
            tiles.clear();
        }
        let pixels = tiles
            .entry(key)
            .or_insert_with(|| SHEET.with(|s| raster(key, s)));
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        // Same-size top-down copy, no device interpolation or second resampling.
        unsafe {
            StretchDIBits(
                c.dc,
                r.left,
                r.top,
                w,
                h,
                0,
                0,
                w,
                h,
                pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    });
}

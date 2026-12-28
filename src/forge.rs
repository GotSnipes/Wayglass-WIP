//! Inventory surfaces. The grain is generated once and shared at every scale.
use super::*;
use std::sync::LazyLock;
use windows_sys::Win32::Graphics::Gdi::*;

const WIDTH: i32 = 450;
const HEIGHT: i32 = 96;
const INK: u32 = 0x080b0e;

// Recessed gunmetal, tempered steel, and brass inlay.
static METAL: LazyLock<[Vec<u32>; 3]> = LazyLock::new(|| {
    let bases = [[13, 13, 14], [21, 20, 18], [49, 40, 23]];
    bases.map(|base| {
        let mut seed = 721u32;
        let mut grain = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 28) as i32 - 8
        };
        let mut pixels = Vec::with_capacity((WIDTH * HEIGHT) as usize);
        for y in 0..HEIGHT {
            let brush = grain() / 3;
            let slope = (HEIGHT / 2 - y) / 6;
            for x in 0..WIDTH {
                let light = (88 - (x - 94 + y / 2).abs()).max(0) / 9;
                let edge = x.min(WIDTH - 1 - x).min(y * 3).min((HEIGHT - 1 - y) * 3);
                let hollow = (36 - edge).max(0) * 2 / 3;
                let pit = if grain() == -8 { grain() * 2 } else { 0 };
                let v = slope / 2 + brush + light / 2 + grain() / 2 + pit / 2 - hollow / 2;
                let [r, g, b] = base.map(|n| (n + v).clamp(0, 255) as u32);
                pixels.push((r << 16) | (g << 8) | b);
            }
        }
        pixels
    })
});

fn metal(c: &Canvas, area: Box4, tone: usize) {
    blit(c, area, &METAL[tone], WIDTH, HEIGHT);
}
fn blit(c: &Canvas, area: Box4, pixels: &[u32], width: i32, height: i32) {
    assert_eq!(pixels.len(), (width * height) as usize);
    let rect = c.rect(area);
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    // SAFETY: the source is a fixed, top-down width × height 32-bit DIB.
    // GDI copies it into the existing offscreen canvas without retaining it.
    unsafe {
        StretchDIBits(
            c.dc,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            0,
            0,
            width,
            height,
            pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

pub(crate) fn plate(c: &Canvas, b: Box4, tone: usize) {
    let (x, y, w, h) = b;
    metal(c, b, tone);
    // Deepest occlusion at the top of each recess. The lower lip catches
    // warm reflected light. Keep the middle of the slot almost black.
    let (outer, bevel, rim, reflected) = match tone {
        2 => (0x5b4024, 0x937750, 0xb39661, 0x785e39),
        1 => (0x28221b, 0x756346, 0x948266, 0x4a3e2c),
        _ => (0x181713, 0x38342b, 0x605542, 0x332f25),
    };
    c.frame(b, 0x060505);
    c.frame((x + 1, y + 1, w - 2, h - 2), outer);
    c.frame((x + 2, y + 2, w - 4, h - 4), bevel);
    c.frame((x + 3, y + 3, w - 6, h - 6), 0x080705);
    c.fill((x + 4, y + 4, w - 8, 2), 0x070706);
    c.fill((x + 4, y + h - 3, w - 8, 1), rim);
    c.fill((x + 3, y + h - 2, w - 6, 1), reflected);
    c.fill((x + w - 3, y + 5, 1, h - 10), reflected);
    if tone != 0 {
        for (u, dx) in [(x + 2, 1), (x + w - 3, -1)] {
            for (v, dy) in [(y + 2, 1), (y + h - 3, -1)] {
                for (j, len) in [8, 5, 3, 2, 2, 1, 1, 1].into_iter().enumerate() {
                    let start = if dx > 0 { u } else { u - len + 1 };
                    c.fill(
                        (start, v + dy * j as i32, len, 1),
                        if j < 2 { bevel } else { outer },
                    );
                }
                c.fill((u + dx, v + dy, 1, 1), rim);
                c.fill((u + 2 * dx, v + 2 * dy, 1, 1), 0x201911);
                c.fill((u + 3 * dx, v + 3 * dy, 1, 1), reflected);
            }
        }
    }
}

pub(crate) fn row(c: &Canvas, b: Box4, index: usize) {
    c.image(if index % 2 == 0 { "row0" } else { "row1" }, b);
}

pub(crate) fn bar(c: &Canvas, b: Box4) {
    c.image("frieze", b);
}
pub(crate) fn band(c: &mut Canvas, y: i32, left: &str, right: &str) {
    bar(c, (19, y, 450, 25));
    c.text(left, (56, y + 1, 216, 25), 12, INK, 4);
    c.text(left, (56, y, 216, 25), 12, GOLD, 4);
    c.text(right, (274, y, 158, 25), 12, DUST, 2);
}

pub(crate) fn tab(c: &mut Canvas, b: Box4, name: &str, on: bool, hot: bool) {
    let (x, y, w, h) = b;
    c.image(
        if on {
            "cast-active"
        } else if hot {
            "cast-hover"
        } else {
            "cast-tab"
        },
        b,
    );
    let area = (x + 7, y + 1, w - 14, h - 2);
    let size = (11..=13)
        .rev()
        .find(|&n| c.fits(name, area, n, 5))
        .unwrap_or(11);
    c.text(name, (x + 7, y + 2, w - 14, h - 2), size, INK, 5);
    c.text(name, area, size, if on || hot { GOLD } else { FG }, 5);
}

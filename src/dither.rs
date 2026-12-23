//! Turns a wallpaper into a dithered, limited-palette version of itself.

use image::imageops::{self, FilterType};
use image::{Rgb, RgbImage};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    Fine,
    Coarse,
    Scatter,
}

impl Pattern {
    pub const ALL: [Pattern; 3] = [Pattern::Coarse, Pattern::Fine, Pattern::Scatter];
    pub fn label(self) -> &'static str {
        match self {
            Pattern::Coarse => "Coarse",
            Pattern::Fine => "Fine",
            Pattern::Scatter => "Scatter",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Colors {
    /// Fixed palette, ordered dark to light.
    Fixed(&'static str, &'static [[u8; 3]]),
    /// This many colors taken from the image.
    Own(&'static str, usize),
}

pub const COLORS: [Colors; 7] = [
    Colors::Own("From image, 4", 4),
    Colors::Own("From image, 8", 8),
    Colors::Fixed("Black and white", &[[0, 0, 0], [255, 255, 255]]),
    Colors::Fixed("Pocket green", &[[24, 40, 28], [52, 92, 58], [128, 160, 74], [198, 212, 134]]),
    Colors::Fixed("Amber tube", &[[20, 8, 0], [122, 62, 0], [255, 176, 0]]),
    Colors::Fixed("Blue desktop", &[[0, 0, 34], [0, 85, 170], [255, 136, 0], [255, 255, 255]]),
    Colors::Fixed("Magenta and cyan", &[[0, 0, 0], [214, 40, 190], [60, 214, 224], [255, 255, 255]]),
];

impl Colors {
    pub fn label(self) -> &'static str {
        match self {
            Colors::Fixed(l, _) | Colors::Own(l, _) => l,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    pub colors: Colors,
    pub pattern: Pattern,
    /// Size of one dither pixel in output pixels.
    pub pixel: u32,
    /// -5 to 5.
    pub contrast: i32,
}

impl Default for Recipe {
    fn default() -> Self {
        Recipe { colors: COLORS[0], pattern: Pattern::Coarse, pixel: 4, contrast: 1 }
    }
}

const B4: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

/// Threshold in 0..1 for a Bayer matrix of side 4 or 8.
pub fn bayer(x: u32, y: u32, side: u32) -> f32 {
    let b4 = |x: u32, y: u32| B4[((y & 3) * 4 + (x & 3)) as usize] as f32;
    if side == 4 {
        (b4(x, y) + 0.5) / 16.0
    } else {
        let q = [0.0, 2.0, 3.0, 1.0][(((y >> 2) & 1) * 2 + ((x >> 2) & 1)) as usize];
        (b4(x, y) * 4.0 + q + 0.5) / 64.0
    }
}

fn dist(a: [f32; 3], b: [u8; 3]) -> f32 {
    let d = [a[0] - b[0] as f32, a[1] - b[1] as f32, a[2] - b[2] as f32];
    // rough perceptual weights
    d[0] * d[0] * 0.30 + d[1] * d[1] * 0.59 + d[2] * d[2] * 0.11
}

fn nearest(c: [f32; 3], pal: &[[u8; 3]]) -> [u8; 3] {
    *pal.iter().min_by(|a, b| dist(c, **a).total_cmp(&dist(c, **b))).unwrap()
}

/// Median cut, then the mean of each box.
pub fn palette_of(img: &RgbImage, n: usize) -> Vec<[u8; 3]> {
    let small = imageops::thumbnail(img, img.width().clamp(1, 96), img.height().clamp(1, 96));
    let mut boxes = vec![small.pixels().map(|p| p.0).collect::<Vec<_>>()];
    let spread = |b: &[[u8; 3]]| {
        (0..3)
            .map(|c| {
                let (lo, hi) = b.iter().fold((255, 0), |(lo, hi), p| (p[c].min(lo), p[c].max(hi)));
                (u8::saturating_sub(hi, lo), c)
            })
            .max()
            .unwrap()
    };
    while boxes.len() < n {
        let Some((at, (range, ch))) = boxes.iter().map(|b| spread(b)).enumerate().max_by_key(|x| x.1.0) else { break };
        if range == 0 {
            break;
        }
        let mut b = boxes.swap_remove(at);
        b.sort_by_key(|p| p[ch]);
        // split where the channel value changes, so both halves are non-empty and distinct
        let mid = b[b.len() / 2][ch];
        let mut cut = b.partition_point(|p| p[ch] < mid);
        if cut == 0 {
            cut = b.partition_point(|p| p[ch] <= mid);
        }
        let hi = b.split_off(cut);
        boxes.push(b);
        boxes.push(hi);
    }
    let mut pal: Vec<[u8; 3]> = boxes
        .iter()
        .map(|b| {
            let s = b.iter().fold([0u64; 3], |s, p| [s[0] + p[0] as u64, s[1] + p[1] as u64, s[2] + p[2] as u64]);
            s.map(|x| (x / b.len() as u64) as u8)
        })
        .collect();
    pal.sort_by_key(|p| p[0] as u32 * 3 + p[1] as u32 * 6 + p[2] as u32);
    pal
}

/// One output pixel per dither pixel.
pub fn dither(src: &RgbImage, r: &Recipe) -> RgbImage {
    let (w, h) = src.dimensions();
    let k = 1.0 + r.contrast as f32 * 0.15;
    let level = |v: f32| ((v - 128.0) * k + 128.0).clamp(0.0, 255.0);
    let own;
    let pal: &[[u8; 3]] = match r.colors {
        Colors::Fixed(_, p) => p,
        Colors::Own(_, n) => {
            own = palette_of(src, n);
            &own
        }
    };
    // Fixed palettes run dark to light, so they are matched on brightness: hue would
    // otherwise collapse most photos to one or two entries.
    let ramp = matches!(r.colors, Colors::Fixed(..));
    let mut buf: Vec<[f32; 3]> = src
        .pixels()
        .map(|p| {
            if ramp {
                [level(p[0] as f32 * 0.30 + p[1] as f32 * 0.59 + p[2] as f32 * 0.11); 3]
            } else {
                p.0.map(|v| level(v as f32))
            }
        })
        .collect();
    let steps = (pal.len() - 1).max(1) as f32;
    let spread = if ramp { 255.0 / steps } else { 420.0 / pal.len() as f32 };
    let mut out = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let at = (y * w + x) as usize;
            let mut c = buf[at];
            if r.pattern != Pattern::Scatter {
                let t = bayer(x, y, if r.pattern == Pattern::Coarse { 4 } else { 8 }) - 0.5;
                c = c.map(|v| v + t * spread);
            }
            let (px, err) = if ramp {
                let i = (c[0] / 255.0 * steps).round().clamp(0.0, steps);
                (pal[(i as usize).min(pal.len() - 1)], [c[0] - i * 255.0 / steps; 3])
            } else {
                let p = nearest(c, pal);
                (p, [c[0] - p[0] as f32, c[1] - p[1] as f32, c[2] - p[2] as f32])
            };
            out.put_pixel(x, y, Rgb(px));
            if r.pattern == Pattern::Scatter {
                for (dx, dy, f) in [(1i64, 0, 7.0), (-1, 1, 3.0), (0, 1, 5.0), (1, 1, 1.0)] {
                    let (nx, ny) = (x as i64 + dx, y + dy);
                    if nx >= 0 && nx < w as i64 && ny < h {
                        let b = &mut buf[(ny * w) as usize + nx as usize];
                        for c in 0..3 {
                            b[c] += err[c].clamp(-128.0, 128.0) * f / 16.0;
                        }
                    }
                }
            }
        }
    }
    out
}

/// Full-size result: shrink, dither, then blow every pixel up to a crisp square.
pub fn render(src: &RgbImage, r: &Recipe) -> RgbImage {
    let (w, h) = src.dimensions();
    let p = r.pixel.max(1);
    let small = imageops::resize(src, w.div_ceil(p), h.div_ceil(p), FilterType::Triangle);
    let d = dither(&small, r);
    RgbImage::from_fn(w, h, |x, y| *d.get_pixel(x / p, y / p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn gradient() -> RgbImage {
        RgbImage::from_fn(97, 61, |x, y| Rgb([(x * 2) as u8, (y * 4) as u8, 90]))
    }

    #[test]
    fn output_keeps_size_and_only_uses_the_palette() {
        for colors in COLORS {
            for pattern in Pattern::ALL {
                let r = Recipe { colors, pattern, pixel: 4, contrast: 0 };
                let out = render(&gradient(), &r);
                assert_eq!(out.dimensions(), (97, 61));
                let used: HashSet<_> = out.pixels().map(|p| p.0).collect();
                let max = match colors {
                    Colors::Fixed(_, p) => {
                        assert!(used.iter().all(|c| p.contains(c)));
                        p.len()
                    }
                    Colors::Own(_, n) => n,
                };
                assert!(used.len() >= 2 && used.len() <= max, "{} {pattern:?}: {}", colors.label(), used.len());
            }
        }
    }

    #[test]
    fn flat_and_tiny_images_do_not_break() {
        for (w, h) in [(1, 1), (3, 200), (50, 50)] {
            let img = RgbImage::from_pixel(w, h, Rgb([10, 10, 10]));
            for colors in COLORS {
                assert_eq!(render(&img, &Recipe { colors, pixel: 16, ..Default::default() }).dimensions(), (w, h));
            }
        }
    }

    #[test]
    fn grey_dithers_to_half_coverage() {
        let img = RgbImage::from_pixel(64, 64, Rgb([128, 128, 128]));
        for pattern in Pattern::ALL {
            let d = dither(&img, &Recipe { colors: COLORS[2], pattern, pixel: 1, contrast: 0 });
            let white = d.pixels().filter(|p| p[0] == 255).count();
            assert!((1900..2200).contains(&white), "{pattern:?} {white}");
        }
    }
}

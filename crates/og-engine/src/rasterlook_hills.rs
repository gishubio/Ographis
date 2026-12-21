//! Heights drawn as on old maps: hachures in rows from one contour to the next, and hills as
//! little pictures seen from the side (molehills).

use crate::model::Grid;

/// Heights of a grid read at places of the picture, between the cells, in pixels: x east and
/// y south from the west and north edge `origin`, pixels `px` wide.
struct Heights<'a> {
    g: &'a Grid,
    origin: [f64; 2],
    px: f64,
}

impl Heights<'_> {
    /// The height at a place of the picture, None outside the grid or where it has none.
    fn at(&self, x: f64, y: f64) -> Option<f64> {
        let gt = self.g.geotransform;
        let (mx, my) = (self.origin[0] + x * self.px, self.origin[1] - y * self.px);
        let (c, r) = ((mx - gt[0]) / gt[1] - 0.5, (my - gt[3]) / gt[5] - 0.5);
        let (c0, r0) = (c.floor(), r.floor());
        let (fx, fy) = (c - c0, r - r0);
        let (w, h) = (self.g.width as i64, self.g.height as i64);
        let cell = |c: i64, r: i64| -> Option<f64> {
            let (c, r) = (c.clamp(0, w - 1), r.clamp(0, h - 1));
            let v = self.g.values[(r * w + c) as usize];
            (!v.is_nan()).then_some(v as f64)
        };
        if c < -0.5 || r < -0.5 || c > w as f64 - 0.5 || r > h as f64 - 0.5 {
            return None;
        }
        let (c0, r0) = (c0 as i64, r0 as i64);
        let (a, b, d, e) = (cell(c0, r0)?, cell(c0 + 1, r0)?, cell(c0, r0 + 1)?, cell(c0 + 1, r0 + 1)?);
        Some((a * (1.0 - fx) + b * fx) * (1.0 - fy) + (d * (1.0 - fx) + e * fx) * fy)
    }

    /// The fall of the ground at a place, in metres per metre, east and south.
    fn slope(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let step = (self.g.geotransform[1].abs() / self.px).max(1.0);
        let gx = (self.at(x + step, y)? - self.at(x - step, y)?) / (2.0 * step * self.px);
        let gy = (self.at(x, y + step)? - self.at(x, y - step)?) / (2.0 * step * self.px);
        Some((gx, gy))
    }
}

/// A round number near `v`: 1, 2, 2.5 or 5 times a power of ten.
fn round_step(v: f64) -> f64 {
    if v <= 0.0 || !v.is_finite() {
        return 1.0;
    }
    let p = 10f64.powf(v.log10().floor());
    let f = v / p;
    p * [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().find(|s| f <= *s * 1.2).unwrap_or(10.0)
}

/// Hachures in rows, as they were engraved: from points along each contour, a stroke down the
/// fall line to the next contour below, closer together and thicker where the ground is
/// steeper, with a little room between the rows. The contours are about `row` pixels apart
/// where the slope is middling. Each stroke as its points in pixels, and its steepness from
/// 0 to 1.
pub fn hachure_rows(g: &Grid, origin: [f64; 2], px: f64, size: (usize, usize), row: f32) -> Vec<(Vec<[f32; 2]>, f32)> {
    let gt = g.geotransform;
    if gt[1] == 0.0 || gt[5] == 0.0 || g.width < 3 || g.height < 3 || px <= 0.0 {
        return Vec::new();
    }
    let hs = Heights { g, origin, px };
    let (w, h) = (size.0 as f64, size.1 as f64);
    // The middling slope of the ground that is steep enough for hachures sets the height
    // between the rows.
    const LEAST: f64 = 0.12;
    let mut slopes = Vec::new();
    let probe = 6.0;
    let mut y = probe / 2.0;
    while y < h {
        let mut x = probe / 2.0;
        while x < w {
            if let Some((gx, gy)) = hs.slope(x, y) {
                let s = gx.hypot(gy);
                if s > LEAST {
                    slopes.push(s);
                }
            }
            x += probe;
        }
        y += probe;
    }
    if slopes.is_empty() {
        return Vec::new();
    }
    slopes.sort_by(f64::total_cmp);
    let middling = slopes[slopes.len() / 2];
    let dz = round_step(middling * row as f64 * px);
    // Seeds just under each contour, on a fine lattice, thinned so that they are closer where
    // the ground is steeper.
    let fine = (row as f64 / 4.0).max(1.5);
    let near = |t: f64| row as f64 * (0.46 - 0.24 * t);
    let cell = row as f64;
    let (cols, rows) = ((w / cell).ceil() as usize + 1, (h / cell).ceil() as usize + 1);
    let mut taken: Vec<Vec<(f64, f64)>> = vec![Vec::new(); cols * rows];
    let mut out = Vec::new();
    let mut y = fine / 2.0;
    while y < h {
        let mut x = fine / 2.0;
        while x < w {
            let here = (x, y);
            x += fine;
            let (Some(z), Some((gx, gy))) = (hs.at(here.0, here.1), hs.slope(here.0, here.1)) else { continue };
            let s = gx.hypot(gy);
            if s <= LEAST {
                continue;
            }
            // Just under a contour: within the fall over about one step of the lattice.
            let level = (z / dz).ceil() * dz;
            if level - z > s * fine * px * 0.75 {
                continue;
            }
            let t = (s.atan() / 0.9).min(1.0);
            let (ci, ri) = ((here.0 / cell) as usize, (here.1 / cell) as usize);
            let d = near(t);
            let crowded = (ri.saturating_sub(1)..=(ri + 1).min(rows - 1))
                .flat_map(|r| (ci.saturating_sub(1)..=(ci + 1).min(cols - 1)).map(move |c| r * cols + c))
                .any(|k| taken[k].iter().any(|p| (p.0 - here.0).hypot(p.1 - here.1) < d));
            if crowded {
                continue;
            }
            taken[ri * cols + ci].push(here);
            // Down the fall line to a little above the next contour.
            let stop = level - dz * 0.82;
            let (mut cx, mut cy) = here;
            let mut pts = vec![[cx as f32, cy as f32]];
            let mut steep = 0.0;
            let mut n = 0;
            let step = 0.8;
            for _ in 0..(row as usize * 4) {
                let Some((gx, gy)) = hs.slope(cx, cy) else { break };
                let s = gx.hypot(gy);
                if s < LEAST * 0.6 {
                    break;
                }
                cx -= gx / s * step;
                cy -= gy / s * step;
                steep += s;
                n += 1;
                match hs.at(cx, cy) {
                    Some(z) if z > stop => {}
                    _ => break,
                }
                if n % 3 == 0 {
                    pts.push([cx as f32, cy as f32]);
                }
            }
            pts.push([cx as f32, cy as f32]);
            if n >= 2 {
                out.push((pts, ((steep / n as f64).atan() / 0.9).min(1.0) as f32));
            }
        }
        y += fine;
    }
    out
}

/// A hill seen from the side, as on an old map: where it stands on the picture (the middle
/// of its foot), how wide and how high it is in pixels, and how high the ground is there
/// from 0 to 1 among the heights of the grid.
#[derive(Debug, Clone, Copy)]
pub struct Hill {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub high: f32,
}

/// Hills over the higher ground of a grid, on a staggered lattice `every` pixels apart: the
/// higher the ground, the larger the hill. In the order to draw them, from the north, so that
/// those in front cover those behind.
pub fn molehills(g: &Grid, origin: [f64; 2], px: f64, size: (usize, usize), every: f32) -> Vec<Hill> {
    let gt = g.geotransform;
    if gt[1] == 0.0 || gt[5] == 0.0 || g.width < 3 || g.height < 3 || px <= 0.0 {
        return Vec::new();
    }
    let hs = Heights { g, origin, px };
    let mut values: Vec<f32> = g.values.iter().copied().filter(|v| !v.is_nan()).collect();
    if values.is_empty() {
        return Vec::new();
    }
    values.sort_by(f32::total_cmp);
    // From the middle of the land to its heights.
    let (lo, hi) = (values[values.len() / 2] as f64, values[values.len() * 995 / 1000] as f64);
    if hi <= lo {
        return Vec::new();
    }
    let step = every.max(8.0) as f64;
    let mut out = Vec::new();
    let mut row = 0;
    let mut y = step * 0.5;
    while y < size.1 as f64 + step {
        let shift = if row % 2 == 1 { step / 2.0 } else { 0.0 };
        let mut x = step * 0.25 + shift;
        while x < size.0 as f64 {
            // A little off the lattice, by the place, so that the hills are not in lines.
            let jx = ((x * 12.9898 + y * 78.233).sin() * 43758.5453).fract() * step * 0.3;
            let jy = ((x * 39.346 + y * 11.135).sin() * 24634.6345).fract() * step * 0.2;
            let (hx, hy) = (x + jx, y + jy);
            x += step;
            let Some(z) = hs.at(hx, hy) else { continue };
            let t = (z - lo) / (hi - lo);
            if t < 0.12 {
                continue;
            }
            let t = t.min(1.0) as f32;
            let width = step as f32 * (0.75 + 0.5 * t);
            out.push(Hill { x: hx as f32, y: hy as f32, width, height: width * (0.32 + 0.45 * t), high: t });
        }
        y += step * 0.55;
        row += 1;
    }
    out.sort_by(|a, b| a.y.total_cmp(&b.y));
    out
}

//! The finer look of a rendered scene, as on a photo rather than a drawing: what surfaces
//! are made of (roof tiles, sheet metal, brick, wooden boards, plaster, concrete, paint),
//! edges rounded so that they catch the light, glass with a dim room behind it, a lawn with
//! a strip of gravel around the buildings and woods on the horizon, a denoiser that smooths
//! what few rays leave grainy, and the finish of a photo: a glow around the brightest parts,
//! a little more depth and a darker rim.

use super::*;

// ---------- What surfaces are made of ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Make {
    None,
    Tiles,
    Sheet,
    Brick,
    Boards,
    Plaster,
    Concrete,
    Paint,
}

/// What a material is made of: by its name, which for IFC is the class (IfcRoof, IfcWall…),
/// and otherwise by how the surface lies and its colour.
pub(super) fn make_of(name: &str, albedo: V3, n: V3) -> Make {
    let l = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| l.contains(w));
    let up = n[2].abs();
    let sloped = up > 0.15 && up < 0.97;
    // Trees are not buildings: their crowns would otherwise be roofs of tiles where they slope.
    if has(&["glass", "glas", "pane", "leaves", "needles", "trunk", "blossom", "branches", "bark", "foliage"]) {
        return Make::None;
    }
    if has(&["brick", "tegel", "masonry", "murverk"]) {
        return Make::Brick;
    }
    if has(&["wood", "timber", "trä", "panel", "cladding", "board", "door", "dörr", "deck"]) {
        return Make::Boards;
    }
    if has(&["metal", "steel", "stål", "plåt", "zinc", "zink", "copper", "koppar", "alumin", "railing"]) {
        return Make::Sheet;
    }
    // A sloping surface of anything else is a roof, as a slab of IFC laid as one.
    if sloped {
        return roof_by_colour(albedo);
    }
    if has(&["roof", "tak", "tile", "pann"]) {
        return if sloped {
            roof_by_colour(albedo)
        } else if up >= 0.97 {
            Make::Concrete
        } else {
            Make::Plaster
        };
    }
    if has(&["concrete", "betong", "slab", "footing", "stair", "column", "beam", "plate", "kerb"]) {
        return Make::Concrete;
    }
    if has(&["plaster", "puts", "render", "stucco", "wall", "vägg", "covering", "facade"]) {
        return if up < 0.5 { Make::Plaster } else { Make::Concrete };
    }
    if has(&["paint", "frame", "karm", "window", "trim", "member"]) {
        return Make::Paint;
    }
    if sloped {
        return roof_by_colour(albedo);
    }
    if up < 0.5 {
        Make::Plaster
    } else {
        Make::Concrete
    }
}

/// A sloping roof: red, brown or black are tiles, other colours sheet metal.
fn roof_by_colour(c: V3) -> Make {
    let warm = c[0] > c[1] * 1.3 && c[0] > c[2] * 1.3;
    let dark = c.iter().all(|v| *v < 0.06);
    if warm || dark {
        Make::Tiles
    } else {
        Make::Sheet
    }
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

/// The make at a place on a surface: its colour, the normal tilted by its relief, and how
/// much more it shines. `base` is the foot of the object, for the splashes at the bottom of
/// a wall.
pub(super) fn detail(make: Make, p: V3, n: V3, albedo: V3, base: f32) -> (V3, V3, f32) {
    if make == Make::None {
        return (albedo, n, 0.0);
    }
    // Along the surface: u across, v up it (along the slope of a roof, up a wall).
    let (hu, hv) = if n[2].abs() > 0.97 {
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
    } else {
        let h = norm(cross([0.0, 0.0, 1.0], n));
        (h, norm(cross(n, h)))
    };
    let (u, v) = (dot(p, hu), dot(p, hv));
    let tilt = |du: f32, dv: f32| norm(add(n, add(mul(hu, du), mul(hv, dv))));
    let wash = |k: f32| albedo.map(|c| (c * k).min(0.95));
    match make {
        Make::Tiles => {
            // Rows of tiles up the slope, each row offset by half a tile, each tile rounded
            // across and its lower end standing out over the row below.
            let row = (v / 0.33).floor();
            let fv = fract(v / 0.33);
            let along = u / 0.24 + 0.5 * (row.rem_euclid(2.0));
            let (tile, fu) = (along.floor(), fract(along));
            let tone = 0.86 + 0.26 * hash01(tile as i32 as u32, row as i32 as u32, 11) + 0.08 * (fbm(u * 0.4, v * 0.4, 2) - 0.5);
            let du = 0.32 * (2.0 * std::f32::consts::PI * fu).sin();
            let (dv, shade) = if fv < 0.06 { (-0.55, 0.55 + 6.0 * fv) } else { (0.06, 1.0) };
            (wash(tone * shade), tilt(du, dv), 0.02)
        }
        Make::Sheet => {
            // Standing seams every 55 cm, a little sheen.
            let fu = fract(u / 0.55) * 0.55;
            let du = if fu < 0.02 {
                0.7
            } else if fu > 0.53 {
                -0.7
            } else {
                0.0
            };
            let tone = 0.95 + 0.1 * fbm(u * 0.3, v * 0.3, 2);
            (wash(tone), tilt(du, 0.0), 0.12)
        }
        Make::Brick => {
            // Bricks of 25 by 6.5 cm in courses offset by half a brick, in mortar.
            let (course, length) = (0.077, 0.262);
            let row = (v / course).floor();
            let fv = fract(v / course) * course;
            let along = u / length + 0.5 * row.rem_euclid(2.0);
            let fu = fract(along) * length;
            if fv < 0.012 || fu < 0.012 {
                // Mortar, light grey, set back a little: darker along its top.
                let k = if fv < 0.012 && fv > 0.008 { 0.75 } else { 0.95 };
                return ([0.42 * k, 0.40 * k, 0.37 * k], n, 0.0);
            }
            let tone = 0.78 + 0.38 * hash01(along.floor() as i32 as u32, row as i32 as u32, 23) + 0.1 * (fbm(u * 9.0, v * 9.0, 2) - 0.5);
            (wash(tone), n, 0.0)
        }
        Make::Boards => {
            // Upright boards 14.5 cm wide, a dark gap between them, the grain along them.
            let w = 0.145;
            let board = (u / w).floor();
            let fu = fract(u / w) * w;
            if fu < 0.006 {
                return (wash(0.4), n, 0.0);
            }
            let du = if fu < 0.016 {
                0.35
            } else if fu > w - 0.01 {
                -0.35
            } else {
                0.0
            };
            let grain = fbm(u * 30.0, v * 1.2 + board * 7.0, 3);
            let tone = 0.88 + 0.2 * hash01(board as i32 as u32, 3, 31) + 0.16 * (grain - 0.5);
            (wash(tone), tilt(du, 0.0), 0.0)
        }
        Make::Plaster => {
            // A fine, uneven surface, cloudy in tone, and the splashes at the foot of the wall.
            let du = (fbm(u * 7.0, v * 7.0, 2) - 0.5) * 0.12;
            let dv = (fbm(u * 7.0 + 31.0, v * 7.0 - 17.0, 2) - 0.5) * 0.12;
            let mut tone = 0.94 + 0.1 * fbm(u * 0.6, v * 0.6, 3);
            let up = p[2] - base;
            if (0.0..0.45).contains(&up) && n[2].abs() < 0.5 {
                tone *= 0.86 + 0.14 * (up / 0.45) + 0.04 * fbm(u * 3.0, up * 6.0, 2);
            }
            (wash(tone), tilt(du, dv), 0.0)
        }
        Make::Concrete => {
            let tone = 0.88 + 0.18 * fbm(u * 0.9, v * 0.9, 3) + 0.06 * (value_noise(u * 25.0, v * 25.0) - 0.5);
            let du = (value_noise(u * 12.0, v * 12.0) - 0.5) * 0.06;
            (wash(tone), tilt(du, 0.0), 0.0)
        }
        Make::Paint => (wash(0.97 + 0.06 * fbm(u * 2.0, v * 2.0, 2)), n, 0.04),
        Make::None => (albedo, n, 0.0),
    }
}

// ---------- Rounded edges ----------

/// For each triangle and each of its three edges (from corner k to the next), where the
/// edge is a sharp one: the normal of the neighbour, and its corner off the edge.
pub(super) struct Creases {
    pub at: Vec<[u32; 3]>,
    pub list: Vec<(V3, V3)>,
}

/// Finds the edges where two triangles meet at an angle of more than 30°.
pub(super) fn creases(tris: &[[V3; 3]], skip: &dyn Fn(usize) -> bool) -> Creases {
    use std::collections::HashMap;
    let key = |p: V3| p.map(|c| (c * 1e4).round() as i64);
    let corners = |k: usize| {
        let [p0, e1, e2] = tris[k];
        [p0, add(p0, e1), add(p0, e2)]
    };
    // The triangles at each edge, by its two corners rounded to a tenth of a millimetre.
    type Corner = [i64; 3];
    let mut edges: HashMap<(Corner, Corner), Vec<(u32, u8)>> = HashMap::new();
    for k in 0..tris.len() {
        if skip(k) {
            continue;
        }
        let c = corners(k);
        for j in 0..3 {
            let (a, b) = (key(c[j]), key(c[(j + 1) % 3]));
            edges.entry(if a < b { (a, b) } else { (b, a) }).or_default().push((k as u32, j as u8));
        }
    }
    let mut at = vec![[u32::MAX; 3]; tris.len()];
    let mut list = Vec::new();
    for sharing in edges.values() {
        if sharing.len() != 2 {
            continue;
        }
        let (a, b) = (sharing[0], sharing[1]);
        let n_of = |k: u32| {
            let [_, e1, e2] = tris[k as usize];
            norm(cross(e1, e2))
        };
        let (na, nb) = (n_of(a.0), n_of(b.0));
        if dot(na, nb).abs() > 0.866 || !na.iter().chain(nb.iter()).all(|c| c.is_finite()) {
            continue;
        }
        // The corner of each that is not on the edge.
        let off = |t: (u32, u8)| corners(t.0 as usize)[(t.1 as usize + 2) % 3];
        at[a.0 as usize][a.1 as usize] = list.len() as u32;
        list.push((nb, off(b)));
        at[b.0 as usize][b.1 as usize] = list.len() as u32;
        list.push((na, off(a)));
    }
    Creases { at, list }
}

/// The normal near a sharp outer edge, turned towards that of the face beyond it, so that
/// the edge looks rounded over `r` and catches the light as real edges do.
pub(super) fn rounded(c: &Creases, k: usize, tri: [V3; 3], wgt: [f32; 3], n: V3, r: f32) -> V3 {
    let Some(at) = c.at.get(k) else { return n };
    if at.iter().all(|i| *i == u32::MAX) || r <= 0.0 {
        return n;
    }
    let [p0, e1, e2] = tri;
    let corners = [p0, add(p0, e1), add(p0, e2)];
    let twice_area = {
        let x = cross(e1, e2);
        dot(x, x).sqrt()
    };
    let centre = mul(add(corners[0], add(corners[1], corners[2])), 1.0 / 3.0);
    let mut out = n;
    for j in 0..3 {
        if at[j] == u32::MAX {
            continue;
        }
        let edge = sub(corners[(j + 1) % 3], corners[j]);
        let len = dot(edge, edge).sqrt().max(1e-6);
        let dist = wgt[(j + 2) % 3] * twice_area / len;
        if dist >= r {
            continue;
        }
        let (nb, off) = c.list[at[j] as usize];
        let mid = mul(add(corners[j], corners[(j + 1) % 3]), 0.5);
        // Only an outer edge: the face beyond falls away behind this one.
        if dot(sub(off, mid), n) >= 0.0 {
            continue;
        }
        let nb = if dot(nb, sub(centre, mid)) > 0.0 { mul(nb, -1.0) } else { nb };
        let half = norm(add(n, nb));
        let k = 1.0 - dist / r;
        out = norm(add(mul(out, 1.0 - k), mul(half, k)));
    }
    out
}

// ---------- The ground ----------

/// How far each place on the floor is from the foot of a building, in cells of 10 cm, up to
/// a metre: for the strip of gravel around the buildings.
pub(super) struct Plinth {
    lo: [f32; 2],
    cols: usize,
    rows: usize,
    /// In cells.
    dist: Vec<f32>,
    width: f32,
}

const PLINTH_CELL: f32 = 0.1;

/// The footprints of what stands on the floor, and how far each place is from them.
pub(super) fn plinth(tris: &[[V3; 3]], floor: f32, width: f32, skip: &dyn Fn(usize) -> bool) -> Option<Plinth> {
    if width <= 0.0 {
        return None;
    }
    let near_floor: Vec<usize> = (0..tris.len())
        .filter(|k| {
            if skip(*k) {
                return false;
            }
            let [p0, e1, e2] = tris[*k];
            [p0[2], p0[2] + e1[2], p0[2] + e2[2]].iter().any(|z| *z < floor + 0.3)
        })
        .collect();
    if near_floor.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for k in &near_floor {
        let [p0, e1, e2] = tris[*k];
        for p in [p0, add(p0, e1), add(p0, e2)] {
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
    }
    let margin = width + 0.5;
    lo = [lo[0] - margin, lo[1] - margin];
    let (cols, rows) = (((hi[0] + margin - lo[0]) / PLINTH_CELL).ceil() as usize + 1, ((hi[1] + margin - lo[1]) / PLINTH_CELL).ceil() as usize + 1);
    if cols * rows > 40_000_000 {
        return None;
    }
    let mut dist = vec![f32::INFINITY; cols * rows];
    // The footprint: every cell that a triangle low on the floor covers, seen from above,
    // and the lines of walls standing on it.
    for k in near_floor {
        let [p0, e1, e2] = tris[k];
        let c = [p0, add(p0, e1), add(p0, e2)].map(|p| [(p[0] - lo[0]) / PLINTH_CELL, (p[1] - lo[1]) / PLINTH_CELL]);
        let (x0, x1) =
            (c.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min).floor().max(0.0) as usize, c.iter().map(|p| p[0]).fold(0.0, f32::max).ceil() as usize);
        let (y0, y1) =
            (c.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min).floor().max(0.0) as usize, c.iter().map(|p| p[1]).fold(0.0, f32::max).ceil() as usize);
        let area = (c[1][0] - c[0][0]) * (c[2][1] - c[0][1]) - (c[2][0] - c[0][0]) * (c[1][1] - c[0][1]);
        for y in y0..=y1.min(rows - 1) {
            for x in x0..=x1.min(cols - 1) {
                let q = [x as f32 + 0.5, y as f32 + 0.5];
                let inside = if area.abs() < 0.25 {
                    // Upright: the line it stands on.
                    let (a, b) = (c[0], if (c[1][0] - c[0][0]).abs() + (c[1][1] - c[0][1]).abs() > 0.1 { c[1] } else { c[2] });
                    let ab = [b[0] - a[0], b[1] - a[1]];
                    let l2 = (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-6);
                    let t = (((q[0] - a[0]) * ab[0] + (q[1] - a[1]) * ab[1]) / l2).clamp(0.0, 1.0);
                    let (dx, dy) = (a[0] + ab[0] * t - q[0], a[1] + ab[1] * t - q[1]);
                    dx * dx + dy * dy < 0.6
                } else {
                    let side = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
                    let s = [side(c[0], c[1]), side(c[1], c[2]), side(c[2], c[0])];
                    s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
                };
                if inside {
                    dist[y * cols + x] = 0.0;
                }
            }
        }
    }
    // Out from the footprint: the distance to it, by two sweeps over the cells, straight and
    // across (a chamfer transform, near enough to the true distance).
    let diag = std::f32::consts::SQRT_2;
    for y in 0..rows {
        for x in 0..cols {
            let mut d = dist[y * cols + x];
            if x > 0 {
                d = d.min(dist[y * cols + x - 1] + 1.0);
            }
            if y > 0 {
                d = d.min(dist[(y - 1) * cols + x] + 1.0);
                if x > 0 {
                    d = d.min(dist[(y - 1) * cols + x - 1] + diag);
                }
                if x + 1 < cols {
                    d = d.min(dist[(y - 1) * cols + x + 1] + diag);
                }
            }
            dist[y * cols + x] = d;
        }
    }
    for y in (0..rows).rev() {
        for x in (0..cols).rev() {
            let mut d = dist[y * cols + x];
            if x + 1 < cols {
                d = d.min(dist[y * cols + x + 1] + 1.0);
            }
            if y + 1 < rows {
                d = d.min(dist[(y + 1) * cols + x] + 1.0);
                if x + 1 < cols {
                    d = d.min(dist[(y + 1) * cols + x + 1] + diag);
                }
                if x > 0 {
                    d = d.min(dist[(y + 1) * cols + x - 1] + diag);
                }
            }
            dist[y * cols + x] = d;
        }
    }
    Some(Plinth { lo, cols, rows, dist, width })
}

impl Plinth {
    /// How far from a footprint, in metres, where it is within the strip.
    fn at(&self, p: V3) -> Option<f32> {
        // Between the middles of the cells, so that the edge of the strip is smooth.
        let (x, y) = ((p[0] - self.lo[0]) / PLINTH_CELL - 0.5, (p[1] - self.lo[1]) / PLINTH_CELL - 0.5);
        if x < 0.0 || y < 0.0 || x as usize + 1 >= self.cols || y as usize + 1 >= self.rows {
            return None;
        }
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |xx: usize, yy: usize| self.dist[yy * self.cols + xx];
        let d = (at(x0, y0) * (1.0 - fx) + at(x0 + 1, y0) * fx) * (1.0 - fy) + (at(x0, y0 + 1) * (1.0 - fx) + at(x0 + 1, y0 + 1) * fx) * fy;
        d.is_finite().then_some(d * PLINTH_CELL)
    }
}

/// The lawn under a sky: grass in patches of lighter and darker green, faint stripes from
/// mowing, and gravel in a strip around the buildings with a stone edge to the grass.
pub(super) fn lawn(p: V3, plinth: Option<&Plinth>) -> (V3, V3) {
    if let Some(d) = plinth.and_then(|pl| pl.at(p).filter(|d| *d <= pl.width)) {
        let edge = plinth.map_or(0.0, |pl| pl.width) - d;
        if edge < 0.08 {
            // The stone edge.
            return (mul([0.36, 0.35, 0.33], 0.9 + 0.1 * value_noise(p[0] * 8.0, p[1] * 8.0)), [0.0, 0.0, 1.0]);
        }
        let speck = value_noise(p[0] * 60.0, p[1] * 60.0);
        let tone = 0.8 + 0.35 * speck + 0.1 * fbm(p[0] * 2.0, p[1] * 2.0, 2);
        let n = norm([(speck - 0.5) * 0.4, (value_noise(p[0] * 60.0 + 9.0, p[1] * 60.0) - 0.5) * 0.4, 1.0]);
        return (mul([0.30, 0.28, 0.25], tone), n);
    }
    let patch = fbm(p[0] * 0.12, p[1] * 0.12, 4);
    let fine = value_noise(p[0] * 9.0, p[1] * 9.0);
    let stripe = if (p[0] / 1.4).floor().rem_euclid(2.0) == 0.0 { 1.03 } else { 0.97 };
    let dry = smooth(0.62, 0.85, fbm(p[0] * 0.03 + 7.0, p[1] * 0.03 - 3.0, 3)) * 0.35;
    // Grass of a few kinds side by side: yellower and bluer greens in drifts of some metres,
    // and dark tufts of clover and moss in smaller patches.
    let kind = fbm(p[0] * 0.05 - 11.0, p[1] * 0.05 + 4.0, 3);
    let green = add(mul([0.15, 0.25, 0.08], 1.0 - kind), mul([0.13, 0.22, 0.11], kind));
    let clover = smooth(0.62, 0.78, fbm(p[0] * 0.45 + 2.0, p[1] * 0.45 - 6.0, 3)) * 0.22;
    let green = add(mul(green, 1.0 - clover), mul([0.09, 0.17, 0.07], clover));
    let straw = [0.27, 0.25, 0.11];
    let base = add(mul(green, 1.0 - dry), mul(straw, dry));
    let tone = (0.78 + 0.44 * patch) * (0.92 + 0.16 * fine) * stripe;
    let n = norm([(fine - 0.5) * 0.25, (value_noise(p[0] * 9.0 + 5.0, p[1] * 9.0) - 0.5) * 0.25, 1.0]);
    (mul(base, tone), n)
}

/// Woods far off on the horizon under a sky, where a ray just above it would see them: a
/// dark, hazy edge of tree tops of varying height.
pub(super) fn woods(d: V3, sky: V3) -> Option<V3> {
    if d[2] <= 0.0 || d[2] > 0.03 {
        return None;
    }
    let az = d[1].atan2(d[0]);
    // The tops of the trees: a rolling edge, with the crowns of single trees in it.
    let crowns = (value_noise(az * 420.0, 1.5) - 0.5).abs() * 2.0;
    let top = 0.007 + 0.013 * fbm(az * 9.0 + 3.0, 0.5, 4) + 0.003 * crowns + 0.001 * value_noise(az * 1500.0, 4.0);
    if d[2] > top {
        return None;
    }
    // Dark green, veiled by the air: more towards the foot, where it is further through.
    let k = 0.18 + 0.2 * (1.0 - d[2] / top);
    let dark = [0.03, 0.05, 0.025];
    Some(add(mul(dark, 1.0 - k), mul(sky, k * 0.85)))
}

// ---------- Fewer grains ----------

/// What the middle of a pixel sees, to steer the denoiser: the colour of the surface without
/// its light, which way it faces, where it is and what it is.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Px {
    pub albedo: V3,
    pub normal: V3,
    pub pos: V3,
    pub depth: f32,
    pub id: u32,
    /// How much the rays of the pixel disagree, in brightness.
    pub var: f32,
}

fn lum(c: V3) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Smooths the grain that few rays per pixel leave, without blurring edges, textures or
/// shadows: the light on each surface (its colour taken out) is averaged with that of its
/// neighbours where they face the same way, lie in the same plane, are the same object and
/// are about as bright, as far as the rays disagree, wider each pass (an à-trous filter, as
/// SVGF has it).
pub(super) fn denoise(colour: &mut [V3], px: &[Px], width: usize, height: usize, passes: u32) {
    let n = width * height;
    if px.len() != n || n == 0 {
        return;
    }
    let use_px = |i: usize| px[i].depth.is_finite();
    let albedo = |i: usize| px[i].albedo.map(|a| a.max(0.03));
    let mut light: Vec<V3> = (0..n).map(|i| if use_px(i) { [0, 1, 2].map(|k| colour[i][k] / albedo(i)[k]) } else { colour[i] }).collect();
    // The disagreement, a little smoothed first, as one pixel's own is a rough measure.
    let mut var: Vec<f32> = (0..n)
        .map(|i| {
            let (x, y) = ((i % width) as i64, (i / width) as i64);
            let (mut s, mut c) = (0.0f32, 0.0f32);
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx >= 0 && yy >= 0 && (xx as usize) < width && (yy as usize) < height {
                        let j = yy as usize * width + xx as usize;
                        if px[j].id == px[i].id {
                            s += px[j].var;
                            c += 1.0;
                        }
                    }
                }
            }
            s / c.max(1.0)
        })
        .collect();
    const H: [f32; 5] = [1.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 1.0 / 4.0, 1.0 / 16.0];
    for pass in 0..passes {
        let step = 1i64 << pass;
        let (src, src_var) = (light.clone(), var.clone());
        let out: Vec<(V3, f32)> = (0..n)
            .into_par_iter()
            .map(|i| {
                if !use_px(i) {
                    return (src[i], src_var[i]);
                }
                let p = px[i];
                let (x, y) = ((i % width) as i64, (i / width) as i64);
                let lp = lum(src[i]);
                let sigma = 4.0 * src_var[i].max(0.0).sqrt() + 1e-4;
                let tol = 0.003 * p.depth + 0.002;
                let (mut acc, mut wsum, mut vacc) = ([0.0f32; 3], 0.0f32, 0.0f32);
                for (ky, hy) in H.iter().enumerate() {
                    for (kx, hx) in H.iter().enumerate() {
                        let (xx, yy) = (x + (kx as i64 - 2) * step, y + (ky as i64 - 2) * step);
                        if xx < 0 || yy < 0 || xx as usize >= width || yy as usize >= height {
                            continue;
                        }
                        let j = yy as usize * width + xx as usize;
                        let q = px[j];
                        if q.id != p.id || !q.depth.is_finite() {
                            continue;
                        }
                        let wn = dot(p.normal, q.normal).max(0.0).powi(64);
                        let plane = dot(sub(q.pos, p.pos), p.normal).abs();
                        let wz = (-plane / tol).exp();
                        let wl = (-(lum(src[j]) - lp).abs() / sigma).exp();
                        let w = hx * hy * wn * wz * wl;
                        if w <= 0.0 {
                            continue;
                        }
                        acc = add(acc, mul(src[j], w));
                        wsum += w;
                        vacc += w * w * src_var[j];
                    }
                }
                if wsum <= 0.0 {
                    return (src[i], src_var[i]);
                }
                (mul(acc, 1.0 / wsum), vacc / (wsum * wsum))
            })
            .collect();
        for (i, (c, v)) in out.into_iter().enumerate() {
            light[i] = c;
            var[i] = v;
        }
    }
    for i in 0..n {
        if use_px(i) {
            colour[i] = [0, 1, 2].map(|k| light[i][k] * albedo(i)[k]);
        }
    }
}

// ---------- The finish of a photo ----------

/// A glow around what is brightest, as light spreads in a lens; a little more depth
/// between light and shade; and the corners a little darker, as through a lens.
pub(super) fn finish(colour: &mut [V3], width: usize, height: usize) {
    let n = width * height;
    if n == 0 || colour.len() != n {
        return;
    }
    // The glow: what is brighter than white, spread wide.
    let mut bright: Vec<V3> = colour.iter().map(|c| c.map(|v| (v - 1.0).max(0.0))).collect();
    if bright.iter().any(|c| c.iter().any(|v| *v > 0.0)) {
        let radius = ((width.max(height) as f32) * 0.012).max(2.0) as usize;
        for _ in 0..3 {
            bright = blur_rows(&bright, width, height, radius);
            bright = blur_cols(&bright, width, height, radius);
        }
        for (c, b) in colour.iter_mut().zip(&bright) {
            *c = add(*c, mul(*b, 0.35));
        }
    }
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let corner = (cx * cx + cy * cy).sqrt();
    for (i, c) in colour.iter_mut().enumerate() {
        // Depth: light and shade a little further apart around a middle grey.
        let l = lum(*c).max(1e-5);
        let k = (l / 0.18).powf(0.06);
        let (x, y) = ((i % width) as f32 + 0.5 - cx, (i / width) as f32 + 0.5 - cy);
        let r = (x * x + y * y).sqrt() / corner;
        let vignette = 1.0 - 0.22 * r.powf(2.5);
        *c = mul(*c, k * vignette);
    }
}

fn blur_rows(src: &[V3], width: usize, height: usize, r: usize) -> Vec<V3> {
    let mut out = vec![[0.0; 3]; src.len()];
    out.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        let line = &src[y * width..(y + 1) * width];
        let mut sum = [0.0f32; 3];
        let mut count = 0.0f32;
        for c in line.iter().take(r.min(width)) {
            sum = add(sum, *c);
            count += 1.0;
        }
        for x in 0..width {
            if x + r < width {
                sum = add(sum, line[x + r]);
                count += 1.0;
            }
            if x > r {
                sum = sub(sum, line[x - r - 1]);
                count -= 1.0;
            }
            row[x] = mul(sum, 1.0 / count.max(1.0));
        }
    });
    let _ = height;
    out
}

fn blur_cols(src: &[V3], width: usize, height: usize, r: usize) -> Vec<V3> {
    // Turned, blurred along rows, and turned back.
    let mut t = vec![[0.0; 3]; src.len()];
    for y in 0..height {
        for x in 0..width {
            t[x * height + y] = src[y * width + x];
        }
    }
    let b = blur_rows(&t, height, width, r);
    let mut out = vec![[0.0; 3]; src.len()];
    for y in 0..height {
        for x in 0..width {
            out[y * width + x] = b[x * height + y];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_are_told_by_name_and_lie() {
        let up = [0.0, 0.0, 1.0];
        let wall = [1.0, 0.0, 0.0];
        let slope = norm([0.0, 0.6, 0.8]);
        assert_eq!(make_of("IfcRoof", [0.3, 0.03, 0.02], slope), Make::Tiles);
        assert_eq!(make_of("IfcRoof", [0.3, 0.3, 0.3], slope), Make::Sheet);
        assert_eq!(make_of("IfcWallStandardCase", [0.7, 0.7, 0.6], wall), Make::Plaster);
        assert_eq!(make_of("IfcWindow glass", [0.5, 0.6, 0.7], wall), Make::None);
        assert_eq!(make_of("IfcDoor", [0.2, 0.1, 0.05], wall), Make::Boards);
        // The sloping crown of a red autumn tree is no roof of tiles.
        assert_eq!(make_of("tree leaves #c0392b", [0.5, 0.1, 0.05], slope), Make::None);
        assert_eq!(make_of("Brick_red", [0.3, 0.1, 0.05], wall), Make::Brick);
        assert_eq!(make_of("IfcSlab", [0.5, 0.5, 0.5], up), Make::Concrete);
        assert_eq!(make_of("something", [0.5, 0.5, 0.5], wall), Make::Plaster);
    }

    #[test]
    fn the_denoiser_smooths_grain_but_keeps_an_edge() {
        let (w, h) = (40, 20);
        let mut rng = 12345u64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng % 1000) as f32 / 1000.0
        };
        // Two surfaces side by side, one bright and one dark, both grainy.
        let mut colour = Vec::new();
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let bright = x < w / 2;
                let base = if bright { 0.8 } else { 0.1 };
                let g = base * (0.6 + 0.8 * next());
                colour.push([g; 3]);
                px.push(Px {
                    albedo: [1.0; 3],
                    normal: [0.0, 0.0, 1.0],
                    pos: [x as f32 * 0.01, y as f32 * 0.01, 0.0],
                    depth: 10.0,
                    id: if bright { 1 } else { 2 },
                    var: (base * 0.23).powi(2) / 1.0,
                });
            }
        }
        let spread = |c: &[V3], from: usize, to: usize| {
            let vals: Vec<f32> = (0..h).flat_map(|y| (from..to).map(move |x| (y, x))).map(|(y, x)| c[y * w + x][0]).collect();
            let m = vals.iter().sum::<f32>() / vals.len() as f32;
            (m, (vals.iter().map(|v| (v - m).powi(2)).sum::<f32>() / vals.len() as f32).sqrt())
        };
        let before = spread(&colour, 2, w / 2 - 2);
        denoise(&mut colour, &px, w, h, 4);
        let after = spread(&colour, 2, w / 2 - 2);
        assert!(after.1 < before.1 * 0.5, "{:?} → {:?}", before, after);
        assert!((after.0 - before.0).abs() < 0.05);
        // The dark side stays dark beside the bright.
        assert!(colour[5 * w + w / 2][0] < 0.25, "{}", colour[5 * w + w / 2][0]);
    }
}

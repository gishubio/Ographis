//! Terrain made up from noise: a grid of heights with hills, ridges and valleys, as land, one
//! island or many, the same each time for the same seed.

use super::geom_transform::number_param;
use super::*;
use crate::model::{err, fmt_count, fmt_real, Grid};

/// Gradient noise on a lattice, with the gradients shuffled by a seed (Perlin).
struct Noise {
    perm: [u8; 512],
}

impl Noise {
    fn new(seed: u64) -> Noise {
        let mut p: Vec<u8> = (0..=255).collect();
        // A small generator of its own, so that the terrain is the same on every computer.
        let mut s = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut next = || {
            s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = s;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        for i in (1..256).rev() {
            let j = (next() % (i as u64 + 1)) as usize;
            p.swap(i, j);
        }
        let mut perm = [0u8; 512];
        for i in 0..512 {
            perm[i] = p[i & 255];
        }
        Noise { perm }
    }

    /// The noise at a place, from about -1 to 1.
    fn at(&self, x: f64, y: f64) -> f64 {
        let (xi, yi) = (x.floor(), y.floor());
        let (xf, yf) = (x - xi, y - yi);
        let (xi, yi) = ((xi as i64 & 255) as usize, (yi as i64 & 255) as usize);
        let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let grad = |h: u8, x: f64, y: f64| match h & 7 {
            0 => x + y,
            1 => x - y,
            2 => -x + y,
            3 => -x - y,
            4 => x,
            5 => -x,
            6 => y,
            _ => -y,
        };
        let p = &self.perm;
        let (aa, ab) = (p[p[xi] as usize + yi], p[p[xi] as usize + yi + 1]);
        let (ba, bb) = (p[p[xi + 1] as usize + yi], p[p[xi + 1] as usize + yi + 1]);
        let (u, v) = (fade(xf), fade(yf));
        let x1 = grad(aa, xf, yf) + u * (grad(ba, xf - 1.0, yf) - grad(aa, xf, yf));
        let x2 = grad(ab, xf, yf - 1.0) + u * (grad(bb, xf - 1.0, yf - 1.0) - grad(ab, xf, yf - 1.0));
        (x1 + v * (x2 - x1)) * 0.9
    }

    /// Noise at several scales, each half the size and `keep` as strong as the one before,
    /// down to `octaves` of them.
    fn fbm(&self, x: f64, y: f64, octaves: u32, keep: f64) -> f64 {
        let (mut sum, mut amp, mut f, mut norm) = (0.0, 1.0, 1.0, 0.0);
        for o in 0..octaves {
            // Each scale turned a little, so that the lattice does not show.
            let (c, s) = (0.8f64, 0.6f64);
            let (rx, ry) = if o % 2 == 1 { (x * c - y * s, x * s + y * c) } else { (x, y) };
            sum += amp * self.at(rx * f + o as f64 * 17.3, ry * f + o as f64 * 9.1);
            norm += amp;
            amp *= keep;
            f *= 2.0;
        }
        sum / norm
    }

    /// Sharp ridges where the noise passes 0, at several scales.
    fn ridges(&self, x: f64, y: f64, octaves: u32) -> f64 {
        let (mut sum, mut amp, mut f, mut norm, mut weight) = (0.0, 1.0, 1.0, 0.0, 1.0);
        for o in 0..octaves {
            let n = 1.0 - self.at(x * f + 31.7 + o as f64 * 5.3, y * f + 47.2 - o as f64 * 3.1).abs() * 1.4;
            let n = n.clamp(0.0, 1.0).powi(2) * weight;
            weight = (n * 1.6).clamp(0.0, 1.0);
            sum += n * amp;
            norm += amp;
            amp *= 0.5;
            f *= 2.0;
        }
        sum / norm
    }
}

/// From 0 below `a` to 1 above `b`, smoothly.
fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What the terrain is to look like.
#[derive(Debug, Clone, Copy)]
pub struct Shape {
    /// The seed: the same seed gives the same terrain.
    pub seed: u64,
    /// The size of the largest hills, in cells.
    pub hills: f64,
    /// 0 for smooth hills, 1 for rough ground.
    pub rough: f64,
    /// "land", "island" or "islands".
    pub kind: &'static str,
    /// The height of the highest top and the depth of the deepest sea, in metres.
    pub height: f64,
    pub depth: f64,
    /// Rounds of weathering, in which steep slopes slide down.
    pub weathering: u32,
}

/// Heights on a grid `w` × `h` cells of `cell` metres, as `shape` says, row by row from the
/// north.
pub fn make_terrain(w: usize, h: usize, cell: f64, shape: &Shape) -> Vec<f32> {
    let noise = Noise::new(shape.seed);
    let warp = Noise::new(shape.seed ^ 0x5DEE_CE66);
    let size = shape.hills.max(2.0);
    // Scales down to about two cells.
    let octaves = ((size / 2.0).log2().ceil() as u32).clamp(1, 12);
    let keep = 0.38 + 0.25 * shape.rough.clamp(0.0, 1.0);
    let mut v = vec![0.0f64; w * h];
    for r in 0..h {
        for c in 0..w {
            let (x, y) = (c as f64 / size, r as f64 / size);
            // The ground bent a little, so that coasts and valleys wind.
            let (wx, wy) = (warp.fbm(x + 5.2, y + 1.3, 4, 0.5) * 0.35, warp.fbm(x + 1.7, y + 9.2, 4, 0.5) * 0.35);
            let (x, y) = (x + wx, y + wy);
            let base = noise.fbm(x, y, octaves, keep);
            // Mountains with ridges only where a slow noise says so.
            let where_high = smoothstep(-0.1, 0.45, noise.fbm(x * 0.45 + 70.0, y * 0.45 - 30.0, 3, 0.5));
            let ridges = noise.ridges(x * 1.3, y * 1.3, octaves.min(8));
            let mut z = 0.6 * base + 0.75 * ridges * where_high;
            if shape.kind == "island" {
                // Higher towards the middle, gently, so that the noise still makes bays and
                // capes, and sea all along the edges.
                let (dx, dy) = ((c as f64 + 0.5) / w as f64 * 2.0 - 1.0, (r as f64 + 0.5) / h as f64 * 2.0 - 1.0);
                let d = dx.hypot(dy) + 0.35 * warp.fbm(x * 0.8 + 11.0, y * 0.8 - 4.0, 4, 0.5);
                let middle = 1.0 - smoothstep(0.1, 1.0, d);
                z = z * (0.5 + 0.5 * middle) + 0.5 * middle - 0.8 * smoothstep(0.85, 1.15, d);
            }
            v[r * w + c] = z;
        }
    }
    let mut sorted: Vec<f64> = v.clone();
    sorted.sort_by(f64::total_cmp);
    let lo = sorted[0];
    // Where the sea comes to: the land and the sea in shares that fit the shape.
    let sea = match shape.kind {
        "island" => sorted[sorted.len() * 60 / 100],
        "islands" => sorted[sorted.len() * 62 / 100],
        _ => lo,
    };
    let top = sorted[sorted.len() * 999 / 1000].max(sea + 1e-9);
    let metres = |z: f64| -> f64 {
        if z >= sea {
            (z - sea) / (top - sea) * shape.height
        } else {
            -((sea - z) / (sea - lo).max(1e-9)) * shape.depth
        }
    };
    let mut m: Vec<f64> = v.iter().map(|z| metres(*z)).collect();
    // Weathering: where a slope is steeper than about 35°, some of the ground slides down to
    // the lowest neighbour, which rounds the tops and fills the valleys a little.
    let talus = cell * 0.7;
    for _ in 0..shape.weathering {
        let mut moved = vec![0.0f64; w * h];
        for r in 1..h.saturating_sub(1) {
            for c in 1..w.saturating_sub(1) {
                let i = r * w + c;
                let mut low = i;
                for (dc, dr) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let j = ((r as i64 + dr) as usize) * w + (c as i64 + dc) as usize;
                    if m[j] < m[low] {
                        low = j;
                    }
                }
                let drop = m[i] - m[low];
                if low != i && drop > talus {
                    let slide = (drop - talus) * 0.25;
                    moved[i] -= slide;
                    moved[low] += slide;
                }
            }
        }
        for (a, d) in m.iter_mut().zip(&moved) {
            *a += d;
        }
    }
    m.into_iter().map(|z| z as f32).collect()
}

const SHAPES: &[(&str, &str)] = &[
    ("land", "Land: hills and mountains all over"),
    ("island", "An island in the middle, with sea around it"),
    ("islands", "Islands: an archipelago in a sea"),
];

const TERRAIN_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "bbox",
        label: "Rectangle",
        kind: ParamKind::Text,
        default: "400000, 6400000, 440000, 6430000",
        hint: "West, south, east, north in the coordinate system below. Not needed when something comes in on Extent, whose extent is used",
    },
    ParamSpec {
        key: "crs",
        label: "Coordinate system",
        kind: ParamKind::Crs,
        default: "EPSG:3006",
        hint: "Of the rectangle, in metres. With something on Extent, its own",
    },
    ParamSpec { key: "cell", label: "Cell size", kind: ParamKind::Text, default: "50", hint: "In metres" },
    ParamSpec { key: "shape", label: "Shape", kind: ParamKind::Choice(SHAPES), default: "land", hint: "Where the sea is, if anywhere. The sea is below 0" },
    ParamSpec { key: "height", label: "Highest top", kind: ParamKind::Text, default: "600", hint: "In metres" },
    ParamSpec { key: "depth", label: "Deepest sea", kind: ParamKind::Text, default: "80", hint: "In metres, with an island or islands" },
    ParamSpec {
        key: "hills",
        label: "Largest hills",
        kind: ParamKind::Text,
        default: "",
        hint: "About how far across the largest hills and valleys are, in metres. Empty: a quarter of the width",
    },
    ParamSpec {
        key: "rough",
        label: "Roughness",
        kind: ParamKind::Text,
        default: "0.5",
        hint: "From 0 for smooth, rounded hills to 1 for rough, broken ground",
    },
    ParamSpec {
        key: "weathering",
        label: "Weathering",
        kind: ParamKind::Choice(&[("none", "None"), ("some", "Some: steep slopes slide down a little"), ("much", "Much: rounded tops and filled valleys")]),
        default: "some",
        hint: "",
    },
    ParamSpec {
        key: "seed",
        label: "Seed",
        kind: ParamKind::Text,
        default: "1",
        hint: "A whole number: the same seed gives the same terrain, another seed other terrain",
    },
];

fn run_terrain(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let extent = input(inp, "Extent");
    let (rect, crs) = if extent.has_geometry() {
        use geo::BoundingRect;
        let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for g in extent.features.iter().filter_map(|f| f.geom.as_ref()).filter_map(|g| g.bounding_rect()) {
            r = [r[0].min(g.min().x), r[1].min(g.min().y), r[2].max(g.max().x), r[3].max(g.max().y)];
        }
        (r, extent.crs)
    } else {
        let text = p.get("bbox").filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "400000, 6400000, 440000, 6430000".into());
        let v: Vec<f64> = text.split([',', ';', ' ']).filter(|t| !t.trim().is_empty()).filter_map(|t| crate::model::parse_number(t.trim())).collect();
        if v.len() != 4 || v[0] >= v[2] || v[1] >= v[3] {
            return err(format!("\"{}\" is not a rectangle. Write west, south, east, north.", text));
        }
        ([v[0], v[1], v[2], v[3]], p.crs("crs")?)
    };
    if crs.is_some_and(|c| ctx.geographic(Some(c)).unwrap_or(false)) {
        return err("The terrain needs a coordinate system in metres, such as SWEREF 99 TM or UTM, rather than degrees.");
    }
    let cell = number_param(p, "cell", "Cell size")?.unwrap_or(50.0);
    if cell <= 0.0 {
        return err("The cell size must be more than 0.");
    }
    let w = ((rect[2] - rect[0]) / cell).ceil().max(2.0) as usize;
    let h = ((rect[3] - rect[1]) / cell).ceil().max(2.0) as usize;
    if w * h > GRID_CELLS {
        return err(format!("That would be {} × {} cells, more than a raster may have. Choose larger cells.", fmt_count(w as u64), fmt_count(h as u64)));
    }
    let kind = SHAPES.iter().map(|s| s.0).find(|k| Some(*k) == p.get("shape").as_deref()).unwrap_or("land");
    let height = number_param(p, "height", "Highest top")?.unwrap_or(600.0);
    let depth = number_param(p, "depth", "Deepest sea")?.unwrap_or(80.0).abs();
    let hills = number_param(p, "hills", "Largest hills")?.filter(|v| *v > 0.0).map_or(w as f64 / 4.0, |m| m / cell);
    let rough = number_param(p, "rough", "Roughness")?.unwrap_or(0.5).clamp(0.0, 1.0);
    let seed = number_param(p, "seed", "Seed")?.unwrap_or(1.0);
    let weathering = match p.get("weathering").as_deref() {
        Some("none") => 0,
        Some("much") => 120,
        _ => 30,
    };
    let shape = Shape { seed: seed.abs() as u64, hills, rough, kind, height, depth, weathering };
    let values = make_terrain(w, h, cell, &shape);
    let g = Grid {
        width: w,
        height: h,
        values,
        geotransform: [rect[0], cell, 0.0, rect[1] + h as f64 * cell, 0.0, -cell],
        crs,
        bands: Vec::new(),
        meta: Default::default(),
    };
    if let Some((lo, hi)) = g.range() {
        ctx.notes.info(format!(
            "{} × {} cells of {} m, heights from {} to {} m",
            w,
            h,
            fmt_real(cell),
            fmt_real(lo.round() as f64),
            fmt_real(hi.round() as f64)
        ));
    }
    Ok(vec![("Raster".into(), g.into_table())])
}

pub(super) const TYPES: &[NodeType] = &[NodeType {
    name: "TerrainMaker",
    title: "Make up terrain",
    hidden: false,
    group: Group::Transformer,
    category: "Terrain",
    desc: "Makes up a grid of heights from noise: hills, ridges and winding valleys, as land all over, one island in a sea or many, the sea below 0. The same seed gives the same terrain. For trying out maps and tools on ground that is nowhere, or for made-up places in games and stories.",
    inputs: &["Extent"],
    outputs: &["Raster"],
    ports: None,
    params: TERRAIN_PARAMS,
    run: run_terrain,
    summary: |p| format!("{}, seed {}", p.get("shape").unwrap_or_else(|| "land".into()), p.get("seed").unwrap_or_else(|| "1".into())),
}];

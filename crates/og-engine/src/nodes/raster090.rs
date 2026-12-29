//! Tools for rasters added in 0.90: interpolate points to a raster, resample a raster to
//! other cells, fill its empty cells, and catchments with the streams and the flow over a
//! terrain model.

use super::geom_transform::number_param;
use super::*;
use crate::model::{err, fmt_count, fmt_real, Grid};
use geo::Geometry;

fn grid_on<'a>(t: &'a Table, port: &str) -> Result<&'a Grid> {
    match t.grid.as_deref() {
        Some(g) if g.is_turned() => err(format!("The raster on {} is turned, which this tool cannot work with yet.", port)),
        Some(g) => Ok(g),
        None if t.image.is_some() => {
            err(format!("The raster on {} is a picture of colours, not values. Read it with Cells as set to Heights or other values on a grid.", port))
        }
        None => err(format!("The stream on {} has no grid of values. Read a GeoTIFF with Cells as set to Heights or other values on a grid.", port)),
    }
}

fn note_grid(g: &Grid, ctx: &mut NodeCtx, what: &str) {
    let short = |v: f32| fmt_real((v as f64 * 1000.0).round() / 1000.0);
    match g.range() {
        Some((lo, hi)) => {
            ctx.notes.info(format!("{} × {} cells of {}, {} from {} to {}", g.width, g.height, fmt_real(g.cell_size().0), what, short(lo), short(hi)))
        }
        None => ctx.notes.warn("Every cell of the result is empty."),
    }
}

/// Cells of a size over a rectangle, lined up with whole multiples of the size.
fn cells_over(rect: [f64; 4], size: f64) -> Result<(usize, usize, [f64; 6])> {
    let left = (rect[0] / size).floor() * size;
    let top = (rect[3] / size).ceil() * size;
    let w = ((rect[2] - left) / size).ceil().max(1.0) as usize;
    let h = ((top - rect[1]) / size).ceil().max(1.0) as usize;
    if w * h > GRID_CELLS {
        return err(format!(
            "That would be {} × {} cells, more than the {} a raster may have. Choose larger cells.",
            fmt_count(w as u64),
            fmt_count(h as u64),
            fmt_count(GRID_CELLS as u64)
        ));
    }
    Ok((w, h, [left, size, 0.0, top, 0.0, -size]))
}

// ---------- Interpolate points (PointInterpolator) ----------

const INTERPOLATION: &[(&str, &str)] = &[
    ("tin", "Linear in triangles between the points (TIN)"),
    ("natural", "Natural neighbours: smooth, through the points"),
    ("idw", "Inverse distance: the nearest points, weighted"),
    ("nearest", "The nearest point"),
    ("spline", "Thin plate spline: smooth and bending as little as it can"),
    ("kriging", "Kriging: by how alike near points are, with how uncertain"),
];

const VARIOGRAMS: &[(&str, &str)] =
    &[("auto", "The shape that fits best"), ("spherical", "Spherical"), ("exponential", "Exponential"), ("gaussian", "Gaussian: smooth")];

const INTERPOLATE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "value",
        label: "Value",
        kind: ParamKind::Expression("Points"),
        default: "",
        hint: "Empty takes the height of the points. Or an attribute or expression, such as depth or the noise measured",
    },
    ParamSpec { key: "method", label: "Between the points", kind: ParamKind::Choice(INTERPOLATION), default: "tin", hint: "" },
    ParamSpec {
        key: "cell",
        label: "Cell size",
        kind: ParamKind::Text,
        default: "10",
        hint: "In the units of the coordinate system, such as metres. A raster connected to Like gives its cells instead",
    },
    ParamSpec {
        key: "neighbours",
        label: "Nearest points",
        kind: ParamKind::Text,
        default: "12",
        hint: "For inverse distance and kriging, and a spline over more than 1 000 points: how many of the nearest points each cell takes",
    },
    ParamSpec {
        key: "smoothing",
        label: "Smoothing",
        kind: ParamKind::Text,
        default: "0",
        hint: "For the spline: 0 goes through every point; more, such as 0.01 or 0.1, lets it pass beside points measured with noise",
    },
    ParamSpec {
        key: "variogram",
        label: "Variogram",
        kind: ParamKind::Choice(VARIOGRAMS),
        default: "auto",
        hint: "For kriging: how unlikeness grows with distance. It is fitted to the points, and the log says what was fitted",
    },
    ParamSpec {
        key: "power",
        label: "Power",
        kind: ParamKind::Text,
        default: "2",
        hint: "For inverse distance: higher lets the nearest points count for more",
    },
    ParamSpec {
        key: "reach",
        label: "As far as",
        kind: ParamKind::Text,
        default: "",
        hint: "Cells farther than this from every point are left empty. Empty: no limit. The triangles reach only between the points",
    },
    ParamSpec {
        key: "each",
        label: "A raster for each",
        kind: ParamKind::Attribute("Points"),
        default: "",
        hint: "Such as the hour of a forecast: a raster for each of its values, all on the same cells, as pictures over time that Contour lines and Draw map take one by one. Empty: one raster of all the points",
    },
];

/// The outputs of Interpolate points to raster: Variance too for kriging.
fn interpolate_ports(p: &P) -> Vec<String> {
    let mut ports = vec!["Raster".to_string()];
    if p.get("method").as_deref() == Some("kriging") {
        ports.push("Variance".into());
    }
    ports
}

/// A point and its value: x, y and the value.
type Measured = (f64, f64, f64);

/// A point with a value, for the triangles.
#[derive(Clone, Copy, Debug)]
struct Valued {
    x: f64,
    y: f64,
    v: f64,
}

impl spade::HasPosition for Valued {
    type Scalar = f64;
    fn position(&self) -> spade::Point2<f64> {
        spade::Point2::new(self.x, self.y)
    }
}

/// How far an interpolation has come, and whether it should stop: read by the node while
/// the work goes on in a thread of its own.
#[derive(Default)]
pub struct Interpolating {
    /// The cells done so far, counted a row at a time.
    pub cells: std::sync::atomic::AtomicU64,
    /// Whether the triangles are made, so that the cells are begun.
    pub triangles_made: std::sync::atomic::AtomicBool,
    /// Set from outside to stop: the cells not done yet are then left empty.
    pub stop: std::sync::atomic::AtomicBool,
    /// Set from outside to pause: no row is begun until it is cleared, or stopped.
    pub pause: std::sync::atomic::AtomicBool,
}

/// Values at the middles of the cells, between the points. `method` is one of INTERPOLATION.
/// The work is done a row at a time over the cores, and counted in `state`.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn interpolate(
    points: &[(f64, f64, f64)],
    w: usize,
    h: usize,
    gt: [f64; 6],
    method: &str,
    k: usize,
    power: f64,
    reach: Option<f64>,
    state: &Interpolating,
) -> Result<Vec<f32>> {
    let fit = Fit { smoothing: 0.0, variogram: (method == "kriging").then(|| crate::surface_fit::fit_variogram(points, None)) };
    Ok(interpolate_with(points, w, h, gt, method, k, power, reach, &fit, state)?.0)
}

/// What the spline and kriging need beyond the other ways: how much the spline may pass
/// beside the points, and the variogram fitted for kriging.
#[derive(Clone, Copy, Default)]
pub struct Fit {
    pub smoothing: f64,
    pub variogram: Option<crate::surface_fit::Variogram>,
}

/// As `interpolate`, with what the spline and kriging need, and for kriging the variance of
/// each cell beside its value.
#[allow(clippy::too_many_arguments)]
pub fn interpolate_with(
    points: &[(f64, f64, f64)],
    w: usize,
    h: usize,
    gt: [f64; 6],
    method: &str,
    k: usize,
    power: f64,
    reach: Option<f64>,
    fit: &Fit,
    state: &Interpolating,
) -> Result<(Vec<f32>, Option<Vec<f32>>)> {
    use rayon::prelude::*;
    use rstar::{primitives::GeomWithData, RTree};
    use std::sync::atomic::Ordering::Relaxed;
    let center = |c: usize, r: usize| (gt[0] + (c as f64 + 0.5) * gt[1], gt[3] + (r as f64 + 0.5) * gt[5]);
    let tree: RTree<GeomWithData<[f64; 2], f64>> = RTree::bulk_load(points.iter().map(|(x, y, v)| GeomWithData::new([*x, *y], *v)).collect());
    let idw = |at: (f64, f64)| idw_at(&tree, at, k, power, reach);
    let near_enough = |x: f64, y: f64| reach.is_none_or(|r| tree.nearest_neighbor([x, y]).is_some_and(|n| (n.geom()[0] - x).hypot(n.geom()[1] - y) <= r));
    // Each row by `row`, over the cores, counted when it is done. Once stopped, the rows
    // left are empty.
    let rows = |row: &(dyn Fn(usize) -> Vec<f32> + Sync)| -> Vec<f32> {
        (0..h)
            .into_par_iter()
            .flat_map_iter(|r| {
                while state.pause.load(Relaxed) && !state.stop.load(Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
                let row: Vec<f32> = if state.stop.load(Relaxed) { vec![f32::NAN; w] } else { row(r) };
                state.cells.fetch_add(w as u64, Relaxed);
                row
            })
            .collect()
    };
    // As `rows`, for rows of twice the width: values and then variances.
    let rows2 = |row: &(dyn Fn(usize) -> Vec<f32> + Sync)| -> Vec<f32> {
        (0..h)
            .into_par_iter()
            .flat_map_iter(|r| {
                while state.pause.load(Relaxed) && !state.stop.load(Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
                let row: Vec<f32> = if state.stop.load(Relaxed) { vec![f32::NAN; 2 * w] } else { row(r) };
                state.cells.fetch_add(w as u64, Relaxed);
                row
            })
            .collect()
    };
    let values: Vec<f32> = match method {
        "tin" | "natural" => {
            use spade::{DelaunayTriangulation, FloatTriangulation, Triangulation};
            // Loaded all at once, which is much quicker than one by one. Points in the same
            // place become one.
            let tri: DelaunayTriangulation<Valued> = DelaunayTriangulation::bulk_load(points.iter().map(|(x, y, v)| Valued { x: *x, y: *y, v: *v }).collect())
                .map_err(|e| GbError(format!("The points cannot be made into triangles: {:?}", e)))?;
            state.triangles_made.store(true, Relaxed);
            let natural = method == "natural";
            rows(&|r| {
                let bary = tri.barycentric();
                let nn = tri.natural_neighbor();
                (0..w)
                    .map(|c| {
                        let (x, y) = center(c, r);
                        if !near_enough(x, y) {
                            return f32::NAN;
                        }
                        let p = spade::Point2::new(x, y);
                        let v = if natural { nn.interpolate(|v| v.data().v, p) } else { bary.interpolate(|v| v.data().v, p) };
                        v.map_or(f32::NAN, |v| v as f32)
                    })
                    .collect()
            })
        }
        "nearest" => rows(&|r| {
            (0..w)
                .map(|c| {
                    let (x, y) = center(c, r);
                    match tree.nearest_neighbor([x, y]) {
                        Some(n) if reach.is_none_or(|r| (n.geom()[0] - x).hypot(n.geom()[1] - y) <= r) => n.data as f32,
                        _ => f32::NAN,
                    }
                })
                .collect()
        }),
        "spline" => {
            use crate::surface_fit::{LocalSplines, Spline, ONE_SPLINE};
            let index: RTree<GeomWithData<[f64; 2], usize>> =
                RTree::bulk_load(points.iter().enumerate().map(|(i, p)| GeomWithData::new([p.0, p.1], i)).collect());
            let one = if points.len() <= ONE_SPLINE {
                Some(
                    Spline::fit(points, fit.smoothing)
                        .ok_or_else(|| GbError("The points lie on one line, so no spline can be fitted. Choose inverse distance.".into()))?,
                )
            } else {
                None
            };
            state.triangles_made.store(true, Relaxed);
            rows(&|r| {
                let mut local = LocalSplines::new(&index, points, k.max(12), fit.smoothing);
                (0..w)
                    .map(|c| {
                        let (x, y) = center(c, r);
                        if !near_enough(x, y) {
                            return f32::NAN;
                        }
                        let v = match &one {
                            Some(s) => Some(s.value(x, y)),
                            None => local.value(x, y),
                        };
                        v.map_or_else(|| idw((x, y)), |v| v as f32)
                    })
                    .collect()
            })
        }
        "kriging" => {
            let v = fit.variogram.unwrap_or_else(|| crate::surface_fit::fit_variogram(points, None));
            let index: RTree<GeomWithData<[f64; 2], usize>> =
                RTree::bulk_load(points.iter().enumerate().map(|(i, p)| GeomWithData::new([p.0, p.1], i)).collect());
            state.triangles_made.store(true, Relaxed);
            // Each row as its values and then their variances.
            let both = rows2(&|r| {
                let mut out = vec![f32::NAN; 2 * w];
                for c in 0..w {
                    let (x, y) = center(c, r);
                    if let Some((z, var)) = crate::surface_fit::krige(&index, points, &v, x, y, k, reach) {
                        out[c] = z as f32;
                        out[w + c] = var as f32;
                    }
                }
                out
            });
            let mut values = Vec::with_capacity(w * h);
            let mut variance = Vec::with_capacity(w * h);
            for row in both.chunks(2 * w) {
                values.extend_from_slice(&row[..w]);
                variance.extend_from_slice(&row[w..]);
            }
            return Ok((values, Some(variance)));
        }
        _ => rows(&|r| (0..w).map(|c| idw(center(c, r))).collect()),
    };
    Ok((values, None))
}

/// The cell at `(x, y)` by inverse distance, for `interpolate`.
fn idw_at(tree: &rstar::RTree<rstar::primitives::GeomWithData<[f64; 2], f64>>, (x, y): (f64, f64), k: usize, power: f64, reach: Option<f64>) -> f32 {
    let (mut sum, mut weights) = (0.0, 0.0);
    for n in tree.nearest_neighbor_iter([x, y]).take(k.max(1)) {
        let d = (n.geom()[0] - x).hypot(n.geom()[1] - y);
        if reach.is_some_and(|r| d > r) {
            break;
        }
        if d < 1e-9 {
            return n.data as f32;
        }
        let wt = 1.0 / d.powf(power);
        sum += wt * n.data;
        weights += wt;
    }
    if weights > 0.0 {
        (sum / weights) as f32
    } else {
        f32::NAN
    }
}

fn run_interpolate(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let t = input(inp, "Points");
    let like = input(inp, "Like");
    let method = p.get("method").unwrap_or_else(|| "tin".into());
    let expr = p.get("value").filter(|v| !v.trim().is_empty());
    let compiled = match &expr {
        Some(e) => Some(crate::expr::compile(e, &t.field_names()).map_err(|e| GbError(format!("Value: {}", e.0)))?),
        None => None,
    };
    let geographic = ctx.geographic(t.crs);
    let each = match p.get("each").filter(|a| !a.trim().is_empty()) {
        Some(a) => Some(t.need_field(a.trim())?),
        None => None,
    };
    let mut points: Vec<(f64, f64, f64)> = Vec::new();
    // With a raster for each value of an attribute: the value of each point.
    let mut keys: Vec<String> = Vec::new();
    let (mut flat, mut empty) = (0usize, 0usize);
    for (i, f) in t.features.iter().enumerate() {
        let Some(g) = &f.geom else { continue };
        let coords = geom::coords(g);
        let z = f.heights();
        for (k, c) in coords.iter().enumerate() {
            let v = match &compiled {
                Some(e) => e.eval(&crate::expr::Row { feature: f, index: i, geographic })?.as_f64(),
                None => z.and_then(|z| z.get(k).copied()),
            };
            match v {
                Some(v) if v.is_finite() => {
                    points.push((c.x, c.y, v));
                    if let Some(a) = each {
                        keys.push(f.attrs[a].to_text());
                    }
                }
                Some(_) => empty += 1,
                None if compiled.is_some() => empty += 1,
                None => flat += 1,
            }
        }
    }
    if points.is_empty() {
        return err(if flat > 0 {
            "The points have no heights. Give the value as an attribute, or set their heights first."
        } else {
            "There are no points with a value to interpolate between."
        });
    }
    if flat + empty > 0 {
        ctx.notes.warn(format!("{} points have no value and were left out.", fmt_count((flat + empty) as u64)));
    }
    // The cells: those of Like, or of a size over the points.
    let (w, h, gt, crs) = match like.grid.as_deref() {
        Some(g) => {
            if g.crs.is_some() && t.crs.is_some() && g.crs != t.crs {
                return err(format!("The raster on Like is in {} and the points in {}. Reproject one of them first.", crs_label(g.crs), crs_label(t.crs)));
            }
            (g.width, g.height, g.geotransform, g.crs.or(t.crs))
        }
        None => {
            let size = number_param(p, "cell", "Cell size")?.unwrap_or(10.0);
            if size <= 0.0 {
                return err("The cell size must be more than 0.");
            }
            let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for (x, y, _) in &points {
                (x0, y0, x1, y1) = (x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y));
            }
            let (w, h, gt) = cells_over([x0, y0, x1, y1], size)?;
            (w, h, gt, t.crs)
        }
    };
    let k = number_param(p, "neighbours", "Nearest points")?.unwrap_or(12.0).clamp(1.0, 1000.0) as usize;
    let power = number_param(p, "power", "Power")?.unwrap_or(2.0);
    let reach = number_param(p, "reach", "As far as")?.filter(|r| *r > 0.0);
    if matches!(method.as_str(), "tin" | "natural" | "spline") && points.len() < 3 {
        return err("Triangles and splines need at least three points. Choose inverse distance or the nearest point.");
    }
    let smoothing = number_param(p, "smoothing", "Smoothing")?.unwrap_or(0.0);
    if smoothing < 0.0 {
        return err("The smoothing must be 0 or more.");
    }
    // The groups of points: all of them, or those of each value, in the order of the values.
    let mut groups: Vec<(String, Vec<Measured>)> = Vec::new();
    if each.is_some() {
        let mut order: Vec<String> = keys.clone();
        order.sort_by(|a, b| match (crate::model::parse_number(a), crate::model::parse_number(b)) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            _ => crate::nodes::alphabetical(a).cmp(&crate::nodes::alphabetical(b)),
        });
        order.dedup();
        if order.len() > 2000 {
            return err(format!("{} has {} values: at most 2000 rasters are made. Make fewer groups.", p.get("each").unwrap_or_default(), order.len()));
        }
        let at: HashMap<&str, usize> = order.iter().enumerate().map(|(k, v)| (v.as_str(), k)).collect();
        groups = order.iter().map(|k| (k.clone(), Vec::new())).collect();
        for (pt, key) in points.iter().zip(&keys) {
            groups[at[key.as_str()]].1.push(*pt);
        }
    }
    let mut made: Vec<(Vec<f32>, Option<Vec<f32>>)> = Vec::new();
    let group_count = groups.len().max(1);
    let all = [(String::new(), points.clone())];
    for (n, (key, pts)) in (if groups.is_empty() { all.iter() } else { groups.iter() }).enumerate() {
        let pts: &Vec<Measured> = pts;
        if group_count > 1 && matches!(method.as_str(), "tin" | "natural" | "spline") && pts.len() < 3 {
            return err(format!("{} has fewer than three points: triangles and splines need at least three.", key));
        }
        if group_count > 1 {
            (ctx.progress)("rasters", n as u64, Some(group_count as u64));
        }
        made.push(interpolate_watched(pts, w, h, gt, &method, k, power, reach, smoothing, p, ctx, group_count == 1)?);
    }
    let keys_made: Vec<String> = groups.iter().map(|g| g.0.clone()).collect();
    if !keys_made.is_empty() {
        // A raster for each value, as pictures over time named by it.
        let grid = |values: Vec<f32>, key: &str| Grid {
            width: w,
            height: h,
            values,
            geotransform: gt,
            crs,
            bands: Vec::new(),
            meta: crate::model::GridMeta { names: Vec::new(), time: Some(key.to_string()) },
        };
        let mut rasters = Vec::new();
        let mut variances = Vec::new();
        for ((values, variance), key) in made.into_iter().zip(&keys_made) {
            rasters.push(grid(values, key));
            if let Some(v) = variance {
                variances.push(grid(v, key));
            }
        }
        ctx.notes.info(format!(
            "{} rasters, one for each {}, from {} points",
            rasters.len(),
            p.get("each").unwrap_or_default(),
            fmt_count(points.len() as u64)
        ));
        let mut out = vec![("Raster".into(), super::remote::series_table(rasters, &[]))];
        if !variances.is_empty() {
            out.push(("Variance".into(), super::remote::series_table(variances, &[])));
        }
        return Ok(out);
    }
    let (values, variance) = made.remove(0);
    let g = Grid { width: w, height: h, values, geotransform: gt, crs, bands: Vec::new(), meta: Default::default() };
    ctx.notes.info(format!("{} points", fmt_count(points.len() as u64)));
    note_grid(&g, ctx, "values");
    let mut out = vec![("Raster".into(), g.into_table())];
    if let Some(variance) = variance {
        let v = Grid { width: w, height: h, values: variance, geotransform: gt, crs, bands: Vec::new(), meta: Default::default() };
        out.push(("Variance".into(), v.into_table()));
    }
    Ok(out)
}

/// The cells of one raster between `points`, worked out in a thread of its own so that the
/// node can say how far it has come and stop when the run is stopped. `say`: whether to tell
/// in the log what it is about to do, as for one large raster.
#[allow(clippy::too_many_arguments)]
fn interpolate_watched(
    pts: &[(f64, f64, f64)],
    w: usize,
    h: usize,
    gt: [f64; 6],
    method: &str,
    k: usize,
    power: f64,
    reach: Option<f64>,
    smoothing: f64,
    p: &P,
    ctx: &mut NodeCtx,
    say: bool,
) -> Result<(Vec<f32>, Option<Vec<f32>>)> {
    let method = method.to_string();
    let variogram = (method == "kriging").then(|| {
        let model = p.get("variogram").and_then(|m| crate::surface_fit::Model::of(&m));
        crate::surface_fit::fit_variogram(pts, model)
    });
    if let (Some(v), true) = (&variogram, say) {
        ctx.notes.info(format!(
            "variogram {}: nugget {}, sill {}, range {}",
            v.model.name(),
            fmt_real((v.nugget * 1000.0).round() / 1000.0),
            fmt_real(((v.nugget + v.sill) * 1000.0).round() / 1000.0),
            fmt_real(v.range.round())
        ));
    }
    let fit = Fit { smoothing, variogram };
    // What it is about to do, at once in the log, as a large raster takes a while.
    let how = match method.as_str() {
        "tin" => "linear in triangles",
        "natural" => "natural neighbours",
        "nearest" => "the nearest point",
        "spline" if pts.len() <= crate::surface_fit::ONE_SPLINE => "a thin plate spline",
        "spline" => "thin plate splines of the nearest points",
        "kriging" => "ordinary kriging",
        _ => "inverse distance",
    };
    if say {
        (ctx.say)(
            crate::run::Level::Info,
            &format!("{}: {} points to {} × {} cells, by {}", ctx.node_name, fmt_count(pts.len() as u64), fmt_count(w as u64), fmt_count(h as u64), how),
        );
    }
    // The work in a thread of its own, so that the node can say how far it has come and
    // stop it when the run is stopped.
    let state = Interpolating::default();
    let total = (w * h) as u64;
    let triangles = matches!(method.as_str(), "tin" | "natural");
    let values = std::thread::scope(|scope| {
        let worker = scope.spawn(|| interpolate_with(pts, w, h, gt, &method, k, power, reach, &fit, &state));
        let mut said_triangles = false;
        while !worker.is_finished() {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if say && triangles && !said_triangles && state.triangles_made.load(std::sync::atomic::Ordering::Relaxed) {
                said_triangles = true;
                (ctx.say)(crate::run::Level::Info, &format!("{}: the triangles are made", ctx.node_name));
            }
            if say {
                (ctx.progress)("cells", state.cells.load(std::sync::atomic::Ordering::Relaxed), Some(total));
            }
            // Passed on to the work, which waits between rows while the run is paused.
            state.pause.store(ctx.gate.pause.load(std::sync::atomic::Ordering::Relaxed), std::sync::atomic::Ordering::Relaxed);
            if ctx.gate.stop.load(std::sync::atomic::Ordering::Relaxed) {
                state.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        worker.join().unwrap_or_else(|_| err("The interpolation failed."))
    })?;
    if state.stop.load(std::sync::atomic::Ordering::Relaxed) {
        return err(crate::model::STOPPED);
    }
    Ok(values)
}

// ---------- Resample raster (RasterResampler) ----------

const RESAMPLE_METHODS: &[(&str, &str)] = &[
    ("nearest", "The cell under the middle: for classes"),
    ("bilinear", "Between the four nearest cells: for heights and measures"),
    ("mean", "The mean of the cells within: to make it coarser"),
    ("majority", "The most common value within: classes made coarser"),
    ("median", "The median of the cells within"),
    ("min", "The smallest within"),
    ("max", "The largest within"),
    ("sum", "The sum of the cells within: people in a population grid"),
];

const RESAMPLE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "cell",
        label: "Cell size",
        kind: ParamKind::Text,
        default: "10",
        hint: "The new size of the cells. A raster connected to Like gives its cells instead, so that the two line up cell by cell",
    },
    ParamSpec {
        key: "factor",
        label: "Or cells into one",
        kind: ParamKind::Text,
        default: "",
        hint: "Instead of a cell size: how many cells across and down become one, such as 4, which makes 1 m cells into 4 m cells. A picture is made coarser this way, by the mean colour",
    },
    ParamSpec {
        key: "method",
        label: "The new value",
        kind: ParamKind::Choice(RESAMPLE_METHODS),
        default: "nearest",
        hint: "Empty cells are left out of those within; a new cell is empty when all its cells are",
    },
];

/// A grid with the values at other cells. Mean and majority gather every cell whose middle
/// lies in a new cell; a new cell without any takes the cell under its middle.
pub fn resample_to(g: &Grid, w: usize, h: usize, gt: [f64; 6], method: &str) -> Grid {
    use rayon::prelude::*;
    let center = |c: usize, r: usize| (gt[0] + (c as f64 + 0.5) * gt[1], gt[3] + (r as f64 + 0.5) * gt[5]);
    let band = |values: &[f32]| -> Vec<f32> {
        let src = Grid {
            width: g.width,
            height: g.height,
            values: values.to_vec(),
            geotransform: g.geotransform,
            crs: g.crs,
            bands: Vec::new(),
            meta: Default::default(),
        };
        match method {
            "mean" | "majority" | "median" | "min" | "max" | "sum" => {
                let mut gathered: Vec<Vec<f32>> = vec![Vec::new(); w * h];
                for r in 0..src.height {
                    for c in 0..src.width {
                        let v = src.values[r * src.width + c];
                        if v.is_nan() {
                            continue;
                        }
                        let (x, y) = src.center(c, r);
                        let (nc, nr) = ((x - gt[0]) / gt[1], (y - gt[3]) / gt[5]);
                        if nc < 0.0 || nr < 0.0 || nc as usize >= w || nr as usize >= h {
                            continue;
                        }
                        gathered[nr as usize * w + nc as usize].push(v);
                    }
                }
                gathered
                    .into_par_iter()
                    .enumerate()
                    .map(|(i, mut vs)| {
                        if vs.is_empty() {
                            let (x, y) = center(i % w, i / w);
                            return src.at(x, y).unwrap_or(f32::NAN);
                        }
                        if method == "mean" {
                            (vs.iter().map(|v| *v as f64).sum::<f64>() / vs.len() as f64) as f32
                        } else {
                            super::raster::combine(&mut vs, method).unwrap_or(f32::NAN)
                        }
                    })
                    .collect()
            }
            _ => (0..w * h)
                .into_par_iter()
                .map(|i| {
                    let (x, y) = center(i % w, i / w);
                    let v = if method == "bilinear" { src.bilinear(x, y) } else { src.at(x, y) };
                    v.unwrap_or(f32::NAN)
                })
                .collect(),
        }
    };
    Grid { width: w, height: h, values: band(&g.values), bands: g.bands.iter().map(|b| band(b)).collect(), meta: g.meta.clone(), geotransform: gt, crs: g.crs }
}

fn run_resample(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let t = input(inp, "Raster");
    let like = input(inp, "Like");
    let method = p.get("method").unwrap_or_else(|| "nearest".into());
    // Cells into one: blocks of cells across and down become one. A picture too.
    let factor = match number_param(p, "factor", "Cells into one")? {
        None => None,
        Some(f) if f >= 1.0 && f.fract() == 0.0 && f <= 10_000.0 => Some(f as usize),
        Some(_) => return err("Cells into one must be a whole number of 1 or more, such as 2 or 4."),
    };
    let picture_alone = t.grid.is_none() && t.image.is_some();
    if like.grid.is_none() && (factor.is_some() || picture_alone) {
        let n = match factor {
            Some(n) => n,
            None => {
                // A cell size for a picture: as many pixels into one as fit in it.
                let size = number_param(p, "cell", "Cell size")?.unwrap_or(10.0);
                let px = t.image.as_deref().map_or(1.0, |i| i.geotransform[1].abs());
                (size / px).round().max(1.0) as usize
            }
        };
        let how = if matches!(method.as_str(), "nearest" | "bilinear") { "mean" } else { method.as_str() };
        let grid = t.grid.as_deref().map(|g| super::raster::generalize_grid(g, n, how));
        let image = t.image.as_deref().map(|i| super::raster::generalize_image(i, n));
        let out = match (grid, image) {
            (None, None) => return err("The stream on Raster has no raster. Read a GeoTIFF or another raster, or connect a tool that makes one."),
            (Some(g), None) => {
                note_grid(&g, ctx, "values");
                g.into_table()
            }
            (g, Some(i)) => {
                if g.is_none() && how != "mean" {
                    ctx.notes.warn("A picture has colours rather than values, so its pixels are put together by their mean colour.");
                }
                i.into_table_with(t.crs, g)
            }
        };
        return Ok(vec![("Raster".into(), out)]);
    }
    let g = grid_on(t, "Raster")?;
    let warped;
    let (g, w, h, gt) = match like.grid.as_deref() {
        Some(l) => {
            let g = match (g.crs, l.crs) {
                (Some(a), Some(b)) if a != b => {
                    ctx.notes.info(format!("The raster was reprojected from {} to {}", crs_label(Some(a)), crs_label(Some(b))));
                    warped = ctx.backend("Reprojecting the raster")?.warp_grid(g, b)?;
                    &warped
                }
                _ => g,
            };
            (g, l.width, l.height, l.geotransform)
        }
        None => {
            let size = number_param(p, "cell", "Cell size")?.unwrap_or(10.0);
            if size <= 0.0 {
                return err("The cell size must be more than 0.");
            }
            let o = g.outline();
            use geo::BoundingRect;
            let r = o.bounding_rect().expect("an outline");
            let gt0 = g.geotransform;
            // Lined up with the corner of the raster, not with whole multiples of the size.
            let w = ((r.width()) / size).round().max(1.0) as usize;
            let h = ((r.height()) / size).round().max(1.0) as usize;
            if w * h > GRID_CELLS {
                return err(format!(
                    "That would be {} × {} cells, more than a raster may have. Choose larger cells.",
                    fmt_count(w as u64),
                    fmt_count(h as u64)
                ));
            }
            (g, w, h, [gt0[0], size, 0.0, gt0[3], 0.0, -size])
        }
    };
    let out = resample_to(g, w, h, gt, &method);
    note_grid(&out, ctx, "values");
    Ok(vec![("Raster".into(), out.into_table())])
}

// ---------- Fill empty cells (RasterFiller) ----------

const FILL_METHODS: &[(&str, &str)] = &[("nearby", "From the cells around, weighted by how near"), ("value", "With one value")];

const FILL_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "method", label: "Fill", kind: ParamKind::Choice(FILL_METHODS), default: "nearby", hint: "" },
    ParamSpec {
        key: "reach",
        label: "As far as",
        kind: ParamKind::Text,
        default: "10",
        hint: "How many cells away the values are taken from. Holes wider than twice this stay empty in the middle",
    },
    ParamSpec { key: "value", label: "Value", kind: ParamKind::Text, default: "0", hint: "For one value: what every empty cell gets" },
];

/// The empty cells filled from the cells with values within `reach` cells, weighted by one
/// over the square of the distance. Gives how many were filled.
pub fn fill_nearby(g: &Grid, reach: usize) -> (Grid, usize) {
    use rayon::prelude::*;
    let (w, h) = (g.width, g.height);
    let r = reach as isize;
    let values: Vec<f32> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let v = g.values[i];
            if !v.is_nan() {
                return v;
            }
            let (c, row) = ((i % w) as isize, (i / w) as isize);
            let (mut sum, mut weights) = (0f64, 0f64);
            for dr in -r..=r {
                let rr = row + dr;
                if rr < 0 || rr >= h as isize {
                    continue;
                }
                for dc in -r..=r {
                    let cc = c + dc;
                    if cc < 0 || cc >= w as isize || (dc == 0 && dr == 0) {
                        continue;
                    }
                    let d2 = (dc * dc + dr * dr) as f64;
                    if d2 > (r * r) as f64 {
                        continue;
                    }
                    let x = g.values[rr as usize * w + cc as usize];
                    if !x.is_nan() {
                        sum += x as f64 / d2;
                        weights += 1.0 / d2;
                    }
                }
            }
            if weights > 0.0 {
                (sum / weights) as f32
            } else {
                f32::NAN
            }
        })
        .collect();
    let filled = g.values.iter().zip(&values).filter(|(a, b)| a.is_nan() && !b.is_nan()).count();
    (Grid { values, ..g.clone() }, filled)
}

fn run_fill(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let g = grid_on(input(inp, "Raster"), "Raster")?;
    let empty = g.values.iter().filter(|v| v.is_nan()).count();
    let (out, filled) = if p.get("method").as_deref() == Some("value") {
        let v = number_param(p, "value", "Value")?.unwrap_or(0.0) as f32;
        let mut out = g.clone();
        out.values.iter_mut().filter(|x| x.is_nan()).for_each(|x| *x = v);
        (out, empty)
    } else {
        let reach = number_param(p, "reach", "As far as")?.unwrap_or(10.0);
        if !(1.0..=500.0).contains(&reach) {
            return err("As far as must be from 1 to 500 cells.");
        }
        fill_nearby(g, reach.round() as usize)
    };
    ctx.notes.info(format!("{} of {} empty cells filled", fmt_count(filled as u64), fmt_count(empty as u64)));
    if filled < empty {
        ctx.notes.warn(format!("{} cells are farther than that from any value, and stay empty.", fmt_count((empty - filled) as u64)));
    }
    Ok(vec![("Raster".into(), out.into_table())])
}

// ---------- Catchments (Watershed) ----------

/// The eight directions, clockwise from east: (column, row) steps.
const D8: [(isize, isize); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

/// Where water runs from each cell of a terrain model: the neighbour of the steepest descent
/// (D8), after the hollows have been filled so that every cell drains to the edge or to an
/// empty cell. None where it leaves the grid. The filling is the priority flood of Barnes,
/// with a tiny slope over flats so that they drain too.
pub fn flow_directions(g: &Grid) -> Vec<Option<u32>> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let (w, h) = (g.width, g.height);
    let n = w * h;
    let mut z: Vec<f64> = g.values.iter().map(|v| *v as f64).collect();
    let mut done = vec![false; n];
    // Ordered by height, then by when they were reached, so that flats drain away from the
    // edge in order.
    let mut heap: BinaryHeap<Reverse<(u64, u64, u32)>> = BinaryHeap::new();
    let key = |v: f64| {
        let b = v.to_bits();
        if v >= 0.0 {
            b ^ (1 << 63)
        } else {
            !b
        }
    };
    let mut order = 0u64;
    let mut down: Vec<Option<u32>> = vec![None; n];
    for i in 0..n {
        let (c, r) = (i % w, i / w);
        let edge = c == 0 || r == 0 || c == w - 1 || r == h - 1;
        let by_empty = !edge && D8.iter().any(|(dc, dr)| z[((r as isize + dr) as usize) * w + (c as isize + dc) as usize].is_nan());
        if z[i].is_nan() {
            done[i] = true;
        } else if edge || by_empty {
            done[i] = true;
            heap.push(Reverse((key(z[i]), order, i as u32)));
            order += 1;
        }
    }
    let (cw, ch) = (g.geotransform[1].abs(), g.geotransform[5].abs());
    let tiny = 1e-5 * cw.min(ch);
    while let Some(Reverse((_, _, i))) = heap.pop() {
        let i = i as usize;
        let (c, r) = ((i % w) as isize, (i / w) as isize);
        for (dc, dr) in D8 {
            let (cc, rr) = (c + dc, r + dr);
            if cc < 0 || rr < 0 || cc >= w as isize || rr >= h as isize {
                continue;
            }
            let j = rr as usize * w + cc as usize;
            if done[j] {
                continue;
            }
            done[j] = true;
            // A cell lower than the one it drains through is raised to just above it.
            if z[j] <= z[i] {
                z[j] = z[i] + tiny;
            }
            down[j] = Some(i as u32);
            heap.push(Reverse((key(z[j]), order, j as u32)));
            order += 1;
        }
    }
    // The steepest way down in the filled terrain, which is the way the flood came where
    // it is flat, and the true steepest descent elsewhere.
    for i in 0..n {
        if z[i].is_nan() {
            down[i] = None;
            continue;
        }
        let (c, r) = ((i % w) as isize, (i / w) as isize);
        let mut best: Option<(f64, usize)> = None;
        for (dc, dr) in D8 {
            let (cc, rr) = (c + dc, r + dr);
            if cc < 0 || rr < 0 || cc >= w as isize || rr >= h as isize {
                continue;
            }
            let j = rr as usize * w + cc as usize;
            if z[j].is_nan() {
                continue;
            }
            let d = ((dc as f64 * cw).powi(2) + (dr as f64 * ch).powi(2)).sqrt();
            let drop = (z[i] - z[j]) / d;
            if drop > 0.0 && best.is_none_or(|b| drop > b.0) {
                best = Some((drop, j));
            }
        }
        if let Some((_, j)) = best {
            down[i] = Some(j as u32);
        }
    }
    down
}

/// How many cells drain through each cell, itself included.
pub fn accumulation(down: &[Option<u32>]) -> Vec<u32> {
    let n = down.len();
    let mut ins = vec![0u32; n];
    for d in down.iter().flatten() {
        ins[*d as usize] += 1;
    }
    let mut acc = vec![1u32; n];
    let mut stack: Vec<usize> = (0..n).filter(|i| ins[*i] == 0).collect();
    while let Some(i) = stack.pop() {
        if let Some(j) = down[i] {
            let j = j as usize;
            acc[j] += acc[i];
            ins[j] -= 1;
            if ins[j] == 0 {
                stack.push(j);
            }
        }
    }
    acc
}

const WATERSHED_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "snap",
        label: "Move outlets",
        kind: ParamKind::Text,
        default: "50",
        hint: "An outlet is moved to the cell with the most water running through it within this distance, so that it lies on the stream",
    },
    ParamSpec {
        key: "stream",
        label: "Streams from",
        kind: ParamKind::Text,
        default: "1",
        hint: "Square kilometres: a cell with water from this much land or more is part of a stream",
    },
    ParamSpec {
        key: "smallest",
        label: "Without outlets, smallest",
        kind: ParamKind::Text,
        default: "1",
        hint: "Square kilometres: without outlets on Outlets, each area that drains to the edge of the terrain this large or larger is a catchment",
    },
];

fn run_watershed(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let g = grid_on(input(inp, "Heights"), "Heights")?;
    if ctx.geographic(g.crs) == Some(true) {
        return err(
            "The heights are in a coordinate system in degrees. Reproject the raster first, such as to EPSG:3006, so that distances and areas are in metres.",
        );
    }
    let outlets = input(inp, "Outlets");
    let (w, h) = (g.width, g.height);
    let cell_area = (g.geotransform[1] * g.geotransform[5]).abs();
    let km2 = |cells: u32| cells as f64 * cell_area / 1e6;
    let down = flow_directions(g);
    let acc = accumulation(&down);
    if ctx.stopped() {
        return err(crate::model::STOPPED);
    }
    // The cells upstream of each outlet: the outlets given, moved onto the stream, or each
    // place where water leaves the terrain with enough land behind it.
    let mut label = vec![0u32; w * h];
    let mut sources: Vec<(usize, Option<usize>)> = Vec::new(); // (cell, feature of Outlets)
    let cells = super::raster089::Cells::of(g);
    if outlets.features.iter().any(|f| f.geom.is_some()) {
        let mut geoms: Vec<Option<Geometry<f64>>> = outlets.features.iter().map(|f| f.geom.clone()).collect();
        if let (Some(from), Some(to)) = (outlets.crs, g.crs) {
            if from != to {
                let b = ctx.backend("Reprojecting the outlets")?;
                geom::transform_all(geoms.iter_mut().flatten(), |xs, ys| b.transform(from, to, xs, ys))?;
            }
        }
        let snap = number_param(p, "snap", "Move outlets")?.unwrap_or(50.0).max(0.0);
        let (cw, ch) = (g.geotransform[1].abs(), g.geotransform[5].abs());
        let (sc, sr) = ((snap / cw).ceil() as isize, (snap / ch).ceil() as isize);
        let mut outside = 0usize;
        for (k, geom) in geoms.iter().enumerate() {
            let Some(geom) = geom else { continue };
            let mut idx = Vec::new();
            cells.of_geometry(&Geometry::Point(geo::Point(geom::coords(geom)[0])), &mut idx);
            let Some(&at) = idx.first() else {
                outside += 1;
                continue;
            };
            let (c0, r0) = ((at % w) as isize, (at / w) as isize);
            let mut best = at;
            for dr in -sr..=sr {
                for dc in -sc..=sc {
                    let (c, r) = (c0 + dc, r0 + dr);
                    if c < 0 || r < 0 || c >= w as isize || r >= h as isize || ((dc as f64 * cw).powi(2) + (dr as f64 * ch).powi(2)).sqrt() > snap {
                        continue;
                    }
                    let j = r as usize * w + c as usize;
                    if !g.values[j].is_nan() && acc[j] > acc[best] {
                        best = j;
                    }
                }
            }
            sources.push((best, Some(k)));
        }
        if outside > 0 {
            ctx.notes.warn(format!("{} outlets lie outside the terrain and were left out.", fmt_count(outside as u64)));
        }
    } else {
        let smallest = number_param(p, "smallest", "Without outlets, smallest")?.unwrap_or(1.0);
        for i in 0..w * h {
            if down[i].is_none() && !g.values[i].is_nan() && km2(acc[i]) >= smallest {
                sources.push((i, None));
            }
        }
        sources.sort_by_key(|s| std::cmp::Reverse(acc[s.0]));
    }
    if sources.is_empty() {
        return err("No catchment is that large. Make Without outlets, smallest smaller, or connect outlets to Outlets.");
    }
    // Upstream from each outlet; an outlet inside the catchment of another, larger one takes
    // its own part, as nested catchments are usually drawn.
    let mut ups: Vec<Vec<u32>> = vec![Vec::new(); w * h];
    for (i, d) in down.iter().enumerate() {
        if let Some(j) = d {
            ups[*j as usize].push(i as u32);
        }
    }
    let mut order: Vec<usize> = (0..sources.len()).collect();
    order.sort_by_key(|k| acc[sources[*k].0]);
    let mut sizes = vec![0u32; sources.len()];
    for k in order {
        let start = sources[k].0;
        if label[start] != 0 {
            continue;
        }
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            if label[i] != 0 {
                continue;
            }
            label[i] = k as u32 + 1;
            sizes[k] += 1;
            stack.extend(ups[i].iter().map(|u| *u as usize));
        }
    }
    // The catchments as areas, through the cells that carry their number.
    let labels =
        Grid { values: label.iter().map(|l| if *l == 0 { f32::NAN } else { *l as f32 }).collect(), bands: Vec::new(), meta: Default::default(), ..g.clone() };
    let polys = ctx.backend("Catchments")?.polygonize(&labels, "catchment", false)?;
    let mut areas = Table {
        fields: vec![Field::new("catchment", FieldType::Int), Field::new("area_km2", FieldType::Real), Field::new("outlet_flow_km2", FieldType::Real)],
        crs: g.crs,
        ..Default::default()
    };
    for f in &outlets.fields {
        if areas.field_index(&f.name).is_none() {
            areas.fields.push(f.clone());
        }
    }
    let mut parts: HashMap<usize, Vec<geo::Polygon<f64>>> = HashMap::new();
    for f in &polys.features {
        let k = f.attrs.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
        if k == 0 {
            continue;
        }
        parts.entry(k - 1).or_default().extend(f.geom.as_ref().map(geom::polygons_of).unwrap_or_default());
    }
    for (k, (cell, from)) in sources.iter().enumerate() {
        let Some(ps) = parts.remove(&k) else { continue };
        let mut attrs =
            vec![Value::Int(k as i64 + 1), Value::Real((km2(sizes[k]) * 1000.0).round() / 1000.0), Value::Real((km2(acc[*cell]) * 1000.0).round() / 1000.0)];
        attrs.resize(areas.fields.len(), Value::Null);
        if let Some(fi) = from {
            for (f, v) in outlets.fields.iter().zip(&outlets.features[*fi].attrs) {
                if let Some(at) = areas.field_index(&f.name) {
                    if at >= 3 {
                        attrs[at] = v.clone();
                    }
                }
            }
        }
        let geom = if ps.len() == 1 { Geometry::Polygon(ps.into_iter().next().unwrap()) } else { Geometry::MultiPolygon(geo::MultiPolygon::new(ps)) };
        areas.features.push(Feature::new(attrs, Some(geom)));
    }
    // The streams: each stream cell joined to the one it drains to, in lines from a source or
    // a confluence to the next.
    let stream_km2 = number_param(p, "stream", "Streams from")?.unwrap_or(1.0).max(0.0);
    let is_stream = |i: usize| km2(acc[i]) >= stream_km2 && !g.values[i].is_nan();
    let mut stream_ins = vec![0u8; w * h];
    for (i, d) in down.iter().enumerate() {
        if let (true, Some(j)) = (is_stream(i), d) {
            stream_ins[*j as usize] = stream_ins[*j as usize].saturating_add(1);
        }
    }
    let mut streams = Table { fields: vec![Field::new("flow_km2", FieldType::Real), Field::new("order", FieldType::Int)], crs: g.crs, ..Default::default() };
    // Strahler order, from the sources down.
    let mut strahler = vec![0u8; w * h];
    let mut seen_in = vec![(0u8, 0u8); w * h]; // (highest order coming in, how many with it)
    let mut ready: Vec<usize> = (0..w * h).filter(|i| is_stream(*i) && stream_ins[*i] == 0).collect();
    let mut left = stream_ins.clone();
    let order_of = |i: usize, strahler: &mut Vec<u8>, seen_in: &Vec<(u8, u8)>| {
        let (hi, n) = seen_in[i];
        strahler[i] = if hi == 0 {
            1
        } else if n >= 2 {
            hi + 1
        } else {
            hi
        };
    };
    while let Some(i) = ready.pop() {
        order_of(i, &mut strahler, &seen_in);
        if let Some(j) = down[i] {
            let j = j as usize;
            if is_stream(j) {
                let o = strahler[i];
                let s = &mut seen_in[j];
                if o > s.0 {
                    *s = (o, 1);
                } else if o == s.0 {
                    s.1 += 1;
                }
                left[j] -= 1;
                if left[j] == 0 {
                    ready.push(j);
                }
            }
        }
    }
    for i in 0..w * h {
        // A line starts at a source or just below a confluence, and goes on until the next.
        if !is_stream(i) || stream_ins[i] == 1 {
            continue;
        }
        let mut line = vec![geo::Coord::from(g.center(i % w, i / w))];
        let mut at = i;
        while let Some(j) = down[at] {
            let j = j as usize;
            line.push(geo::Coord::from(g.center(j % w, j / w)));
            if !is_stream(j) || stream_ins[j] != 1 || strahler[j] != strahler[i] {
                break;
            }
            at = j;
        }
        if line.len() >= 2 {
            streams.features.push(Feature::new(
                vec![Value::Real((km2(acc[at]) * 1000.0).round() / 1000.0), Value::Int(strahler[i] as i64)],
                Some(Geometry::LineString(geo::LineString::new(line))),
            ));
        }
    }
    let flow = Grid {
        values: acc.iter().zip(&g.values).map(|(a, v)| if v.is_nan() { f32::NAN } else { (*a as f64 * cell_area) as f32 }).collect(),
        bands: Vec::new(),
        meta: Default::default(),
        ..g.clone()
    };
    ctx.notes.info(format!("{} catchments, {} stream lines", fmt_count(areas.len() as u64), fmt_count(streams.len() as u64)));
    Ok(vec![("Catchments".into(), areas), ("Streams".into(), streams), ("Flow".into(), flow.into_table())])
}

/// The tools of this module, for the registry in mod.rs.
pub(super) const TYPES: &[NodeType] = &[
    NodeType {
        name: "PointInterpolator",
        title: "Interpolate points to raster",
        hidden: false,
        group: Group::Transformer,
        category: "Raster",
        desc: "Makes a raster of values between points: heights from measured points, depths from soundings, noise or temperature from where it was measured. Linear in triangles (TIN), smooth by natural neighbours, by inverse distance, the nearest point, a thin plate spline, or kriging, which also gives how uncertain each cell is on Variance, at a cell size or on the cells of a raster on Like.",
        inputs: &["Points", "Like"],
        outputs: &["Raster"],
        ports: Some(interpolate_ports),
        params: INTERPOLATE_PARAMS,
        run: run_interpolate,
        summary: |p| p.get("method").unwrap_or_else(|| "tin".into()),
    },
    NodeType {
        name: "RasterResampler",
        title: "Resample raster",
        hidden: false,
        group: Group::Transformer,
        category: "Raster",
        desc: "Gives a raster other cells: a cell size, or the cells of a raster on Like, so that two rasters line up cell by cell for Raster calculator. The cell under the middle for classes, between the nearest for heights, or the mean, most common value, median, smallest, largest or sum of the cells within to make it coarser. Or a number of cells across and down into one, for grids and pictures, which was Generalize raster before 0.96.8.",
        inputs: &["Raster", "Like"],
        outputs: &["Raster"],
        ports: None,
        params: RESAMPLE_PARAMS,
        run: run_resample,
        summary: |p| p.get("method").unwrap_or_else(|| "nearest".into()),
    },
    NodeType {
        name: "RasterFiller",
        title: "Fill empty cells",
        hidden: false,
        group: Group::Transformer,
        category: "Raster",
        desc: "Fills the empty cells of a raster: holes in a terrain model under water or buildings, gaps between scans. From the cells around, weighted by how near they are, or with one value.",
        inputs: &["Raster"],
        outputs: &["Raster"],
        ports: None,
        params: FILL_PARAMS,
        run: run_fill,
        summary: |p| if p.get("method").as_deref() == Some("value") { format!("with {}", p.get("value").unwrap_or_else(|| "0".into())) } else { String::new() },
    },
    NodeType {
        name: "Watershed",
        title: "Catchments and streams",
        hidden: false,
        group: Group::Transformer,
        category: "Terrain",
        desc: "Follows the water over a terrain model: the catchment above each outlet on Outlets, or the areas that drain off the terrain, as polygons with their area; the streams, with their order (Strahler) and the land they drain; and the flow, the area upstream of each cell, as a raster. Hollows are filled first, so that all water runs off.",
        inputs: &["Heights", "Outlets"],
        outputs: &["Catchments", "Streams", "Flow"],
        ports: None,
        params: WATERSHED_PARAMS,
        run: run_watershed,
        summary: |_| String::new(),
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn points() -> Table {
        // Heights on a plane z = x + 2y, at the corners and the middle of a 100 m square.
        let pts = [(0.0, 0.0), (100.0, 0.0), (0.0, 100.0), (100.0, 100.0), (50.0, 50.0)];
        Table {
            fields: vec![Field::new("depth", FieldType::Real)],
            crs: Some(3006),
            features: pts
                .iter()
                .map(|(x, y)| Feature {
                    attrs: vec![Value::Real(x * 0.1)],
                    geom: Some(Geometry::Point(geo::Point::new(*x, *y))),
                    z: Some(Arc::from(vec![x + 2.0 * y])),
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn points_are_interpolated_and_rasters_resampled_and_filled() {
        let (out, _) = run_for_test("PointInterpolator", &[("cell", "10")], vec![("Points", points())]).unwrap();
        let g = out[0].1.grid.clone().unwrap();
        assert_eq!((g.width, g.height), (10, 10));
        // A plane is given back exactly by the triangles.
        let v = g.at(25.0, 35.0).unwrap();
        assert!((v - (25.0 + 70.0)).abs() < 1e-3, "{}", v);
        for m in ["natural", "idw", "nearest"] {
            let (out, _) = run_for_test("PointInterpolator", &[("cell", "10"), ("method", m), ("value", "depth")], vec![("Points", points())]).unwrap();
            let g = out[0].1.grid.clone().unwrap();
            let v = g.at(95.0, 95.0).unwrap();
            assert!((9.0..=10.0).contains(&v), "{} gives {}", m, v);
        }
        // The cells are counted as they are done, so that the log can say how far it has
        // come; once stopped, the rows left are empty.
        let pts = [(0.0, 0.0, 1.0), (100.0, 0.0, 2.0), (0.0, 100.0, 3.0), (100.0, 100.0, 4.0)];
        let gt = [0.0, 10.0, 0.0, 100.0, 0.0, -10.0];
        for m in ["tin", "natural", "idw", "nearest"] {
            let state = Interpolating::default();
            let v = interpolate(&pts, 10, 10, gt, m, 12, 2.0, None, &state).unwrap();
            assert_eq!(state.cells.load(std::sync::atomic::Ordering::Relaxed), 100, "{}", m);
            assert_eq!(state.triangles_made.load(std::sync::atomic::Ordering::Relaxed), matches!(m, "tin" | "natural"), "{}", m);
            assert!(v.iter().all(|v| v.is_finite()), "{}", m);
            let stopped = Interpolating::default();
            stopped.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            let v = interpolate(&pts, 10, 10, gt, m, 12, 2.0, None, &stopped).unwrap();
            assert!(v.iter().all(|v| v.is_nan()), "{}", m);
        }
        // Resample to 20 m: the mean of four cells, and the cell under the middle.
        let fine = Grid {
            width: 4,
            height: 2,
            values: vec![1.0, 3.0, 5.0, 7.0, 1.0, 3.0, 5.0, 7.0],
            geotransform: [0.0, 10.0, 0.0, 20.0, 0.0, -10.0],
            crs: None,
            bands: Vec::new(),
            meta: Default::default(),
        };
        let mean = resample_to(&fine, 2, 1, [0.0, 20.0, 0.0, 20.0, 0.0, -20.0], "mean");
        assert_eq!(mean.values, [2.0, 6.0]);
        let (out, _) = run_for_test("RasterResampler", &[("cell", "5"), ("method", "nearest")], vec![("Raster", fine.clone().into_table())]).unwrap();
        let g = out[0].1.grid.clone().unwrap();
        assert_eq!((g.width, g.height, g.get(2, 0)), (8, 4, Some(3.0)));
        // A hole filled from around it.
        let mut holed = fine.clone();
        holed.values[1] = f32::NAN;
        let (filled, n) = fill_nearby(&holed, 2);
        assert_eq!(n, 1);
        assert!(filled.values[1] > 1.0 && filled.values[1] < 7.0);
    }

    #[test]
    fn water_runs_down_into_catchments_and_streams() {
        // A valley along the middle, falling to the south: two slopes drain into it.
        let (w, h) = (21usize, 30usize);
        let values = (0..w * h).map(|i| ((i % w) as f32 - 10.0).abs() * 2.0 + (h - i / w) as f32 * 0.5).collect();
        let g = Grid {
            width: w,
            height: h,
            values,
            geotransform: [0.0, 10.0, 0.0, 300.0, 0.0, -10.0],
            crs: Some(3006),
            bands: Vec::new(),
            meta: Default::default(),
        };
        let down = flow_directions(&g);
        let acc = accumulation(&down);
        // The bottom of the valley gathers the most.
        let bottom = (h - 1) * w + 10;
        assert_eq!(acc.iter().max(), Some(&acc[bottom]));
        assert!(acc[bottom] as usize > w * h / 3, "{}", acc[bottom]);
        // A hollow is filled and drains over its rim.
        let mut pit = g.clone();
        pit.values[15 * w + 10] = -5.0;
        let down = flow_directions(&pit);
        let acc2 = accumulation(&down);
        assert!(acc2[bottom] >= acc[bottom] - 1, "{} {}", acc2[bottom], acc[bottom]);
    }
}

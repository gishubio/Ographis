//! Surfaces fitted to points with values, for Interpolate points to raster: a thin plate
//! spline, which bends as little as it can and goes through the points, and ordinary
//! kriging, which weighs the nearest points by how alike points at such distances are, as
//! a variogram fitted to the points tells, and says how uncertain each value is.

use rstar::{primitives::GeomWithData, RTree};

/// Solves `a x = b` for an `n` × `n` matrix `a`, row by row, by Gaussian elimination with
/// partial pivoting. `b` becomes `x`. False when the matrix is singular.
pub fn solve(a: &mut [f64], b: &mut [f64], n: usize) -> bool {
    for col in 0..n {
        let pivot = (col..n).max_by(|i, j| a[i * n + col].abs().total_cmp(&a[j * n + col].abs())).unwrap_or(col);
        if a[pivot * n + col].abs() < 1e-12 {
            return false;
        }
        if pivot != col {
            for k in 0..n {
                a.swap(col * n + k, pivot * n + k);
            }
            b.swap(col, pivot);
        }
        let d = a[col * n + col];
        for row in col + 1..n {
            let f = a[row * n + col] / d;
            if f != 0.0 {
                for k in col..n {
                    a[row * n + k] -= f * a[col * n + k];
                }
                b[row] -= f * b[col];
            }
        }
    }
    for col in (0..n).rev() {
        let mut s = b[col];
        for k in col + 1..n {
            s -= a[col * n + k] * b[k];
        }
        b[col] = s / a[col * n + col];
    }
    b.iter().all(|v| v.is_finite())
}

// ---------- Thin plate spline ----------

/// Points up to this many are fitted by one spline over all of them; with more, each cell
/// gets a spline of its nearest points.
pub const ONE_SPLINE: usize = 1000;

/// r² ln r, from r².
fn kernel(r2: f64) -> f64 {
    if r2 <= 0.0 {
        0.0
    } else {
        0.5 * r2 * r2.ln()
    }
}

/// A thin plate spline through points: a plane and a sum of r² ln r about each point, in
/// coordinates moved to the middle of the points and scaled to about 1, so that the numbers
/// stay well apart from each other.
pub struct Spline {
    centre: (f64, f64),
    scale: f64,
    at: Vec<(f64, f64)>,
    weights: Vec<f64>,
    plane: [f64; 3],
}

impl Spline {
    /// The spline through `points` of (x, y, value). `smoothing` 0 goes through every point;
    /// more lets it pass beside them, for values that are measured with noise. None for
    /// fewer than three points, or points on one line.
    pub fn fit(points: &[(f64, f64, f64)], smoothing: f64) -> Option<Spline> {
        let n = points.len();
        if n < 3 {
            return None;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for (x, y, _) in points {
            (x0, y0, x1, y1) = (x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y));
        }
        let centre = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let scale = (x1 - x0).max(y1 - y0).max(1e-9);
        let at: Vec<(f64, f64)> = points.iter().map(|(x, y, _)| ((x - centre.0) / scale, (y - centre.1) / scale)).collect();
        let m = n + 3;
        let mut a = vec![0.0; m * m];
        let mut b = vec![0.0; m];
        for i in 0..n {
            for j in 0..n {
                let (dx, dy) = (at[i].0 - at[j].0, at[i].1 - at[j].1);
                a[i * m + j] = kernel(dx * dx + dy * dy);
            }
            a[i * m + i] += smoothing;
            for (k, v) in [1.0, at[i].0, at[i].1].into_iter().enumerate() {
                a[i * m + n + k] = v;
                a[(n + k) * m + i] = v;
            }
            b[i] = points[i].2;
        }
        if !solve(&mut a, &mut b, m) {
            return None;
        }
        Some(Spline { centre, scale, at, weights: b[..n].to_vec(), plane: [b[n], b[n + 1], b[n + 2]] })
    }

    /// The value of the spline at (x, y).
    pub fn value(&self, x: f64, y: f64) -> f64 {
        let (u, v) = ((x - self.centre.0) / self.scale, (y - self.centre.1) / self.scale);
        let mut s = self.plane[0] + self.plane[1] * u + self.plane[2] * v;
        for (p, w) in self.at.iter().zip(&self.weights) {
            let (dx, dy) = (u - p.0, v - p.1);
            s += w * kernel(dx * dx + dy * dy);
        }
        s
    }
}

/// Splines of the nearest points, one at a time for a row of cells: a cell whose nearest
/// points are the same as those of the cell before uses the same spline.
pub struct LocalSplines<'a> {
    tree: &'a RTree<GeomWithData<[f64; 2], usize>>,
    points: &'a [(f64, f64, f64)],
    k: usize,
    smoothing: f64,
    last: Option<(Vec<usize>, Option<Spline>)>,
}

impl<'a> LocalSplines<'a> {
    pub fn new(tree: &'a RTree<GeomWithData<[f64; 2], usize>>, points: &'a [(f64, f64, f64)], k: usize, smoothing: f64) -> Self {
        LocalSplines { tree, points, k: k.max(6), smoothing, last: None }
    }

    /// The value at (x, y) of the spline of its nearest points, or None where they lie on
    /// one line.
    pub fn value(&mut self, x: f64, y: f64) -> Option<f64> {
        let mut near: Vec<usize> = self.tree.nearest_neighbor_iter([x, y]).take(self.k).map(|n| n.data).collect();
        near.sort_unstable();
        if self.last.as_ref().is_none_or(|l| l.0 != near) {
            let pts: Vec<(f64, f64, f64)> = near.iter().map(|i| self.points[*i]).collect();
            self.last = Some((near, Spline::fit(&pts, self.smoothing)));
        }
        self.last.as_ref().and_then(|l| l.1.as_ref()).map(|s| s.value(x, y))
    }
}

// ---------- Kriging ----------

/// The shape of a variogram: how fast unlikeness grows with distance up to the range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Model {
    Spherical,
    Exponential,
    Gaussian,
}

impl Model {
    pub fn of(name: &str) -> Option<Model> {
        match name {
            "spherical" => Some(Model::Spherical),
            "exponential" => Some(Model::Exponential),
            "gaussian" => Some(Model::Gaussian),
            _ => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Model::Spherical => "spherical",
            Model::Exponential => "exponential",
            Model::Gaussian => "Gaussian",
        }
    }

    /// From 0 at no distance towards 1 at the range and beyond; for exponential and
    /// Gaussian, 95 % at the range.
    fn shape(&self, h: f64, range: f64) -> f64 {
        let r = h / range.max(1e-12);
        match self {
            Model::Spherical => {
                if r >= 1.0 {
                    1.0
                } else {
                    1.5 * r - 0.5 * r * r * r
                }
            }
            Model::Exponential => 1.0 - (-3.0 * r).exp(),
            Model::Gaussian => 1.0 - (-3.0 * r * r).exp(),
        }
    }
}

/// How unlike the values of two points are, by their distance: a nugget at once, rising by
/// a partial sill up to the range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Variogram {
    pub model: Model,
    pub nugget: f64,
    pub sill: f64,
    pub range: f64,
}

impl Variogram {
    pub fn at(&self, h: f64) -> f64 {
        if h <= 0.0 {
            0.0
        } else {
            self.nugget + self.sill * self.model.shape(h, self.range)
        }
    }
}

/// At most this many points are compared in pairs to fit the variogram.
const PAIRED: usize = 1500;
/// The distances are put in this many classes.
const LAGS: usize = 15;

/// The variogram that fits the points best: of the shape given, or of the one of the three
/// that fits best. The half variance of the value differences of pairs of points, in classes
/// of distance up to half the extent of the points, is fitted by weighted least squares,
/// each class weighed by its number of pairs.
pub fn fit_variogram(points: &[(f64, f64, f64)], model: Option<Model>) -> Variogram {
    let step = points.len().div_ceil(PAIRED).max(1);
    let sample: Vec<&(f64, f64, f64)> = points.iter().step_by(step).collect();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y, _) in points {
        (x0, y0, x1, y1) = (x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y));
    }
    let max_lag = ((x1 - x0).hypot(y1 - y0) / 2.0).max(1e-9);
    let (mut sum, mut count) = ([0.0f64; LAGS], [0usize; LAGS]);
    for i in 0..sample.len() {
        for j in i + 1..sample.len() {
            let h = (sample[i].0 - sample[j].0).hypot(sample[i].1 - sample[j].1);
            if h <= 0.0 || h >= max_lag {
                continue;
            }
            let k = ((h / max_lag) * LAGS as f64) as usize;
            let d = sample[i].2 - sample[j].2;
            sum[k.min(LAGS - 1)] += 0.5 * d * d;
            count[k.min(LAGS - 1)] += 1;
        }
    }
    let lags: Vec<(f64, f64, f64)> =
        (0..LAGS).filter(|k| count[*k] > 0).map(|k| ((k as f64 + 0.5) * max_lag / LAGS as f64, sum[k] / count[k] as f64, count[k] as f64)).collect();
    let n = points.len() as f64;
    let mean = points.iter().map(|p| p.2).sum::<f64>() / n.max(1.0);
    let variance = points.iter().map(|p| (p.2 - mean).powi(2)).sum::<f64>() / n.max(1.0);
    let fallback = Variogram { model: model.unwrap_or(Model::Spherical), nugget: 0.0, sill: variance.max(1e-12), range: max_lag };
    if lags.len() < 3 {
        return fallback;
    }
    let models = match model {
        Some(m) => vec![m],
        None => vec![Model::Spherical, Model::Exponential, Model::Gaussian],
    };
    let mut best: Option<(f64, Variogram)> = None;
    for m in models {
        for step in 1..=60 {
            let range = max_lag * 1.5 * step as f64 / 60.0;
            // γ ≈ nugget + sill · shape(h): weighted least squares for the two, neither below 0.
            let fit = |with_nugget: bool| -> (f64, f64) {
                let (mut sw, mut sf, mut sg, mut sff, mut sfg) = (0.0, 0.0, 0.0, 0.0, 0.0);
                for (h, g, w) in &lags {
                    let f = m.shape(*h, range);
                    sw += w;
                    sf += w * f;
                    sg += w * g;
                    sff += w * f * f;
                    sfg += w * f * g;
                }
                if !with_nugget {
                    return (0.0, if sff > 0.0 { (sfg / sff).max(0.0) } else { 0.0 });
                }
                let det = sw * sff - sf * sf;
                if det.abs() < 1e-12 {
                    return (sg / sw, 0.0);
                }
                ((sff * sg - sf * sfg) / det, (sw * sfg - sf * sg) / det)
            };
            let (mut nugget, mut sill) = fit(true);
            if nugget < 0.0 || sill < 0.0 {
                (nugget, sill) = fit(false);
            }
            let v = Variogram { model: m, nugget, sill, range };
            let err: f64 = lags.iter().map(|(h, g, w)| w * (g - v.at(*h)).powi(2)).sum();
            if best.as_ref().is_none_or(|b| err < b.0) {
                best = Some((err, v));
            }
        }
    }
    match best {
        Some((_, v)) if v.nugget + v.sill > 0.0 => v,
        _ => fallback,
    }
}

/// The ordinary kriging estimate at (x, y) from its `k` nearest points, and its variance.
/// None where the points around cannot be solved for, as when they all lie in one place.
pub fn krige(
    tree: &RTree<GeomWithData<[f64; 2], usize>>,
    points: &[(f64, f64, f64)],
    v: &Variogram,
    x: f64,
    y: f64,
    k: usize,
    reach: Option<f64>,
) -> Option<(f64, f64)> {
    let near: Vec<usize> = tree
        .nearest_neighbor_iter([x, y])
        .take(k.max(1))
        .filter(|n| reach.is_none_or(|r| (n.geom()[0] - x).hypot(n.geom()[1] - y) <= r))
        .map(|n| n.data)
        .collect();
    let n = near.len();
    if n == 0 {
        return None;
    }
    if let Some(i) = near.iter().find(|i| points[**i].0 == x && points[**i].1 == y) {
        return Some((points[*i].2, 0.0));
    }
    if n == 1 {
        let p = points[near[0]];
        return Some((p.2, 2.0 * v.at((p.0 - x).hypot(p.1 - y))));
    }
    let m = n + 1;
    let mut a = vec![0.0; m * m];
    let mut b = vec![0.0; m];
    for (r, i) in near.iter().enumerate() {
        let (pi, qi) = (points[*i].0, points[*i].1);
        for (c, j) in near.iter().enumerate() {
            a[r * m + c] = v.at((pi - points[*j].0).hypot(qi - points[*j].1));
        }
        a[r * m + n] = 1.0;
        a[n * m + r] = 1.0;
        b[r] = v.at((pi - x).hypot(qi - y));
    }
    b[n] = 1.0;
    let to_point = b.clone();
    if !solve(&mut a, &mut b, m) {
        return None;
    }
    let value: f64 = near.iter().zip(&b).map(|(i, l)| l * points[*i].2).sum();
    let variance: f64 = b[..n].iter().zip(&to_point[..n]).map(|(l, g)| l * g).sum::<f64>() + b[n];
    Some((value, variance.max(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(points: &[(f64, f64, f64)]) -> RTree<GeomWithData<[f64; 2], usize>> {
        RTree::bulk_load(points.iter().enumerate().map(|(i, p)| GeomWithData::new([p.0, p.1], i)).collect())
    }

    #[test]
    fn a_linear_system_is_solved() {
        let mut a = vec![2.0, 1.0, 1.0, 3.0];
        let mut b = vec![3.0, 5.0];
        assert!(solve(&mut a, &mut b, 2));
        assert!((b[0] - 0.8).abs() < 1e-12 && (b[1] - 1.4).abs() < 1e-12);
        let mut s = vec![1.0, 2.0, 2.0, 4.0];
        assert!(!solve(&mut s, &mut [1.0, 2.0], 2));
    }

    #[test]
    fn a_spline_goes_through_its_points_and_keeps_a_plane_flat() {
        let pts: Vec<(f64, f64, f64)> = (0..30).map(|i| (((i * 37) % 100) as f64, ((i * 53) % 100) as f64, ((i * 11) % 7) as f64)).collect();
        let s = Spline::fit(&pts, 0.0).unwrap();
        for p in &pts {
            assert!((s.value(p.0, p.1) - p.2).abs() < 1e-6, "{:?} gives {}", p, s.value(p.0, p.1));
        }
        // Values on a plane give the plane everywhere.
        let plane: Vec<(f64, f64, f64)> = pts.iter().map(|p| (p.0, p.1, 3.0 + 0.5 * p.0 - 0.25 * p.1)).collect();
        let s = Spline::fit(&plane, 0.0).unwrap();
        assert!((s.value(50.0, 50.0) - (3.0 + 25.0 - 12.5)).abs() < 1e-6);
        // Points on one line give no spline.
        assert!(Spline::fit(&[(0.0, 0.0, 1.0), (1.0, 1.0, 2.0), (2.0, 2.0, 3.0)], 0.0).is_none());
    }

    #[test]
    fn local_splines_reuse_the_spline_of_the_same_points() {
        let pts: Vec<(f64, f64, f64)> = (0..200).map(|i| ((i % 20) as f64 * 10.0, (i / 20) as f64 * 10.0, (i % 20) as f64)).collect();
        let t = tree(&pts);
        let mut l = LocalSplines::new(&t, &pts, 12, 0.0);
        let v = l.value(55.0, 45.0).unwrap();
        assert!((v - 5.5).abs() < 1e-6, "{}", v);
    }

    #[test]
    fn a_variogram_is_fitted_and_kriging_honours_the_points() {
        // A smooth surface over a grid of points: values rise towards the east.
        let pts: Vec<(f64, f64, f64)> =
            (0..400).map(|i| ((i % 20) as f64 * 50.0, (i / 20) as f64 * 50.0, ((i % 20) as f64 * 0.3).sin() * 10.0 + (i / 20) as f64 * 0.1)).collect();
        let v = fit_variogram(&pts, None);
        assert!(v.sill > 0.0 && v.range > 0.0, "{:?}", v);
        let t = tree(&pts);
        // At a point: its value, with no uncertainty.
        let (z, var) = krige(&t, &pts, &v, 100.0, 100.0, 12, None).unwrap();
        assert!((z - pts[42].2).abs() < 1e-9 && var == 0.0);
        // Between points: between their values, and more uncertain far away than near.
        let (z, near_var) = krige(&t, &pts, &v, 125.0, 125.0, 12, None).unwrap();
        assert!(z.is_finite());
        let (_, far_var) = krige(&t, &pts, &v, 1500.0, 1500.0, 12, None).unwrap();
        assert!(far_var > near_var, "{} {}", far_var, near_var);
        // A shape that is asked for is the one fitted.
        assert_eq!(fit_variogram(&pts, Some(Model::Gaussian)).model, Model::Gaussian);
    }
}

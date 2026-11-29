//! Marks on a grid of heights, as a printed topographic map or a sea chart has them: cliffs
//! where the ground falls steeply, the heights of the tops, and depths over the water.

use super::*;
use crate::model::Grid;

/// The value of the cell under a point of the map, None outside the grid or where it has none.
fn value_at(g: &Grid, x: f64, y: f64) -> Option<f64> {
    let gt = g.geotransform;
    if gt[1] == 0.0 || gt[5] == 0.0 {
        return None;
    }
    let (c, r) = (((x - gt[0]) / gt[1]).floor(), ((y - gt[3]) / gt[5]).floor());
    if c < 0.0 || r < 0.0 || c as usize >= g.width || r as usize >= g.height {
        return None;
    }
    let v = g.values[r as usize * g.width + c as usize];
    (!v.is_nan()).then_some(v as f64)
}

/// The grid seen from the map: its value every `step` pixels across the picture, row by row,
/// NaN where it has none.
fn sampled(g: &Grid, origin: [f64; 2], px: f64, size: (usize, usize), step: usize) -> (Vec<f64>, usize, usize) {
    let (w, h) = (size.0.div_ceil(step), size.1.div_ceil(step));
    let mut out = Vec::with_capacity(w * h);
    for r in 0..h {
        for c in 0..w {
            let (x, y) = (origin[0] + ((c * step) as f64 + step as f64 / 2.0) * px, origin[1] - ((r * step) as f64 + step as f64 / 2.0) * px);
            out.push(value_at(g, x, y).unwrap_or(f64::NAN));
        }
    }
    (out, w, h)
}

/// Cliffs: where the ground falls more than `degrees`, a line along the top of the steep
/// slope, and teeth from it down the slope as far as it stays steep. Looked at every `every`
/// pixels; in pixels on the picture: the pieces of the line along the tops, and each tooth
/// from the top to its tip.
#[allow(clippy::type_complexity)]
pub fn cliffs(g: &Grid, origin: [f64; 2], px: f64, size: (usize, usize), every: f32, degrees: f32) -> (Vec<([f32; 2], [f32; 2])>, Vec<([f32; 2], [f32; 2])>) {
    let gt = g.geotransform;
    if gt[1] == 0.0 || gt[5] == 0.0 || g.width < 3 || g.height < 3 {
        return (Vec::new(), Vec::new());
    }
    let at = |c: f64, r: f64| -> Option<f64> {
        let (x, y) = (c.floor() as i64, r.floor() as i64);
        if x < 0 || y < 0 || x as usize >= g.width || y as usize >= g.height {
            return None;
        }
        let v = g.values[y as usize * g.width + x as usize];
        (!v.is_nan()).then_some(v as f64)
    };
    let limit = (degrees.clamp(1.0, 89.0) as f64).to_radians().tan();
    let step = every.max(2.0) as f64;
    // The slope measured over about a step, so that the cliffs follow the ground the map
    // shows rather than every stone in it.
    let span = (step * px / gt[1].abs()).max(1.0);
    let (w, h) = ((size.0 as f64 / step).ceil() as usize, (size.1 as f64 / step).ceil() as usize);
    // Down the slope at each spot of the lattice, where it is steep enough.
    let mut down: Vec<Option<(f64, f64)>> = Vec::with_capacity(w * h);
    for r in 0..h {
        for c in 0..w {
            let (x, y) = (origin[0] + (c as f64 + 0.5) * step * px, origin[1] - (r as f64 + 0.5) * step * px);
            let (gc, gr) = ((x - gt[0]) / gt[1], (y - gt[3]) / gt[5]);
            let d = match (at(gc - span, gr), at(gc + span, gr), at(gc, gr - span), at(gc, gr + span)) {
                (Some(l), Some(rr), Some(u), Some(dd)) => {
                    let gx = (rr - l) / (2.0 * span * gt[1]);
                    let gy = (u - dd) / (2.0 * span * gt[5].abs());
                    let gy = if gt[5] < 0.0 { gy } else { -gy };
                    let slope = gx.hypot(gy);
                    (slope > limit).then(|| (-gx / slope, gy / slope))
                }
                _ => None,
            };
            down.push(d);
        }
    }
    let steep = |c: i64, r: i64| c >= 0 && r >= 0 && (c as usize) < w && (r as usize) < h && down[r as usize * w + c as usize].is_some();
    let centre = |c: usize, r: usize| [((c as f64 + 0.5) * step) as f32, ((r as f64 + 0.5) * step) as f32];
    // The tops: steep, with the spot up the slope from it not steep.
    let mut top = vec![false; w * h];
    for r in 0..h {
        for c in 0..w {
            if let Some((dx, dy)) = down[r * w + c] {
                let (uc, ur) = ((c as f64 - dx).round() as i64, (r as f64 - dy).round() as i64);
                top[r * w + c] = !steep(uc, ur);
            }
        }
    }
    let mut edges = Vec::new();
    let mut teeth = Vec::new();
    for r in 0..h {
        for c in 0..w {
            if !top[r * w + c] {
                continue;
            }
            // Joined to the tops next to it, each pair once.
            for (dc, dr) in [(1i64, 0i64), (0, 1), (1, 1), (-1, 1)] {
                let (nc, nr) = (c as i64 + dc, r as i64 + dr);
                if nc >= 0 && (nc as usize) < w && (nr as usize) < h && top[nr as usize * w + nc as usize] {
                    // Not across a corner when the two beside it are joined already.
                    if dc != 0 && dr != 0 && (top[r * w + nc as usize] || top[nr as usize * w + c]) {
                        continue;
                    }
                    edges.push((centre(c, r), centre(nc as usize, nr as usize)));
                }
            }
            // A tooth down the slope while it stays steep, every other top.
            if (c + r) % 2 == 0 {
                let (dx, dy) = down[r * w + c].unwrap_or((0.0, 0.0));
                let mut n = 1;
                while n < 8 && steep((c as f64 + dx * n as f64).round() as i64, (r as f64 + dy * n as f64).round() as i64) {
                    n += 1;
                }
                let len = (n as f64 * step * 0.8).max(step * 0.9);
                let a = centre(c, r);
                teeth.push((a, [a[0] + (dx * len) as f32, a[1] + (dy * len) as f32]));
            }
        }
    }
    (edges, teeth)
}

/// Draws the cliffs of a grid of heights in dark grey, or as the style draws lines: the
/// line along the tops, and the teeth as thin wedges down the slope.
pub fn draw_cliffs(pixmap: &mut Canvas, g: &Grid, origin: [f64; 2], px: f64, degrees: f32, style: &str) {
    let k = (pixmap.width().min(pixmap.height()) as f32 / 800.0).clamp(0.6, 4.0);
    let (edges, teeth) = cliffs(g, origin, px, (pixmap.width() as usize, pixmap.height() as usize), 3.0 * k, degrees);
    if edges.is_empty() && teeth.is_empty() {
        return;
    }
    let ink = [0x3a, 0x34, 0x30, 255];
    let ink = if style.is_empty() { ink } else { style_colour(style, ink, Role::Line) };
    let mut line = PathBuilder::new();
    for (a, b) in &edges {
        line.move_to(a[0], a[1]);
        line.line_to(b[0], b[1]);
    }
    let mut wedges = PathBuilder::new();
    let half = 0.9 * k;
    for (a, tip) in &teeth {
        let (dx, dy) = (tip[0] - a[0], tip[1] - a[1]);
        let l = dx.hypot(dy).max(1e-3);
        let (nx, ny) = (-dy / l * half, dx / l * half);
        wedges.move_to(a[0] + nx, a[1] + ny);
        wedges.line_to(tip[0], tip[1]);
        wedges.line_to(a[0] - nx, a[1] - ny);
        wedges.close();
    }
    if let Some(p) = line.finish() {
        pixmap.stroke_path(
            &p,
            &paint(ink),
            &Stroke { width: 1.1 * k, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Stroke::default() },
            Transform::identity(),
            None,
        );
    }
    if let Some(p) = wedges.finish() {
        pixmap.fill_path(&p, &paint(ink), FillRule::Winding, Transform::identity(), None);
    }
}

/// The tops of a grid of heights on the map, the most marked first: points that are the
/// highest for `reach` pixels around, with how much they rise over the lowest point there.
/// In pixels on the picture, with the height.
pub fn tops(g: &Grid, origin: [f64; 2], px: f64, size: (usize, usize), reach: f32) -> Vec<(f32, f32, f64)> {
    let step = 3usize;
    let (v, w, h) = sampled(g, origin, px, size, step);
    if w < 3 || h < 3 {
        return Vec::new();
    }
    let r = ((reach / step as f32).round() as usize).max(2);
    // The highest and lowest in a square around each sample, a row and then a column at a
    // time, so that the search is quick also for a large map.
    let sweep = |vals: &[f64], high: bool, across: bool| -> Vec<f64> {
        let mut out = vec![f64::NAN; vals.len()];
        let (outer, inner) = if across { (h, w) } else { (w, h) };
        for o in 0..outer {
            for i in 0..inner {
                let mut best = f64::NAN;
                for j in i.saturating_sub(r)..(i + r + 1).min(inner) {
                    let x = if across { vals[o * w + j] } else { vals[j * w + o] };
                    if !x.is_nan() && (best.is_nan() || (high && x > best) || (!high && x < best)) {
                        best = x;
                    }
                }
                if across {
                    out[o * w + i] = best;
                } else {
                    out[i * w + o] = best;
                }
            }
        }
        out
    };
    let highest = sweep(&sweep(&v, true, true), true, false);
    let lowest = sweep(&sweep(&v, false, true), false, false);
    let mut out: Vec<(f32, f32, f64, f64)> = Vec::new();
    for row in r..h.saturating_sub(r) {
        for col in r..w.saturating_sub(r) {
            let i = row * w + col;
            let x = v[i];
            if x.is_nan() || x < highest[i] || x <= lowest[i] {
                continue;
            }
            // A plateau has many highest samples: the first of them stands for it.
            if out.iter().any(|t| (t.0 - col as f32 * step as f32).abs() < reach && (t.1 - row as f32 * step as f32).abs() < reach && t.2 == x) {
                continue;
            }
            let (cx, cy) = ((col * step) as f32 + step as f32 / 2.0, (row * step) as f32 + step as f32 / 2.0);
            out.push((cx, cy, x, x - lowest[i]));
        }
    }
    // A top rises clearly over what is around it: a twentieth of the heights the map shows.
    let (lo, hi) = v.iter().filter(|x| !x.is_nan()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
    let least = (hi - lo) / 20.0;
    out.retain(|t| t.3 >= least);
    out.sort_by(|a, b| b.3.total_cmp(&a.3).then(b.2.total_cmp(&a.2)));
    out.into_iter().map(|(x, y, z, _)| (x, y, z)).collect()
}

/// Depths over the water, values below 0: in each square `every` pixels across, the
/// shallowest, and where it is. In pixels on the picture, with the depth as a positive number.
pub fn depths(g: &Grid, origin: [f64; 2], px: f64, size: (usize, usize), every: f32) -> Vec<(f32, f32, f64)> {
    let step = 3usize;
    let (v, w, h) = sampled(g, origin, px, size, step);
    let cell = ((every / step as f32).round() as usize).max(3);
    let mut out = Vec::new();
    // Not right at the edge of a square, so that two figures of neighbouring squares keep
    // apart.
    let edge = cell / 5;
    let mut r0 = 0;
    while r0 < h {
        let mut c0 = 0;
        while c0 < w {
            let mut best: Option<(usize, usize, f64)> = None;
            for r in (r0 + edge)..(r0 + cell - edge).min(h) {
                for c in (c0 + edge)..(c0 + cell - edge).min(w) {
                    let x = v[r * w + c];
                    if x < 0.0 && best.is_none_or(|b| x > b.2) {
                        best = Some((c, r, x));
                    }
                }
            }
            if let Some((c, r, x)) = best {
                out.push(((c * step) as f32 + step as f32 / 2.0, (r * step) as f32 + step as f32 / 2.0, -x));
            }
            c0 += cell;
        }
        r0 += cell;
    }
    out
}

/// A height or a depth as it is written on a map: whole metres, and a depth rounded down, as
/// sea charts have them, with one decimal under 10 m.
pub fn figure(v: f64, depth: bool) -> String {
    if depth {
        if v < 10.0 {
            let d = (v * 10.0).floor() / 10.0;
            return if d.fract() == 0.0 { format!("{}", d as i64) } else { format!("{:.1}", d) };
        }
        return format!("{}", v.floor() as i64);
    }
    format!("{}", v.round() as i64)
}

/// Places the spot heights and depths of the raster layers that have them, after the other
/// labels, where there is still room. The dots of the heights are drawn with their figures.
#[allow(clippy::too_many_arguments)]
pub fn place_spots(pm: &mut Canvas, text: &crate::chart::Text, req: &Request, li: usize, origin: [f64; 2], px: f64, taken: &mut Vec<[f32; 4]>, dry: bool) {
    let Some(r) = req.rasters.get(li).and_then(|r| r.as_ref()) else { return };
    let Some(g) = req.layers[li].0.grid.as_deref() else { return };
    let marks = &r.marks;
    let k = (pm.width().min(pm.height()) as f32 / 800.0).clamp(0.6, 4.0);
    let size = (pm.width() as usize, pm.height() as usize);
    let (pw, ph) = (pm.width() as f32, pm.height() as f32);
    let style = &req.map_style;
    if marks.spot_heights > 0 {
        let ink = [0x2a, 0x22, 0x1c, 255];
        let ink = if style.is_empty() { ink } else { style_colour(style, ink, Role::Line) };
        let spec = LabelSpec { size: 9.5 * k, colour: ink, halo_width: 1.6 * k, ..LabelSpec::default() };
        let dot = 1.5 * k;
        let mut placed = 0;
        for (x, y, z) in tops(g, origin, px, size, 70.0 * k) {
            if placed >= marks.spot_heights {
                break;
            }
            let item = LabelItem { feature: 0, text: figure(z, false), size: spec.size, priority: 0.0, bold: false, at: None };
            let d = dot + 1.5;
            let mid = spec.size * 0.35;
            let spots = [
                Spot { x: x + d, y: y + mid, angle: 0.0, align: 0.0, glyphs: Vec::new() },
                Spot { x: x - d, y: y + mid, angle: 0.0, align: 1.0, glyphs: Vec::new() },
                Spot { x, y: y - d - spec.size * 0.2, angle: 0.0, align: 0.5, glyphs: Vec::new() },
                Spot { x, y: y + d + spec.size * 0.8, angle: 0.0, align: 0.5, glyphs: Vec::new() },
            ];
            // The dot needs its room too, so that no other figure covers it.
            let own = [x - dot, y - dot, x + dot, y + dot];
            if taken.iter().any(|t| t[0] < own[2] && own[0] < t[2] && t[1] < own[3] && own[1] < t[3]) {
                continue;
            }
            if draw_one(pm, text, &item, &spec, &spots, taken, pw, ph, dry).is_some() {
                taken.push(own);
                if !dry {
                    let mut pb = PathBuilder::new();
                    pb.push_circle(x, y, dot);
                    if let Some(p) = pb.finish() {
                        pm.fill_path(&p, &paint(ink), FillRule::Winding, Transform::identity(), None);
                    }
                }
                placed += 1;
            }
        }
    }
    if marks.spot_depths > 0.0 {
        let ink = [0x16, 0x26, 0x3a, 255];
        let ink = if style.is_empty() { ink } else { style_colour(style, ink, Role::Line) };
        // Dark and leaning, as on a sea chart, with a light edge so that they can be read
        // over deep water too.
        let spec = LabelSpec { size: 9.0 * k, colour: ink, italic: true, halo: Some([0xf4, 0xf8, 0xfb, 200]), halo_width: 1.3 * k, ..LabelSpec::default() };
        for (x, y, z) in depths(g, origin, px, size, marks.spot_depths * k) {
            let item = LabelItem { feature: 0, text: figure(z, true), size: spec.size, priority: 0.0, bold: false, at: None };
            let spots = [Spot { x, y: y + spec.size * 0.35, angle: 0.0, align: 0.5, glyphs: Vec::new() }];
            draw_one(pm, text, &item, &spec, &spots, taken, pw, ph, dry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cone 100 m high in the middle of a flat grid of 100 × 100 cells of 10 m, with a
    /// sea to the west whose bottom falls to 30 m.
    fn hill() -> Grid {
        let (w, h) = (100usize, 100usize);
        let mut values = Vec::with_capacity(w * h);
        for r in 0..h {
            for c in 0..w {
                let d = ((c as f64 - 60.0).powi(2) + (r as f64 - 50.0).powi(2)).sqrt();
                let v = if c < 20 { -(20.0 - c as f64) * 1.5 } else { (100.0 - d * 4.0).max(5.0) };
                values.push(v as f32);
            }
        }
        Grid { width: w, height: h, values, geotransform: [0.0, 10.0, 0.0, 1000.0, 0.0, -10.0], crs: None, bands: Vec::new(), meta: Default::default() }
    }

    #[test]
    fn the_top_of_a_hill_is_found_with_its_height() {
        let t = tops(&hill(), [0.0, 1000.0], 2.5, (400, 400), 60.0);
        let (x, y, z) = t[0];
        // The top at cell 60, 50: 600 m east, 500 m south, 240 and 200 pixels.
        assert!((x - 241.0).abs() < 6.0 && (y - 201.0).abs() < 6.0, "{:?}", t[0]);
        assert!(z > 95.0, "{}", z);
    }

    #[test]
    fn depths_are_the_shallowest_and_rounded_down() {
        let d = depths(&hill(), [0.0, 1000.0], 2.5, (400, 400), 40.0);
        assert!(!d.is_empty());
        assert!(d.iter().all(|(x, _, z)| *x < 80.0 && *z > 0.0), "{:?}", d);
        assert_eq!(figure(7.86, true), "7.8");
        assert_eq!(figure(12.9, true), "12");
        assert_eq!(figure(12.5, false), "13");
    }

    #[test]
    fn cliffs_only_where_it_is_steep() {
        let g = hill();
        // The cone falls 4 m in 10 m, about 22 degrees.
        let (edges, teeth) = cliffs(&g, [0.0, 1000.0], 2.5, (400, 400), 6.0, 15.0);
        assert!(!edges.is_empty() && !teeth.is_empty());
        assert!(cliffs(&g, [0.0, 1000.0], 2.5, (400, 400), 6.0, 30.0).0.is_empty());
    }
}

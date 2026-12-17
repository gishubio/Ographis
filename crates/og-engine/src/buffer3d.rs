//! Buffers in 3D, for Buffer: all within a distance of a geometry, as a closed body of
//! triangles. A point becomes a sphere and a line a tube, both drawn directly. An area or a
//! 3D model is made thicker by the distance on every side: the distance to it is measured
//! on a grid of cells around it, and the surface where it equals the distance is drawn by
//! marching tetrahedra, which gives a closed surface without holes. A closed model is
//! filled, so that its buffer is one body and not a shell.

use std::collections::HashMap;

/// A body of triangles: its corners, a normal for each corner when it has them, and the
/// triangles, turned so that they face out.
#[derive(Debug, Default, Clone)]
pub struct Body {
    pub positions: Vec<[f64; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub tris: Vec<[u32; 3]>,
}

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V) -> V {
    let l = len(a);
    if l > 0.0 {
        mul(a, 1.0 / l)
    } else {
        a
    }
}
fn to_f32(a: V) -> [f32; 3] {
    [a[0] as f32, a[1] as f32, a[2] as f32]
}

/// A sphere of radius `r` about `c`, with `segments` steps in a quarter circle.
pub fn sphere(c: V, r: f64, segments: usize) -> Body {
    let q = segments.max(2);
    let (rings, around) = (2 * q, 4 * q);
    let mut b = Body::default();
    for i in 0..=rings {
        let lat = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / rings as f64;
        for j in 0..around {
            let lon = std::f64::consts::TAU * j as f64 / around as f64;
            let n = [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()];
            b.positions.push(add(c, mul(n, r)));
            b.normals.push(to_f32(n));
        }
    }
    let at = |i: usize, j: usize| (i * around + j % around) as u32;
    for i in 0..rings {
        for j in 0..around {
            // Counter-clockwise seen from outside.
            let (a, bb, cc, d) = (at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j));
            if i > 0 {
                b.tris.push([a, bb, cc]);
            }
            if i + 1 < rings {
                b.tris.push([a, cc, d]);
            }
        }
    }
    b
}

/// `v` turned by the turn that takes direction `from` to direction `to`.
fn turn(v: V, from: V, to: V) -> V {
    let axis = cross(from, to);
    let s = len(axis);
    let c = dot(from, to);
    if s < 1e-12 {
        return v;
    }
    let k = mul(axis, 1.0 / s);
    // Rodrigues' rotation.
    add(add(mul(v, c), mul(cross(k, v), s)), mul(k, dot(k, v) * (1.0 - c)))
}

/// A tube of radius `r` along a line, with `segments` steps in a quarter circle. Where the
/// line turns, the tube turns round its corner, rounded on the outside. The ends are half
/// spheres when `round`, and otherwise flat.
pub fn tube(line: &[V], r: f64, segments: usize, round: bool) -> Body {
    let mut pts: Vec<V> = Vec::with_capacity(line.len());
    for p in line {
        if pts.last().is_none_or(|l| len(sub(*p, *l)) > 1e-9) {
            pts.push(*p);
        }
    }
    if pts.len() < 2 {
        return pts.first().map_or_else(Body::default, |p| sphere(*p, r, segments));
    }
    let q = segments.max(2);
    let around = 4 * q;
    let dirs: Vec<V> = pts.windows(2).map(|w| unit(sub(w[1], w[0]))).collect();
    // A first direction across the line, carried along it without twisting.
    let d0 = dirs[0];
    let helper = if d0[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let mut across = unit(cross(d0, helper));
    // The rings: a centre, the direction there, and how far out (1 for the tube itself).
    let mut rings: Vec<(V, V, V, f64)> = Vec::new();
    let ring_steps = |angle: f64| ((angle / std::f64::consts::FRAC_PI_2) * q as f64).ceil().max(1.0) as usize;
    let cap = |rings: &mut Vec<(V, V, V, f64)>, at: V, d: V, across: V, out: bool| {
        // Rings of a half sphere beyond an end: smaller as they go out.
        for s in 1..q {
            let phi = std::f64::consts::FRAC_PI_2 * s as f64 / q as f64;
            let off = if out { r * phi.sin() } else { -r * phi.sin() };
            rings.push((add(at, mul(d, off)), d, across, phi.cos()));
        }
    };
    if round {
        let mut start: Vec<(V, V, V, f64)> = Vec::new();
        cap(&mut start, pts[0], d0, across, false);
        start.reverse();
        rings.extend(start);
    }
    rings.push((pts[0], d0, across, 1.0));
    for i in 1..pts.len() - 1 {
        let (a, b) = (dirs[i - 1], dirs[i]);
        rings.push((pts[i], a, across, 1.0));
        let angle = dot(a, b).clamp(-1.0, 1.0).acos();
        if angle > 1e-6 {
            let steps = ring_steps(angle);
            let mut prev = a;
            for s in 1..=steps {
                // Directions part of the way round, by slerp.
                let t = s as f64 / steps as f64;
                let d = unit(add(mul(a, ((1.0 - t) * angle).sin()), mul(b, (t * angle).sin())));
                across = unit(turn(across, prev, d));
                prev = d;
                rings.push((pts[i], d, across, 1.0));
            }
        }
    }
    let last = *pts.last().unwrap_or(&pts[0]);
    let dl = *dirs.last().unwrap_or(&d0);
    rings.push((last, dl, across, 1.0));
    if round {
        cap(&mut rings, last, dl, across, true);
    }
    let mut body = Body::default();
    for (c, d, u, k) in &rings {
        let w = cross(*d, *u);
        for j in 0..around {
            let a = std::f64::consts::TAU * j as f64 / around as f64;
            let n = add(mul(*u, a.cos()), mul(w, a.sin()));
            body.positions.push(add(*c, mul(n, r * k)));
            // On a cap, the normal leans out along the line.
            let lean = (1.0 - k * k).max(0.0).sqrt();
            let side = if round && *k < 1.0 {
                if dot(sub(*c, pts[0]), *d) < 0.0 {
                    -lean
                } else {
                    lean
                }
            } else {
                0.0
            };
            body.normals.push(to_f32(unit(add(mul(n, *k), mul(*d, side)))));
        }
    }
    let at = |i: usize, j: usize| (i * around + j % around) as u32;
    for i in 0..rings.len() - 1 {
        for j in 0..around {
            // Counter-clockwise seen from outside: around the line, then along it.
            body.tris.push([at(i, j), at(i, j + 1), at(i + 1, j + 1)]);
            body.tris.push([at(i, j), at(i + 1, j + 1), at(i + 1, j)]);
        }
    }
    // Closed at each end: by a point on the line, the tip of the cap or the middle of a flat end.
    let close = |body: &mut Body, ring: usize, tip: V, normal: V, first: bool| {
        let t = body.positions.len() as u32;
        body.positions.push(tip);
        body.normals.push(to_f32(normal));
        for j in 0..around {
            if first {
                body.tris.push([t, at(ring, j + 1), at(ring, j)]);
            } else {
                body.tris.push([t, at(ring, j), at(ring, j + 1)]);
            }
        }
    };
    let n = rings.len();
    let (start_tip, end_tip) = if round { (sub(pts[0], mul(d0, r)), add(last, mul(dl, r))) } else { (pts[0], last) };
    close(&mut body, 0, start_tip, mul(d0, -1.0), true);
    close(&mut body, n - 1, end_tip, dl, false);
    body
}

/// The distance from `p` to the triangle `t`.
fn distance_to_triangle(p: V, t: &[V; 3]) -> f64 {
    // Ericson, Real-Time Collision Detection, 5.1.5: the closest point by its region.
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return len(ap);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return len(bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return len(sub(p, add(a, mul(ab, v))));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return len(cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return len(sub(p, add(a, mul(ac, w))));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return len(sub(p, add(b, mul(sub(c, b), w))));
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    len(sub(p, add(a, add(mul(ab, v), mul(ac, w)))))
}

/// Whether triangles make a closed body: after corners within `eps` are made one, every
/// edge is shared by exactly two triangles.
pub fn is_closed(tris: &[[V; 3]], eps: f64) -> bool {
    if tris.is_empty() {
        return false;
    }
    let key = |p: V| [(p[0] / eps).round() as i64, (p[1] / eps).round() as i64, (p[2] / eps).round() as i64];
    let mut edges: HashMap<([i64; 3], [i64; 3]), u32> = HashMap::new();
    for t in tris {
        let k = [key(t[0]), key(t[1]), key(t[2])];
        if k[0] == k[1] || k[1] == k[2] || k[0] == k[2] {
            continue;
        }
        for (a, b) in [(k[0], k[1]), (k[1], k[2]), (k[2], k[0])] {
            *edges.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
        }
    }
    !edges.is_empty() && edges.values().all(|n| *n == 2)
}

/// What `offset` gives: the body, the size of the cells it was drawn on, and whether that
/// had to be coarser than asked to stay within the most cells.
pub struct Offset {
    pub body: Body,
    pub cell: f64,
    pub coarser: bool,
}

/// All within `r` of triangles, as a closed body: drawn on cells of about `cell`, at most
/// `most` corners of cells, coarser when there would be more. A closed body is filled first.
pub fn offset(tris: &[[V; 3]], r: f64, cell: f64, most: usize) -> Offset {
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for t in tris {
        for p in t {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    if tris.is_empty() || r <= 0.0 {
        return Offset { body: Body::default(), cell, coarser: false };
    }
    let mut h = cell.max(r * 1e-3);
    let size = |h: f64| -> [usize; 3] { [0, 1, 2].map(|k| (((hi[k] - lo[k]) + 2.0 * r + 4.0 * h) / h).ceil() as usize + 1) };
    let mut n = size(h);
    let mut coarser = false;
    while n[0].saturating_mul(n[1]).saturating_mul(n[2]) > most {
        h *= 1.25;
        n = size(h);
        coarser = true;
    }
    let origin = [0, 1, 2].map(|k| lo[k] - r - 2.0 * h);
    let at = |i: usize, j: usize, k: usize| (k * n[1] + j) * n[0] + i;
    let node = |i: usize, j: usize, k: usize| [origin[0] + i as f64 * h, origin[1] + j as f64 * h, origin[2] + k as f64 * h];
    let mut dist = vec![f32::INFINITY; n[0] * n[1] * n[2]];
    let band = r + 2.0 * h;
    for t in tris {
        let (mut a, mut b) = ([usize::MAX; 3], [0usize; 3]);
        for k in 0..3 {
            let (mn, mx) = (t[0][k].min(t[1][k]).min(t[2][k]), t[0][k].max(t[1][k]).max(t[2][k]));
            a[k] = (((mn - band - origin[k]) / h).floor().max(0.0)) as usize;
            b[k] = ((((mx + band - origin[k]) / h).ceil()) as usize).min(n[k] - 1);
        }
        for k in a[2]..=b[2] {
            for j in a[1]..=b[1] {
                for i in a[0]..=b[0] {
                    let d = distance_to_triangle(node(i, j, k), t) as f32;
                    let cell = &mut dist[at(i, j, k)];
                    if d < *cell {
                        *cell = d;
                    }
                }
            }
        }
    }
    // Inside a closed body: by the number of times a line along x from the corner crosses it.
    let mut inside = vec![false; dist.len()];
    if is_closed(tris, (h * 1e-3).max(1e-9)) {
        let mut rows: HashMap<(usize, usize), Vec<f64>> = HashMap::new();
        for t in tris {
            let (ymin, ymax) = (t[0][1].min(t[1][1]).min(t[2][1]), t[0][1].max(t[1][1]).max(t[2][1]));
            let (zmin, zmax) = (t[0][2].min(t[1][2]).min(t[2][2]), t[0][2].max(t[1][2]).max(t[2][2]));
            // The rows whose line passes within the triangle's box, as whole numbers.
            let j0 = ((ymin - origin[1]) / h).ceil().max(0.0) as i64;
            let j1 = (((ymax - origin[1]) / h).floor() as i64).min(n[1] as i64 - 1);
            let k0 = ((zmin - origin[2]) / h).ceil().max(0.0) as i64;
            let k1 = (((zmax - origin[2]) / h).floor() as i64).min(n[2] as i64 - 1);
            for k in k0..=k1 {
                for j in j0..=j1 {
                    // Nudged a hair, so that a line through an edge or a corner counts once.
                    let (y, z) = (origin[1] + j as f64 * h + h * 1.234e-7, origin[2] + k as f64 * h + h * 2.345e-7);
                    if let Some(x) = cross_x(t, y, z) {
                        rows.entry((j as usize, k as usize)).or_default().push(x);
                    }
                }
            }
        }
        for ((j, k), mut xs) in rows {
            xs.sort_by(f64::total_cmp);
            for pair in xs.chunks(2) {
                let [x0, x1] = pair else { continue };
                let i0 = ((x0 - origin[0]) / h).ceil().max(0.0) as i64;
                let i1 = (((x1 - origin[0]) / h).floor() as i64).min(n[0] as i64 - 1);
                for i in i0..=i1 {
                    inside[at(i as usize, j, k)] = true;
                }
            }
        }
    }
    // A corner exactly on the surface counts as a hair outside, so that no two corners of
    // the surface fall on one place.
    let field: Vec<f32> = dist
        .iter()
        .zip(&inside)
        .map(|(d, ins)| if *ins { -(d.min(1e30)) - r as f32 } else { *d - r as f32 })
        .map(|v| if v == 0.0 { (h * 1e-6) as f32 } else { v })
        .collect();
    let body = march(&field, n, origin, h);
    Offset { body, cell: h, coarser }
}

/// Where a line along x at (y, z) crosses the triangle, if it does.
fn cross_x(t: &[V; 3], y: f64, z: f64) -> Option<f64> {
    let (a, b, c) = (t[0], t[1], t[2]);
    let area = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    let (pa, pb, pc, p) = ([a[1], a[2]], [b[1], b[2]], [c[1], c[2]], [y, z]);
    let total = area(pa, pb, pc);
    if total.abs() < 1e-18 {
        return None;
    }
    let (u, v, w) = (area(p, pb, pc) / total, area(pa, p, pc) / total, area(pa, pb, p) / total);
    (u >= 0.0 && v >= 0.0 && w >= 0.0).then(|| u * a[0] + v * b[0] + w * c[0])
}

/// The surface where the field is 0, between corners below 0 (inside) and above, by
/// marching tetrahedra: each cell cut into six by its diagonal, the same way in every cell,
/// so that neighbours meet without cracks. A corner on an edge is made once and shared.
fn march(field: &[f32], n: [usize; 3], origin: V, h: f64) -> Body {
    let at = |i: usize, j: usize, k: usize| (k * n[1] + j) * n[0] + i;
    let pos = |id: usize| {
        let i = id % n[0];
        let j = (id / n[0]) % n[1];
        let k = id / (n[0] * n[1]);
        [origin[0] + i as f64 * h, origin[1] + j as f64 * h, origin[2] + k as f64 * h]
    };
    let mut body = Body::default();
    let mut on_edge: HashMap<(usize, usize), u32> = HashMap::new();
    let mut corner = |body: &mut Body, a: usize, b: usize| -> u32 {
        let key = if a < b { (a, b) } else { (b, a) };
        *on_edge.entry(key).or_insert_with(|| {
            let (fa, fb) = (field[a] as f64, field[b] as f64);
            let t = if (fa - fb).abs() > 1e-20 { (fa / (fa - fb)).clamp(0.0, 1.0) } else { 0.5 };
            let p = add(pos(a), mul(sub(pos(b), pos(a)), t));
            body.positions.push(p);
            (body.positions.len() - 1) as u32
        })
    };
    // The six tetrahedra of a cell, as the paths from corner 0 to corner 7 along the axes.
    const PATHS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    for k in 0..n[2] - 1 {
        for j in 0..n[1] - 1 {
            for i in 0..n[0] - 1 {
                let base = [i, j, k];
                // Quick: a cell wholly inside or outside gives nothing.
                let corners: Vec<usize> = (0..8).map(|c| at(i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1))).collect();
                let below = corners.iter().filter(|c| field[**c] < 0.0).count();
                if below == 0 || below == 8 {
                    continue;
                }
                for path in PATHS {
                    let mut p = base;
                    let mut tet = [at(p[0], p[1], p[2]); 4];
                    for (s, axis) in path.iter().enumerate() {
                        p[*axis] += 1;
                        tet[s + 1] = at(p[0], p[1], p[2]);
                    }
                    let ins: Vec<usize> = tet.iter().copied().filter(|v| field[*v] < 0.0).collect();
                    let outs: Vec<usize> = tet.iter().copied().filter(|v| field[*v] >= 0.0).collect();
                    let mut faces: Vec<[u32; 3]> = Vec::new();
                    match (ins.len(), outs.len()) {
                        (1, 3) => faces.push([corner(&mut body, ins[0], outs[0]), corner(&mut body, ins[0], outs[1]), corner(&mut body, ins[0], outs[2])]),
                        (3, 1) => faces.push([corner(&mut body, outs[0], ins[0]), corner(&mut body, outs[0], ins[1]), corner(&mut body, outs[0], ins[2])]),
                        (2, 2) => {
                            let a = corner(&mut body, ins[0], outs[0]);
                            let b = corner(&mut body, ins[0], outs[1]);
                            let c = corner(&mut body, ins[1], outs[1]);
                            let d = corner(&mut body, ins[1], outs[0]);
                            faces.push([a, b, c]);
                            faces.push([a, c, d]);
                        }
                        _ => {}
                    }
                    // Facing out: from the corners inside towards those outside.
                    let mid = |vs: &[usize]| mul(vs.iter().fold([0.0; 3], |s, v| add(s, pos(*v))), 1.0 / vs.len().max(1) as f64);
                    let out_dir = sub(mid(&outs), mid(&ins));
                    for mut f in faces {
                        if f[0] == f[1] || f[1] == f[2] || f[0] == f[2] {
                            continue;
                        }
                        let (pa, pb, pc) = (body.positions[f[0] as usize], body.positions[f[1] as usize], body.positions[f[2] as usize]);
                        let nrm = cross(sub(pb, pa), sub(pc, pa));
                        if dot(nrm, out_dir) < 0.0 {
                            f.swap(1, 2);
                        }
                        body.tris.push(f);
                    }
                }
            }
        }
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(b: &Body) -> f64 {
        b.tris.iter().map(|t| dot(b.positions[t[0] as usize], cross(b.positions[t[1] as usize], b.positions[t[2] as usize])) / 6.0).sum()
    }

    fn closed(b: &Body) -> bool {
        let tris: Vec<[V; 3]> = b.tris.iter().map(|t| t.map(|i| b.positions[i as usize])).collect();
        is_closed(&tris, 1e-9)
    }

    #[test]
    fn a_sphere_is_closed_and_has_the_volume_of_a_sphere() {
        let s = sphere([10.0, 20.0, 5.0], 2.0, 16);
        assert!(closed(&s));
        let v = volume(&s);
        let exact = 4.0 / 3.0 * std::f64::consts::PI * 8.0;
        assert!((v - exact).abs() / exact < 0.02, "{} {}", v, exact);
    }

    #[test]
    fn a_tube_is_closed_and_faces_out() {
        let straight = tube(&[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]], 1.0, 8, false);
        assert!(closed(&straight));
        let v = volume(&straight);
        let exact = std::f64::consts::PI * 10.0;
        assert!((v - exact).abs() / exact < 0.03, "{} {}", v, exact);
        // Round ends add a sphere.
        let capsule = tube(&[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]], 1.0, 8, true);
        assert!(closed(&capsule));
        let exact = std::f64::consts::PI * 10.0 + 4.0 / 3.0 * std::f64::consts::PI;
        assert!((volume(&capsule) - exact).abs() / exact < 0.03);
        // A pipe that rises and turns.
        let bent = tube(&[[0.0, 0.0, 0.0], [5.0, 0.0, 2.0], [5.0, 6.0, 2.0]], 0.5, 6, true);
        assert!(closed(&bent) && volume(&bent) > 0.0);
    }

    #[test]
    fn a_flat_square_becomes_a_slab_with_round_edges() {
        let sq: Vec<[V; 3]> = vec![[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]], [[0.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0]]];
        let o = offset(&sq, 1.0, 0.25, 10_000_000);
        assert!(!o.coarser);
        assert!(closed(&o.body), "the buffer is closed");
        // 100 m² × 2 m, the half cylinders along the edges and the quarter spheres at the corners.
        let exact = 200.0 + std::f64::consts::PI * 40.0 / 2.0 + 4.0 / 3.0 * std::f64::consts::PI;
        let v = volume(&o.body);
        assert!((v - exact).abs() / exact < 0.03, "{} {}", v, exact);
    }

    #[test]
    fn a_closed_box_is_filled_not_a_shell() {
        let c = |x: f64, y: f64, z: f64| [x * 4.0, y * 4.0, z * 4.0];
        let quads = [
            [c(0., 0., 0.), c(0., 1., 0.), c(1., 1., 0.), c(1., 0., 0.)],
            [c(0., 0., 1.), c(1., 0., 1.), c(1., 1., 1.), c(0., 1., 1.)],
            [c(0., 0., 0.), c(1., 0., 0.), c(1., 0., 1.), c(0., 0., 1.)],
            [c(1., 1., 0.), c(0., 1., 0.), c(0., 1., 1.), c(1., 1., 1.)],
            [c(0., 1., 0.), c(0., 0., 0.), c(0., 0., 1.), c(0., 1., 1.)],
            [c(1., 0., 0.), c(1., 1., 0.), c(1., 1., 1.), c(1., 0., 1.)],
        ];
        let tris: Vec<[V; 3]> = quads.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect();
        assert!(is_closed(&tris, 1e-9));
        let o = offset(&tris, 0.5, 0.125, 10_000_000);
        assert!(closed(&o.body));
        // A box of 4 m grown by 0.5 m: 5³ less the rounding of edges and corners.
        let exact = 64.0 + 6.0 * 16.0 * 0.5 + 12.0 * 4.0 * std::f64::consts::PI * 0.25 / 4.0 + 4.0 / 3.0 * std::f64::consts::PI * 0.125;
        let v = volume(&o.body);
        assert!((v - exact).abs() / exact < 0.03, "{} {}", v, exact);
        // Too many cells: drawn coarser, and said.
        let coarse = offset(&tris, 0.5, 0.01, 100_000);
        assert!(coarse.coarser && coarse.cell > 0.01 && closed(&coarse.body));
    }
}

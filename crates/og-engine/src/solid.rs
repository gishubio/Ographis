//! Checks of the objects of a 3D model, such as the walls and spaces of an IFC file or the
//! buildings of a city model: whether each is a body that holds a volume, closed and turned
//! outwards, with no faces that cross one another, or, for surfaces, at least whole and
//! turned one way. The rules and their numbers are those of ISO 19107 as val3dity gives
//! them, so that a problem can be looked up: 102 faces without area, 302 a body that is not
//! closed, 303 an edge of more than two faces, 306 faces that cross, 307 faces turned
//! opposite ways, 308 a body turned inside out.

use crate::mesh::{Mesh, Tri, NONE};
use std::collections::HashMap;

/// What an object is to be: a body that holds a volume, or surfaces, which need not close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Solid,
    Surface,
}

/// What was found of an object.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// The problems, each with its number and what it is.
    pub problems: Vec<(u32, String)>,
    /// The volume of the closed bodies, turned outwards, in cubic units of the coordinates.
    /// None when no part of the object is closed.
    pub volume: Option<f64>,
    /// The area of all its faces.
    pub area: f64,
    /// How many bodies or surfaces it is made of, apart.
    pub parts: usize,
    /// Whether the problems are only of those a repair can mend: faces without area, and
    /// faces turned the wrong way.
    pub mendable: bool,
}

impl Report {
    /// The problems in words, as the problem attribute gives them.
    pub fn text(&self) -> Option<String> {
        (!self.problems.is_empty()).then(|| self.problems.iter().map(|(c, w)| format!("{} {}", c, w)).collect::<Vec<_>>().join("; "))
    }
}

/// The most faces of one object that are looked through for faces that cross.
const MOST_FACES: usize = 200_000;

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// The corners of an object, with those closer than the tolerance made one: an object
/// read from a file often has each corner once for each face it is a corner of.
struct Welded {
    /// For each corner of the object, the point it was made.
    points: Vec<[f64; 3]>,
    /// The triangles of the object as points, and which of those given each is.
    tris: Vec<([usize; 3], usize)>,
}

fn weld(positions: &[[f64; 3]], tris: &[&Tri], tol: f64) -> Welded {
    let tol = tol.max(1e-12);
    let mut cells: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut by_index: HashMap<u32, usize> = HashMap::new();
    // Coordinates from near the object, so that those of a national grid keep their decimals.
    let origin = tris.first().and_then(|t| positions.get(t.v[0] as usize)).copied().unwrap_or([0.0; 3]);
    let mut find = |p: [f64; 3]| -> usize {
        let p = sub(p, origin);
        let cell = |x: f64| (x / tol).floor() as i64;
        let (cx, cy, cz) = (cell(p[0]), cell(p[1]), cell(p[2]));
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = cells.get(&(cx + dx, cy + dy, cz + dz)) {
                        if let Some(&k) = list.iter().find(|&&k| length(sub(points[k], p)) <= tol) {
                            return k;
                        }
                    }
                }
            }
        }
        points.push(p);
        cells.entry((cx, cy, cz)).or_default().push(points.len() - 1);
        points.len() - 1
    };
    let mut out = Vec::with_capacity(tris.len());
    for (t, tri) in tris.iter().enumerate() {
        let mut ids = [0usize; 3];
        for k in 0..3 {
            let v = tri.v[k];
            ids[k] = match by_index.get(&v) {
                Some(&id) => id,
                None => {
                    let id = find(positions.get(v as usize).copied().unwrap_or([f64::NAN; 3]));
                    by_index.insert(v, id);
                    id
                }
            };
        }
        out.push((ids, t));
    }
    Welded { points, tris: out }
}

/// Finds the parts of a set of triangles that hang together by their edges.
fn parts(n: usize, pairs: &[(usize, usize)]) -> Vec<usize> {
    let mut up: Vec<usize> = (0..n).collect();
    fn root(up: &mut [usize], mut x: usize) -> usize {
        while up[x] != x {
            up[x] = up[up[x]];
            x = up[x];
        }
        x
    }
    for &(a, b) in pairs {
        let (ra, rb) = (root(&mut up, a), root(&mut up, b));
        if ra != rb {
            up[ra] = rb;
        }
    }
    (0..n).map(|x| root(&mut up, x)).collect()
}

/// The edges of the triangles, each with the triangles that have it and which way they go
/// along it: true from the lower point to the higher. An edge with a corner of another face
/// on it, as where a face meets two smaller ones, is cut at that corner, so that the pieces
/// match those of the faces on the other side.
struct Edges {
    uses: HashMap<(usize, usize), Vec<(usize, bool)>>,
    /// The pieces of edge of each triangle.
    of: Vec<Vec<(usize, usize)>>,
}

fn edges(points: &[[f64; 3]], tris: &[[usize; 3]], live: &[bool], tol: f64) -> Edges {
    // The corners used, sorted along x, to find those that lie on an edge.
    let mut used: Vec<usize> = tris.iter().zip(live).filter(|(_, l)| **l).flat_map(|(t, _)| t.iter().copied()).collect();
    used.sort_unstable();
    used.dedup();
    used.sort_by(|a, b| points[*a][0].total_cmp(&points[*b][0]));
    let xs: Vec<f64> = used.iter().map(|&i| points[i][0]).collect();
    let mut cut: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut pieces = |a: usize, b: usize| -> Vec<usize> {
        let key = (a.min(b), a.max(b));
        if let Some(c) = cut.get(&key) {
            return c.clone();
        }
        let (p, q) = (points[key.0], points[key.1]);
        let d = sub(q, p);
        let len2 = dot(d, d);
        let (lo, hi) = (p[0].min(q[0]) - tol, p[0].max(q[0]) + tol);
        let from = xs.partition_point(|x| *x < lo);
        let mut on: Vec<(f64, usize)> = Vec::new();
        for &k in used[from..].iter().take_while(|&&k| points[k][0] <= hi) {
            if k == key.0 || k == key.1 {
                continue;
            }
            let r = points[k];
            let s = dot(sub(r, p), d) / len2.max(f64::MIN_POSITIVE);
            if s <= 0.0 || s >= 1.0 {
                continue;
            }
            let foot = [p[0] + d[0] * s, p[1] + d[1] * s, p[2] + d[2] * s];
            if length(sub(r, foot)) <= tol {
                on.push((s, k));
            }
        }
        on.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut chain = vec![key.0];
        chain.extend(on.into_iter().map(|x| x.1));
        chain.push(key.1);
        cut.insert(key, chain.clone());
        chain
    };
    let mut uses: HashMap<(usize, usize), Vec<(usize, bool)>> = HashMap::new();
    let mut of = vec![Vec::new(); tris.len()];
    for (i, t) in tris.iter().enumerate() {
        if !live[i] {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let chain = pieces(a, b);
            for w in chain.windows(2) {
                let key = (w[0].min(w[1]), w[0].max(w[1]));
                // The chain runs from the lower corner of the edge, and the face from a.
                let (from, to) = if a < b { (w[0], w[1]) } else { (w[1], w[0]) };
                uses.entry(key).or_default().push((i, from < to));
                of[i].push(key);
            }
        }
    }
    Edges { uses, of }
}

/// The bodies of an object. Triangles that share corners in the file are one part; a part
/// that is closed on its own is a body, as each part of a window is, and parts that are
/// open are put together where they meet, as the faces of a box are in a file that gives
/// each face corners of its own for its normals. Where the file gives every triangle
/// corners of its own, the object is one body.
fn bodies(positions: &[[f64; 3]], faces: &[&Tri], tol: f64) -> Vec<Vec<usize>> {
    let n = faces.len();
    let mut by_corner: HashMap<u32, usize> = HashMap::new();
    let mut links = Vec::new();
    for (i, t) in faces.iter().enumerate() {
        for v in t.v {
            match by_corner.get(&v) {
                Some(&j) => links.push((i, j)),
                None => {
                    by_corner.insert(v, i);
                }
            }
        }
    }
    if links.is_empty() {
        return vec![(0..n).collect()];
    }
    let part = parts(n, &links);
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, p) in part.into_iter().enumerate() {
        groups.entry(p).or_default().push(i);
    }
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut open: Vec<Vec<usize>> = Vec::new();
    for g in groups.into_values() {
        let these: Vec<&Tri> = g.iter().map(|&i| faces[i]).collect();
        let w = weld(positions, &these, tol);
        let shape: Vec<[usize; 3]> = w.tris.iter().map(|t| t.0).collect();
        let live: Vec<bool> = shape.iter().map(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]).collect();
        let e = edges(&w.points, &shape, &live, tol);
        if e.uses.values().any(|u| u.len() == 1) {
            open.push(g);
        } else {
            out.push(g);
        }
    }
    // The open parts that meet, at a corner within the tolerance, are one body.
    if open.len() > 1 {
        let all: Vec<usize> = open.iter().flatten().copied().collect();
        let of_part: Vec<usize> = open.iter().enumerate().flat_map(|(k, g)| std::iter::repeat_n(k, g.len())).collect();
        let these: Vec<&Tri> = all.iter().map(|&i| faces[i]).collect();
        let w = weld(positions, &these, tol);
        let mut at_corner: HashMap<usize, usize> = HashMap::new();
        let mut meet = Vec::new();
        for (k, (ids, _)) in w.tris.iter().enumerate() {
            for id in ids {
                match at_corner.get(id) {
                    Some(&other) if other != of_part[k] => meet.push((other, of_part[k])),
                    Some(_) => {}
                    None => {
                        at_corner.insert(*id, of_part[k]);
                    }
                }
            }
        }
        let joined = parts(open.len(), &meet);
        let mut merged: HashMap<usize, Vec<usize>> = HashMap::new();
        for (k, g) in open.into_iter().enumerate() {
            merged.entry(joined[k]).or_default().extend(g);
        }
        out.extend(merged.into_values());
    } else {
        out.extend(open);
    }
    for g in out.iter_mut() {
        g.sort_unstable();
    }
    out.sort_by_key(|g| g[0]);
    out
}

/// Whether a segment from p to q goes through the inside of a triangle, not only touching
/// its edges or corners. Segments in the plane of the triangle are checked in that plane.
fn segment_through(p: [f64; 3], q: [f64; 3], t: [[f64; 3]; 3], tol: f64) -> bool {
    let d = sub(q, p);
    let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let h = cross(d, e2);
    let det = dot(e1, h);
    let n = cross(e1, e2);
    let nl = length(n);
    if nl <= f64::EPSILON {
        return false;
    }
    let eps = 1e-9;
    if det.abs() <= eps * length(d) * length(e1) * length(e2) {
        // Parallel: in the plane, the segment must cross an edge of the triangle.
        let off = dot(sub(p, t[0]), n) / nl;
        if off.abs() > tol {
            return false;
        }
        return (0..3).any(|k| segments_cross(p, q, t[k], t[(k + 1) % 3], n, tol));
    }
    let f = 1.0 / det;
    let s = sub(p, t[0]);
    let u = f * dot(s, h);
    let qv = cross(s, e1);
    let v = f * dot(d, qv);
    let w = f * dot(e2, qv);
    // Strictly inside the triangle and strictly between the ends of the segment, by more
    // than the tolerance, so that faces that only touch are not taken to cross.
    let at = |x: f64, len: f64| x * len > tol;
    let side = |k: usize| length(sub(t[(k + 1) % 3], t[k]));
    let (lu, lv) = (side(0).max(side(2)), side(1).max(side(2)));
    at(w, length(d)) && at(1.0 - w, length(d)) && at(u, lu) && at(v, lv) && at(1.0 - u - v, lu.min(lv))
}

/// Whether two segments in a plane with normal n cross each other inside both.
fn segments_cross(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3], n: [f64; 3], tol: f64) -> bool {
    // Seen along the axis the plane faces most.
    let axis = (0..3).max_by(|x, y| n[*x].abs().total_cmp(&n[*y].abs())).unwrap_or(2);
    let (i, j) = match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    let p = |v: [f64; 3]| [v[i], v[j]];
    let (a, b, c, d) = (p(a), p(b), p(c), p(d));
    let orient = |o: [f64; 2], x: [f64; 2], y: [f64; 2]| (x[0] - o[0]) * (y[1] - o[1]) - (x[1] - o[1]) * (y[0] - o[0]);
    let len = |x: [f64; 2], y: [f64; 2]| ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2)).sqrt();
    let (lab, lcd) = (len(a, b).max(f64::EPSILON), len(c, d).max(f64::EPSILON));
    // Distances from the line of the other segment, beyond the tolerance on both sides.
    let (d1, d2) = (orient(a, b, c) / lab, orient(a, b, d) / lab);
    let (d3, d4) = (orient(c, d, a) / lcd, orient(c, d, b) / lcd);
    ((d1 > tol && d2 < -tol) || (d1 < -tol && d2 > tol)) && ((d3 > tol && d4 < -tol) || (d3 < -tol && d4 > tol))
}

/// Whether two triangles that share no corner go through each other.
fn tris_cross(a: [[f64; 3]; 3], b: [[f64; 3]; 3], tol: f64) -> bool {
    (0..3).any(|k| segment_through(a[k], a[(k + 1) % 3], b, tol)) || (0..3).any(|k| segment_through(b[k], b[(k + 1) % 3], a, tol))
}

/// The pairs of faces that cross, by a sweep along x over their boxes. Faces that share a
/// corner are not compared.
fn crossings(points: &[[f64; 3]], tris: &[[usize; 3]], live: &[bool], tol: f64, most: usize) -> usize {
    let corners = |t: &[usize; 3]| [points[t[0]], points[t[1]], points[t[2]]];
    let mut boxes: Vec<(usize, [f64; 3], [f64; 3])> = tris
        .iter()
        .enumerate()
        .filter(|(i, _)| live[*i])
        .map(|(i, t)| {
            let c = corners(t);
            let lo = [0, 1, 2].map(|k| c[0][k].min(c[1][k]).min(c[2][k]));
            let hi = [0, 1, 2].map(|k| c[0][k].max(c[1][k]).max(c[2][k]));
            (i, lo, hi)
        })
        .collect();
    boxes.sort_by(|x, y| x.1[0].total_cmp(&y.1[0]));
    let mut found = 0;
    let mut open: Vec<usize> = Vec::new();
    for k in 0..boxes.len() {
        let (i, lo, hi) = boxes[k];
        open.retain(|&o| boxes[o].2[0] >= lo[0] - tol);
        for &o in &open {
            let (j, olo, ohi) = boxes[o];
            if olo[1] > hi[1] + tol || ohi[1] < lo[1] - tol || olo[2] > hi[2] + tol || ohi[2] < lo[2] - tol {
                continue;
            }
            let (ta, tb) = (&tris[i], &tris[j]);
            if ta.iter().any(|v| tb.contains(v)) {
                continue;
            }
            if tris_cross(corners(ta), corners(tb), tol) {
                found += 1;
                if found >= most {
                    return found;
                }
            }
        }
        open.push(k);
    }
    found
}

/// The signed volume a closed set of triangles holds: above zero when they face outwards.
fn signed_volume(points: &[[f64; 3]], tris: &[[usize; 3]], which: &[usize]) -> f64 {
    which.iter().map(|&i| dot(points[tris[i][0]], cross(points[tris[i][1]], points[tris[i][2]]))).sum::<f64>() / 6.0
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", n, if n == 1 { one } else { many })
}

/// Checks the triangles `tris` of a model, one object, as a body or as surfaces. Corners
/// closer than `tol` are one.
pub fn check(mesh: &Mesh, tris: &[usize], kind: Kind, tol: f64) -> Report {
    let faces: Vec<&Tri> = tris.iter().map(|&t| &mesh.tris[t]).collect();
    check_faces(&mesh.positions, &faces, kind, tol)
}

/// Checks triangles into `positions`, one object, as a body or as surfaces: each body of
/// it on its own, so that the parts of a window or a chair may touch and go into one another.
pub fn check_faces(positions: &[[f64; 3]], faces: &[&Tri], kind: Kind, tol: f64) -> Report {
    let mut report = Report { mendable: true, ..Default::default() };
    if faces.is_empty() {
        report.problems.push((101, "no faces".into()));
        report.mendable = false;
        return report;
    }
    // The problems of all bodies, summed by their number.
    let mut sums: Vec<(u32, usize)> = Vec::new();
    let mut add = |code: u32, n: usize| match sums.iter_mut().find(|s| s.0 == code) {
        Some(s) => s.1 += n,
        None => sums.push((code, n)),
    };
    let (mut volume, mut closed, mut inside_out, mut bodies_seen) = (0.0, 0usize, 0usize, 0usize);
    let mut crossed_capped = false;
    for body in bodies(positions, faces, tol) {
        let these: Vec<&Tri> = body.iter().map(|&i| faces[i]).collect();
        let w = weld(positions, &these, tol);
        let shape: Vec<[usize; 3]> = w.tris.iter().map(|t| t.0).collect();
        if w.points.iter().any(|p| !p.iter().all(|c| c.is_finite())) {
            report.problems.push((101, "corners that are not numbers".into()));
            report.mendable = false;
            return report;
        }
        // Faces without area: two corners in one, or all three on a line.
        let area = |t: &[usize; 3]| length(cross(sub(w.points[t[1]], w.points[t[0]]), sub(w.points[t[2]], w.points[t[0]]))) / 2.0;
        let live: Vec<bool> = shape.iter().map(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2] && area(t) > tol * tol / 2.0).collect();
        let flat = live.iter().filter(|l| !**l).count();
        if flat > 0 {
            add(102, flat);
        }
        report.area += shape.iter().zip(&live).filter(|(_, l)| **l).map(|(t, _)| area(t)).sum::<f64>();
        let e = edges(&w.points, &shape, &live, tol);
        let (mut open, mut crowded, mut turned) = (0usize, 0usize, 0usize);
        let mut links: Vec<(usize, usize)> = Vec::new();
        for uses in e.uses.values() {
            match uses.len() {
                1 => open += 1,
                2 => {
                    links.push((uses[0].0, uses[1].0));
                    // Two faces turned the same way go the same way along the edge they share.
                    if uses[0].1 == uses[1].1 {
                        turned += 1;
                    }
                }
                _ => crowded += 1,
            }
        }
        if open > 0 && kind == Kind::Solid {
            add(302, open);
        }
        if crowded > 0 {
            add(303, crowded);
        }
        if turned > 0 {
            add(307, turned);
        }
        let live_count = live.iter().filter(|l| **l).count();
        if live_count <= MOST_FACES {
            let crossed = crossings(&w.points, &shape, &live, tol, 1_000);
            if crossed > 0 {
                add(306, crossed);
                crossed_capped |= crossed >= 1_000;
            }
        }
        // The pieces that hang together, closed and turned one way, hold a volume.
        let part = parts(shape.len(), &links);
        let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, p) in part.iter().enumerate() {
            if live[i] {
                groups.entry(*p).or_default().push(i);
            }
        }
        bodies_seen += groups.len();
        for tris_of in groups.values() {
            let shut = tris_of.iter().all(|&i| e.of[i].iter().all(|k| e.uses.get(k).is_some_and(|u| u.len() == 2 && u[0].1 != u[1].1)));
            if !shut {
                continue;
            }
            closed += 1;
            let v = signed_volume(&w.points, &shape, tris_of);
            if v < 0.0 {
                inside_out += 1;
            }
            volume += v.abs();
        }
    }
    report.parts = bodies_seen;
    if closed > 0 {
        report.volume = Some(volume);
    }
    for (code, n) in sums {
        let text = match code {
            102 => format!("{} without area", count(n, "face", "faces")),
            302 => format!("not closed: {} of one face only", count(n, "edge", "edges")),
            303 => format!("{} of more than two faces", count(n, "edge", "edges")),
            307 => format!("faces turned opposite ways along {}", count(n, "edge", "edges")),
            306 => format!("faces that cross: {}{} pairs", if crossed_capped { "at least " } else { "" }, n),
            _ => continue,
        };
        if matches!(code, 302 | 303 | 306) {
            report.mendable = false;
        }
        report.problems.push((code, text));
    }
    if inside_out > 0 && kind == Kind::Solid {
        let what = if inside_out == closed && closed == 1 {
            "the body is turned inside out".to_string()
        } else {
            format!("{} turned inside out", count(inside_out, "body", "bodies"))
        };
        report.problems.push((308, what));
    }
    // In the order of their numbers.
    report.problems.sort_by_key(|p| p.0);
    if report.problems.is_empty() {
        report.mendable = false;
    }
    report
}

/// The triangles of an object mended: faces without area left out, every part turned one
/// way, and bodies turned outwards. None when there is nothing it can mend; the caller
/// checks the result again. Turned faces lose their normals, which are worked out again.
pub fn mend(mesh: &Mesh, tris: &[usize], tol: f64) -> Option<Vec<Tri>> {
    let faces: Vec<&Tri> = tris.iter().map(|&t| &mesh.tris[t]).collect();
    let mut out = Vec::new();
    let mut changed = false;
    for body in bodies(&mesh.positions, &faces, tol) {
        let these: Vec<&Tri> = body.iter().map(|&i| faces[i]).collect();
        let (mended, did) = mend_body(&mesh.positions, &these, tol);
        changed |= did;
        out.extend(mended);
    }
    changed.then_some(out)
}

/// One body mended, and whether anything was.
fn mend_body(positions: &[[f64; 3]], faces: &[&Tri], tol: f64) -> (Vec<Tri>, bool) {
    let w = weld(positions, faces, tol);
    let shape: Vec<[usize; 3]> = w.tris.iter().map(|t| t.0).collect();
    let area = |t: &[usize; 3]| length(cross(sub(w.points[t[1]], w.points[t[0]]), sub(w.points[t[2]], w.points[t[0]]))) / 2.0;
    let live: Vec<bool> = shape.iter().map(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2] && area(t) > tol * tol / 2.0).collect();
    let e = edges(&w.points, &shape, &live, tol);
    // Each part walked from a face, turning each face it meets to go along with it: faces
    // that go together go opposite ways along the edge they share.
    let mut flip = vec![false; shape.len()];
    let mut seen = vec![false; shape.len()];
    let mut next_to: Vec<Vec<(usize, bool, bool)>> = vec![Vec::new(); shape.len()];
    for uses in e.uses.values() {
        if uses.len() == 2 {
            let ((i, fi), (j, fj)) = (uses[0], uses[1]);
            next_to[i].push((j, fi, fj));
            next_to[j].push((i, fj, fi));
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for start in 0..shape.len() {
        if !live[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut group = vec![start];
        let mut todo = vec![start];
        while let Some(i) = todo.pop() {
            for &(j, fi, fj) in &next_to[i] {
                if seen[j] {
                    continue;
                }
                seen[j] = true;
                flip[j] = (fi != flip[i]) == fj;
                group.push(j);
                todo.push(j);
            }
        }
        groups.push(group);
    }
    // A closed part whose volume is below zero is turned outwards.
    for group in &groups {
        let turned: Vec<[usize; 3]> = group.iter().map(|&i| if flip[i] { [shape[i][0], shape[i][2], shape[i][1]] } else { shape[i] }).collect();
        let idx: Vec<usize> = (0..turned.len()).collect();
        let shut = group.iter().all(|&i| e.of[i].iter().all(|k| e.uses.get(k).is_some_and(|u| u.len() == 2)));
        if shut && signed_volume(&w.points, &turned, &idx) < 0.0 {
            for &i in group {
                flip[i] = !flip[i];
            }
        }
    }
    let changed = live.iter().any(|l| !l) || flip.iter().zip(&live).any(|(f, l)| *f && *l);
    let mut out = Vec::new();
    for (k, (_, t)) in w.tris.iter().enumerate() {
        if !live[k] {
            continue;
        }
        let mut tri = *faces[*t];
        if flip[k] {
            tri.v.swap(1, 2);
            tri.t.swap(1, 2);
            tri.n = [NONE; 3];
        }
        out.push(tri);
    }
    (out, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box of a metre, its faces turned outwards, each face with corners of its own as
    /// files often give them, far out in a national grid.
    fn cube(at: [f64; 3], object: u32, mesh: &mut Mesh) {
        let c = |x: f64, y: f64, z: f64| [at[0] + x, at[1] + y, at[2] + z];
        let corners = [c(0., 0., 0.), c(1., 0., 0.), c(1., 1., 0.), c(0., 1., 0.), c(0., 0., 1.), c(1., 0., 1.), c(1., 1., 1.), c(0., 1., 1.)];
        // Counter-clockwise seen from outside.
        let quads = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
        for q in quads {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                let base = mesh.positions.len() as u32;
                for k in t {
                    mesh.positions.push(corners[k]);
                }
                mesh.tris.push(Tri { v: [base, base + 1, base + 2], n: [NONE; 3], t: [NONE; 3], material: 0, object });
            }
        }
    }

    fn all(mesh: &Mesh) -> Vec<usize> {
        (0..mesh.tris.len()).collect()
    }

    const FAR: [f64; 3] = [319_500.0, 6_399_800.0, 52.0];

    #[test]
    fn a_closed_box_holds_its_volume() {
        let mut m = Mesh::default();
        cube(FAR, 0, &mut m);
        let r = check(&m, &all(&m), Kind::Solid, 0.001);
        assert_eq!(r.problems, vec![]);
        assert!((r.volume.unwrap() - 1.0).abs() < 1e-6, "{:?}", r.volume);
        assert!((r.area - 6.0).abs() < 1e-6);
        assert_eq!(r.parts, 1);
    }

    #[test]
    fn a_box_without_its_lid_is_not_closed_but_is_a_whole_surface() {
        let mut m = Mesh::default();
        cube(FAR, 0, &mut m);
        m.tris.drain(2..4);
        let r = check(&m, &all(&m), Kind::Solid, 0.001);
        assert_eq!(r.problems, vec![(302, "not closed: 4 edges of one face only".to_string())]);
        assert_eq!(r.volume, None);
        assert!(check(&m, &all(&m), Kind::Surface, 0.001).problems.is_empty());
    }

    #[test]
    fn faces_turned_the_wrong_way_are_mended() {
        let mut m = Mesh::default();
        cube(FAR, 0, &mut m);
        m.tris[4].v.swap(1, 2);
        let r = check(&m, &all(&m), Kind::Solid, 0.001);
        assert_eq!(r.problems[0].0, 307, "{:?}", r.problems);
        assert!(r.mendable);
        let mended = mend(&m, &all(&m), 0.001).unwrap();
        let fixed = Mesh { tris: mended, ..m.clone() };
        let again = check(&fixed, &all(&fixed), Kind::Solid, 0.001);
        assert!(again.problems.is_empty(), "{:?}", again.problems);
        // A box turned inside out, every face, is turned back.
        let mut inside = Mesh::default();
        cube(FAR, 0, &mut inside);
        inside.tris.iter_mut().for_each(|t| t.v.swap(1, 2));
        let r = check(&inside, &all(&inside), Kind::Solid, 0.001);
        assert_eq!(r.problems, vec![(308, "the body is turned inside out".to_string())]);
        let mended = Mesh { tris: mend(&inside, &all(&inside), 0.001).unwrap(), ..inside.clone() };
        assert!(check(&mended, &all(&mended), Kind::Solid, 0.001).problems.is_empty());
    }

    #[test]
    fn two_boxes_through_each_other_and_on_an_edge() {
        let mut m = Mesh::default();
        cube(FAR, 0, &mut m);
        cube([FAR[0] + 0.3, FAR[1] + 0.4, FAR[2] + 0.45], 0, &mut m);
        let r = check(&m, &all(&m), Kind::Solid, 0.001);
        assert!(r.problems.iter().any(|p| p.0 == 306), "{:?}", r.problems);
        assert!(!r.mendable);
        assert_eq!(r.parts, 2);
        // Boxes that share an edge: four faces on it.
        let mut m = Mesh::default();
        cube(FAR, 0, &mut m);
        cube([FAR[0] + 1.0, FAR[1] + 1.0, FAR[2]], 0, &mut m);
        let r = check(&m, &all(&m), Kind::Solid, 0.001);
        assert_eq!(r.problems.iter().map(|p| p.0).collect::<Vec<_>>(), vec![303], "{:?}", r.problems);
        // Boxes side by side share the edges of a face, but do not cross.
        let mut m = Mesh::default();
        cube(FAR, 0, &mut m);
        cube([FAR[0] + 1.0, FAR[1], FAR[2]], 0, &mut m);
        let r = check(&m, &all(&m), Kind::Solid, 0.001);
        assert!(r.problems.iter().all(|p| p.0 != 306), "{:?}", r.problems);
    }

    #[test]
    fn a_face_without_area_is_left_out_by_a_repair() {
        let mut m = Mesh::default();
        cube(FAR, 0, &mut m);
        let base = m.positions.len() as u32;
        m.positions.extend([FAR, [FAR[0] + 1.0, FAR[1], FAR[2]], [FAR[0] + 0.5, FAR[1], FAR[2]]]);
        m.tris.push(Tri { v: [base, base + 1, base + 2], n: [NONE; 3], t: [NONE; 3], material: 0, object: 0 });
        let r = check(&m, &all(&m), Kind::Solid, 0.001);
        assert_eq!(r.problems[0], (102, "1 face without area".to_string()));
        let mended = Mesh { tris: mend(&m, &all(&m), 0.001).unwrap(), ..m.clone() };
        assert_eq!(mended.tris.len(), 12);
        assert!(check(&mended, &all(&mended), Kind::Solid, 0.001).problems.is_empty());
    }

    /// A box whose faces share their corners, as most formats give them.
    fn shared_cube(at: [f64; 3], object: u32, mesh: &mut Mesh) {
        let base = mesh.positions.len() as u32;
        for z in [0., 1.] {
            for (x, y) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
                mesh.positions.push([at[0] + x, at[1] + y, at[2] + z]);
            }
        }
        for q in [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]] {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                mesh.tris.push(Tri { v: t.map(|k| base + k), n: [NONE; 3], t: [NONE; 3], material: 0, object });
            }
        }
    }

    #[test]
    fn the_bodies_of_an_object_may_go_into_one_another() {
        // A window: a frame and a pane, two bodies of one object, the one into the other.
        let mut m = Mesh::default();
        shared_cube(FAR, 0, &mut m);
        shared_cube([FAR[0] + 0.3, FAR[1] + 0.4, FAR[2] + 0.45], 0, &mut m);
        let r = check(&m, &all(&m), Kind::Solid, 0.001);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        assert_eq!(r.parts, 2);
        assert!((r.volume.unwrap() - 2.0).abs() < 1e-6);
    }

    #[test]
    fn a_face_that_meets_two_smaller_ones_is_closed() {
        // The side x = 1 in two halves: the bottom and the top each meet them at a corner
        // in the middle of their edge.
        let mut m = Mesh::default();
        let p = |x: f64, y: f64, z: f64| [FAR[0] + x, FAR[1] + y, FAR[2] + z];
        let quads: Vec<[[f64; 3]; 4]> = vec![
            [p(0., 0., 0.), p(0., 1., 0.), p(1., 1., 0.), p(1., 0., 0.)],
            [p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.)],
            [p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.), p(0., 0., 1.)],
            [p(1., 0., 0.), p(1., 0.5, 0.), p(1., 0.5, 1.), p(1., 0., 1.)],
            [p(1., 0.5, 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., 0.5, 1.)],
            [p(1., 1., 0.), p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.)],
            [p(0., 1., 0.), p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.)],
        ];
        for q in quads {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                let base = m.positions.len() as u32;
                m.positions.extend(t);
                m.tris.push(Tri { v: [base, base + 1, base + 2], n: [NONE; 3], t: [NONE; 3], material: 0, object: 0 });
            }
        }
        let r = check(&m, &all(&m), Kind::Solid, 0.001);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        assert!((r.volume.unwrap() - 1.0).abs() < 1e-6, "{:?}", r.volume);
    }
}

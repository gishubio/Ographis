//! Simplifies many geometries together so that they stay a whole: what neighbours share is
//! simplified once, and no simplified line crosses another or jumps over one. Lines and
//! rings are cut into arcs between the places where they meet; each arc is simplified with
//! Douglas–Peucker, or Visvalingam–Whyatt. Where the result would cross another arc, cross
//! itself or pass over another arc, vertices of the arc are put back on that stretch only,
//! the farthest from the simplified line first, until nothing crosses, so that one island
//! near a coast does not keep the whole coast as it was.
//!
//! Neighbours that share a boundary with vertices that differ by a hair, or that have a
//! vertex on the other's edge, as after cutting and joining, are first made to share it:
//! vertices closer than a millionth of a millimetre per metre of the data's extent are made
//! one, and a vertex on another's edge is put into that edge.

use crate::geom::{coord_key, map_chains};
use geo::{coordinate_position::CoordPos, CoordinatePosition};
use geo::{BoundingRect, Coord, Geometry, Line, LineString, Polygon, Simplify};
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{RTree, AABB};
use std::collections::{HashMap, HashSet};

type Key = (u64, u64);
type Seg = GeomWithData<Rectangle<[f64; 2]>, (u32, u32)>;
/// Vertices to put into an edge, by where along it they lie.
type Inserts = HashMap<(Key, Key), Vec<(f64, Coord<f64>)>>;

/// How many rounds of putting vertices back an arc gets before it is kept as it was.
const ROUNDS: usize = 200;

fn seg_box(a: Coord<f64>, b: Coord<f64>, data: (u32, u32)) -> Seg {
    GeomWithData::new(Rectangle::from_corners([a.x.min(b.x), a.y.min(b.y)], [a.x.max(b.x), a.y.max(b.y)]), data)
}

/// The lines and rings of the geometries, in the order map_chains visits them, without
/// repeated vertices, with whether each is a ring.
fn chains_of(geoms: &[Option<Geometry<f64>>]) -> Vec<(Vec<Coord<f64>>, bool)> {
    let mut chains = Vec::new();
    for g in geoms.iter().flatten() {
        map_chains(g, &mut |ls, ring| {
            let mut c: Vec<Coord<f64>> = Vec::with_capacity(ls.0.len());
            for p in &ls.0 {
                if c.last() != Some(p) {
                    c.push(*p);
                }
            }
            chains.push((c, ring));
            ls.clone()
        });
    }
    chains
}

/// Makes vertices closer than `eps` one, the first met, and puts a vertex that lies within
/// `eps` of another chain's edge into that edge, so that neighbours share their boundary.
fn make_shared(chains: &mut [(Vec<Coord<f64>>, bool)], eps: f64) {
    if eps <= 0.0 {
        return;
    }
    // One of each place, in the order met.
    let mut index: HashMap<Key, usize> = HashMap::new();
    let mut places: Vec<Coord<f64>> = Vec::new();
    for (c, _) in chains.iter() {
        for p in c {
            index.entry(coord_key(p)).or_insert_with(|| {
                places.push(*p);
                places.len() - 1
            });
        }
    }
    let tree: RTree<GeomWithData<[f64; 2], usize>> = RTree::bulk_load(places.iter().enumerate().map(|(i, p)| GeomWithData::new([p.x, p.y], i)).collect());
    let mut moved: HashMap<Key, Coord<f64>> = HashMap::new();
    for (i, p) in places.iter().enumerate() {
        let first = tree.locate_within_distance([p.x, p.y], eps * eps).map(|n| n.data).min().unwrap_or(i);
        if first < i {
            moved.insert(coord_key(p), places[first]);
        }
    }
    if !moved.is_empty() {
        for (c, _) in chains.iter_mut() {
            for p in c.iter_mut() {
                if let Some(to) = moved.get(&coord_key(p)) {
                    *p = *to;
                }
            }
            c.dedup();
        }
    }
    // Vertices on the edges of others.
    let mut segs: Vec<(Coord<f64>, Coord<f64>)> = Vec::new();
    let mut seen: HashSet<(Key, Key)> = HashSet::new();
    for (c, _) in chains.iter() {
        for w in c.windows(2) {
            let (a, b) = (coord_key(&w[0]), coord_key(&w[1]));
            if seen.insert(if a <= b { (a, b) } else { (b, a) }) {
                segs.push((w[0], w[1]));
            }
        }
    }
    let seg_tree: RTree<Seg> = RTree::bulk_load(segs.iter().enumerate().map(|(i, (a, b))| seg_box(*a, *b, (i as u32, 0))).collect());
    let kept: HashSet<Key> = chains.iter().flat_map(|(c, _)| c.iter().map(coord_key)).collect();
    let mut inserts: Inserts = HashMap::new();
    for p in places.iter().filter(|p| kept.contains(&coord_key(p))) {
        let near = AABB::from_corners([p.x - eps, p.y - eps], [p.x + eps, p.y + eps]);
        for s in seg_tree.locate_in_envelope_intersecting(near) {
            let (a, b) = segs[s.data.0 as usize];
            if a == *p || b == *p {
                continue;
            }
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len2 = dx * dx + dy * dy;
            if len2 == 0.0 {
                continue;
            }
            let t = ((p.x - a.x) * dx + (p.y - a.y) * dy) / len2;
            if t <= 0.0 || t >= 1.0 {
                continue;
            }
            let (qx, qy) = (a.x + t * dx, a.y + t * dy);
            if (qx - p.x).powi(2) + (qy - p.y).powi(2) < eps * eps {
                inserts.entry((coord_key(&a), coord_key(&b))).or_default().push((t, *p));
            }
        }
    }
    if inserts.is_empty() {
        return;
    }
    for list in inserts.values_mut() {
        list.sort_by(|x, y| x.0.total_cmp(&y.0));
    }
    for (c, _) in chains.iter_mut() {
        let mut out = Vec::with_capacity(c.len());
        for (k, p) in c.iter().enumerate() {
            out.push(*p);
            if let Some(q) = c.get(k + 1) {
                let (a, b) = (coord_key(p), coord_key(q));
                if let Some(list) = inserts.get(&(a, b)) {
                    out.extend(list.iter().map(|x| x.1));
                } else if let Some(list) = inserts.get(&(b, a)) {
                    out.extend(list.iter().rev().map(|x| x.1));
                }
            }
        }
        out.dedup();
        *c = out;
    }
}

/// Whether two segments meet other than at a vertex they share.
fn conflict(p: Line<f64>, q: Line<f64>) -> bool {
    use geo::line_intersection::{line_intersection, LineIntersection};
    match line_intersection(p, q) {
        None => false,
        Some(LineIntersection::SinglePoint { is_proper: true, .. }) => true,
        Some(LineIntersection::SinglePoint { intersection, .. }) => {
            let shared = [p.start, p.end].iter().any(|a| *a == q.start || *a == q.end);
            !(shared && (intersection == p.start || intersection == p.end) && (intersection == q.start || intersection == q.end))
        }
        Some(LineIntersection::Collinear { intersection }) => {
            let shared = [p.start, p.end].iter().any(|a| *a == q.start || *a == q.end);
            !(shared && intersection.start == intersection.end)
        }
    }
}

/// Simplifies many geometries together; see the module.
pub fn simplify(geoms: &[Option<Geometry<f64>>], tolerance: f64) -> Vec<Option<Geometry<f64>>> {
    simplify_round(geoms, tolerance, 0)
}

/// Simplifies many geometries together, and then rounds each arc with `rounds` passes of
/// Chaikin's corner cutting, its ends where they are, so that neighbours stay together. An arc
/// that would cross another when rounded, or pass over one, is left straight.
pub fn simplify_round(geoms: &[Option<Geometry<f64>>], tolerance: f64, rounds: usize) -> Vec<Option<Geometry<f64>>> {
    simplify_round_by(geoms, tolerance, rounds, false)
}

/// As `simplify_round`, with Visvalingam–Whyatt in place of Douglas–Peucker when `vw` is
/// set: a vertex goes when the triangle it makes with its neighbours is smaller than the
/// tolerance squared, the smallest first.
pub fn simplify_round_by(geoms: &[Option<Geometry<f64>>], tolerance: f64, rounds: usize, vw: bool) -> Vec<Option<Geometry<f64>>> {
    use geo::SimplifyVw;
    let mut chains = chains_of(geoms);
    // A millionth of a millimetre per metre of extent: 0.3 mm over 300 km.
    let extent = chains
        .iter()
        .flat_map(|(c, _)| c.iter())
        .fold(None::<(Coord<f64>, Coord<f64>)>, |acc, p| match acc {
            None => Some((*p, *p)),
            Some((lo, hi)) => Some((Coord { x: lo.x.min(p.x), y: lo.y.min(p.y) }, Coord { x: hi.x.max(p.x), y: hi.y.max(p.y) })),
        })
        .map_or(0.0, |(lo, hi)| (hi.x - lo.x).max(hi.y - lo.y));
    make_shared(&mut chains, extent * 1e-9);

    // Which other vertices each vertex is joined to, over all chains.
    let mut neighbours: HashMap<Key, HashSet<Key>> = HashMap::new();
    for (c, _) in &chains {
        for w in c.windows(2) {
            let (a, b) = (coord_key(&w[0]), coord_key(&w[1]));
            neighbours.entry(a).or_default().insert(b);
            neighbours.entry(b).or_default().insert(a);
        }
    }
    // A node is where a chain meets more than one other way: three or more neighbours, or
    // the end of a line, also where that end lies on another chain.
    let ends: HashSet<Key> =
        chains.iter().filter(|(c, ring)| !ring && !c.is_empty()).flat_map(|(c, _)| [coord_key(&c[0]), coord_key(&c[c.len() - 1])]).collect();
    let is_node = |k: &Key| ends.contains(k) || neighbours.get(k).is_none_or(|n| n.len() != 2);

    // The arcs, each once in one direction, and each chain as its arcs.
    let mut arcs: Vec<Vec<Coord<f64>>> = Vec::new();
    let mut arc_of: HashMap<Vec<Key>, usize> = HashMap::new();
    let mut plans: Vec<Option<Vec<(usize, bool)>>> = Vec::with_capacity(chains.len());
    for (c, ring) in &chains {
        let mut pts = c.clone();
        if *ring {
            if pts.first() == pts.last() {
                pts.pop();
            }
            let n = pts.len();
            if n < 3 {
                plans.push(None);
                continue;
            }
            // A ring starts at a node. One with none starts at its lowest vertex, so that a
            // ring that is the same as another, such as an island and its hole, starts at the
            // same place.
            let start = (0..n).find(|i| is_node(&coord_key(&pts[*i]))).unwrap_or_else(|| (0..n).min_by_key(|i| coord_key(&pts[*i])).unwrap_or(0));
            pts.rotate_left(start);
            pts.push(pts[0]);
        } else if pts.len() < 2 {
            plans.push(None);
            continue;
        }
        let mut breaks: Vec<usize> = (0..pts.len()).filter(|i| *i == 0 || *i == pts.len() - 1 || is_node(&coord_key(&pts[*i]))).collect();
        breaks.dedup();
        let mut plan = Vec::new();
        for w in breaks.windows(2) {
            let arc = &pts[w[0]..=w[1]];
            let keys: Vec<Key> = arc.iter().map(coord_key).collect();
            let mut rev = keys.clone();
            rev.reverse();
            let forward = keys <= rev;
            let canonical = if forward { keys } else { rev };
            let id = *arc_of.entry(canonical).or_insert_with(|| {
                let mut a = arc.to_vec();
                if !forward {
                    a.reverse();
                }
                arcs.push(a);
                arcs.len() - 1
            });
            plan.push((id, !forward));
        }
        plans.push(Some(plan));
    }

    // Each arc simplified in turn, against the others as they are by then.
    let mut current = arcs.clone();
    let mut tree: RTree<Seg> = RTree::bulk_load(
        current.iter().enumerate().flat_map(|(i, a)| a.windows(2).enumerate().map(move |(k, w)| seg_box(w[0], w[1], (i as u32, k as u32)))).collect(),
    );
    for i in 0..arcs.len() {
        let orig = &arcs[i];
        if orig.len() <= 2 || tolerance <= 0.0 {
            continue;
        }
        let closed = orig.first() == orig.last();
        let line = LineString::new(orig.clone());
        let mut kept = if vw { line.simplify_vw_idx(tolerance * tolerance) } else { line.simplify_idx(tolerance) };
        if kept.len() >= orig.len() {
            continue;
        }
        // A ring keeps at least three corners.
        while closed && kept.len() < 4 {
            let all: Vec<usize> = (0..kept.len().saturating_sub(1)).collect();
            if !put_back(orig, &mut kept, &all) {
                break;
            }
        }
        let mut done = false;
        for _ in 0..ROUNDS {
            let bad = bad_spans(i, orig, &kept, &current, &tree);
            if bad.is_empty() {
                done = true;
                break;
            }
            if !put_back(orig, &mut kept, &bad) {
                break;
            }
        }
        if !done || kept.len() >= orig.len() {
            continue;
        }
        for (k, w) in current[i].windows(2).enumerate() {
            tree.remove(&seg_box(w[0], w[1], (i as u32, k as u32)));
        }
        current[i] = kept.iter().map(|k| orig[*k]).collect();
        for (k, w) in current[i].windows(2).enumerate() {
            tree.insert(seg_box(w[0], w[1], (i as u32, k as u32)));
        }
    }

    // Each arc rounded in turn, against the others as they are by then.
    if rounds > 0 {
        use geo::ChaikinSmoothing;
        for i in 0..current.len() {
            if current[i].len() <= 2 {
                continue;
            }
            let was = current[i].clone();
            let whole = LineString::new(was.clone()).chaikin_smoothing(rounds).0;
            let cand = if allowed_line(i, &was, &whole, &current, &tree) {
                whole
            } else {
                // Corner by corner, from the middle of the segment before it to the middle of
                // the one after: a corner that would cross or pass over something stays sharp,
                // and the others are rounded.
                let mid = |a: Coord<f64>, b: Coord<f64>| Coord { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 };
                let mut out = vec![was[0]];
                for k in 1..was.len() - 1 {
                    let piece = [mid(was[k - 1], was[k]), was[k], mid(was[k], was[k + 1])];
                    let round = LineString::new(piece.to_vec()).chaikin_smoothing(rounds).0;
                    if allowed_line(i, &piece, &round, &current, &tree) {
                        out.extend(round);
                    } else {
                        out.push(was[k]);
                    }
                }
                out.push(was[was.len() - 1]);
                out.dedup();
                out
            };
            if cand.len() <= was.len() {
                continue;
            }
            for (k, w) in was.windows(2).enumerate() {
                tree.remove(&seg_box(w[0], w[1], (i as u32, k as u32)));
            }
            current[i] = cand;
            for (k, w) in current[i].windows(2).enumerate() {
                tree.insert(seg_box(w[0], w[1], (i as u32, k as u32)));
            }
        }
    }

    // The chains again from their arcs.
    let mut results: Vec<LineString<f64>> = Vec::with_capacity(chains.len());
    for ((c, ring), plan) in chains.iter().zip(&plans) {
        let Some(plan) = plan else {
            results.push(LineString::new(c.clone()));
            continue;
        };
        let mut out: Vec<Coord<f64>> = Vec::new();
        for (id, rev) in plan {
            let mut arc = current[*id].clone();
            if *rev {
                arc.reverse();
            }
            for p in arc {
                if out.last() != Some(&p) {
                    out.push(p);
                }
            }
        }
        // A ring that collapsed keeps its shape before simplifying.
        if *ring && (out.len() < 4 || geo::Area::unsigned_area(&Polygon::new(LineString::new(out.clone()), vec![])) == 0.0) {
            out = c.clone();
        }
        results.push(LineString::new(out));
    }
    let mut next = results.into_iter();
    geoms.iter().map(|g| g.as_ref().map(|g| map_chains(g, &mut |ls, _| next.next().unwrap_or_else(|| ls.clone())))).collect()
}

/// Whether arc `i`, as it is, `was`, may become `cand`, with the same ends: it crosses no other
/// arc and not itself, and no other arc lies between the two.
fn allowed_line(i: usize, was: &[Coord<f64>], cand: &[Coord<f64>], current: &[Vec<Coord<f64>>], tree: &RTree<Seg>) -> bool {
    let me = i as u32;
    let new: Vec<Line<f64>> = cand.windows(2).map(|w| Line::new(w[0], w[1])).collect();
    let other = |d: &(u32, u32)| Line::new(current[d.0 as usize][d.1 as usize], current[d.0 as usize][d.1 as usize + 1]);
    let closed = cand.first() == cand.last();
    for (k, s) in new.iter().enumerate() {
        let b = s.bounding_rect();
        let env = AABB::from_corners([b.min().x, b.min().y], [b.max().x, b.max().y]);
        if tree.locate_in_envelope_intersecting(env).any(|h| h.data.0 != me && conflict(*s, other(&h.data))) {
            return false;
        }
        // Rounding cuts corners: segments of it that are not next to each other do not meet.
        // Only those near in the line are looked at, as a cut corner stays near its corner.
        for (l, q) in new.iter().enumerate().skip(k + 2).take(8) {
            if closed && k == 0 && l == new.len() - 1 {
                continue;
            }
            if geo::line_intersection::line_intersection(*s, *q).is_some() {
                return false;
            }
        }
    }
    // What lies between the line as it was and as it would be.
    let mut ring = was.to_vec();
    ring.extend(cand.iter().rev().skip(1));
    let between = Polygon::new(LineString::new(ring), vec![]);
    let Some(b) = between.bounding_rect() else { return true };
    let env = AABB::from_corners([b.min().x, b.min().y], [b.max().x, b.max().y]);
    !tree.locate_in_envelope_intersecting(env).any(|h| h.data.0 != me && between.coordinate_position(&other(&h.data).start) == CoordPos::Inside)
}

/// Puts back, in each of the spans `bad` of `kept`, the vertex of `orig` farthest from the
/// span's straight line. False when none of them has a vertex left to put back.
fn put_back(orig: &[Coord<f64>], kept: &mut Vec<usize>, bad: &[usize]) -> bool {
    let mut added = Vec::new();
    for &j in bad {
        let (a, b) = (kept[j], kept[j + 1]);
        if b - a < 2 {
            continue;
        }
        let line = Line::new(orig[a], orig[b]);
        let far = (a + 1..b)
            .max_by(|x, y| {
                use geo::{Distance, Euclidean};
                Euclidean.distance(&line, orig[*x]).total_cmp(&Euclidean.distance(&line, orig[*y]))
            })
            .unwrap_or(a + 1);
        added.push(far);
    }
    if added.is_empty() {
        return false;
    }
    kept.extend(added);
    kept.sort_unstable();
    kept.dedup();
    true
}

/// The spans of arc `i`, simplified to the vertices `kept` of `orig`, that cross another arc
/// as they are now, cross another span of the arc, or pass over another arc, which would
/// then lie on the wrong side: by the number of their first vertex in `kept`.
fn bad_spans(i: usize, orig: &[Coord<f64>], kept: &[usize], current: &[Vec<Coord<f64>>], tree: &RTree<Seg>) -> Vec<usize> {
    let me = i as u32;
    let new: Vec<Line<f64>> = kept.windows(2).map(|w| Line::new(orig[w[0]], orig[w[1]])).collect();
    let other = |d: &(u32, u32)| Line::new(current[d.0 as usize][d.1 as usize], current[d.0 as usize][d.1 as usize + 1]);
    let env_of = |s: &Line<f64>| {
        let b = s.bounding_rect();
        AABB::from_corners([b.min().x, b.min().y], [b.max().x, b.max().y])
    };
    let mut bad = vec![false; new.len()];
    for (k, s) in new.iter().enumerate() {
        if tree.locate_in_envelope_intersecting(env_of(s)).any(|h| h.data.0 != me && conflict(*s, other(&h.data))) {
            bad[k] = true;
        }
    }
    // Itself: spans that are not next to each other do not meet; those that are meet only
    // at their shared vertex.
    let closed = orig.first() == orig.last();
    let own: RTree<GeomWithData<Rectangle<[f64; 2]>, usize>> = RTree::bulk_load(
        new.iter()
            .enumerate()
            .map(|(k, s)| {
                let e = env_of(s);
                GeomWithData::new(Rectangle::from_corners(e.lower(), e.upper()), k)
            })
            .collect(),
    );
    for (k, s) in new.iter().enumerate() {
        for h in own.locate_in_envelope_intersecting(env_of(s)) {
            let l = h.data;
            if l <= k {
                continue;
            }
            let q = &new[l];
            let next_to = l == k + 1 || (closed && k == 0 && l == new.len() - 1);
            let meets = if next_to {
                matches!(geo::line_intersection::line_intersection(*s, *q), Some(geo::line_intersection::LineIntersection::Collinear { intersection }) if intersection.start != intersection.end)
            } else {
                geo::line_intersection::line_intersection(*s, *q).is_some()
            };
            if meets {
                bad[k] = true;
                bad[l] = true;
            }
        }
    }
    // What lies between each span and the part of the arc it replaces: no other arc may
    // start there.
    for (k, (w, s)) in kept.windows(2).zip(&new).enumerate() {
        if bad[k] || w[1] - w[0] < 2 {
            continue;
        }
        let mut ring: Vec<Coord<f64>> = orig[w[0]..=w[1]].to_vec();
        ring.push(s.start);
        let piece = Polygon::new(LineString::new(ring), vec![]);
        let Some(b) = piece.bounding_rect() else { continue };
        let env = AABB::from_corners([b.min().x, b.min().y], [b.max().x, b.max().y]);
        if tree.locate_in_envelope_intersecting(env).any(|h| h.data.0 != me && piece.coordinate_position(&other(&h.data).start) == CoordPos::Inside) {
            bad[k] = true;
        }
    }
    (0..new.len()).filter(|k| bad[*k]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::{polygon, Area, BooleanOps, MultiPolygon};

    fn total_area(gs: &[Option<Geometry<f64>>]) -> f64 {
        gs.iter().flatten().map(|g| g.unsigned_area()).sum()
    }

    fn union_area(gs: &[Option<Geometry<f64>>]) -> f64 {
        let mut u = MultiPolygon::<f64>::new(vec![]);
        for g in gs.iter().flatten() {
            if let Geometry::Polygon(p) = g {
                u = u.union(&MultiPolygon::new(vec![p.clone()]));
            }
        }
        u.unsigned_area()
    }

    /// A grid of areas whose shared edges zigzag more than the tolerance, so that
    /// simplifying them on their own would make them cross.
    pub(super) fn zigzag_grid(n: usize, size: f64, teeth: usize, depth: f64) -> Vec<Option<Geometry<f64>>> {
        // The vertical edge at column x: points down from top, with teeth.
        let vertical = |x: usize, y0: f64, y1: f64| -> Vec<Coord<f64>> {
            let mut v = vec![Coord { x: x as f64 * size, y: y0 }];
            for k in 1..teeth {
                let off = if (k + x).is_multiple_of(2) { depth } else { -depth };
                let interior = x > 0 && x < n;
                v.push(Coord { x: x as f64 * size + if interior { off } else { 0.0 }, y: y0 + (y1 - y0) * k as f64 / teeth as f64 });
            }
            v.push(Coord { x: x as f64 * size, y: y1 });
            v
        };
        let horizontal = |y: usize, x0: f64, x1: f64| -> Vec<Coord<f64>> {
            let mut v = vec![Coord { x: x0, y: y as f64 * size }];
            for k in 1..teeth {
                let off = if (k + y).is_multiple_of(2) { depth } else { -depth };
                let interior = y > 0 && y < n;
                v.push(Coord { x: x0 + (x1 - x0) * k as f64 / teeth as f64, y: y as f64 * size + if interior { off } else { 0.0 } });
            }
            v.push(Coord { x: x1, y: y as f64 * size });
            v
        };
        let mut out = Vec::new();
        for i in 0..n {
            for j in 0..n {
                let (x0, x1, y0, y1) = (i as f64 * size, (i + 1) as f64 * size, j as f64 * size, (j + 1) as f64 * size);
                let mut ring = horizontal(j, x0, x1);
                ring.extend(vertical(i + 1, y0, y1).into_iter().skip(1));
                let mut top = horizontal(j + 1, x0, x1);
                top.reverse();
                ring.extend(top.into_iter().skip(1));
                let mut left = vertical(i, y0, y1);
                left.reverse();
                ring.extend(left.into_iter().skip(1));
                out.push(Some(Geometry::Polygon(Polygon::new(LineString::new(ring), vec![]))));
            }
        }
        out
    }

    #[test]
    fn neighbours_stay_whole_without_gaps_or_overlaps() {
        let grid = zigzag_grid(5, 100.0, 5, 8.0);
        let before = total_area(&grid);
        // A tolerance larger than the teeth: the inner edges become straight, the outer
        // corners stay, so the whole is the same.
        let out = simplify(&grid, 60.0);
        assert!((total_area(&out) - before).abs() < 1e-6 * before, "{} → {}", before, total_area(&out));
        assert!((union_area(&out) - before).abs() < 1e-6 * before, "no overlaps");
        assert!(out.iter().flatten().all(|g| matches!(g, Geometry::Polygon(p) if p.exterior().0.len() < 4 * 5 + 1)), "and simpler");
        // Near the size of the areas: the outer corners may go, but the areas still meet
        // without gaps or overlaps, as one area without holes.
        let out = simplify(&grid, 80.0);
        assert!((union_area(&out) - total_area(&out)).abs() < 1e-6 * before, "no overlaps");
        let mut u = MultiPolygon::<f64>::new(vec![]);
        for g in out.iter().flatten() {
            if let Geometry::Polygon(p) = g {
                u = u.union(&MultiPolygon::new(vec![p.clone()]));
            }
        }
        assert!(u.0.len() == 1 && u.0[0].interiors().is_empty(), "no gaps: {:?}", u);
    }

    #[test]
    fn neighbours_that_share_a_boundary_by_a_hair_are_made_to_share_it() {
        // The right square's corners on the shared edge lie a hundred-millionth of a metre off.
        let gs = vec![
            Some(Geometry::Polygon(polygon![(x: 0.0, y: 0.0), (x: 100.0, y: 0.0), (x: 100.0, y: 100.0), (x: 0.0, y: 100.0), (x: 0.0, y: 0.0)])),
            Some(Geometry::Polygon(
                polygon![(x: 100.00000001, y: 0.0), (x: 200.0, y: 0.0), (x: 200.0, y: 100.0), (x: 100.00000001, y: 100.0), (x: 100.00000001, y: 0.0)],
            )),
        ];
        let out = simplify(&gs, 10.0);
        let Some(Geometry::Polygon(right)) = &out[1] else { panic!() };
        assert!(right.exterior().0.contains(&Coord { x: 100.0, y: 0.0 }), "{:?}", right);
    }

    #[test]
    fn a_vertex_on_the_edge_of_a_neighbour_is_shared() {
        // The right area has a vertex in the middle of the shared edge; the left does not.
        let gs = vec![
            Some(Geometry::Polygon(polygon![(x: 0.0, y: 0.0), (x: 100.0, y: 0.0), (x: 100.0, y: 100.0), (x: 0.0, y: 100.0), (x: 0.0, y: 0.0)])),
            Some(Geometry::Polygon(
                polygon![(x: 100.0, y: 0.0), (x: 200.0, y: 0.0), (x: 200.0, y: 100.0), (x: 100.0, y: 100.0), (x: 100.0, y: 50.0), (x: 100.0, y: 0.0)],
            )),
        ];
        let out = simplify(&gs, 1.0);
        let Some(Geometry::Polygon(left)) = &out[0] else { panic!() };
        assert!(left.exterior().0.len() == 5, "a straight vertex in the edge is taken away for both: {:?}", left);
        assert!((union_area(&out) - 20000.0).abs() < 1e-6 && (total_area(&out) - 20000.0).abs() < 1e-6);
    }

    #[test]
    fn a_boundary_does_not_jump_over_an_island_or_fold_onto_another() {
        // A below, B above with a deep bay into A, and an island in the bay, a hole in B.
        let a = polygon![(x: 0.0, y: 0.0), (x: 100.0, y: 0.0), (x: 100.0, y: 100.0), (x: 60.0, y: 100.0), (x: 60.0, y: 30.0), (x: 40.0, y: 30.0), (x: 40.0, y: 100.0), (x: 0.0, y: 100.0), (x: 0.0, y: 0.0)];
        let island = LineString::from(vec![(45.0, 40.0), (55.0, 40.0), (55.0, 50.0), (45.0, 50.0), (45.0, 40.0)]);
        let b = Polygon::new(
            LineString::from(vec![
                (0.0, 100.0),
                (40.0, 100.0),
                (40.0, 30.0),
                (60.0, 30.0),
                (60.0, 100.0),
                (100.0, 100.0),
                (100.0, 200.0),
                (0.0, 200.0),
                (0.0, 100.0),
            ]),
            vec![island.clone()],
        );
        let gs = vec![Some(Geometry::Polygon(a)), Some(Geometry::Polygon(b)), Some(Geometry::Polygon(Polygon::new(island, vec![])))];
        let before = total_area(&gs);
        let out = simplify(&gs, 80.0);
        assert!((union_area(&out) - total_area(&out)).abs() < 1e-6 * before, "the island stays in its hole, with nothing over it: {:?}", out);
        let Some(Geometry::Polygon(a)) = &out[0] else { panic!() };
        assert!(!geo::Contains::contains(a, &Coord { x: 50.0, y: 45.0 }), "the bay is not cut off over the island: {:?}", a);

        // Two bends between the same nodes: they would both become the same straight line.
        let lens_top = vec![(0.0, 0.0), (50.0, 10.0), (100.0, 0.0)];
        let lens_bottom = vec![(100.0, 0.0), (50.0, -10.0), (0.0, 0.0)];
        let mut lens = lens_top.clone();
        lens.extend(lens_bottom.iter().skip(1));
        let mut above = vec![(0.0, 0.0), (0.0, 50.0), (100.0, 50.0)];
        above.extend(lens_top.iter().rev().skip(1));
        let mut below = lens_bottom.clone();
        below.extend([(0.0, -50.0), (100.0, -50.0), (100.0, 0.0)]);
        let gs: Vec<Option<Geometry<f64>>> =
            [lens, above, below].into_iter().map(|r| Some(Geometry::Polygon(Polygon::new(LineString::from(r), vec![])))).collect();
        let out = simplify(&gs, 20.0);
        let Some(Geometry::Polygon(lens)) = &out[0] else { panic!() };
        assert!(lens.unsigned_area() > 0.0 && (union_area(&out) - total_area(&out)).abs() < 1e-6, "the lens keeps an area: {:?}", lens);
    }

    #[test]
    fn rounded_neighbours_stay_together() {
        let grid = zigzag_grid(4, 100.0, 5, 8.0);
        let before = total_area(&grid);
        let out = simplify_round(&grid, 1.0, 3);
        assert!((union_area(&out) - total_area(&out)).abs() < 1e-6 * before, "no overlaps");
        let mut u = MultiPolygon::<f64>::new(vec![]);
        for g in out.iter().flatten() {
            if let Geometry::Polygon(p) = g {
                u = u.union(&MultiPolygon::new(vec![p.clone()]));
            }
        }
        assert!(u.0.len() == 1 && u.0[0].interiors().is_empty(), "no gaps");
        // Rounder: more vertices than the teeth had.
        let Some(Geometry::Polygon(p)) = &out[5] else { panic!() };
        assert!(p.exterior().0.len() > 4 * 5 + 1, "{}", p.exterior().0.len());
    }
}
#[cfg(test)]
fn tests_grid(n: usize) -> Vec<Option<Geometry<f64>>> {
    tests::zigzag_grid(n, 100.0, 5, 8.0)
}

#[cfg(test)]
mod timing {
    #[test]
    #[ignore]
    fn ten_thousand_areas() {
        let grid = super::tests_grid(100);
        let t = std::time::Instant::now();
        let out = super::simplify(&grid, 60.0);
        eprintln!("{} areas in {:?}", out.len(), t.elapsed());
    }
}

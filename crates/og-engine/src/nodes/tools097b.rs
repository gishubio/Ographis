//! Tools of 0.97.0 for places and shapes: Filter by location, Split areas with lines, Line
//! crossings, Add vertices, Random sample and Random points in areas.

use super::geom_overlay::{box_index, related, same_crs, Boxed};
use super::props::Rng;
use super::*;
use crate::model::{crs_label, err, fmt_count, Feature, Field, FieldType, Result, Table, Value};
use geo::{BoundingRect, Contains, Coord, Geometry, LineString, MultiLineString, MultiPoint, MultiPolygon, Point, Polygon};
use rstar::{RTree, AABB};
use std::collections::BTreeMap;

// ---------- Filter by location ----------

pub(super) const LOCATION_RELATIONS: &[(&str, &str)] = &[
    ("intersects", "Touch or overlap in any way"),
    ("disjoint", "Do not touch at all"),
    ("within", "Lie within"),
    ("contains", "Contain"),
    ("equals", "Have the same shape"),
    ("crosses", "Cross"),
    ("touches", "Only touch at the edge"),
    ("overlaps", "Overlap, of the same kind"),
    ("near", "Lie within a distance"),
];
pub(super) const AGAINST: &[(&str, &str)] =
    &[("any", "Any one of them"), ("whole", "All of them as one, such as within the land of all the counties together")];

pub(super) const LOCATION_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "relation",
        label: "Features that",
        kind: ParamKind::Choice(LOCATION_RELATIONS),
        default: "intersects",
        hint: "How a feature in Features is to lie to those in Filter to pass. Within: the feature lies within one in Filter",
    },
    ParamSpec { key: "distance", label: "Distance", kind: ParamKind::Text, default: "100", hint: "For Lie within a distance, in the units of the coordinate system" },
    ParamSpec {
        key: "against",
        label: "To",
        kind: ParamKind::Choice(AGAINST),
        default: "any",
        hint: "Whether one feature in Filter is enough, or whether those in Filter count as one shape. A feature that lies across two areas is within them together, but within neither",
    },
    ParamSpec {
        key: "invert",
        label: "Turn around",
        kind: ParamKind::Choice(YES_NO),
        default: "false",
        hint: "Yes: those that do not stand in the relation pass, and those that do fail",
    },
];

/// The geometries of a table as one: the areas melted together, the lines and the points
/// each as one, and a collection when there are more kinds than one.
fn as_one(table: &Table) -> Option<Geometry<f64>> {
    let (mut areas, mut lines, mut points) = (Vec::<Polygon<f64>>::new(), Vec::<LineString<f64>>::new(), Vec::<Point<f64>>::new());
    fn add(g: &Geometry<f64>, areas: &mut Vec<Polygon<f64>>, lines: &mut Vec<LineString<f64>>, points: &mut Vec<Point<f64>>) {
        match g {
            Geometry::Polygon(p) => areas.push(p.clone()),
            Geometry::MultiPolygon(m) => areas.extend(m.0.iter().cloned()),
            Geometry::Rect(r) => areas.push(r.to_polygon()),
            Geometry::Triangle(t) => areas.push(t.to_polygon()),
            Geometry::LineString(l) => lines.push(l.clone()),
            Geometry::MultiLineString(m) => lines.extend(m.0.iter().cloned()),
            Geometry::Line(l) => lines.push(LineString::new(vec![l.start, l.end])),
            Geometry::Point(p) => points.push(*p),
            Geometry::MultiPoint(m) => points.extend(m.0.iter().copied()),
            Geometry::GeometryCollection(c) => c.0.iter().for_each(|g| add(g, areas, lines, points)),
        }
    }
    for g in table.features.iter().filter_map(|f| f.geom.as_ref()) {
        add(g, &mut areas, &mut lines, &mut points);
    }
    let mut parts: Vec<Geometry<f64>> = Vec::new();
    if !areas.is_empty() {
        parts.push(Geometry::MultiPolygon(geo::unary_union(areas.iter())));
    }
    if !lines.is_empty() {
        parts.push(Geometry::MultiLineString(MultiLineString::new(lines)));
    }
    if !points.is_empty() {
        parts.push(Geometry::MultiPoint(MultiPoint::new(points)));
    }
    match parts.len() {
        0 => None,
        1 => parts.pop(),
        _ => Some(Geometry::GeometryCollection(geo::GeometryCollection::new_from(parts))),
    }
}

fn envelope(g: &Geometry<f64>, grow: f64) -> Option<AABB<[f64; 2]>> {
    let r = g.bounding_rect()?;
    Some(AABB::from_corners([r.min().x - grow, r.min().y - grow], [r.max().x + grow, r.max().y + grow]))
}

pub(super) fn run_location_filter(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let features = input(inp, "Features");
    let filter = input(inp, "Filter");
    let relation = p.get("relation").unwrap_or_else(|| "intersects".into());
    // Do not touch at all is touching in any way, turned around.
    let (test, mut invert) = if relation == "disjoint" { ("intersects".to_string(), true) } else { (relation.clone(), false) };
    if p.flag("invert") {
        invert = !invert;
    }
    let distance = if test == "near" {
        match number_param(p, "distance", "The distance")? {
            Some(d) if d >= 0.0 => d,
            _ => return err("Give the distance as a number of 0 or more."),
        }
    } else {
        0.0
    };
    if test == "near" && ctx.geographic(features.crs) == Some(true) {
        ctx.notes.warn(format!("The distance is in degrees, since Features are in {}. Reproject first to count in metres.", crs_label(features.crs)));
    }
    if filter.features.iter().all(|f| f.geom.is_none()) {
        ctx.notes.warn("There is nothing with a geometry on Filter, so nothing stands in the relation.".to_string());
    }
    let moved = same_crs(filter, "Filter", features.crs, ctx)?;
    let filter = moved.as_ref().unwrap_or(filter);
    let whole = p.get("against").as_deref() == Some("whole");

    let hits: Vec<Option<bool>> = if whole {
        let one = as_one(filter);
        let one_box = one.as_ref().and_then(|g| envelope(g, distance));
        ctx.gate.each(features.len(), |i| {
            let Some(g) = &features.features[i].geom else { return Ok(None) };
            let (Some(one), Some(b)) = (&one, &one_box) else { return Ok(Some(false)) };
            // Far apart, nothing but not touching can hold.
            let near = envelope(g, 0.0).is_some_and(|e| rstar::Envelope::intersects(&e, b));
            Ok(Some(near && related(&test, g, one, distance)))
        })?
    } else {
        let index: RTree<Boxed> = box_index(filter.features.iter().map(|f| f.geom.as_ref()));
        ctx.gate.each(features.len(), |i| {
            let Some(g) = &features.features[i].geom else { return Ok(None) };
            let Some(env) = envelope(g, distance) else { return Ok(Some(false)) };
            let found =
                index.locate_in_envelope_intersecting(&env).any(|b| filter.features[b.data].geom.as_ref().is_some_and(|o| related(&test, g, o, distance)));
            Ok(Some(found))
        })?
    };

    let (mut passed, mut failed) = (features.like(), features.like());
    let mut no_geometry = 0usize;
    for (f, hit) in features.features.iter().zip(hits) {
        let pass = match hit {
            Some(h) => h != invert,
            None => {
                no_geometry += 1;
                false
            }
        };
        (if pass { &mut passed } else { &mut failed }).features.push(f.clone());
    }
    if no_geometry > 0 {
        ctx.notes.info(format!("{} features have no geometry and went to Failed", fmt_count(no_geometry as u64)));
    }
    ctx.notes.info(format!("{} passed, {} failed", fmt_count(passed.len() as u64), fmt_count(failed.len() as u64)));
    Ok(vec![("Passed".into(), passed), ("Failed".into(), failed)])
}

// ---------- Split areas with lines ----------

pub(super) const AREA_SPLIT_PARAMS: &[ParamSpec] = &[ParamSpec {
    key: "part",
    label: "Part number",
    kind: ParamKind::Text,
    default: "",
    hint: "The name of an attribute with the number of each part of an area, 1 and up. Empty: none",
}];

/// The rings of an area as paths for the overlay: the outline first, then the holes.
fn shape_of(p: &Polygon<f64>) -> Vec<Vec<[f64; 2]>> {
    let ring = |l: &LineString<f64>| -> Vec<[f64; 2]> {
        let mut v: Vec<[f64; 2]> = l.0.iter().map(|c| [c.x, c.y]).collect();
        if v.len() > 1 && v.first() == v.last() {
            v.pop();
        }
        v
    };
    std::iter::once(p.exterior()).chain(p.interiors()).map(ring).filter(|r| r.len() >= 3).collect()
}

fn polygon_of(shape: Vec<Vec<[f64; 2]>>) -> Option<Polygon<f64>> {
    let mut rings = shape.into_iter().map(|r| LineString::new(r.into_iter().map(|[x, y]| Coord { x, y }).collect()));
    let outer = rings.next()?;
    Some(Polygon::new(outer, rings.collect()))
}

pub(super) fn run_area_splitter(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    use i_overlay::core::fill_rule::FillRule;
    use i_overlay::float::slice::FloatSlice;
    let areas = input(inp, "Areas");
    let lines = input(inp, "Lines");
    let moved = same_crs(lines, "Lines", areas.crs, ctx)?;
    let lines = moved.as_ref().unwrap_or(lines);
    // Every line, as a path, by its box.
    let mut paths: Vec<Vec<[f64; 2]>> = Vec::new();
    for g in lines.features.iter().filter_map(|f| f.geom.as_ref()) {
        let mut add = |l: &LineString<f64>| {
            if l.0.len() >= 2 {
                paths.push(l.0.iter().map(|c| [c.x, c.y]).collect())
            }
        };
        match g {
            Geometry::LineString(l) => add(l),
            Geometry::MultiLineString(m) => m.0.iter().for_each(add),
            Geometry::Line(l) => add(&LineString::new(vec![l.start, l.end])),
            // The outline of an area cuts too.
            Geometry::Polygon(p) => std::iter::once(p.exterior()).chain(p.interiors()).for_each(add),
            Geometry::MultiPolygon(m) => m.0.iter().flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors())).for_each(add),
            _ => {}
        }
    }
    if paths.is_empty() {
        ctx.notes.warn("There are no lines on Lines, so no area was split.".to_string());
    }
    let index: RTree<Boxed> = RTree::bulk_load(
        paths
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
                for c in p {
                    lo = [lo[0].min(c[0]), lo[1].min(c[1])];
                    hi = [hi[0].max(c[0]), hi[1].max(c[1])];
                }
                rstar::primitives::GeomWithData::new(rstar::primitives::Rectangle::from_corners(lo, hi), i)
            })
            .collect(),
    );

    let pieces: Vec<Option<Vec<Polygon<f64>>>> = ctx.gate.each(areas.len(), |i| {
        let polys: Vec<Polygon<f64>> = match &areas.features[i].geom {
            Some(Geometry::Polygon(p)) => vec![p.clone()],
            Some(Geometry::MultiPolygon(m)) => m.0.clone(),
            Some(Geometry::Rect(r)) => vec![r.to_polygon()],
            _ => return Ok(None),
        };
        let mut out = Vec::new();
        for poly in polys {
            let Some(env) = envelope(&Geometry::Polygon(poly.clone()), 0.0) else { continue };
            let cut: Vec<Vec<[f64; 2]>> = index.locate_in_envelope_intersecting(&env).map(|b| paths[b.data].clone()).collect();
            if cut.is_empty() {
                out.push(poly);
                continue;
            }
            let shape = shape_of(&poly);
            let sliced = shape.slice_by(&cut, FillRule::EvenOdd);
            if sliced.is_empty() {
                out.push(poly);
            } else {
                out.extend(sliced.into_iter().filter_map(polygon_of));
            }
        }
        Ok(Some(out))
    })?;

    let mut out = areas.like();
    let mut other = areas.like();
    let part_at = match p.get("part").filter(|n| !n.trim().is_empty()) {
        Some(name) => Some(match out.field_index(&name) {
            Some(i) => {
                out.fields[i].ty = FieldType::Int;
                i
            }
            None => {
                out.fields.push(Field::new(name, FieldType::Int));
                out.fields.len() - 1
            }
        }),
        None => None,
    };
    let (mut split, mut made) = (0usize, 0usize);
    for (f, parts) in areas.features.iter().zip(pieces) {
        let Some(parts) = parts else {
            other.features.push(f.clone());
            continue;
        };
        split += usize::from(parts.len() > 1);
        for (n, poly) in parts.into_iter().enumerate() {
            let mut attrs = f.attrs.clone();
            if let Some(at) = part_at {
                attrs.resize(out.fields.len(), Value::Null);
                attrs[at] = Value::Int(n as i64 + 1);
            }
            made += 1;
            out.features.push(Feature { attrs, geom: Some(Geometry::Polygon(poly)), z: None });
        }
    }
    if !other.is_empty() {
        ctx.notes.info(format!("{} features are not areas and went to Other", fmt_count(other.len() as u64)));
    }
    ctx.notes.info(format!("{} areas were split, into {} parts in all", fmt_count(split as u64), fmt_count(made as u64)));
    Ok(vec![("Areas".into(), out), ("Other".into(), other)])
}

// ---------- Line crossings ----------

pub(super) const CROSSING_PARAMS: &[ParamSpec] = &[ParamSpec {
    key: "prefix",
    label: "Before the attributes of the other",
    kind: ParamKind::Text,
    default: "other_",
    hint: "Each point gets the attributes of its line in Lines, and those of the line it crosses with this before their names",
}];

/// The segments of the lines of a feature, also the outlines of areas.
fn segments(g: &Geometry<f64>) -> Vec<(Coord<f64>, Coord<f64>)> {
    let mut out = Vec::new();
    let mut add = |l: &LineString<f64>| out.extend(l.0.windows(2).map(|w| (w[0], w[1])));
    match g {
        Geometry::LineString(l) => add(l),
        Geometry::MultiLineString(m) => m.0.iter().for_each(&mut add),
        Geometry::Line(l) => add(&LineString::new(vec![l.start, l.end])),
        Geometry::Polygon(p) => std::iter::once(p.exterior()).chain(p.interiors()).for_each(&mut add),
        Geometry::MultiPolygon(m) => m.0.iter().flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors())).for_each(&mut add),
        _ => {}
    }
    out
}

pub(super) fn run_line_crossings(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    use geo::line_intersection::{line_intersection, LineIntersection};
    let lines = input(inp, "Lines");
    // Without Other, the lines are crossed with each other.
    let alone =
        inp.get("Other").is_none_or(|t| t.features.is_empty()) || inp.get("Lines").zip(inp.get("Other")).is_some_and(|(a, b)| std::sync::Arc::ptr_eq(a, b));
    let moved = if alone { None } else { same_crs(input(inp, "Other"), "Other", lines.crs, ctx)? };
    let other = if alone { lines } else { moved.as_ref().unwrap_or(input(inp, "Other")) };
    let prefix = p.get("prefix").unwrap_or_default();

    let segs: Vec<(usize, Coord<f64>, Coord<f64>)> = other
        .features
        .iter()
        .enumerate()
        .flat_map(|(i, f)| f.geom.as_ref().map(segments).unwrap_or_default().into_iter().map(move |(a, b)| (i, a, b)))
        .collect();
    let index: RTree<Boxed> = RTree::bulk_load(
        segs.iter()
            .enumerate()
            .map(|(k, (_, a, b))| {
                rstar::primitives::GeomWithData::new(rstar::primitives::Rectangle::from_corners([a.x.min(b.x), a.y.min(b.y)], [a.x.max(b.x), a.y.max(b.y)]), k)
            })
            .collect(),
    );
    // The places where each pair crosses, each place once.
    let found: Vec<BTreeMap<usize, Vec<Coord<f64>>>> = ctx.gate.each(lines.len(), |i| {
        let mut by: BTreeMap<usize, Vec<Coord<f64>>> = BTreeMap::new();
        let Some(g) = &lines.features[i].geom else { return Ok(by) };
        for (a, b) in segments(g) {
            let env = AABB::from_corners([a.x.min(b.x), a.y.min(b.y)], [a.x.max(b.x), a.y.max(b.y)]);
            for s in index.locate_in_envelope_intersecting(&env) {
                let (j, a2, b2) = segs[s.data];
                // Each pair once, and not a line with itself.
                if alone && j <= i {
                    continue;
                }
                let places = match line_intersection(geo::Line::new(a, b), geo::Line::new(a2, b2)) {
                    Some(LineIntersection::SinglePoint { intersection, .. }) => vec![intersection],
                    Some(LineIntersection::Collinear { intersection }) => vec![intersection.start, intersection.end],
                    None => continue,
                };
                let list = by.entry(j).or_default();
                for c in places {
                    if !list.iter().any(|o| (o.x - c.x).abs() < 1e-9 && (o.y - c.y).abs() < 1e-9) {
                        list.push(c);
                    }
                }
            }
        }
        Ok(by)
    })?;

    let mut fields = lines.fields.clone();
    for f in &other.fields {
        let name = format!("{}{}", prefix, f.name);
        if fields.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
            return err(format!("Both lines have an attribute {}. Give another text to put before the attributes of the other.", name));
        }
        fields.push(Field::new(name, f.ty));
    }
    let mut out = Table { fields, crs: lines.crs, ..Table::default() };
    for (i, by) in found.into_iter().enumerate() {
        for (j, places) in by {
            for c in places {
                let mut attrs = lines.features[i].attrs.clone();
                attrs.extend(other.features[j].attrs.iter().cloned());
                out.features.push(Feature { attrs, geom: Some(Geometry::Point(Point::from(c))), z: None });
            }
        }
    }
    ctx.notes.info(format!("{} crossings", fmt_count(out.len() as u64)));
    Ok(vec![("Points".into(), out)])
}

// ---------- Add vertices ----------

pub(super) const DENSIFY_PARAMS: &[ParamSpec] = &[ParamSpec {
    key: "distance",
    label: "At most between",
    kind: ParamKind::Text,
    default: "10",
    hint: "The longest a segment may be. Longer ones get vertices in between, evenly. In metres for degrees too",
}];

pub(super) fn run_densifier(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    use geo::{Densify, Euclidean, Haversine};
    let table = input(inp, "Input");
    let d = match number_param(p, "distance", "The distance")? {
        Some(d) if d > 0.0 => d,
        _ => return err("Give the longest a segment may be, as a number above 0."),
    };
    let degrees = ctx.geographic(table.crs) == Some(true);
    let mut out = table.clone();
    let before: usize = table.features.iter().filter_map(|f| f.geom.as_ref()).map(geom::vertex_count).sum();
    let more: Vec<Option<Geometry<f64>>> = ctx.gate.each(table.len(), |i| {
        fn dense<M: Densify<f64>>(m: &M, g: &Geometry<f64>, d: f64) -> Option<Geometry<f64>> {
            Some(match g {
                Geometry::LineString(l) => Geometry::LineString(m.densify(l, d)),
                Geometry::MultiLineString(l) => Geometry::MultiLineString(m.densify(l, d)),
                Geometry::Line(l) => Geometry::LineString(m.densify(l, d)),
                Geometry::Polygon(l) => Geometry::Polygon(m.densify(l, d)),
                Geometry::MultiPolygon(l) => Geometry::MultiPolygon(m.densify(l, d)),
                Geometry::Rect(l) => Geometry::Polygon(m.densify(l, d)),
                Geometry::Triangle(l) => Geometry::Polygon(m.densify(l, d)),
                Geometry::GeometryCollection(c) => {
                    Geometry::GeometryCollection(geo::GeometryCollection::new_from(c.0.iter().map(|g| dense(m, g, d).unwrap_or_else(|| g.clone())).collect()))
                }
                _ => return None,
            })
        }
        let Some(g) = &table.features[i].geom else { return Ok(None) };
        Ok(if degrees { dense(&Haversine, g, d) } else { dense(&Euclidean, g, d) })
    })?;
    for (f, g) in out.features.iter_mut().zip(more) {
        if let Some(g) = g {
            f.geom = Some(g);
            // Heights by vertex no longer fit.
            f.z = None;
        }
    }
    let after: usize = out.features.iter().filter_map(|f| f.geom.as_ref()).map(geom::vertex_count).sum();
    ctx.notes.info(format!("{} vertices added", fmt_count(after.saturating_sub(before) as u64)));
    Ok(vec![("Output".into(), out)])
}

// ---------- Random sample ----------

pub(super) const SAMPLE_HOW: &[(&str, &str)] = &[("count", "A number of them"), ("percent", "A share, in percent"), ("every", "Every nth, from the first")];

pub(super) const SAMPLE_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "how", label: "Take", kind: ParamKind::Choice(SAMPLE_HOW), default: "count", hint: "" },
    ParamSpec { key: "value", label: "How many", kind: ParamKind::Text, default: "100", hint: "The number, the percent, or n for every nth" },
    ParamSpec { key: "seed", label: "Seed", kind: ParamKind::Text, default: "1", hint: "The same seed takes the same ones each run. Empty: others each time" },
];

/// A seed from the parameter, or from the clock when it is empty.
pub(super) fn seed_of(p: &P) -> Result<u64> {
    Ok(match p.get("seed").filter(|s| !s.trim().is_empty()) {
        Some(s) => match s.trim().parse::<i64>() {
            Ok(n) => n as u64,
            Err(_) => return err(format!("The seed \"{}\" is not a whole number.", s)),
        },
        None => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1),
    })
}

pub(super) fn run_random_sample(p: &P, _inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(_inp, "Input");
    let n = table.len();
    let how = p.get("how").unwrap_or_else(|| "count".into());
    let v = match number_param(p, "value", "How many")? {
        Some(v) if v >= 0.0 => v,
        _ => return err("Give how many as a number of 0 or more."),
    };
    let mut taken = vec![false; n];
    if how == "every" {
        let step = v.round() as usize;
        if step < 1 {
            return err("Every nth needs an n of 1 or more.");
        }
        for (i, t) in taken.iter_mut().enumerate() {
            *t = i % step == 0;
        }
    } else {
        let k = if how == "percent" {
            if v > 100.0 {
                return err("A share is at most 100 percent.");
            }
            (n as f64 * v / 100.0).round() as usize
        } else {
            v.round() as usize
        }
        .min(n);
        // The first k of a shuffle, by a seed, so that the same seed takes the same.
        let mut rng = Rng::new(seed_of(p)?);
        let mut order: Vec<usize> = (0..n).collect();
        for i in 0..k {
            let j = i + ((rng.next() * (n - i) as f64) as usize).min(n - i - 1);
            order.swap(i, j);
            taken[order[i]] = true;
        }
    }
    let (mut a, mut b) = (table.like(), table.like());
    for (f, t) in table.features.iter().zip(taken) {
        (if t { &mut a } else { &mut b }).features.push(f.clone());
    }
    ctx.notes.info(format!("{} of {} taken", fmt_count(a.len() as u64), fmt_count(n as u64)));
    Ok(vec![("Sample".into(), a), ("Rest".into(), b)])
}

// ---------- Random points in areas ----------

pub(super) const RANDOM_POINT_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "count", label: "Points in each", kind: ParamKind::Text, default: "10", hint: "How many points in each area" },
    ParamSpec {
        key: "count_from",
        label: "Or from",
        kind: ParamKind::Attribute("Areas"),
        default: "",
        hint: "An attribute with how many in each area, such as the people living there, for a dot map. Then the number above is left aside",
    },
    ParamSpec {
        key: "seed",
        label: "Seed",
        kind: ParamKind::Text,
        default: "1",
        hint: "The same seed places the points the same each run. Empty: elsewhere each time",
    },
    ParamSpec {
        key: "number",
        label: "Point number",
        kind: ParamKind::Text,
        default: "point",
        hint: "An attribute with the number of each point in its area, 1 and up. Empty: none",
    },
];

pub(super) fn run_random_points(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let areas = input(inp, "Areas");
    let from = match p.get("count_from") {
        Some(a) => Some(areas.need_field(&a)?),
        None => None,
    };
    let fixed = number_param(p, "count", "Points in each")?.unwrap_or(10.0);
    if from.is_none() && fixed < 0.0 {
        return err("Give how many points as a number of 0 or more.");
    }
    let seed = seed_of(p)?;
    let counts: Vec<usize> = areas
        .features
        .iter()
        .map(|f| match from {
            Some(a) => f.attrs[a].as_f64().filter(|v| v.is_finite() && *v > 0.0).map_or(0, |v| v.round() as usize),
            None => fixed.round() as usize,
        })
        .collect();
    let total: usize = counts.iter().sum();
    if total > 10_000_000 {
        return err(format!("That is {} points. At most ten million are made at a time.", fmt_count(total as u64)));
    }
    let placed: Vec<Vec<Point<f64>>> = ctx.gate.each(areas.len(), |i| {
        let mp: MultiPolygon<f64> = match &areas.features[i].geom {
            Some(Geometry::Polygon(p)) => MultiPolygon::new(vec![p.clone()]),
            Some(Geometry::MultiPolygon(m)) => m.clone(),
            Some(Geometry::Rect(r)) => MultiPolygon::new(vec![r.to_polygon()]),
            _ => return Ok(Vec::new()),
        };
        let Some(r) = mp.bounding_rect() else { return Ok(Vec::new()) };
        // A seed of its own for each area, so that the points do not hang on the others.
        let mut rng = Rng::new(seed ^ (i as u64).wrapping_mul(0x9E37_79B9));
        let want = counts[i];
        let mut out = Vec::with_capacity(want);
        let mut tries = 0usize;
        while out.len() < want && tries < want.saturating_mul(1000).max(1000) {
            tries += 1;
            let pt = Point::new(rng.range(r.min().x, r.max().x), rng.range(r.min().y, r.max().y));
            if mp.contains(&pt) {
                out.push(pt);
            }
        }
        Ok(out)
    })?;
    let mut fields = areas.fields.clone();
    let number = p.get("number").filter(|n| !n.trim().is_empty());
    let number_at = number.map(|name| match fields.iter().position(|f| f.name.eq_ignore_ascii_case(&name)) {
        Some(i) => {
            fields[i].ty = FieldType::Int;
            i
        }
        None => {
            fields.push(Field::new(name, FieldType::Int));
            fields.len() - 1
        }
    });
    let mut out = Table { crs: areas.crs, ..Table::default() };
    let mut short = 0usize;
    for ((f, pts), want) in areas.features.iter().zip(placed).zip(&counts) {
        short += want - pts.len();
        for (n, pt) in pts.into_iter().enumerate() {
            let mut attrs = f.attrs.clone();
            if let Some(at) = number_at {
                attrs.resize(fields.len(), Value::Null);
                attrs[at] = Value::Int(n as i64 + 1);
            }
            out.features.push(Feature { attrs, geom: Some(Geometry::Point(pt)), z: None });
        }
    }
    out.fields = fields;
    if short > 0 {
        ctx.notes.warn(format!("{} points could not be placed: their areas are too thin or have no area.", fmt_count(short as u64)));
    }
    ctx.notes.info(format!("{} points", fmt_count(out.len() as u64)));
    Ok(vec![("Points".into(), out)])
}

pub(super) const TYPES: &[NodeType] = &[
    NodeType {
        name: "LocationFilter",
        title: "Filter by location",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Lets through the features that lie in a way to those in Filter, such as the schools within a county, the roads that cross a river, or with Turn around the buildings that touch no protected area. Nothing is added to them: those that stand in the relation go to Passed and the others to Failed, each once. Those in Filter can count one by one, or all together as one shape.",
        inputs: &["Features", "Filter"],
        outputs: &["Passed", "Failed"],
        ports: None,
        params: LOCATION_PARAMS,
        run: run_location_filter,
        summary: |p| {
            let r = p.get("relation").unwrap_or_else(|| "intersects".into());
            let label = LOCATION_RELATIONS.iter().find(|(k, _)| *k == r).map_or(r.clone(), |(_, l)| l.to_lowercase());
            if p.flag("invert") {
                format!("not: {}", label)
            } else {
                label
            }
        },
    },
    NodeType {
        name: "AreaSplitter",
        title: "Split areas with lines",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Cuts areas where lines run across them, such as properties by a new road or a county by its rivers. Each part keeps the attributes of its area. A line that does not run all the way across leaves the area whole. Outlines of areas on Lines cut too.",
        inputs: &["Areas", "Lines"],
        outputs: &["Areas", "Other"],
        ports: None,
        params: AREA_SPLIT_PARAMS,
        run: run_area_splitter,
        summary: |_| String::new(),
    },
    NodeType {
        name: "LineIntersector",
        title: "Line crossings",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Makes a point where lines cross or meet, such as where roads cross rivers, with the attributes of both lines. With nothing on Other, the lines on Lines are crossed with each other, each pair once. Lines that run along each other get a point where the shared part starts and one where it ends.",
        inputs: &["Lines", "Other"],
        outputs: &["Points"],
        ports: None,
        params: CROSSING_PARAMS,
        run: run_line_crossings,
        summary: |_| String::new(),
    },
    NodeType {
        name: "Densifier",
        title: "Add vertices",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Adds vertices along lines and outlines of areas, so that no segment is longer than a distance, such as before reprojecting a long straight border so that it bends as it should, or before draping a line on a terrain. Points are left as they are.",
        inputs: &["Input"],
        outputs: &["Output"],
        ports: None,
        params: DENSIFY_PARAMS,
        run: run_densifier,
        summary: |p| format!("every {}", p.get("distance").unwrap_or_else(|| "10".into())),
    },
    NodeType {
        name: "RandomSampler",
        title: "Random sample",
        hidden: false,
        group: Group::Transformer,
        category: "Attributes",
        desc: "Takes features at random, a number of them or a share, or every nth, such as a hundred addresses to check by hand, or a tenth of the points to try a model on first. The order they came in is kept. The rest go to Rest.",
        inputs: &["Input"],
        outputs: &["Sample", "Rest"],
        ports: None,
        params: SAMPLE_PARAMS,
        run: run_random_sample,
        summary: |p| {
            let v = p.get("value").unwrap_or_else(|| "100".into());
            match p.get("how").as_deref() {
                Some("percent") => format!("{} %", v),
                Some("every") => format!("every {}", v),
                _ => v,
            }
        },
    },
    NodeType {
        name: "RandomPointsInArea",
        title: "Random points in areas",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Places points at random within each area, a number in each or as many as an attribute says, such as one dot for each ten people living in each area for a dot map, or places to survey. Each point gets the attributes of its area.",
        inputs: &["Areas"],
        outputs: &["Points"],
        ports: None,
        params: RANDOM_POINT_PARAMS,
        run: run_random_points,
        summary: |p| match p.get("count_from") {
            Some(a) => format!("by {}", a),
            None => format!("{} in each", p.get("count").unwrap_or_else(|| "10".into())),
        },
    },
];

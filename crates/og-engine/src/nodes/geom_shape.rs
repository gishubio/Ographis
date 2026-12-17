//! Tools that change the shape of geometry: Buffer, Center point, Generalize, Extend lines
//! and Snap.

use super::*;
use crate::model::{err, fmt_count, fmt_real, Result};
use geo::{Coord, Geometry};
use rstar::primitives::{GeomWithData, Line as RLine};
use rstar::RTree;

// ---------- Buffer (Bufferer) ----------

const BUFFER_SIDES: &[(&str, &str)] = &[("both", "Both"), ("left", "Left of the line"), ("right", "Right of the line")];
const BUFFER_ENDS: &[(&str, &str)] = &[("round", "Round"), ("flat", "Flat"), ("square", "Square")];
const BUFFER_CORNERS: &[(&str, &str)] = &[("round", "Round"), ("mitre", "Sharp"), ("bevel", "Cut off")];

const BUFFER_IN: &[(&str, &str)] = &[("2d", "On the map, in 2D"), ("3d", "In 3D: spheres, tubes and thicker models")];

pub(super) const BUFFERER_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "dimension",
        label: "Buffer",
        kind: ParamKind::Choice(BUFFER_IN),
        default: "2d",
        hint: "In 3D, by the heights of the geometry: points become spheres, lines tubes, and areas and 3D models grow by the distance on every side, as one closed body, such as the space a pipe needs or 5 cm around a wall. The area on the map is the 2D buffer",
    },
    ParamSpec {
        key: "distance",
        label: "Distance",
        kind: ParamKind::Expression("Input"),
        default: "100",
        hint: "In metres. A number, or an expression such as width / 2. Negative shrinks areas",
    },
    ParamSpec {
        key: "side",
        label: "Side",
        kind: ParamKind::Choice(BUFFER_SIDES),
        default: "both",
        hint: "Of lines: one side only, left or right as the line is drawn, such as the land along one bank of a river. Areas and points get buffers all round",
    },
    ParamSpec {
        key: "ends",
        label: "Ends of lines",
        kind: ParamKind::Choice(BUFFER_ENDS),
        default: "round",
        hint: "Flat ends stop where the line stops; square ones reach the distance past it. Points become squares with square ends",
    },
    ParamSpec {
        key: "corners",
        label: "Corners",
        kind: ParamKind::Choice(BUFFER_CORNERS),
        default: "round",
        hint:
            "Where the buffer turns round a corner: a curve, a sharp corner as the shape has, cut off where it is sharper than about 23°, or cut off straight",
    },
    ParamSpec {
        key: "segments",
        label: "Segments in a quarter circle",
        kind: ParamKind::Text,
        default: "",
        hint: "Of round ends and corners: more is smoother, fewer is lighter. Empty: about 8",
    },
];

// ---------- Remove holes (HoleRemover) ----------

pub(super) const HOLE_PARAMS: &[ParamSpec] = &[ParamSpec {
    key: "smallest",
    label: "Holes smaller than",
    kind: ParamKind::Text,
    default: "",
    hint: "In square metres: holes smaller than this are filled, larger ones kept. Empty fills every hole",
}];

pub(super) fn run_holes(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let smallest = number_param(p, "smallest", "Holes smaller than")?;
    let geographic = ctx.geographic(table.crs).unwrap_or(false);
    let mut out = table.clone();
    let mut removed = 0usize;
    for f in out.features.iter_mut() {
        if let Some(g) = &f.geom {
            let (g, n) = geom::remove_holes(g, smallest, geographic);
            if n > 0 {
                removed += n;
                f.geom = Some(g);
                f.z = None;
            }
        }
    }
    ctx.notes.info(format!("{} holes filled", fmt_count(removed as u64)));
    Ok(vec![("Output".into(), out)])
}

/// Fails with a clear message if the stream is in degrees, where a distance in metres means nothing.
pub(super) fn need_metres(ctx: &NodeCtx, table: &Table, what: &str) -> Result<()> {
    match ctx.geographic(table.crs) {
        Some(true) => err(format!("{} works in metres, but the stream is in {}, which is in degrees. Put Reproject before it.", what, crs_label(table.crs))),
        _ => Ok(()),
    }
}

// ---------- Round shapes (Rounder) ----------

pub(super) const ROUNDER_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "radius",
        label: "Radius in metres",
        kind: ParamKind::Text,
        default: "50",
        hint: "Corners become curves of this radius, and inlets, gaps and spits narrower than twice it go",
    },
    ParamSpec { key: "smallest", label: "Smallest part in m²", kind: ParamKind::Text, default: "", hint: "Parts and holes smaller go. Empty: keep all" },
];

pub(super) fn run_rounder(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    if table.has_geometry() {
        need_metres(ctx, table, "Round shapes")?;
    }
    let radius = number_param(p, "radius", "The radius")?.unwrap_or(50.0);
    if radius < 0.0 {
        return err("The radius must be 0 or more.");
    }
    let smallest = number_param(p, "smallest", "The smallest part")?.unwrap_or(0.0);
    let mut out = table.like();
    let (mut vanished, mut not_areas) = (0usize, 0usize);
    // The areas rounded on every core; the rest passed on as they are.
    let rounded = ctx.gate.each(table.len(), |i| {
        Ok(match &table.features[i].geom {
            Some(g) if geom::family(g) == Family::Area => Some(geom::soften(g, radius, smallest)),
            _ => None,
        })
    })?;
    for (f, r) in table.features.iter().zip(rounded) {
        match r {
            None => {
                if f.geom.is_some() {
                    not_areas += 1;
                }
                out.features.push(f.clone());
            }
            Some(Some(r)) => out.features.push(Feature { z: None, attrs: f.attrs.clone(), geom: Some(r) }),
            Some(None) => vanished += 1,
        }
    }
    if not_areas > 0 {
        ctx.notes.info(format!("{} features are not areas and were passed on as they are", fmt_count(not_areas as u64)));
    }
    if vanished > 0 {
        ctx.notes
            .warn(format!("{} areas were narrower than twice the radius, or smaller than the smallest part, and disappeared.", fmt_count(vanished as u64)));
    }
    Ok(vec![("Rounded".into(), out)])
}

pub(super) fn run_bufferer(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    if p.get("dimension").as_deref() == Some("3d") {
        return run_buffer_3d(p, inp, ctx);
    }
    let table = input(inp, "Input");
    let e = expr::compile(&p.need("distance", "Give the buffer distance.")?, &table.field_names())?;
    if table.has_geometry() {
        need_metres(ctx, table, "Buffer")?;
    }
    let geographic = ctx.geographic(table.crs);
    let side = match p.get("side").as_deref() {
        Some("left") => geom::Side::Left,
        Some("right") => geom::Side::Right,
        _ => geom::Side::Both,
    };
    let look = geom::BufferLook {
        ends: match p.get("ends").as_deref() {
            Some("flat") => geom::Ends::Flat,
            Some("square") => geom::Ends::Square,
            _ => geom::Ends::Round,
        },
        corners: match p.get("corners").as_deref() {
            Some("mitre") => geom::Corners::Mitre,
            Some("bevel") => geom::Corners::Bevel,
            _ => geom::Corners::Round,
        },
        segments: match p.get("segments") {
            None => None,
            Some(t) => Some(
                t.trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=1000).contains(n))
                    .ok_or_else(|| GbError(format!("Segments in a quarter circle is a whole number from 1 to 1000, not \"{}\".", t)))?,
            ),
        },
    };
    let mut out = table.like();
    let (mut no_distance, mut vanished) = (0usize, 0usize);
    // Each feature on a core of its own: what it became, or why it is passed on as it was.
    enum Done {
        Kept,
        NoDistance,
        Buffered(Geometry<f64>),
        Vanished,
    }
    let done = ctx.gate.each(table.len(), |i| {
        let f = &table.features[i];
        let Some(g) = &f.geom else { return Ok(Done::Kept) };
        let d = match e.eval(&Row { feature: f, index: i, geographic }).map_err(|e| at_row(e, i))?.as_f64() {
            Some(d) => d,
            None => return Ok(Done::NoDistance),
        };
        Ok(match geom::buffer_look(g, d, look, side) {
            Some(b) => Done::Buffered(b),
            None => Done::Vanished,
        })
    })?;
    for (f, d) in table.features.iter().zip(done) {
        match d {
            Done::Kept => out.features.push(f.clone()),
            Done::NoDistance => {
                no_distance += 1;
                out.features.push(f.clone());
            }
            Done::Buffered(b) => out.features.push(Feature { z: None, attrs: f.attrs.clone(), geom: Some(b) }),
            Done::Vanished => vanished += 1,
        }
    }
    if no_distance > 0 {
        ctx.notes.warn(format!("{} features have no distance and were passed on unchanged.", fmt_count(no_distance as u64)));
    }
    if vanished > 0 {
        ctx.notes.warn(format!("{} features disappeared because the distance left nothing of them.", fmt_count(vanished as u64)));
    }
    Ok(vec![("Buffered".into(), out)])
}

/// At most this many corners of cells for the buffer of one area or 3D model; more are
/// drawn on coarser cells, as the log says.
const MOST_CELLS_3D: usize = 8_000_000;

/// Buffer in 3D: each feature as a closed body of triangles within the distance of it, with
/// its 2D buffer as the area on the map.
fn run_buffer_3d(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    use crate::buffer3d::{offset, sphere, tube, Body};
    use crate::mesh::{Material, Mesh, Tri, NONE};
    let table = input(inp, "Input");
    let e = expr::compile(&p.need("distance", "Give the buffer distance.")?, &table.field_names())?;
    if table.has_geometry() {
        need_metres(ctx, table, "Buffer")?;
    }
    let geographic = ctx.geographic(table.crs);
    let segments = match p.get("segments") {
        None => 8,
        Some(t) => t
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=1000).contains(n))
            .ok_or_else(|| GbError(format!("Segments in a quarter circle is a whole number from 1 to 1000, not \"{}\".", t)))?,
    };
    let round = !matches!(p.get("ends").as_deref(), Some("flat") | Some("square"));
    let square = p.get("ends").as_deref() == Some("square");
    // The triangles of the 3D model of each feature, when the stream has one.
    let mut model: Vec<Vec<[[f64; 3]; 3]>> = vec![Vec::new(); table.len()];
    if let Some(m) = table.mesh.as_deref() {
        for t in &m.tris {
            if let Some(list) = model.get_mut(t.object as usize) {
                list.push(t.v.map(|v| m.positions[v as usize]));
            }
        }
    }
    let flat_look = geom::BufferLook { ends: geom::Ends::Round, corners: geom::Corners::Round, segments: Some(segments) };
    enum Done {
        Kept,
        NoDistance,
        Vanished,
        Body(Geometry<f64>, Body, bool),
    }
    let done = ctx.gate.each(table.len(), |i| {
        let f = &table.features[i];
        let Some(g) = &f.geom else { return Ok(Done::Kept) };
        let d = match e.eval(&Row { feature: f, index: i, geographic }).map_err(|e| at_row(e, i))?.as_f64() {
            Some(d) => d,
            None => return Ok(Done::NoDistance),
        };
        if d <= 0.0 {
            return Ok(Done::Vanished);
        }
        let Some(area) = geom::buffer_look(g, d, flat_look, geom::Side::Both) else { return Ok(Done::Vanished) };
        let z = f.heights();
        let coords = geom::coords(g);
        let at = |k: usize| [coords[k].x, coords[k].y, z.map_or(0.0, |z| z[k])];
        let mut body = Body::default();
        let mut coarser = false;
        let join = |body: &mut Body, part: Body| {
            let base = body.positions.len() as u32;
            // Corners without normals get none, for all of the body, so that the two stay in step.
            let keep = body.normals.len() == body.positions.len() && part.normals.len() == part.positions.len();
            body.positions.extend(part.positions);
            if keep {
                body.normals.extend(part.normals);
            } else {
                body.normals.clear();
            }
            body.tris.extend(part.tris.into_iter().map(|t| t.map(|v| v + base)));
        };
        if !model[i].is_empty() {
            let o = offset(&model[i], d, 2.0 * d / segments as f64, MOST_CELLS_3D);
            coarser = o.coarser;
            join(&mut body, o.body);
        } else {
            match geom::family(g) {
                geom::Family::Point => {
                    for k in 0..coords.len() {
                        join(&mut body, sphere(at(k), d, segments));
                    }
                }
                geom::Family::Line => {
                    // Each line of the feature, by where its coordinates begin.
                    let mut start = 0;
                    let lines: Vec<usize> = match g {
                        Geometry::MultiLineString(m) => m.0.iter().map(|l| l.0.len()).collect(),
                        _ => vec![coords.len()],
                    };
                    for n in lines {
                        let mut pts: Vec<[f64; 3]> = (start..start + n).map(at).collect();
                        if square && pts.len() >= 2 {
                            // Square ends reach the distance past the line.
                            let stretch = |a: [f64; 3], b: [f64; 3]| {
                                let v = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
                                let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
                                [a[0] + v[0] / l * d, a[1] + v[1] / l * d, a[2] + v[2] / l * d]
                            };
                            let last = pts.len() - 1;
                            pts[0] = stretch(pts[0], pts[1]);
                            pts[last] = stretch(pts[last], pts[last - 1]);
                        }
                        join(&mut body, tube(&pts, d, segments, round));
                        start += n;
                    }
                }
                _ => {
                    // An area: its triangles at the heights of its corners.
                    let heights: HashMap<(u64, u64), f64> = coords.iter().enumerate().map(|(k, c)| (geom::coord_key(c), at(k)[2])).collect();
                    let mut tris: Vec<[[f64; 3]; 3]> = Vec::new();
                    for poly in geom::polygons_of(g) {
                        use geo::TriangulateEarcut;
                        for t in poly.earcut_triangles() {
                            let h = |c: geo::Coord<f64>| [c.x, c.y, heights.get(&geom::coord_key(&c)).copied().unwrap_or(0.0)];
                            tris.push([h(t.v1()), h(t.v2()), h(t.v3())]);
                        }
                    }
                    let o = offset(&tris, d, 2.0 * d / segments as f64, MOST_CELLS_3D);
                    coarser = o.coarser;
                    join(&mut body, o.body);
                }
            }
        }
        Ok(Done::Body(area, body, coarser))
    })?;
    let mut out = table.like();
    let mut mesh =
        Mesh { materials: vec![Material { name: "buffer".into(), diffuse: [0.55, 0.72, 0.92], opacity: 0.6, ..Default::default() }], ..Default::default() };
    let (mut no_distance, mut vanished, mut coarse) = (0usize, 0usize, 0usize);
    for (f, d) in table.features.iter().zip(done) {
        let object = out.features.len() as u32;
        match d {
            Done::Kept => out.features.push(Feature { z: None, attrs: f.attrs.clone(), geom: None }),
            Done::NoDistance => {
                no_distance += 1;
                out.features.push(Feature { z: None, attrs: f.attrs.clone(), geom: None });
            }
            Done::Vanished => {
                vanished += 1;
                continue;
            }
            Done::Body(area, body, coarser) => {
                coarse += coarser as usize;
                let base = mesh.positions.len() as u32;
                let nbase = mesh.normals.len() as u32;
                let with_normals = body.normals.len() == body.positions.len();
                mesh.positions.extend(body.positions);
                if with_normals {
                    mesh.normals.extend(body.normals);
                }
                for t in body.tris {
                    let n = if with_normals { t.map(|v| v + nbase) } else { [NONE; 3] };
                    mesh.tris.push(Tri { v: t.map(|v| v + base), n, t: [NONE; 3], material: 0, object });
                }
                out.features.push(Feature { z: None, attrs: f.attrs.clone(), geom: Some(area) });
            }
        }
        mesh.objects.push(format!("buffer {}", object + 1));
    }
    if no_distance > 0 {
        ctx.notes.warn(format!("{} features have no distance and have no buffer.", fmt_count(no_distance as u64)));
    }
    if vanished > 0 {
        ctx.notes.warn(format!("{} features have a distance of 0 or less, which in 3D gives nothing, and were left out.", fmt_count(vanished as u64)));
    }
    if coarse > 0 {
        ctx.notes.warn(format!(
            "{} areas or models are large for the distance, so their buffers were drawn on coarser cells and are less round. Fewer segments in a quarter circle, or a larger distance, is quicker.",
            fmt_count(coarse as u64)
        ));
    }
    ctx.notes.info(format!("{} triangles in 3D", fmt_count(mesh.tris.len() as u64)));
    out.mesh = Some(Arc::new(mesh));
    Ok(vec![("Buffered".into(), out)])
}

// ---------- Replace with center point (CenterPointReplacer) ----------

pub(super) const CENTER_MODES: &[(&str, &str)] = &[("centroid", "Centre of mass"), ("inside", "A point inside"), ("bbox", "Centre of bounding box")];
pub(super) const CENTER_PARAMS: &[ParamSpec] = &[ParamSpec {
    key: "mode",
    label: "Point",
    kind: ParamKind::Choice(CENTER_MODES),
    default: "centroid",
    hint: "The centre of mass can fall outside a curved shape. A point inside never does",
}];

pub(super) fn run_center(p: &P, inp: &Inputs, _ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let mode = match p.get("mode").as_deref() {
        Some("inside") => Center::Inside,
        Some("bbox") => Center::BoundingBox,
        Some("centroid") | None => Center::Centroid,
        Some(other) => return err(format!("Unknown point type: {}.", other)),
    };
    let mut out = table.like();
    out.features =
        table.features.iter().map(|f| Feature { z: None, attrs: f.attrs.clone(), geom: f.geom.as_ref().and_then(|g| geom::center(g, mode)) }).collect();
    Ok(vec![("Point".into(), out)])
}

// ---------- Generalize (Generalizer) ----------

const GENERALIZE_METHODS: &[(&str, &str)] =
    &[("dp", "Douglas–Peucker: keeps the vertices that carry the shape"), ("vw", "Visvalingam–Whyatt: removes the smallest bends first")];

pub(super) const GENERALIZER_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "tolerance",
        label: "Tolerance",
        kind: ParamKind::Text,
        default: "10",
        hint: "In the units of the coordinate system, normally metres. Douglas–Peucker removes vertices closer than this to the simplified line; Visvalingam–Whyatt those whose triangle with their neighbours is smaller than this squared",
    },
    ParamSpec {
        key: "method",
        label: "Method",
        kind: ParamKind::Choice(GENERALIZE_METHODS),
        default: "dp",
        hint: "Visvalingam–Whyatt gives calmer lines at small scales, such as coasts and municipal borders, where Douglas–Peucker keeps sharp spikes",
    },
    ParamSpec {
        key: "topology",
        label: "Keep neighbours together",
        kind: ParamKind::Choice(YES_NO),
        default: "false",
        hint: "A boundary that two areas share is simplified once, so that no gaps or overlaps arise, and no boundary crosses another",
    },
    ParamSpec {
        key: "min_area",
        label: "Smallest area to keep",
        kind: ParamKind::Text,
        default: "",
        hint: "In square metres: small islands, and holes such as lakes, smaller than this are left out, as a map at a small scale does, such as 100000 for 0.1 km². Each area keeps its largest part, and a part that touches another area stays. Empty keeps them all",
    },
    ParamSpec {
        key: "shape",
        label: "Corners",
        kind: ParamKind::Choice(GENERALIZE_SHAPES),
        default: "straight",
        hint: "Rounded cuts each corner of the simplified shape off in small steps, twice or four times, so that it is soft rather than angular, as for a map at a small scale or a diorama. The ends of lines stay where they are",
    },
];

/// Leaves out the parts of areas, and the holes, smaller than `least` that touch no other
/// feature, such as small islands and lakes: each feature keeps its largest part, and a
/// part or hole that meets another feature stays, so that no gap opens between them. The
/// number of parts and holes left out.
fn drop_small_parts(geoms: &mut [Option<Geometry<f64>>], least: f64) -> (usize, usize) {
    use geo::{Area, BoundingRect, Intersects, LineString, Polygon};
    use rstar::{primitives::Rectangle, AABB};
    let rect = |r: geo::Rect<f64>| Rectangle::from_corners([r.min().x, r.min().y], [r.max().x, r.max().y]);
    // Every part of every feature, by its box.
    let parts: Vec<(usize, Polygon<f64>)> =
        geoms.iter().enumerate().flat_map(|(i, g)| g.as_ref().map_or_else(Vec::new, geom::polygons_of).into_iter().map(move |p| (i, p))).collect();
    let tree: RTree<GeomWithData<Rectangle<[f64; 2]>, usize>> =
        RTree::bulk_load(parts.iter().enumerate().filter_map(|(k, (_, p))| p.bounding_rect().map(|r| GeomWithData::new(rect(r), k))).collect());
    let touches_other = |me: usize, shape: &Polygon<f64>| -> bool {
        let Some(r) = shape.bounding_rect() else { return false };
        let env = AABB::from_corners([r.min().x, r.min().y], [r.max().x, r.max().y]);
        tree.locate_in_envelope_intersecting(env).any(|h| parts[h.data].0 != me && parts[h.data].1.intersects(shape))
    };
    let (mut gone_parts, mut gone_holes) = (0, 0);
    for (i, slot) in geoms.iter_mut().enumerate() {
        let Some(g) = slot.as_ref() else { continue };
        if !matches!(g, Geometry::Polygon(_) | Geometry::MultiPolygon(_)) {
            continue;
        }
        let mut polys = geom::polygons_of(g);
        let largest = (0..polys.len()).max_by(|a, b| polys[*a].unsigned_area().total_cmp(&polys[*b].unsigned_area()));
        let mut kept = Vec::with_capacity(polys.len());
        for (k, p) in polys.drain(..).enumerate() {
            if Some(k) != largest && p.unsigned_area() < least && !touches_other(i, &p) {
                gone_parts += 1;
                continue;
            }
            let (outer, holes) = p.into_inner();
            let holes: Vec<LineString<f64>> = holes
                .into_iter()
                .filter(|h| {
                    let hole = Polygon::new(h.clone(), vec![]);
                    let keep = hole.unsigned_area() >= least || touches_other(i, &hole);
                    gone_holes += usize::from(!keep);
                    keep
                })
                .collect();
            kept.push(Polygon::new(outer, holes));
        }
        *slot = Some(if kept.len() == 1 { Geometry::Polygon(kept.remove(0)) } else { Geometry::MultiPolygon(geo::MultiPolygon::new(kept)) });
    }
    (gone_parts, gone_holes)
}

const GENERALIZE_SHAPES: &[(&str, &str)] = &[("straight", "Straight"), ("round", "Rounded"), ("rounder", "Very rounded")];

pub(super) fn run_generalizer(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let text = p.need("tolerance", "Give a tolerance.")?;
    let tolerance = parse_number(&text)
        .filter(|t| *t >= 0.0)
        .ok_or_else(|| GbError(format!("The tolerance must be a number that is zero or larger, not \"{}\".", text)))?;
    if ctx.geographic(table.crs) == Some(true) && table.has_geometry() {
        ctx.notes.warn(format!("The stream is in degrees, so the tolerance {} is taken as degrees. Reproject first to give it in metres.", text));
    }
    let (mut before, mut after) = (0usize, 0usize);
    let mut out = table.like();
    let rounds = match p.get("shape").as_deref() {
        Some("round") => 2,
        Some("rounder") => 4,
        _ => 0,
    };
    let vw = p.get("method").as_deref() == Some("vw");
    let mut inputs: Vec<Option<geo::Geometry<f64>>> = table.features.iter().map(|f| f.geom.clone()).collect();
    if let Some(least) = number_param(p, "min_area", "The smallest area to keep")?.filter(|a| *a > 0.0) {
        let (parts, holes) = drop_small_parts(&mut inputs, least);
        if parts + holes > 0 {
            ctx.notes.info(format!("{} parts and {} holes smaller than {} m² left out", fmt_count(parts as u64), fmt_count(holes as u64), fmt_real(least)));
        }
    }
    let geoms: Vec<Option<geo::Geometry<f64>>> = if p.flag("topology") {
        geom::generalize_shared_round_by(&inputs, tolerance, rounds, vw)
    } else {
        ctx.gate.each(table.len(), |i| Ok(inputs[i].as_ref().map(|g| geom::generalize_round_by(g, tolerance, rounds, vw))))?
    };
    for (f, g) in table.features.iter().zip(geoms) {
        before += f.geom.as_ref().map_or(0, geom::vertex_count);
        after += g.as_ref().map_or(0, geom::vertex_count);
        out.features.push(Feature { z: None, attrs: f.attrs.clone(), geom: g });
    }
    if before > 0 {
        ctx.notes.info(format!("{} vertices became {}", before, after));
    }
    Ok(vec![("Generalized".into(), out)])
}

// ---------- Extend lines ----------

pub(super) const EXTENDER_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "distance",
        label: "Distance",
        kind: ParamKind::Text,
        default: "1",
        hint: "In the units of the coordinate system, such as metres in SWEREF 99 TM",
    },
    ParamSpec {
        key: "ends",
        label: "At",
        kind: ParamKind::Choice(&[("both", "Both ends"), ("start", "The start"), ("end", "The end")]),
        default: "both",
        hint: "Each end goes on in the direction of its last piece",
    },
];

/// Lengthens a line at its start, its end or both, straight on from the piece nearest the end.
pub(super) fn extend_line(line: &mut geo::LineString<f64>, d: f64, start: bool, end: bool) {
    let pts = &mut line.0;
    if pts.len() < 2 {
        return;
    }
    let out_from = |a: geo::Coord<f64>, b: geo::Coord<f64>| -> Option<geo::Coord<f64>> {
        let (dx, dy) = (a.x - b.x, a.y - b.y);
        let len = dx.hypot(dy);
        (len > 0.0).then(|| geo::coord! { x: a.x + dx / len * d, y: a.y + dy / len * d })
    };
    if start {
        // The first point that is not where the start is gives the direction.
        if let Some(b) = pts.iter().skip(1).find(|c| **c != pts[0]).copied() {
            if let Some(c) = out_from(pts[0], b) {
                pts[0] = c;
            }
        }
    }
    if end {
        let last = pts.len() - 1;
        if let Some(b) = pts.iter().rev().skip(1).find(|c| **c != pts[last]).copied() {
            if let Some(c) = out_from(pts[last], b) {
                pts[last] = c;
            }
        }
    }
}

pub(super) fn run_extender(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    use geo::Geometry as G;
    let table = input(inp, "Input");
    let Some(d) = number_param(p, "distance", "The distance")? else {
        return err("Write how far to extend the lines, for example 1.");
    };
    let ends = p.get("ends").unwrap_or_else(|| "both".into());
    let (start, end) = (ends != "end", ends != "start");
    let mut out = table.clone();
    let mut others = 0usize;
    for f in &mut out.features {
        match f.geom.as_mut() {
            Some(G::LineString(l)) => extend_line(l, d, start, end),
            Some(G::MultiLineString(m)) => m.0.iter_mut().for_each(|l| extend_line(l, d, start, end)),
            Some(G::Line(l)) => {
                let mut ls = geo::LineString::from(vec![l.start, l.end]);
                extend_line(&mut ls, d, start, end);
                f.geom = Some(G::LineString(ls));
            }
            Some(_) => others += 1,
            None => {}
        }
    }
    if others > 0 {
        ctx.notes.warn(format!("{} are not lines and were let through as they were", fmt_count(others as u64)));
    }
    if table.crs.is_some_and(|c| c == 4326 || c == 4258) {
        ctx.notes.warn("The stream is in degrees, so the distance is in degrees too. Reproject first to extend by metres.".to_string());
    }
    Ok(vec![("Output".into(), out)])
}

// ---------- Snap ----------

pub(super) const SNAP_TO: &[(&str, &str)] = &[("vertices", "The nearest point of a line or area"), ("edges", "The nearest place on a line or edge")];

pub(super) const SNAP_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "tolerance",
        label: "Largest distance",
        kind: ParamKind::Text,
        default: "1",
        hint: "Points closer than this are moved. In the units of the coordinate system, such as metres",
    },
    ParamSpec {
        key: "to",
        label: "Snap to",
        kind: ParamKind::Choice(SNAP_TO),
        default: "vertices",
        hint: "With Fixed connected. Without it, the features snap to each other's points, and the first ones stay where they are",
    },
];

pub(super) type Seg = GeomWithData<RLine<[f64; 2]>, ()>;

/// Moves every coordinate of a geometry with a function, and takes away a point that lands
/// on the one before it.
pub(super) fn map_coords(g: &mut Geometry<f64>, f: &mut dyn FnMut(Coord<f64>) -> Coord<f64>) {
    fn ring(l: &mut geo::LineString<f64>, f: &mut dyn FnMut(Coord<f64>) -> Coord<f64>) {
        for c in l.0.iter_mut() {
            *c = f(*c);
        }
        l.0.dedup();
    }
    fn poly(p: &mut geo::Polygon<f64>, f: &mut dyn FnMut(Coord<f64>) -> Coord<f64>) {
        p.exterior_mut(|e| ring(e, f));
        p.interiors_mut(|is| {
            for i in is.iter_mut() {
                ring(i, f);
            }
        });
    }
    match g {
        Geometry::Point(p) => p.0 = f(p.0),
        Geometry::MultiPoint(m) => m.0.iter_mut().for_each(|p| p.0 = f(p.0)),
        Geometry::LineString(l) => ring(l, f),
        Geometry::MultiLineString(m) => m.0.iter_mut().for_each(|l| ring(l, f)),
        Geometry::Polygon(p) => poly(p, f),
        Geometry::MultiPolygon(m) => m.0.iter_mut().for_each(|p| poly(p, f)),
        Geometry::GeometryCollection(c) => c.0.iter_mut().for_each(|g| map_coords(g, f)),
        Geometry::Line(l) => {
            l.start = f(l.start);
            l.end = f(l.end);
        }
        Geometry::Rect(_) | Geometry::Triangle(_) => {}
    }
}

/// The straight pieces of the lines and edges of a geometry.
pub(super) fn segments(g: &Geometry<f64>, out: &mut Vec<Seg>) {
    let mut add = |l: &geo::LineString<f64>| {
        for w in l.0.windows(2) {
            if w[0] != w[1] {
                out.push(GeomWithData::new(RLine::new([w[0].x, w[0].y], [w[1].x, w[1].y]), ()));
            }
        }
    };
    match g {
        Geometry::LineString(l) => add(l),
        Geometry::MultiLineString(m) => m.0.iter().for_each(&mut add),
        Geometry::Polygon(p) => {
            add(p.exterior());
            p.interiors().iter().for_each(&mut add);
        }
        Geometry::MultiPolygon(m) => {
            for p in &m.0 {
                add(p.exterior());
                p.interiors().iter().for_each(&mut add);
            }
        }
        Geometry::GeometryCollection(c) => {
            for g in &c.0 {
                segments(g, out);
            }
        }
        _ => {}
    }
}

pub(super) fn run_snap(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    use rstar::PointDistance;
    let table = input(inp, "Input");
    let fixed = input(inp, "Fixed");
    let tol = number_param(p, "tolerance", "The largest distance")?.unwrap_or(1.0);
    if tol <= 0.0 {
        return err("The largest distance must be more than 0.");
    }
    let moved_fixed = super::geom_overlay::same_crs(fixed, "Fixed", table.crs, ctx)?;
    let fixed = moved_fixed.as_ref().unwrap_or(fixed);
    let edges = p.get("to").as_deref() == Some("edges");
    let tol2 = tol * tol;
    let mut out = table.clone();
    let mut moved = 0usize;
    if fixed.has_geometry() {
        let points: Vec<[f64; 2]> = fixed
            .features
            .iter()
            .filter_map(|f| f.geom.as_ref())
            .flat_map(|g| geo::CoordsIter::coords_iter(g).map(|c| [c.x, c.y]).collect::<Vec<_>>())
            .collect();
        let tree = RTree::bulk_load(points);
        let mut segs: Vec<Seg> = Vec::new();
        if edges {
            for g in fixed.features.iter().filter_map(|f| f.geom.as_ref()) {
                segments(g, &mut segs);
            }
        }
        let seg_tree = RTree::bulk_load(segs);
        // Each feature snapped on a core of its own, as nothing it does changes another.
        let snapped = ctx.gate.each(out.len(), |i| {
            let Some(mut g) = out.features[i].geom.clone() else { return Ok((None, 0usize)) };
            let mut n = 0usize;
            map_coords(&mut g, &mut |c| {
                let q = [c.x, c.y];
                if let Some(t) = tree.nearest_neighbor(q).filter(|t| t.distance_2(&q) <= tol2) {
                    if t[0] != c.x || t[1] != c.y {
                        n += 1;
                    }
                    return Coord { x: t[0], y: t[1] };
                }
                if let Some(s) = seg_tree.nearest_neighbor(q).filter(|s| s.distance_2(&q) <= tol2) {
                    let at = s.geom().nearest_point(&q);
                    n += 1;
                    return Coord { x: at[0], y: at[1] };
                }
                c
            });
            Ok((Some(g), n))
        })?;
        for (f, (g, n)) in out.features.iter_mut().zip(snapped) {
            if g.is_some() {
                f.geom = g;
            }
            moved += n;
        }
    } else {
        // To each other: a point moves to one that came before it, if one is near enough.
        let mut tree: RTree<[f64; 2]> = RTree::new();
        for f in out.features.iter_mut() {
            let Some(g) = f.geom.as_mut() else { continue };
            let mut added: Vec<[f64; 2]> = Vec::new();
            map_coords(g, &mut |c| {
                let q = [c.x, c.y];
                if let Some(t) = tree.nearest_neighbor(q).filter(|t| t.distance_2(&q) <= tol2) {
                    if t[0] != c.x || t[1] != c.y {
                        moved += 1;
                    }
                    return Coord { x: t[0], y: t[1] };
                }
                added.push(q);
                c
            });
            for a in added {
                tree.insert(a);
            }
        }
    }
    ctx.notes.info(format!("{} points moved", fmt_count(moved as u64)));
    Ok(vec![("Snapped".into(), out)])
}

/// The tools of this module, for the registry in mod.rs.
pub(super) const TYPES: &[NodeType] = &[
    NodeType {
        name: "LineExtender",
        title: "Extend lines",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Makes lines longer at one or both ends, straight on in the direction of the end, by a distance in the units of the coordinate system.",
        inputs: &["Input"],
        outputs: &["Output"],
        ports: None,
        params: EXTENDER_PARAMS,
        run: run_extender,
        summary: |p| {
            let at = match p.get("ends").as_deref() {
                Some("start") => " at the start",
                Some("end") => " at the end",
                _ => "",
            };
            format!("+ {}{}", p.get("distance").unwrap_or_else(|| "1".into()), at)
        },
    },
    NodeType {
        name: "Snapper",
        title: "Snap",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Moves the points of the features that lie within a distance of the features on Fixed, which stay as they are: to their nearest point, or to the nearest place on their lines and edges. Without Fixed, the features snap to each other.",
        inputs: &["Input", "Fixed"],
        outputs: &["Snapped"],
        ports: None,
        params: SNAP_PARAMS,
        run: run_snap,
        summary: |p| format!("within {}", p.get("tolerance").unwrap_or_else(|| "1".into())),
    },
    NodeType {
        name: "Bufferer",
        title: "Buffer",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Replaces each geometry with the area within a distance of it. Points become discs, lines corridors, and areas grow, or shrink with a negative distance. Lines can be buffered on one side only, left or right as they are drawn, and with flat ends. Works in metres. In 3D, by the heights of the geometry, points become spheres, lines tubes, and areas and 3D models grow by the distance on every side, as a closed body.",
        inputs: &["Input"],
        outputs: &["Buffered"],
        ports: None,
        params: BUFFERER_PARAMS,
        run: run_bufferer,
        summary: |p| {
            let side = match p.get("side").as_deref() {
                Some("left") => ", left",
                Some("right") => ", right",
                _ => "",
            };
            let three = if p.get("dimension").as_deref() == Some("3d") { " in 3D" } else { "" };
            format!("{} m{}{}", p.get("distance").unwrap_or_default(), side, three)
        },
    },
    NodeType {
        name: "HoleRemover",
        title: "Remove holes",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Fills the holes of areas: all of them, or those smaller than a size, such as the courtyards of blocks or small clearings in a forest.",
        inputs: &["Input"],
        outputs: &["Output"],
        ports: None,
        params: HOLE_PARAMS,
        run: run_holes,
        summary: |p| p.get("smallest").filter(|s| !s.is_empty()).map(|s| format!("smaller than {} m²", s)).unwrap_or_else(|| "all".into()),
    },
    NodeType {
        name: "ShapeRounder",
        title: "Round shapes",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Rounds areas as in a drawing for children or a game map: every corner becomes a curve of the radius, narrow gaps and inlets are filled and narrow spits and points cut away. Parts and holes smaller than a size you give go. Works in metres; lines and points are passed on as they are.",
        inputs: &["Input"],
        outputs: &["Rounded"],
        ports: None,
        params: ROUNDER_PARAMS,
        run: run_rounder,
        summary: |p| format!("radius {} m", p.get("radius").unwrap_or_default()),
    },
    NodeType {
        name: "CenterPointReplacer",
        title: "Replace with center point",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Replaces each geometry with a single point: its centre of mass, a point guaranteed to lie inside it, or the centre of its bounding box.",
        inputs: &["Input"],
        outputs: &["Point"],
        ports: None,
        params: CENTER_PARAMS,
        run: run_center,
        summary: |p| choice_label(CENTER_MODES, &p.get("mode").unwrap_or_default()).to_lowercase(),
    },
    NodeType {
        name: "Generalizer",
        title: "Generalize",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Simplifies lines and area boundaries by removing vertices that change the shape by less than the tolerance, by Douglas–Peucker or by Visvalingam–Whyatt, which removes the smallest bends first and gives calmer lines at small scales. Points are left as they are.",
        inputs: &["Input"],
        outputs: &["Generalized"],
        ports: None,
        params: GENERALIZER_PARAMS,
        run: run_generalizer,
        summary: |p| format!("tolerance {}{}", p.get("tolerance").unwrap_or_default(), if p.flag("topology") { " · neighbours kept together" } else { "" }),
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use geo::{line_string, Area, BoundingRect};

    fn one(g: Geometry<f64>) -> Table {
        Table { fields: vec![], crs: Some(3006), features: vec![Feature::new(vec![], Some(g))], ..Default::default() }
    }

    #[test]
    fn a_line_is_buffered_on_one_side_and_holes_are_filled() {
        // A line drawn east: left is north.
        let line = Geometry::LineString(line_string![(x: 0.0, y: 0.0), (x: 100.0, y: 0.0)]);
        let (out, _) = run_for_test("Bufferer", &[("distance", "10"), ("side", "left")], vec![("Input", one(line.clone()))]).unwrap();
        let g = out[0].1.features[0].geom.clone().unwrap();
        let r = g.bounding_rect().unwrap();
        assert!(r.min().y > -0.01 && (r.max().y - 10.0).abs() < 0.01, "{:?}", r);
        assert!((g.unsigned_area() - 1000.0).abs() < 1.0, "{}", g.unsigned_area());
        let (out, _) = run_for_test("Bufferer", &[("distance", "10"), ("side", "right")], vec![("Input", one(line.clone()))]).unwrap();
        let r = out[0].1.features[0].geom.clone().unwrap().bounding_rect().unwrap();
        assert!(r.max().y < 0.01 && (r.min().y + 10.0).abs() < 0.01, "{:?}", r);
        // Flat ends, both sides: a rectangle.
        let (out, _) = run_for_test("Bufferer", &[("distance", "10"), ("ends", "flat")], vec![("Input", one(line))]).unwrap();
        let g = out[0].1.features[0].geom.clone().unwrap();
        assert!((g.unsigned_area() - 2000.0).abs() < 1.0, "{}", g.unsigned_area());
        // A block with a courtyard of 100 m² and one of 2500 m².
        let block = Geometry::Polygon(geo::Polygon::new(
            line_string![(x: 0.0, y: 0.0), (x: 200.0, y: 0.0), (x: 200.0, y: 100.0), (x: 0.0, y: 100.0), (x: 0.0, y: 0.0)],
            vec![
                line_string![(x: 10.0, y: 10.0), (x: 20.0, y: 10.0), (x: 20.0, y: 20.0), (x: 10.0, y: 20.0), (x: 10.0, y: 10.0)],
                line_string![(x: 100.0, y: 10.0), (x: 150.0, y: 10.0), (x: 150.0, y: 60.0), (x: 100.0, y: 60.0), (x: 100.0, y: 10.0)],
            ],
        ));
        let (out, _) = run_for_test("HoleRemover", &[("smallest", "1000")], vec![("Input", one(block.clone()))]).unwrap();
        match &out[0].1.features[0].geom {
            Some(Geometry::Polygon(p)) => assert_eq!(p.interiors().len(), 1),
            g => panic!("{:?}", g),
        }
        let (out, _) = run_for_test("HoleRemover", &[], vec![("Input", one(block))]).unwrap();
        assert!(matches!(&out[0].1.features[0].geom, Some(Geometry::Polygon(p)) if p.interiors().is_empty()));
    }
}

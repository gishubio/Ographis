//! Tools that measure or look at geometry: Calculate area and length, Filter by geometry type,
//! Check geometry and Extract coordinates.

use super::*;
use crate::geom;
use crate::model::{crs_label, err, fmt_count, Feature, Field, FieldType, Result, Table, Value};
use geo::Geometry;

// ---------- Calculate area and length (AreaCalculator) ----------

pub(super) const AREA_UNITS: &[(&str, &str)] =
    &[("m2", "m²"), ("a", "ares (100 m²)"), ("ha", "hectares"), ("km2", "km²"), ("ft2", "square feet"), ("ac", "acres"), ("mi2", "square miles")];
pub(super) const LENGTH_UNITS: &[(&str, &str)] = &[
    ("mm", "mm"),
    ("cm", "cm"),
    ("dm", "dm"),
    ("m", "m"),
    ("km", "km"),
    ("mil", "Swedish miles (10 km)"),
    ("in", "inches"),
    ("ft", "feet"),
    ("yd", "yards"),
    ("mi", "miles"),
    ("nmi", "nautical miles"),
];

/// How many metres, or square metres, a unit of length or area is.
pub(super) fn unit_size(unit: &str) -> Option<f64> {
    Some(match unit {
        "mm" => 1e-3,
        "cm" => 1e-2,
        "dm" => 0.1,
        "m" | "m2" => 1.0,
        "km" => 1e3,
        "mil" => 1e4,
        "in" => 0.0254,
        "ft" => 0.3048,
        "yd" => 0.9144,
        "mi" => 1609.344,
        "nmi" => 1852.0,
        "a" => 100.0,
        "ha" => 1e4,
        "km2" => 1e6,
        "ft2" => 0.3048 * 0.3048,
        "ac" => 4046.8564224,
        "mi2" => 1609.344 * 1609.344,
        _ => return None,
    })
}

pub(super) const MEASURES: &[(&str, &str)] = &[("area", "The area"), ("length", "The length, or the perimeter of an area"), ("both", "Both")];

pub(super) const AREA_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "what", label: "Calculate", kind: ParamKind::Choice(MEASURES), default: "area", hint: "" },
    ParamSpec { key: "name", label: "Area in", kind: ParamKind::Text, default: "_area", hint: "The attribute that gets the area" },
    ParamSpec { key: "unit", label: "Unit of area", kind: ParamKind::Choice(AREA_UNITS), default: "m2", hint: "" },
    ParamSpec {
        key: "length_name",
        label: "Length in",
        kind: ParamKind::Text,
        default: "_length",
        hint: "The attribute that gets the length of a line, or the perimeter of an area",
    },
    ParamSpec { key: "length_unit", label: "Unit of length", kind: ParamKind::Choice(LENGTH_UNITS), default: "m", hint: "" },
    ParamSpec { key: "decimals", label: "Decimals", kind: ParamKind::Text, default: "", hint: "Rounds to this many decimals. Empty keeps them all" },
];

pub(super) fn run_area(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let what = p.get("what").unwrap_or_else(|| "area".into());
    // The value is rounded to a number of decimals, if one is given.
    let scale = match p.get("decimals") {
        None => None,
        Some(text) => match decimals(&text) {
            Some(d) => Some(10f64.powi(d as i32)),
            None => return err(format!("The number of decimals must be a whole number from 0 to 15, not \"{}\". Leave it empty to keep them all.", text)),
        },
    };
    let geographic = match ctx.geographic(table.crs) {
        Some(g) => g,
        None if !table.has_geometry() => false,
        None => return err(format!("It is not known whether {} is in metres or degrees.", crs_label(table.crs))),
    };
    if geographic && table.has_geometry() {
        ctx.notes.info("calculated geodesically on the ellipsoid because the coordinates are in degrees");
    }
    let mut out = table.clone();
    if what != "length" {
        let name = p.get("name").unwrap_or_else(|| "_area".into());
        let unit = p.get("unit").unwrap_or_else(|| "m2".into());
        out = measure(&out, &name, &unit, true, scale, geographic, what == "area", ctx)?;
    }
    if what != "area" {
        let name = p.get("length_name").unwrap_or_else(|| "_length".into());
        let unit = p.get("length_unit").unwrap_or_else(|| "m".into());
        out = measure(&out, &name, &unit, false, scale, geographic, true, ctx)?;
    }
    Ok(vec![("Output".into(), out)])
}

/// The area or the length of each feature in an attribute, in a unit, rounded with `scale`.
/// With `warn`, those that are not of the kind measured are counted in a warning.
#[allow(clippy::too_many_arguments)]
fn measure(table: &Table, name: &str, unit: &str, area: bool, scale: Option<f64>, geographic: bool, warn: bool, ctx: &mut NodeCtx) -> Result<Table> {
    let units = if area { AREA_UNITS } else { LENGTH_UNITS };
    let Some(div) = unit_size(unit).filter(|_| units.iter().any(|u| u.0 == unit)) else {
        return err(format!("Unknown unit: {}. It may be {}.", unit, units.iter().map(|u| u.0).collect::<Vec<_>>().join(", ")));
    };
    let rounded = |v: f64| scale.map_or(v, |k| (v * k).round() / k);
    let mut wrong = 0usize;
    let values: Vec<Value> = table
        .features
        .iter()
        .map(|f| match &f.geom {
            None => Value::Null,
            Some(g) => {
                let fam = geom::family(g);
                if (area && fam != geom::Family::Area) || (!area && !matches!(fam, geom::Family::Line | geom::Family::Area)) {
                    wrong += 1;
                }
                Value::Real(rounded(if area { geom::area(g, geographic) } else { geom::length(g, geographic) } / div))
            }
        })
        .collect();
    if wrong > 0 && warn {
        ctx.notes.warn(format!("{} features are not {} and got the value 0.", fmt_count(wrong as u64), if area { "areas" } else { "lines or areas" }));
    }
    let mut out = with_column(table, name, values);
    // The column is a decimal number even when the stream is empty or holds only nulls.
    if let Some(i) = out.field_index(name) {
        out.fields[i].ty = FieldType::Real;
    }
    Ok(out)
}

// ---------- Filter by geometry type (GeometryFilter) ----------

pub(super) fn run_geometry_filter(_p: &P, inp: &Inputs, _ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let (mut point, mut line, mut area, mut raster, mut other) = (table.like(), table.like(), table.like(), table.like(), table.like());
    // The objects of a 3D model that have triangles go to Surface, with their model; the
    // rest by the shape of their geometry.
    let mut solid = vec![false; table.features.len()];
    if let Some(m) = table.mesh.as_deref() {
        for t in &m.tris {
            if let Some(s) = solid.get_mut(t.object as usize) {
                *s = true;
            }
        }
    }
    let mut surface = table.like();
    let rows: Vec<usize> = (0..table.features.len()).filter(|r| solid[*r]).collect();
    if let Some(m) = table.mesh.as_deref() {
        surface.features = rows.iter().map(|r| table.features[*r].clone()).collect();
        surface.mesh = Some(std::sync::Arc::new(m.pick(&rows)));
    }
    for (r, f) in table.features.iter().enumerate() {
        if solid[r] {
            continue;
        }
        // The cells of a raster go together, whatever shape they were read as.
        if table.raster {
            raster.features.push(f.clone());
            continue;
        }
        let target = match f.geom.as_ref().map(geom::family) {
            Some(Family::Point) => &mut point,
            Some(Family::Line) => &mut line,
            Some(Family::Area) => &mut area,
            Some(Family::Other) | None => &mut other,
        };
        target.features.push(f.clone());
    }
    Ok(vec![
        ("Point".into(), point),
        ("Line".into(), line),
        ("Area".into(), area),
        ("Surface".into(), surface),
        ("Raster".into(), raster),
        ("Other".into(), other),
    ])
}

pub(super) fn run_dimension_filter(_p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let (mut three, mut two, mut none) = (table.like(), table.like(), table.like());
    for f in &table.features {
        // The objects of a 3D model are 3D, as is all that has a height for each coordinate.
        let target = if f.geom.is_none() && table.mesh.is_none() {
            &mut none
        } else if table.mesh.is_some() || f.heights().is_some() {
            &mut three
        } else {
            &mut two
        };
        target.features.push(f.clone());
    }
    if !none.features.is_empty() {
        ctx.notes.info(format!("{} features without geometry went to No geometry", fmt_count(none.features.len() as u64)));
    }
    Ok(vec![("3D".into(), three), ("2D".into(), two), ("No geometry".into(), none)])
}

/// A new attribute at the end, or the one that is there, which is written over.
pub(super) fn column(t: &mut Table, name: &str, ty: FieldType) -> usize {
    match t.field_index(name) {
        Some(i) => {
            t.fields[i].ty = ty;
            i
        }
        None => {
            t.fields.push(Field::new(name, ty));
            for f in t.features.iter_mut() {
                f.attrs.push(Value::Null);
            }
            t.fields.len() - 1
        }
    }
}

// ---------- Check geometry ----------

pub(super) const GEOMETRY_CHECK_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "repair",
        label: "Repair what is wrong",
        kind: ParamKind::Choice(YES_NO),
        default: "true",
        hint: "Repaired features go to Repaired, as GDAL makes them valid. Those that cannot be repaired go to Invalid",
    },
    ParamSpec { key: "problem", label: "Problem attribute", kind: ParamKind::Text, default: "problem", hint: "What was wrong, on Invalid and Repaired" },
    ParamSpec {
        key: "bodies",
        label: "3D objects are",
        kind: ParamKind::Choice(BODIES),
        default: "solid",
        hint: "What the objects of a 3D model are to be, such as those of IFC, CityGML, OBJ or glTF. A body must be closed and turned outwards; surfaces, such as a terrain or roofs alone, need not close",
    },
    ParamSpec {
        key: "tolerance",
        label: "Tolerance in 3D",
        kind: ParamKind::Text,
        default: "0.001",
        hint: "Corners of a 3D object closer than this are one, in the units of the coordinates: 0.001 is a millimetre in metres. Faces that only touch within it do not cross",
    },
    ParamSpec {
        key: "volume",
        label: "Volume attribute",
        kind: ParamKind::Text,
        default: "",
        hint: "The volume of each closed 3D object, in cubic units of the coordinates, on every output. Empty: none",
    },
];

/// What the objects of a 3D model are to be.
pub(super) const BODIES: &[(&str, &str)] = &[("solid", "Closed bodies, that hold a volume"), ("surface", "Surfaces, which need not close")];

/// What is wrong with a geometry, or None when it is valid.
pub fn geometry_problem(g: &Geometry<f64>) -> Option<String> {
    use geo::algorithm::Validation;
    let coords_ok = geo::CoordsIter::coords_iter(g).all(|c| c.x.is_finite() && c.y.is_finite());
    if !coords_ok {
        return Some("coordinates that are not numbers".into());
    }
    let errors = match g {
        Geometry::Point(x) => x.validation_errors().into_iter().map(|e| e.to_string()).collect::<Vec<_>>(),
        Geometry::MultiPoint(x) => x.validation_errors().into_iter().map(|e| e.to_string()).collect(),
        Geometry::LineString(x) => x.validation_errors().into_iter().map(|e| e.to_string()).collect(),
        Geometry::MultiLineString(x) => x.validation_errors().into_iter().map(|e| e.to_string()).collect(),
        Geometry::Polygon(x) => x.validation_errors().into_iter().map(|e| e.to_string()).collect(),
        Geometry::MultiPolygon(x) => x.validation_errors().into_iter().map(|e| e.to_string()).collect(),
        Geometry::GeometryCollection(x) => x.validation_errors().into_iter().map(|e| e.to_string()).collect(),
        Geometry::Line(x) => x.validation_errors().into_iter().map(|e| e.to_string()).collect(),
        Geometry::Rect(x) => x.validation_errors().into_iter().map(|e| e.to_string()).collect(),
        Geometry::Triangle(x) => x.validation_errors().into_iter().map(|e| e.to_string()).collect(),
    };
    if errors.is_empty() {
        None
    } else {
        let mut e = errors;
        e.dedup();
        Some(e.join("; "))
    }
}

pub(super) fn run_geometry_check(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    use crate::solid;
    let table = input(inp, "Input");
    let name = p.get("problem").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "problem".into());
    let repair = p.get("repair").as_deref() != Some("false");
    let kind = if p.get("bodies").as_deref() == Some("surface") { solid::Kind::Surface } else { solid::Kind::Solid };
    let tol = number_param(p, "tolerance", "The tolerance in 3D")?.unwrap_or(0.001);
    if tol.is_nan() || tol <= 0.0 {
        return err("The tolerance in 3D must be above zero, such as 0.001.");
    }
    let volume_name = p.get("volume").map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    // The triangles of each object of a 3D model: those features are checked in 3D.
    let mesh = table.mesh.clone();
    let mut tris_of: Vec<Vec<usize>> = vec![Vec::new(); table.features.len()];
    if let Some(m) = mesh.as_deref() {
        for (i, t) in m.tris.iter().enumerate() {
            if let Some(list) = tris_of.get_mut(t.object as usize) {
                list.push(i);
            }
        }
    }
    let mut valid = table.like();
    let mut invalid = table.like();
    let at = column(&mut invalid, &name, FieldType::Text);
    let mut repaired = invalid.like();
    let volume_at = volume_name
        .as_ref()
        .map(|v| (column(&mut valid, v, FieldType::Real), column(&mut invalid, v, FieldType::Real), column(&mut repaired, v, FieldType::Real)));
    /// What was found of a feature: its problem, triangles mended in 3D, and its volume.
    struct Found {
        problem: Option<String>,
        mended: Option<Vec<crate::mesh::Tri>>,
        volume: Option<f64>,
        solid: bool,
    }
    // Each geometry checked on a core of its own.
    let found = ctx.gate.each(table.features.len(), |i| {
        if let (Some(m), false) = (mesh.as_deref(), tris_of[i].is_empty()) {
            let r = solid::check(m, &tris_of[i], kind, tol);
            // Mended, and checked again: the volume is then that of the mended body.
            let mended = if repair && r.mendable {
                solid::mend(m, &tris_of[i], tol).and_then(|tris| {
                    let again = solid::check_faces(&m.positions, &tris.iter().collect::<Vec<_>>(), kind, tol);
                    again.problems.is_empty().then_some((tris, again.volume))
                })
            } else {
                None
            };
            let volume = mended.as_ref().map_or(r.volume, |m| m.1);
            return Ok(Found { problem: r.text(), volume, mended: mended.map(|m| m.0), solid: true });
        }
        Ok(Found {
            problem: match &table.features[i].geom {
                None => Some("no geometry".to_string()),
                Some(g) => geometry_problem(g),
            },
            mended: None,
            volume: None,
            solid: false,
        })
    })?;
    let put_volume = |attrs: &mut Vec<Value>, at: Option<usize>, v: Option<f64>| {
        if let Some(at) = at {
            attrs.resize(at, Value::Null);
            attrs.insert(at, v.map_or(Value::Null, Value::Real));
        }
    };
    let (mut rows_valid, mut rows_invalid, mut rows_repaired) = (Vec::new(), Vec::new(), Vec::new());
    let mut mended_tris: Vec<(usize, Vec<crate::mesh::Tri>)> = Vec::new();
    let mut broken: Vec<(usize, Feature, String)> = Vec::new();
    let mut solids = (0usize, 0usize);
    for (r, (f, got)) in table.features.iter().zip(found).enumerate() {
        if got.solid {
            solids.0 += 1;
        }
        match (got.problem, got.mended) {
            (None, _) => {
                let mut f = f.clone();
                put_volume(&mut f.attrs, volume_at.map(|v| v.0), got.volume);
                valid.features.push(f);
                rows_valid.push(r);
            }
            (Some(why), Some(tris)) => {
                solids.1 += 1;
                let mut attrs = f.attrs.clone();
                attrs.resize(at, Value::Null);
                attrs.insert(at, Value::Text(why));
                attrs.truncate(table.fields.len() + 1);
                put_volume(&mut attrs, volume_at.map(|v| v.2), got.volume);
                repaired.features.push(Feature { attrs, ..f.clone() });
                rows_repaired.push(r);
                mended_tris.push((r, tris));
            }
            (Some(why), None) if got.solid => {
                let mut attrs = f.attrs.clone();
                attrs.resize(at, Value::Null);
                attrs.insert(at, Value::Text(why));
                attrs.truncate(table.fields.len() + 1);
                put_volume(&mut attrs, volume_at.map(|v| v.1), got.volume);
                invalid.features.push(Feature { attrs, ..f.clone() });
                rows_invalid.push(r);
            }
            (Some(why), None) => broken.push((r, f.clone(), why)),
        }
    }
    let fixable: Vec<Geometry<f64>> = broken.iter().filter_map(|(_, f, _)| f.geom.clone()).collect();
    let fixed: Vec<Option<Geometry<f64>>> = if repair && !fixable.is_empty() {
        let b = ctx.backend("Repairing geometries")?;
        b.make_valid(&fixable)?
    } else {
        vec![None; fixable.len()]
    };
    let mut fixed = fixed.into_iter();
    for (r, f, why) in broken {
        let mut attrs = f.attrs.clone();
        attrs.resize(at, Value::Null);
        attrs.insert(at, Value::Text(why.clone()));
        attrs.truncate(table.fields.len() + 1);
        let mended = if f.geom.is_some() { fixed.next().flatten() } else { None };
        // A repair that turns a line into a point, or an area into a line, is no repair.
        let same_kind = |g: &Geometry<f64>| f.geom.as_ref().is_some_and(|was| geom::family(was) == geom::family(g));
        match mended.filter(|g| geometry_problem(g).is_none() && geo::CoordsIter::coords_count(g) > 0 && same_kind(g)) {
            Some(g) => {
                put_volume(&mut attrs, volume_at.map(|v| v.2), None);
                repaired.features.push(Feature { z: None, attrs, geom: Some(g) });
                rows_repaired.push(r);
            }
            None => {
                put_volume(&mut attrs, volume_at.map(|v| v.1), None);
                invalid.features.push(Feature { z: f.z, attrs, geom: f.geom });
                rows_invalid.push(r);
            }
        }
    }
    // Each output with the part of the 3D model its objects have; the mended ones with
    // their mended triangles.
    if let Some(m) = mesh.as_deref() {
        valid.mesh = Some(std::sync::Arc::new(m.pick(&rows_valid)));
        invalid.mesh = Some(std::sync::Arc::new(m.pick(&rows_invalid)));
        let mut whole = m.clone();
        if !mended_tris.is_empty() {
            let gone: std::collections::HashSet<u32> = mended_tris.iter().map(|(r, _)| *r as u32).collect();
            whole.tris.retain(|t| !gone.contains(&t.object));
            for (_, tris) in mended_tris {
                whole.tris.extend(tris);
            }
        }
        repaired.mesh = Some(std::sync::Arc::new(whole.pick(&rows_repaired)));
    }
    if solids.0 > 0 {
        ctx.notes.info(format!("{} checked in 3D as {}", fmt_count(solids.0 as u64), if kind == solid::Kind::Solid { "bodies" } else { "surfaces" }));
    }
    if !repaired.features.is_empty() {
        ctx.notes.info(format!("{} repaired", fmt_count(repaired.len() as u64)));
    }
    Ok(vec![("Valid".into(), valid), ("Repaired".into(), repaired), ("Invalid".into(), invalid)])
}

// ---------- Extract coordinates ----------

pub(super) const OTHER_GEOMETRIES: &[(&str, &str)] =
    &[("inside", "A point inside it"), ("centroid", "Its centre of mass"), ("first", "Its first point"), ("none", "No coordinates")];

const WRITE_AS: &[(&str, &str)] = &[
    ("numbers", "Numbers, in the coordinate system of the data"),
    ("degrees", "Decimal degrees, WGS 84"),
    ("dms", "Degrees, minutes and seconds, WGS 84"),
    ("dm", "Degrees and decimal minutes, WGS 84"),
];

const DMS_LETTERS: &[(&str, &str)] = &[("en", "N, S, E, W"), ("sv", "N, S, Ö, V"), ("sign", "A minus sign for south and west")];

pub(super) const COORDINATE_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "x_name", label: "Attribute for x", kind: ParamKind::Text, default: "x", hint: "East, or longitude in degrees" },
    ParamSpec { key: "y_name", label: "Attribute for y", kind: ParamKind::Text, default: "y", hint: "North, or latitude in degrees" },
    ParamSpec {
        key: "write_as",
        label: "Write as",
        kind: ParamKind::Choice(WRITE_AS),
        default: "numbers",
        hint: "In degrees, the points are reprojected to WGS 84 first when they are in another system, such as SWEREF 99 TM. Degrees, minutes and seconds are text, such as 57°42'31.2\"N",
    },
    ParamSpec {
        key: "decimals",
        label: "Decimals",
        kind: ParamKind::Text,
        default: "",
        hint: "Rounds the coordinates, such as 0 for whole metres or 6 for degrees. Empty keeps them as they are. With minutes and seconds, the decimals of the seconds, 1 if empty, or of the minutes, 3 if empty",
    },
    ParamSpec { key: "letters", label: "Which way", kind: ParamKind::Choice(DMS_LETTERS), default: "en", hint: "The letters after the degrees, or a minus sign" },
    ParamSpec { key: "letter_first", label: "Letter first", kind: ParamKind::Choice(YES_NO), default: "false", hint: "N 57°42.520' rather than 57°42.520'N" },
    ParamSpec { key: "primes", label: "Primes", kind: ParamKind::Choice(YES_NO), default: "false", hint: "′ and ″ for minutes and seconds, rather than ' and \"" },
    ParamSpec { key: "comma", label: "Decimal comma", kind: ParamKind::Choice(YES_NO), default: "false", hint: "31,2\" rather than 31.2\"" },
    ParamSpec { key: "pad", label: "Zeros before the degrees", kind: ParamKind::Choice(YES_NO), default: "false", hint: "Two places for latitude and three for longitude: 011°58'25.0\"E" },
    ParamSpec { key: "other", label: "For lines and areas", kind: ParamKind::Choice(OTHER_GEOMETRIES), default: "inside", hint: "" },
];

pub(super) fn run_coordinates(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    use crate::dms::{format, Axis, Letters, Style};
    use geo::Centroid;
    let table = input(inp, "Input");
    let xn = p.get("x_name").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "x".into());
    let yn = p.get("y_name").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "y".into());
    if xn == yn {
        return err("x and y need attributes of their own, with different names.");
    }
    let decimals = number_param(p, "decimals", "The decimals")?.map(|d| d.clamp(0.0, 12.0) as i32);
    let other = p.get("other").unwrap_or_else(|| "inside".into());
    let write_as = p.get("write_as").unwrap_or_else(|| "numbers".into());
    let text = matches!(write_as.as_str(), "dms" | "dm");
    let mut out = table.clone();
    let ty = if text { FieldType::Text } else { FieldType::Real };
    let xi = column(&mut out, &xn, ty);
    let yi = column(&mut out, &yn, ty);
    out.fields[xi].ty = ty;
    out.fields[yi].ty = ty;
    let round = |v: f64| match decimals {
        Some(d) => {
            let k = 10f64.powi(d);
            (v * k).round() / k
        }
        None => v,
    };
    let mut at: Vec<Option<geo::Coord<f64>>> = out
        .features
        .iter()
        .map(|f| match &f.geom {
            None => None,
            Some(Geometry::Point(pt)) => Some(pt.0),
            Some(Geometry::MultiPoint(m)) if m.0.len() == 1 => Some(m.0[0].0),
            Some(g) => match other.as_str() {
                "none" => None,
                "first" => geo::CoordsIter::coords_iter(g).next(),
                "centroid" => g.centroid().map(|c| c.0),
                _ => match geom::center(g, geom::Center::Inside) {
                    Some(Geometry::Point(pt)) => Some(pt.0),
                    _ => None,
                },
            },
        })
        .collect();
    // Degrees in WGS 84: from another system, reprojected.
    if write_as != "numbers" {
        let rows: Vec<usize> = (0..at.len()).filter(|i| at[*i].is_some()).collect();
        match table.crs {
            Some(4326) => {}
            None => {
                if rows.iter().any(|i| at[*i].is_some_and(|c| c.x.abs() > 180.0 || c.y.abs() > 90.0)) {
                    return err("The data has no coordinate system, and its coordinates are not degrees. Say what it is with Set coordinate system.");
                }
                ctx.notes.info("the data has no coordinate system; its coordinates are taken as degrees".to_string());
            }
            Some(code) if !rows.is_empty() => {
                let mut xs: Vec<f64> = rows.iter().map(|i| at[*i].map_or(0.0, |c| c.x)).collect();
                let mut ys: Vec<f64> = rows.iter().map(|i| at[*i].map_or(0.0, |c| c.y)).collect();
                let geographic = ctx.geographic(Some(code)) == Some(true);
                match ctx.backend("Reprojecting to WGS 84") {
                    Ok(b) => b.transform(code, 4326, &mut xs, &mut ys)?,
                    // Degrees of another datum, such as SWEREF 99, are within a metre of WGS 84.
                    Err(_) if geographic => {}
                    Err(e) => return Err(e),
                }
                for (k, i) in rows.iter().enumerate() {
                    at[*i] = Some(geo::Coord { x: xs[k], y: ys[k] });
                }
                if !geographic {
                    ctx.notes.info(format!("reprojected from EPSG:{} to WGS 84", code));
                }
            }
            Some(_) => {}
        }
    }
    let style = if text {
        let words = match p.get("letters").as_deref() {
            Some("sv") => Letters::Swedish,
            Some("sign") => Letters::Sign,
            _ => Letters::English,
        };
        let mut s = Style::from_words(if write_as == "dm" { "dm" } else { "" }, decimals.map(|d| d.clamp(0, 9) as usize)).map_err(GbError)?;
        s.letters = words;
        s.letter_first = p.flag("letter_first");
        s.primes = p.flag("primes");
        s.comma = p.flag("comma");
        s.pad = p.flag("pad");
        Some(s)
    } else {
        None
    };
    let mut outside = 0usize;
    for (f, c) in out.features.iter_mut().zip(&at) {
        let (x, y) = match (c, &style) {
            (None, _) => (Value::Null, Value::Null),
            (Some(c), None) => (Value::Real(round(c.x)), Value::Real(round(c.y))),
            (Some(c), Some(s)) => match (format(c.x, Axis::East, s), format(c.y, Axis::North, s)) {
                (Ok(x), Ok(y)) => (Value::Text(x), Value::Text(y)),
                _ => {
                    outside += 1;
                    (Value::Null, Value::Null)
                }
            },
        };
        f.attrs[xi] = x;
        f.attrs[yi] = y;
    }
    if outside > 0 {
        ctx.notes.warn(format!("{} points are not within the degrees of the earth and have no coordinates.", fmt_count(outside as u64)));
    }
    Ok(vec![("Output".into(), out)])
}

/// The tools of this module, for the registry in mod.rs.
pub(super) const TYPES: &[NodeType] = &[
    NodeType {
        name: "GeometryValidator",
        title: "Check geometry",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Finds geometries that are not valid, such as areas whose boundary crosses itself, and says what is wrong. The objects of a 3D model, such as those of IFC, CityGML, OBJ or glTF, are checked in 3D: whether each is a closed body turned outwards, or a whole surface, with no faces that cross, by the rules of ISO 19107 with the numbers val3dity gives them. They can be repaired: the repaired ones go to Repaired and those that cannot be go to Invalid. Features without geometry are Invalid.",
        inputs: &["Input"],
        outputs: &["Valid", "Repaired", "Invalid"],
        ports: None,
        params: GEOMETRY_CHECK_PARAMS,
        run: run_geometry_check,
        summary: |p| if p.get("repair").as_deref() == Some("false") { "find only".into() } else { "find and repair".into() },
    },
    NodeType {
        name: "CoordinateExtractor",
        title: "Extract coordinates from point",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Puts the x and y of each point in attributes of their own: as numbers, in decimal degrees, or as text in degrees, minutes and seconds such as 57°42'31.2\"N, or degrees and decimal minutes, reprojected to WGS 84 when they are in another system. Lines and areas give a point inside them, their centre or their first point.",
        inputs: &["Input"],
        outputs: &["Output"],
        ports: None,
        params: COORDINATE_PARAMS,
        run: run_coordinates,
        summary: |p| {
            let names = format!("{}, {}", p.get("x_name").unwrap_or_else(|| "x".into()), p.get("y_name").unwrap_or_else(|| "y".into()));
            match p.get("write_as").as_deref() {
                Some("degrees") => format!("{} in degrees", names),
                Some("dms") => format!("{} in ° ' \"", names),
                Some("dm") => format!("{} in ° '", names),
                _ => names,
            }
        },
    },
    NodeType {
        name: "GeometryFilter",
        title: "Filter by geometry type",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Sends points, lines and areas to an output each. The objects of a 3D model, such as the meshes of a DWG, a TIN or buildings, go to Surface with their triangles. The cells of a raster go to Raster, and features without geometry to Other. The points of a point cloud go to Point: to take its ground or buildings out, use Filter by value or Test on classification.",
        inputs: &["Input"],
        outputs: &["Point", "Line", "Area", "Surface", "Raster", "Other"],
        ports: None,
        params: &[],
        run: run_geometry_filter,
        summary: |_| String::new(),
    },
    NodeType {
        name: "DimensionFilter",
        title: "Filter 2D/3D",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Sends features with heights to 3D and flat ones to 2D: geometry with a height for each coordinate, as read with Z or given heights with Set height, and the objects of a 3D model, which keep their part of the model. Features without geometry go to No geometry.",
        inputs: &["Input"],
        outputs: &["3D", "2D", "No geometry"],
        ports: None,
        params: &[],
        run: run_dimension_filter,
        summary: |_| String::new(),
    },
    NodeType {
        name: "AreaCalculator",
        title: "Calculate area and length",
        hidden: false,
        group: Group::Transformer,
        category: "Geometry",
        desc: "Writes the area, the length of a line or the perimeter of an area, or both, to attributes. In metre-based systems they are planar, in degrees geodesic on the ellipsoid. The length was Calculate length before 0.96.8.",
        inputs: &["Input"],
        outputs: &["Output"],
        ports: None,
        params: AREA_PARAMS,
        run: run_area,
        summary: |p| {
            let area = || format!("{} in {}", p.get("name").unwrap_or_default(), choice_label(AREA_UNITS, &p.get("unit").unwrap_or_default()));
            let length = || format!("{} in {}", p.get("length_name").unwrap_or_default(), choice_label(LENGTH_UNITS, &p.get("length_unit").unwrap_or_default()));
            match p.get("what").as_deref() {
                Some("length") => length(),
                Some("both") => format!("{}, {}", area(), length()),
                _ => area(),
            }
        },
    },
];

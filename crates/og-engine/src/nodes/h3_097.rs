//! The cells of H3: a grid of hexagons over the whole earth, at 16 resolutions, in which
//! data from different sources can be counted and shared alike.

use super::*;
use crate::model::{err, fmt_count, Feature, Field, FieldType, GbError, Result, Table, Value};
use geo::{Centroid, InteriorPoint};
use h3o::{CellIndex, LatLng, Resolution};
use std::collections::HashMap;

const PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "resolution",
        label: "Resolution",
        kind: ParamKind::Text,
        default: "8",
        hint: "From 0 to 15, each about 2.6 times as fine as the one before. The side of a hexagon is about 1 100 km at 0, 8.5 km at 5, 530 m at 8, 66 m at 10, 3.5 m at 13 and 0.5 m at 15",
    },
    ParamSpec { key: "attribute", label: "Attribute of the cell", kind: ParamKind::Text, default: "h3", hint: "The cell, as the text H3 writes it, such as 881f1d4887fffff" },
    ParamSpec {
        key: "as",
        label: "Out",
        kind: ParamKind::Choice(&[
            ("attribute", "Each feature, with its cell"),
            ("hexagon", "Each feature as the hexagon of its cell"),
            ("count", "Each cell once, with how many features are in it"),
        ]),
        default: "attribute",
        hint: "A line or an area is placed by a point within it. Count by other attributes with Aggregate, grouped by the cell",
    },
];

/// The cell of a place in longitude and latitude, as text.
fn cell_of(lon: f64, lat: f64, res: Resolution) -> Option<CellIndex> {
    LatLng::new(lat, lon).ok().map(|ll| ll.to_cell(res))
}

/// The hexagon of a cell, in longitude and latitude. A cell across 180 degrees keeps its
/// longitudes on one side of it, so that it is not drawn round the earth.
fn hexagon(cell: CellIndex) -> geo::Polygon<f64> {
    let mut ring: Vec<(f64, f64)> = cell.boundary().iter().map(|ll| (ll.lng(), ll.lat())).collect();
    let first = ring.first().map(|c| c.0).unwrap_or(0.0);
    for c in &mut ring {
        if c.0 - first > 180.0 {
            c.0 -= 360.0;
        } else if first - c.0 > 180.0 {
            c.0 += 360.0;
        }
    }
    if let Some(&f) = ring.first() {
        ring.push(f);
    }
    geo::Polygon::new(geo::LineString::from(ring), vec![])
}

/// Where a feature is, for its cell: a point as it is, a line or area by a point within it.
fn place_of(g: &geo::Geometry<f64>) -> Option<geo::Point<f64>> {
    match g {
        geo::Geometry::Point(p) => Some(*p),
        geo::Geometry::MultiPoint(m) => m.centroid(),
        other => other.interior_point().or_else(|| other.centroid()),
    }
}

fn run_h3(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let text = p.get("resolution").unwrap_or_else(|| "8".into());
    let res = text
        .trim()
        .parse::<u8>()
        .ok()
        .and_then(|r| Resolution::try_from(r).ok())
        .ok_or_else(|| GbError(format!("The resolution is a whole number from 0 to 15, not \"{}\".", text.trim())))?;
    let name = p.get("attribute").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "h3".into()).trim().to_string();
    let mode = p.get("as").unwrap_or_else(|| "attribute".into());
    let crs = table.crs;
    if crs.is_none() && !table.features.is_empty() {
        return err("The stream has no coordinate system, so where on earth it is cannot be told. Give it one with Set coordinate system.");
    }
    // The places in longitude and latitude.
    let mut places = Table { fields: Vec::new(), features: Vec::with_capacity(table.features.len()), crs, ..Table::default() };
    for f in &table.features {
        places.features.push(Feature { geom: f.geom.as_ref().and_then(place_of).map(geo::Geometry::Point), attrs: Vec::new(), z: None });
    }
    if crs != Some(4326) && !places.features.is_empty() {
        places = reproject(&places, 4326, ctx.backend)?;
    }
    let cells: Vec<Option<CellIndex>> = places
        .features
        .iter()
        .map(|f| match &f.geom {
            Some(geo::Geometry::Point(pt)) => cell_of(pt.x(), pt.y(), res),
            _ => None,
        })
        .collect();
    let without = cells.iter().filter(|c| c.is_none()).count();
    if without > 0 {
        ctx.notes.info(format!("{} of {} features have no place, and no cell", fmt_count(without as u64), fmt_count(cells.len() as u64)));
    }
    // Hexagons, in longitude and latitude and then in the coordinate system of the stream.
    let back = |polys: Vec<Option<geo::Polygon<f64>>>, ctx: &NodeCtx| -> Result<Vec<Option<geo::Geometry<f64>>>> {
        let mut t = Table { crs: Some(4326), ..Table::default() };
        t.features = polys.into_iter().map(|g| Feature { geom: g.map(geo::Geometry::Polygon), attrs: Vec::new(), z: None }).collect();
        if crs != Some(4326) && !t.features.is_empty() {
            t = reproject(&t, crs.unwrap_or(4326), ctx.backend)?;
        }
        Ok(t.features.into_iter().map(|f| f.geom).collect())
    };
    let out = match mode.as_str() {
        "count" => {
            let mut order: Vec<CellIndex> = Vec::new();
            let mut counts: HashMap<CellIndex, i64> = HashMap::new();
            for c in cells.iter().flatten() {
                let n = counts.entry(*c).or_insert(0);
                if *n == 0 {
                    order.push(*c);
                }
                *n += 1;
            }
            let shapes = back(order.iter().map(|c| Some(hexagon(*c))).collect(), ctx)?;
            let features =
                order.iter().zip(shapes).map(|(c, g)| Feature { geom: g, attrs: vec![Value::Text(c.to_string()), Value::Int(counts[c])], z: None }).collect();
            Table { fields: vec![Field::new(name.clone(), FieldType::Text), Field::new("count", FieldType::Int)], features, crs, ..Table::default() }
        }
        _ => {
            let values: Vec<Value> = cells.iter().map(|c| c.map_or(Value::Null, |c| Value::Text(c.to_string()))).collect();
            let mut out = with_column(table, &name, values);
            if let Some(i) = out.field_index(&name) {
                out.fields[i].ty = FieldType::Text;
            }
            if mode == "hexagon" {
                let shapes = back(cells.iter().map(|c| c.map(hexagon)).collect(), ctx)?;
                for (f, g) in out.features.iter_mut().zip(shapes) {
                    f.geom = g;
                    f.z = None;
                }
            }
            out
        }
    };
    Ok(vec![("Output".into(), out)])
}

pub(super) const TYPES: &[NodeType] = &[NodeType {
    name: "H3Indexer",
    title: "H3 cells",
    hidden: false,
    group: Group::Transformer,
    category: "Geometry",
    desc: "Gives each feature its cell in H3, the grid of hexagons over the whole earth that Uber made, at a resolution from 0 to 15: as an attribute, as the hexagon itself, or each cell once with how many features are in it. Data from different sources counted in the same cells can be compared and shared without the features themselves.",
    inputs: &["Input"],
    outputs: &["Output"],
    ports: None,
    params: PARAMS,
    run: run_h3,
    summary: |p| {
        let mode = match p.get("as").as_deref() {
            Some("hexagon") => " · hexagons",
            Some("count") => " · counted",
            _ => "",
        };
        format!("resolution {}{}", p.get("resolution").unwrap_or_else(|| "8".into()), mode)
    },
}];

#[cfg(test)]
mod tests {
    use super::*;
    use geo::Area;

    fn points(xy: &[(f64, f64)]) -> Table {
        Table {
            fields: vec![Field::new("id", FieldType::Int)],
            features: xy
                .iter()
                .enumerate()
                .map(|(i, (x, y))| Feature { geom: Some(geo::Geometry::Point(geo::Point::new(*x, *y))), attrs: vec![Value::Int(i as i64)], z: None })
                .collect(),
            crs: Some(4326),
            ..Table::default()
        }
    }

    #[test]
    fn points_get_their_cells_and_are_counted() {
        // Two points close together in Gothenburg, one in Stockholm.
        let t = points(&[(11.9746, 57.7089), (11.9747, 57.7090), (18.0686, 59.3293)]);
        let run = |params: &[(&str, &str)]| run_for_test("H3Indexer", params, vec![("Input", t.clone())]).map(|r| r.0);
        let out = run(&[("resolution", "8")]).unwrap();
        let o = &out[0].1;
        let h = o.field_index("h3").unwrap();
        let cells: Vec<String> = o.features.iter().map(|f| f.attrs[h].to_text()).collect();
        assert_eq!(cells[0], cells[1], "close together, one cell");
        assert_ne!(cells[0], cells[2]);
        assert_eq!(cells[0].len(), 15);
        assert!(cells[0].starts_with("88"), "resolution 8: {}", cells[0]);
        let counted = run(&[("resolution", "8"), ("as", "count")]).unwrap();
        let c = &counted[0].1;
        assert_eq!(c.features.len(), 2);
        assert_eq!(c.features[0].attrs[1], Value::Int(2));
        // A hexagon at resolution 8 is 0.74 km² on average, from about half to twice that.
        let Some(geo::Geometry::Polygon(hex)) = &c.features[0].geom else { panic!() };
        assert_eq!(hex.exterior().0.len(), 7, "six corners and back");
        let km2 = hex.unsigned_area() * 111.32 * 111.32 * 57.7f64.to_radians().cos();
        assert!((0.4..1.0).contains(&km2), "{}", km2);
        assert!(run(&[("resolution", "16")]).unwrap_err().0.contains("from 0 to 15"));
    }
}

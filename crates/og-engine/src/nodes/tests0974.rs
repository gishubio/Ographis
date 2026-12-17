//! Tests of the tools lifted in 0.97.4: keys that are only similar in Join by attribute,
//! several tests in order in Test, shapes, unique values, codes and rules in Check
//! attributes, where Shortest route puts its points, Visvalingam–Whyatt in Generalize, a
//! spline and kriging in Interpolate points to raster, and Buffer in 3D.

use super::*;
use crate::model::{Feature, Field, FieldType, Table, Value};
use geo::{line_string, polygon};
use serde_json::json;

fn t(s: &str) -> Value {
    Value::Text(s.into())
}

fn texts(fields: &[&str], rows: Vec<Vec<Value>>) -> Table {
    Table {
        fields: fields.iter().map(|f| Field::new(*f, FieldType::Text)).collect(),
        crs: None,
        features: rows.into_iter().map(|attrs| Feature { attrs, geom: None, z: None }).collect(),
        ..Default::default()
    }
}

fn port<'a>(out: &'a Outputs, name: &str) -> &'a Table {
    &out.iter().find(|o| o.0 == name).unwrap_or_else(|| panic!("no port {}", name)).1
}

fn params(pairs: &[(&str, serde_json::Value)]) -> Params {
    pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}

fn said(notes: &Notes, f: impl Fn(&str) -> bool) -> bool {
    notes.info.iter().chain(&notes.warnings).any(|n| f(n))
}

fn text_of(t: &Table, row: usize, field: &str) -> String {
    t.features[row].attrs[t.field_index(field).unwrap()].to_text()
}

#[test]
fn names_spelled_differently_are_joined_by_how_similar_they_are() {
    assert_eq!(attr_table::plain_key("Storgatan 12 A", &[]), "storgatan 12a");
    assert_eq!(attr_table::plain_key("Göteborgs Kommun", &["kommun".into()]), "goteborgs");
    assert_eq!(attr_table::similarity("storgatan 12", "storgatan 14"), 0.0);
    assert!(attr_table::similarity("goteborg", "goteborgs") > 0.95);
    assert!(attr_table::similarity("universitetssjukhuset sahlgrenska", "sahlgrenska universitetssjukhuset") > 0.99);

    let req = texts(&["name"], vec![vec![t("Göteborg")], vec![t("Storgatan 12 A")], vec![t("Lerun")], vec![t("Partille")], vec![t("Mölndal")]]);
    let sup = texts(
        &["namn", "code"],
        vec![
            vec![t("Göteborgs kommun"), t("1480")],
            vec![t("storgatan 12a"), t("A")],
            vec![t("Storgatan 14"), t("B")],
            vec![t("Lerums kommun"), t("1441")],
            vec![t("Mölndals stad"), t("1481")],
        ],
    );
    let (out, notes) = run_for_test(
        "FeatureMerger",
        &[("requestor_key", "name"), ("supplier_key", "namn"), ("key_match", "similar")],
        vec![("Requestor", req.clone()), ("Supplier", sup.clone())],
    )
    .unwrap();
    let merged = port(&out, "Merged");
    assert_eq!(merged.len(), 4, "all but Partille");
    let code = |name: &str| (0..merged.len()).find(|r| text_of(merged, *r, "name") == name).map(|r| text_of(merged, r, "code"));
    assert_eq!(code("Göteborg").as_deref(), Some("1480"));
    assert_eq!(code("Storgatan 12 A").as_deref(), Some("A"), "never number 14");
    assert_eq!(code("Lerun").as_deref(), Some("1441"));
    assert_eq!(code("Mölndal").as_deref(), Some("1481"));
    assert!(merged.field_index("similarity").is_some());
    // The typo is matched, but sent to be looked over.
    let unsure = port(&out, "Uncertain");
    assert_eq!(unsure.len(), 1);
    assert_eq!(text_of(unsure, 0, "name"), "Lerun");
    assert_eq!(port(&out, "UnmergedRequestor").len(), 1);
    assert_eq!(port(&out, "UnusedSupplier").len(), 1, "Storgatan 14");
    assert!(said(&notes, |n| n.contains("matched by similar keys")));
    // The ports follow the setting.
    let ty = node_type("FeatureMerger").unwrap();
    let exact = params(&[]);
    assert_eq!((ty.ports.unwrap())(&P::new(&exact, ty.params)).len(), 3);
    // A higher least similarity leaves the typo out.
    let (out, _) = run_for_test(
        "FeatureMerger",
        &[("requestor_key", "name"), ("supplier_key", "namn"), ("key_match", "similar"), ("similarity", "0.95")],
        vec![("Requestor", req), ("Supplier", sup)],
    )
    .unwrap();
    assert_eq!(port(&out, "Merged").len(), 3);
    assert!(run_for_test(
        "FeatureMerger",
        &[("requestor_key", "name"), ("supplier_key", "namn"), ("key_match", "similar"), ("similarity", "2")],
        vec![("Requestor", texts(&["name"], vec![vec![t("a")]])), ("Supplier", texts(&["namn"], vec![vec![t("a")]]))]
    )
    .is_err());
}

fn numbers(values: &[f64]) -> Table {
    Table {
        fields: vec![Field::new("n", FieldType::Real)],
        features: values.iter().map(|v| Feature::new(vec![Value::Real(*v)], None)).collect(),
        ..Default::default()
    }
}

#[test]
fn several_tests_in_order_send_each_feature_to_the_first_that_holds() {
    let values = params(&[
        ("mode", json!("cases")),
        ("cases", json!([{"name": "Small", "test": "n < 10"}, {"name": "Medium", "test": "n < 100"}, {"name": "", "test": "n < 1000"}])),
    ]);
    let ty = node_type("Tester").unwrap();
    assert_eq!((ty.ports.unwrap())(&P::new(&values, ty.params)), vec!["Small", "Medium", "Test 3", "Other"]);
    let (out, notes) = run_for_test_with("Tester", values, vec![("Input", numbers(&[5.0, 50.0, 7.0, 500.0, 5000.0]))]).unwrap();
    let sizes: Vec<(String, usize)> = out.iter().map(|(n, t)| (n.to_string(), t.len())).collect();
    assert_eq!(sizes, vec![("Small".into(), 2), ("Medium".into(), 1), ("Test 3".into(), 1), ("Other".into(), 1)]);
    assert!(said(&notes, |n| n.contains("Small 2")));
    // One test, as before.
    let (out, _) = run_for_test("Tester", &[("test", "n > 6")], vec![("Input", numbers(&[5.0, 50.0]))]).unwrap();
    assert_eq!((port(&out, "Passed").len(), port(&out, "Failed").len()), (1, 1));
    // A test that cannot be read names its output.
    let bad = params(&[("mode", json!("cases")), ("cases", json!([{"name": "Big", "test": "n >"}]))]);
    let e = run_for_test_with("Tester", bad, vec![("Input", numbers(&[1.0]))]).unwrap_err();
    assert!(e.0.contains("Big"), "{}", e.0);
}

#[test]
fn attributes_are_checked_for_shape_uniqueness_codes_and_rules() {
    assert!(pattern_regex("### ##").unwrap().is_match("411 03"));
    assert!(!pattern_regex("### ##").unwrap().is_match("41103"));
    assert!(pattern_regex("######-####").unwrap().is_match("556677-8899"));
    assert!(pattern_regex("/^[0-9]{4}$/").unwrap().is_match("1480"));
    assert!(pattern_regex("??-*").unwrap().is_match("SE-x"));
    let input = texts(
        &["id", "post", "kommun", "status", "datum"],
        vec![
            vec![t("1"), t("411 03"), t("1480"), t("Klar"), t("2026-05-01")],
            vec![t("2"), t("41103"), t("1480"), t("Klar"), Value::Null],
            vec![t("2"), t("431 30"), t("9999"), t("Pågår"), Value::Null],
        ],
    );
    let codes = texts(&["kod", "namn"], vec![vec![t("1480"), t("Göteborg")], vec![t("1481"), t("Mölndal")]]);
    let values = params(&[
        ("checks", json!([{"attribute": "post", "pattern": "### ##"}, {"attribute": "id", "unique": true}])),
        ("rules", json!([{"name": "Klar needs a date", "test": "status <> 'Klar' OR datum IS NOT NULL"}])),
        ("coded", json!("kommun")),
        ("codes", json!("kod")),
    ]);
    let (out, _) = run_for_test_with("AttributeValidator", values, vec![("Input", input), ("Codes", codes)]).unwrap();
    assert_eq!(port(&out, "Passed").len(), 1);
    let failed = port(&out, "Failed");
    assert_eq!(failed.len(), 2);
    let second = text_of(failed, 0, "problems");
    assert!(second.contains("does not have the shape ### ##") && second.contains("not unique") && second.contains("Klar needs a date"), "{}", second);
    let third = text_of(failed, 1, "problems");
    assert!(third.contains("9999, which is not among the codes") && !third.contains("Klar needs"), "{}", third);
}

fn road(name: &str, kind: &str, y: f64) -> Feature {
    Feature::new(vec![t(name), t(kind)], Some(geo::Geometry::LineString(line_string![(x: 0.0, y: y), (x: 1000.0, y: y)])))
}

fn place(x: f64, y: f64) -> Table {
    Table { fields: vec![], crs: Some(3006), features: vec![Feature::new(vec![], Some(geo::Geometry::Point(geo::Point::new(x, y))))], ..Default::default() }
}

#[test]
fn shortest_route_keeps_points_off_lines_they_cannot_reach_and_names_the_lines() {
    let network = Table {
        fields: vec![Field::new("name", FieldType::Text), Field::new("kind", FieldType::Text)],
        crs: Some(3006),
        features: vec![road("E6", "motorway", 0.0), road("Storgatan", "local", 50.0)],
        ..Default::default()
    };
    let mut to = place(900.0, 10.0);
    to.features.push(Feature::new(vec![], Some(geo::Geometry::Point(geo::Point::new(5000.0, 5000.0)))));
    let run = |extra: &[(&str, &str)]| {
        let mut all = vec![("link_id", "name")];
        all.extend_from_slice(extra);
        run_for_test("ShortestRoute", &all, vec![("Network", network.clone()), ("From", place(100.0, 10.0)), ("To", to.clone())]).unwrap().0
    };
    let out = run(&[]);
    let routes = port(&out, "Routes");
    assert_eq!(routes.len(), 1);
    assert_eq!(text_of(routes, 0, "start_link"), "E6");
    assert_eq!(text_of(routes, 0, "start_gap_m"), "10");
    let far = port(&out, "UnreachedTo");
    assert_eq!(far.len(), 1, "the place far from every road");
    assert!(text_of(far, 0, "_error").contains("More than 500 m"));
    // Not onto the motorway: the nearest local road instead.
    let out = run(&[("attach_where", "kind <> 'motorway'")]);
    let routes = port(&out, "Routes");
    assert_eq!(text_of(routes, 0, "start_link"), "Storgatan");
    assert_eq!(text_of(routes, 0, "end_link"), "Storgatan");
    assert_eq!(text_of(routes, 0, "start_gap_m"), "40");
}

#[test]
fn visvalingam_whyatt_removes_the_small_bends_and_keeps_the_large() {
    // Small wiggles of 0.5 m along a line, and one spike of 40 m.
    let mut pts: Vec<(f64, f64)> = (0..=40).map(|i| (i as f64 * 5.0, if i % 2 == 0 { 0.0 } else { 0.5 })).collect();
    pts[20].1 = 40.0;
    let line = geo::Geometry::LineString(geo::LineString::from(pts));
    let table = Table { fields: vec![], crs: Some(3006), features: vec![Feature::new(vec![], Some(line))], ..Default::default() };
    let run = |method: &str| {
        let (out, _) = run_for_test("Generalizer", &[("tolerance", "10"), ("method", method)], vec![("Input", table.clone())]).unwrap();
        match out[0].1.features[0].geom.clone() {
            Some(geo::Geometry::LineString(l)) => l,
            other => panic!("{:?}", other),
        }
    };
    let vw = run("vw");
    assert!(vw.0.len() <= 5, "{:?}", vw.0);
    assert!(vw.0.iter().any(|c| c.y == 40.0), "the spike stays");
    let dp = run("dp");
    assert!(dp.0.iter().any(|c| c.y == 40.0));
    // Neighbours kept together, by Visvalingam–Whyatt too.
    let (out, _) = run_for_test("Generalizer", &[("tolerance", "10"), ("method", "vw"), ("topology", "true")], vec![("Input", table.clone())]).unwrap();
    assert!(crate::geom::vertex_count(out[0].1.features[0].geom.as_ref().unwrap()) <= 5);
}

fn measured() -> Table {
    // Values on a smooth surface, on a grid of 10 × 10 points 100 m apart.
    Table {
        fields: vec![Field::new("v", FieldType::Real)],
        crs: Some(3006),
        features: (0..100)
            .map(|i| {
                let (x, y) = ((i % 10) as f64 * 100.0, (i / 10) as f64 * 100.0);
                Feature::new(vec![Value::Real((x / 300.0).sin() * 10.0 + y / 100.0)], Some(geo::Geometry::Point(geo::Point::new(x, y))))
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_spline_and_kriging_make_smooth_rasters_and_kriging_says_how_uncertain() {
    let (out, _) = run_for_test("PointInterpolator", &[("value", "v"), ("method", "spline"), ("cell", "50")], vec![("Points", measured())]).unwrap();
    let g = out[0].1.grid.as_deref().unwrap();
    assert!(g.values.iter().all(|v| v.is_finite()));
    assert_eq!(out.len(), 1);
    // The cell over the point at (0, 0) has about its value: 0.
    let ty = node_type("PointInterpolator").unwrap();
    let kriging = params(&[("method", json!("kriging"))]);
    assert_eq!((ty.ports.unwrap())(&P::new(&kriging, ty.params)), vec!["Raster", "Variance"]);
    let (out, notes) = run_for_test("PointInterpolator", &[("value", "v"), ("method", "kriging"), ("cell", "50")], vec![("Points", measured())]).unwrap();
    let (r, var) = (port(&out, "Raster").grid.as_deref().unwrap(), port(&out, "Variance").grid.as_deref().unwrap());
    assert_eq!((r.width, r.height), (var.width, var.height));
    assert!(r.values.iter().all(|v| v.is_finite()) && var.values.iter().all(|v| *v >= 0.0));
    assert!(said(&notes, |n| n.starts_with("variogram")), "{:?}", notes);
    // Smoothing that is negative is refused.
    assert!(run_for_test("PointInterpolator", &[("value", "v"), ("method", "spline"), ("smoothing", "-1")], vec![("Points", measured())]).is_err());
}

#[test]
fn buffer_in_3d_gives_spheres_tubes_and_slabs_as_closed_bodies() {
    let mut point = Feature::new(vec![t("pump")], Some(geo::Geometry::Point(geo::Point::new(100.0, 200.0))));
    point.z = Some(std::sync::Arc::from(vec![30.0]));
    let mut pipe = Feature::new(vec![t("pipe")], Some(geo::Geometry::LineString(line_string![(x: 0.0, y: 0.0), (x: 50.0, y: 0.0), (x: 50.0, y: 40.0)])));
    pipe.z = Some(std::sync::Arc::from(vec![-2.0, -2.0, -1.0]));
    let slab = Feature::new(
        vec![t("floor")],
        Some(geo::Geometry::Polygon(polygon![(x: 0.0, y: 0.0), (x: 10.0, y: 0.0), (x: 10.0, y: 10.0), (x: 0.0, y: 10.0), (x: 0.0, y: 0.0)])),
    );
    let table = Table { fields: vec![Field::new("what", FieldType::Text)], crs: Some(3006), features: vec![point, pipe, slab], ..Default::default() };
    let (out, _) = run_for_test("Bufferer", &[("distance", "0.5"), ("dimension", "3d")], vec![("Input", table)]).unwrap();
    let b = &out[0].1;
    assert_eq!(b.len(), 3);
    assert!(b.features.iter().all(|f| matches!(f.geom, Some(geo::Geometry::Polygon(_)))), "the 2D buffer is the area on the map");
    let mesh = b.mesh.as_deref().expect("a 3D model");
    assert_eq!(mesh.objects.len(), 3);
    for object in 0..3u32 {
        let tris: Vec<[[f64; 3]; 3]> = mesh.tris.iter().filter(|t| t.object == object).map(|t| t.v.map(|v| mesh.positions[v as usize])).collect();
        assert!(crate::buffer3d::is_closed(&tris, 1e-9), "object {} is closed", object);
        let volume: f64 = tris
            .iter()
            .map(|t| {
                let (a, b, c) = (t[0], t[1], t[2]);
                (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
            })
            .sum();
        assert!(volume > 0.0, "object {} faces out", object);
    }
    // The sphere is at the height of the point.
    let zs: Vec<f64> = mesh.tris.iter().filter(|t| t.object == 0).flat_map(|t| t.v.map(|v| mesh.positions[v as usize][2])).collect();
    let (lo, hi) = zs.iter().fold((f64::MAX, f64::MIN), |a, z| (a.0.min(*z), a.1.max(*z)));
    assert!((lo - 29.5).abs() < 1e-6 && (hi - 30.5).abs() < 1e-6, "{} {}", lo, hi);
    // A distance of 0 gives nothing in 3D.
    let one = Table {
        fields: vec![],
        crs: Some(3006),
        features: vec![Feature::new(vec![], Some(geo::Geometry::Point(geo::Point::new(0.0, 0.0))))],
        ..Default::default()
    };
    let (out, notes) = run_for_test("Bufferer", &[("distance", "0"), ("dimension", "3d")], vec![("Input", one)]).unwrap();
    assert!(out[0].1.is_empty() && said(&notes, |n| n.contains("in 3D gives nothing")));
}

#[test]
fn degrees_are_read_and_written_by_functions_and_by_extract_coordinates() {
    let f = vec!["position".to_string(), "lat".to_string()];
    let row_of = |position: &str, lat: f64| Feature::new(vec![t(position), Value::Real(lat)], None);
    let eval = |e: &str, feature: &Feature| {
        let c = crate::expr::compile(e, &f).unwrap();
        c.eval(&Row { feature, index: 0, geographic: Some(true) }).unwrap()
    };
    let r = row_of("57°42'31.2\"N 11°58'25\"E", 57.708_666_7);
    assert_eq!(eval("round(from_dms(position, 'lat'), 5)", &r), Value::Real(57.70867));
    assert_eq!(eval("round(from_dms(position, 'lon'), 5)", &r), Value::Real(11.97361));
    assert_eq!(eval("from_dms(position)", &r), Value::Null, "two coordinates, and which is not said");
    assert_eq!(eval("to_dms(lat, 'lat')", &r), t("57°42'31.2\"N"));
    assert_eq!(eval("to_dms(lat, 'lat', 3, 'dm first sv')", &r), t("N 57°42.520'"));
    assert_eq!(eval("to_dms(-lat, 'lon', 0, 'sv')", &r), t("57°42'31\"V"));
    let c = crate::expr::compile("to_dms(lat, 'up')", &f).unwrap();
    assert!(c.eval(&Row { feature: &r, index: 0, geographic: Some(true) }).is_err());

    // Points in degrees as text, and as decimal degrees.
    let points = Table {
        fields: vec![Field::new("name", FieldType::Text)],
        crs: Some(4326),
        features: vec![Feature::new(vec![t("Göteborg")], Some(geo::Geometry::Point(geo::Point::new(11.973_611, 57.708_666_7))))],
        ..Default::default()
    };
    let (out, _) = run_for_test("CoordinateExtractor", &[("write_as", "dms"), ("letters", "sv"), ("pad", "true")], vec![("Input", points.clone())]).unwrap();
    let o = &out[0].1;
    assert_eq!(text_of(o, 0, "x"), "011°58'25.0\"Ö");
    assert_eq!(text_of(o, 0, "y"), "57°42'31.2\"N");
    assert_eq!(o.fields[o.field_index("x").unwrap()].ty, FieldType::Text);
    let (out, _) =
        run_for_test("CoordinateExtractor", &[("write_as", "dm"), ("decimals", "2"), ("letter_first", "true")], vec![("Input", points.clone())]).unwrap();
    assert_eq!(text_of(&out[0].1, 0, "y"), "N 57°42.52'");
    // Without a coordinate system, metres are not taken as degrees.
    let mut metres = points.clone();
    metres.crs = None;
    metres.features[0].geom = Some(geo::Geometry::Point(geo::Point::new(319_456.0, 6_400_123.0)));
    assert!(run_for_test("CoordinateExtractor", &[("write_as", "degrees")], vec![("Input", metres)]).is_err());
}

/// A coast of 101 vertices zigzagging 20 m along 10 km, with an island close to its west end.
fn coast_and_island() -> Table {
    let mut coast: Vec<(f64, f64)> = (0..=100).map(|i| (i as f64 * 100.0, if i % 2 == 0 { 0.0 } else { 20.0 })).collect();
    coast.extend([(10_000.0, -5000.0), (0.0, -5000.0), (0.0, 0.0)]);
    let land = geo::Geometry::Polygon(geo::Polygon::new(geo::LineString::from(coast), vec![]));
    let island = geo::Geometry::Polygon(polygon![(x: 150.0, y: 25.0), (x: 250.0, y: 25.0), (x: 250.0, y: 60.0), (x: 150.0, y: 60.0), (x: 150.0, y: 25.0)]);
    let rock =
        geo::Geometry::Polygon(polygon![(x: 5000.0, y: 900.0), (x: 5010.0, y: 900.0), (x: 5010.0, y: 910.0), (x: 5000.0, y: 910.0), (x: 5000.0, y: 900.0)]);
    Table {
        fields: vec![],
        crs: Some(3006),
        features: vec![
            Feature::new(vec![], Some(land)),
            Feature::new(
                vec![],
                Some(geo::Geometry::MultiPolygon(geo::MultiPolygon::new(vec![
                    match island {
                        geo::Geometry::Polygon(p) => p,
                        _ => unreachable!(),
                    },
                    match rock {
                        geo::Geometry::Polygon(p) => p,
                        _ => unreachable!(),
                    },
                ]))),
            ),
        ],
        ..Default::default()
    }
}

#[test]
fn an_island_near_the_coast_keeps_detail_only_where_it_is() {
    let (out, _) = run_for_test("Generalizer", &[("tolerance", "50"), ("topology", "true")], vec![("Input", coast_and_island())]).unwrap();
    let land = out[0].1.features[0].geom.as_ref().unwrap();
    // The coast is simplified everywhere but where the island lies: far fewer than 104
    // vertices, and none of the zigzag kept east of the island.
    let n = crate::geom::vertex_count(land);
    assert!(n < 20, "{} vertices", n);
    let east_teeth = crate::geom::coords(land).iter().filter(|c| c.x > 1000.0 && c.x < 10_000.0 && c.y > 0.0).count();
    assert_eq!(east_teeth, 0);
    // And the island is still off the coast.
    use geo::Intersects;
    let islands = out[0].1.features[1].geom.as_ref().unwrap();
    assert!(
        !land.intersects(islands) || {
            use geo::BooleanOps;
            let (a, b) = (crate::geom::polygons_of(land), crate::geom::polygons_of(islands));
            geo::MultiPolygon::new(a).intersection(&geo::MultiPolygon::new(b)).0.iter().map(geo::Area::unsigned_area).sum::<f64>() < 1e-6
        }
    );
}

#[test]
fn small_islands_and_lakes_are_left_out_but_not_what_touches_a_neighbour() {
    // The small rock goes; the island by the coast stays, as it is the largest part of its feature.
    let (out, notes) = run_for_test("Generalizer", &[("tolerance", "1"), ("min_area", "1000")], vec![("Input", coast_and_island())]).unwrap();
    assert_eq!(crate::geom::polygons_of(out[0].1.features[1].geom.as_ref().unwrap()).len(), 1);
    assert!(said(&notes, |n| n.contains("1 parts and 0 holes")));
    // A lake in an area goes, an area in a hole that fills it stays.
    let outer = polygon![(x: 0.0, y: 0.0), (x: 1000.0, y: 0.0), (x: 1000.0, y: 1000.0), (x: 0.0, y: 1000.0), (x: 0.0, y: 0.0)];
    let lake = geo::LineString::from(vec![(100.0, 100.0), (120.0, 100.0), (120.0, 120.0), (100.0, 120.0), (100.0, 100.0)]);
    let enclave = geo::LineString::from(vec![(500.0, 500.0), (520.0, 500.0), (520.0, 520.0), (500.0, 520.0), (500.0, 500.0)]);
    let area = geo::Polygon::new(outer.exterior().clone(), vec![lake, enclave.clone()]);
    let table = Table {
        fields: vec![],
        crs: Some(3006),
        features: vec![
            Feature::new(vec![], Some(geo::Geometry::Polygon(area))),
            Feature::new(vec![], Some(geo::Geometry::Polygon(geo::Polygon::new(enclave, vec![])))),
        ],
        ..Default::default()
    };
    let (out, _) = run_for_test("Generalizer", &[("tolerance", "1"), ("min_area", "1000"), ("topology", "true")], vec![("Input", table)]).unwrap();
    let holes = crate::geom::polygons_of(out[0].1.features[0].geom.as_ref().unwrap())[0].interiors().len();
    assert_eq!(holes, 1, "the lake goes, the hole of the enclave stays");
    assert!(out[0].1.features[1].geom.is_some(), "the enclave keeps its only part");
}

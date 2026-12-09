//! Tests of the finer settings of 0.97: the corners and ends of Buffer, keys that match
//! without regard to case, numbers in text sorted by their value, the figures of Aggregate,
//! and outputs that stop or keep a file that is already there.

use super::*;
use crate::model::{Feature, Field, FieldType, Table, Value};
use geo::{line_string, polygon, Area};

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

fn one(g: geo::Geometry<f64>) -> Table {
    Table { fields: vec![], crs: Some(3006), features: vec![Feature::new(vec![], Some(g))], ..Default::default() }
}

fn port<'a>(out: &'a Outputs, name: &str) -> &'a Table {
    &out.iter().find(|o| o.0 == name).unwrap().1
}

#[test]
fn buffers_have_sharp_or_cut_corners_square_ends_and_few_or_many_segments() {
    let square = geo::Geometry::Polygon(polygon![(x: 0.0, y: 0.0), (x: 100.0, y: 0.0), (x: 100.0, y: 100.0), (x: 0.0, y: 100.0), (x: 0.0, y: 0.0)]);
    let area = |params: &[(&str, &str)], g: &geo::Geometry<f64>| {
        let mut all = vec![("distance", "10")];
        all.extend_from_slice(params);
        let (out, _) = run_for_test("Bufferer", &all, vec![("Input", one(g.clone()))]).unwrap();
        out[0].1.features[0].geom.as_ref().unwrap().unsigned_area()
    };
    // Sharp corners: the square grows to 120 × 120. Cut off: less a triangle of 50 at each corner.
    assert!((area(&[("corners", "mitre")], &square) - 14400.0).abs() < 1.0);
    assert!((area(&[("corners", "bevel")], &square) - (14400.0 - 4.0 * 50.0)).abs() < 1.0);
    let round = area(&[], &square);
    assert!(round > 14400.0 - 4.0 * 50.0 && round < 14400.0, "{}", round);
    // A line 100 m long with square ends: 120 × 20.
    let line = geo::Geometry::LineString(line_string![(x: 0.0, y: 0.0), (x: 100.0, y: 0.0)]);
    assert!((area(&[("ends", "square")], &line) - 2400.0).abs() < 1.0);
    // A point with one segment in a quarter circle is a diamond; with 64 nearly a circle.
    let point = geo::Geometry::Point(geo::Point::new(0.0, 0.0));
    assert!((area(&[("segments", "1")], &point) - 200.0).abs() < 1.0, "{}", area(&[("segments", "1")], &point));
    assert!((area(&[("segments", "64")], &point) - std::f64::consts::PI * 100.0).abs() < 0.5);
    assert!(run_for_test("Bufferer", &[("distance", "10"), ("segments", "many")], vec![("Input", one(point))]).is_err());
}

#[test]
fn keys_match_without_regard_to_case_or_spaces_when_told() {
    let req = texts(&["name"], vec![vec![t("Göteborg")], vec![t("Borås ")]]);
    let sup = texts(&["namn", "pop"], vec![vec![t("GÖTEBORG"), t("600000")], vec![t("borås"), t("115000")]]);
    let merged = |how: &str| {
        let (out, _) = run_for_test(
            "FeatureMerger",
            &[("requestor_key", "name"), ("supplier_key", "namn"), ("key_match", how)],
            vec![("Requestor", req.clone()), ("Supplier", sup.clone())],
        )
        .unwrap();
        port(&out, "Merged").len()
    };
    assert_eq!(merged("exact"), 0);
    assert_eq!(merged("case"), 1);
    assert_eq!(merged("trim"), 0);
    assert_eq!(merged("both"), 2);
}

#[test]
fn numbers_in_text_sort_by_their_value_when_asked() {
    let roads = texts(&["name"], ["Väg 10", "väg 2", "Väg 1", "9B", "10A", "Väg 02"].iter().map(|n| vec![t(n)]).collect());
    let sorted = |natural: &str| {
        let mut values = Params::new();
        values.insert("sort_keys".into(), serde_json::json!([["name", "ascending"]]));
        values.insert("natural".into(), serde_json::json!(natural));
        let (out, _) = run_for_test_with("Sorter", values, vec![("Input", roads.clone())]).unwrap();
        out[0].1.features.iter().map(|f| f.attrs[0].to_text()).collect::<Vec<_>>()
    };
    assert_eq!(sorted("true"), ["9B", "10A", "Väg 1", "väg 2", "Väg 02", "Väg 10"]);
    assert_eq!(sorted("false"), ["10A", "9B", "Väg 02", "Väg 1", "Väg 10", "väg 2"]);
}

#[test]
fn aggregate_gives_figures_of_the_attributes() {
    let mut table = Table {
        fields: vec![Field::new("county", FieldType::Text), Field::new("name", FieldType::Text), Field::new("pop", FieldType::Int)],
        crs: Some(3006),
        ..Default::default()
    };
    for (c, n, p, x) in [("A", "Ale", 30, 0.0), ("A", "Alingsås", 40, 1.0), ("A", "Ale", 50, 2.0), ("B", "Bollebygd", 10, 3.0)] {
        table.features.push(Feature::new(vec![t(c), t(n), Value::Int(p)], Some(geo::Geometry::Point(geo::Point::new(x, 0.0)))));
    }
    let (out, _) =
        run_for_test("Aggregator", &[("group_by", "county"), ("figures", "pop: sum, median, p90, max\nname: list, distinct")], vec![("Input", table)]).unwrap();
    let a = &out[0].1;
    let names: Vec<&str> = a.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["county", "pop_sum", "pop_median", "pop_p90", "pop_max", "name_list", "name_distinct"]);
    let row = &a.features[0].attrs;
    assert_eq!(row[1], Value::Real(120.0));
    assert_eq!(row[2], Value::Real(40.0));
    assert!((row[3].as_f64().unwrap() - 48.0).abs() < 1e-9);
    assert_eq!(row[4], Value::Int(50));
    assert_eq!(row[5], t("Ale, Alingsås"));
    assert_eq!(row[6], Value::Int(2));
    assert!(run_for_test("Aggregator", &[("figures", "pop: middle")], vec![("Input", a.clone())]).is_err());
}

#[test]
fn an_output_stops_or_keeps_a_file_that_is_already_there() {
    let dir = std::env::temp_dir().join(format!("og-097-mode-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("towns.csv");
    std::fs::write(&path, "name\nold\n").unwrap();
    let table = texts(&["name"], vec![vec![t("new")]]);
    let file = path.to_string_lossy().into_owned();
    let e = run_for_test("Writer", &[("path", &file), ("mode", "stop")], vec![("Input", table.clone())]).unwrap_err();
    assert!(e.0.contains("already there"), "{}", e.0);
    let (_, notes) = run_for_test("Writer", &[("path", &file), ("mode", "keep")], vec![("Input", table.clone())]).unwrap();
    assert!(notes.info.iter().any(|n| n.contains("kept as it is")), "{:?}", notes);
    assert!(std::fs::read_to_string(&path).unwrap().contains("old"));
    run_for_test("Writer", &[("path", &file)], vec![("Input", table)]).unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().contains("new"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn generalize_rounds_the_corners_when_asked() {
    let square = geo::Geometry::Polygon(polygon![(x: 0.0, y: 0.0), (x: 100.0, y: 0.0), (x: 100.0, y: 100.0), (x: 0.0, y: 100.0), (x: 0.0, y: 0.0)]);
    let shape = |how: &str, topology: &str| {
        let (out, _) =
            run_for_test("Generalizer", &[("tolerance", "1"), ("shape", how), ("topology", topology)], vec![("Input", one(square.clone()))]).unwrap();
        let g = out[0].1.features[0].geom.clone().unwrap();
        (crate::geom::vertex_count(&g), g.unsigned_area())
    };
    let (n, a) = shape("straight", "false");
    assert_eq!((n, a), (5, 10000.0));
    let (n2, a2) = shape("round", "false");
    let (n4, a4) = shape("rounder", "false");
    assert!(n2 > 5 && n4 > n2, "{} {}", n2, n4);
    assert!(a2 < 10000.0 && a4 < a2 && a4 > 8000.0, "{} {}", a2, a4);
    // With neighbours kept together too; a ring alone is one arc and is rounded all round.
    let (n, a) = shape("round", "true");
    assert!(n > 5 && a < 10000.0, "{} {}", n, a);
}

fn shapes(rows: Vec<(&str, geo::Geometry<f64>)>) -> Table {
    Table {
        fields: vec![Field::new("name", FieldType::Text)],
        crs: Some(3006),
        features: rows.into_iter().map(|(n, g)| Feature::new(vec![t(n)], Some(g))).collect(),
        ..Default::default()
    }
}

fn names(t: &Table) -> Vec<String> {
    t.features.iter().map(|f| f.attrs[0].to_text()).collect()
}

fn square(x: f64, y: f64, s: f64) -> geo::Geometry<f64> {
    geo::Geometry::Polygon(polygon![(x: x, y: y), (x: x + s, y: y), (x: x + s, y: y + s), (x: x, y: y + s), (x: x, y: y)])
}

#[test]
fn filter_by_location_passes_each_feature_once_and_adds_nothing() {
    use geo::Point;
    let pt = |n: &'static str, x: f64, y: f64| (n, geo::Geometry::Point(Point::new(x, y)));
    let features = shapes(vec![pt("in a", 5.0, 5.0), pt("in both", 10.0, 5.0), pt("outside", 50.0, 50.0), pt("in b", 15.0, 5.0)]);
    let counties = shapes(vec![("a", square(0.0, 0.0, 10.0)), ("b", square(10.0, 0.0, 10.0))]);
    let run = |params: &[(&str, &str)]| {
        let (out, _) = run_for_test("LocationFilter", params, vec![("Features", features.clone()), ("Filter", counties.clone())]).unwrap();
        (names(port(&out, "Passed")), names(port(&out, "Failed")), port(&out, "Passed").fields.len())
    };
    let (passed, failed, width) = run(&[("relation", "intersects")]);
    assert_eq!(passed, ["in a", "in both", "in b"], "the one on the shared border once");
    assert_eq!(failed, ["outside"]);
    assert_eq!(width, 1, "no attributes are added");
    let (passed, _, _) = run(&[("relation", "disjoint")]);
    assert_eq!(passed, ["outside"]);
    let (passed, _, _) = run(&[("relation", "intersects"), ("invert", "true")]);
    assert_eq!(passed, ["outside"]);
    // A line across both counties lies within neither, but within them together.
    let road = shapes(vec![("road", geo::Geometry::LineString(line_string![(x: 2.0, y: 5.0), (x: 18.0, y: 5.0)]))]);
    let within = |against: &str| {
        let (out, _) =
            run_for_test("LocationFilter", &[("relation", "within"), ("against", against)], vec![("Features", road.clone()), ("Filter", counties.clone())])
                .unwrap();
        port(&out, "Passed").len()
    };
    assert_eq!((within("any"), within("whole")), (0, 1));
    // The same shape.
    let same = shapes(vec![("same", square(0.0, 0.0, 10.0)), ("other", square(1.0, 1.0, 5.0))]);
    let (out, _) = run_for_test("LocationFilter", &[("relation", "equals")], vec![("Features", same), ("Filter", counties.clone())]).unwrap();
    assert_eq!(names(port(&out, "Passed")), ["same"]);
}

#[test]
fn find_nearest_gives_the_nearest_few_in_order() {
    use geo::Point;
    let pt = |n: &'static str, x: f64| (n, geo::Geometry::Point(Point::new(x, 0.0)));
    let base = shapes(vec![pt("home", 0.0)]);
    let schools = shapes(vec![pt("far", 30.0), pt("near", 2.0), pt("middle", 10.0)]);
    let (out, _) = run_for_test("NeighborFinder", &[("count", "2")], vec![("Base", base), ("Candidates", schools)]).unwrap();
    let m = port(&out, "Matched");
    assert_eq!(m.len(), 2);
    let rank = m.field_index("near_rank").unwrap();
    assert_eq!(m.features[0].attrs[rank], Value::Int(1));
    assert_eq!(m.features[1].attrs[rank], Value::Int(2));
    let dist = m.fields.iter().position(|f| f.name.contains("dist")).unwrap();
    assert_eq!((m.features[0].attrs[dist].as_f64(), m.features[1].attrs[dist].as_f64()), (Some(2.0), Some(10.0)));
}

#[test]
fn remove_duplicates_keeps_the_largest_or_the_last() {
    let table = texts(
        &["id", "date"],
        vec![vec![t("1"), t("2024-01-01")], vec![t("1"), t("2026-05-01")], vec![t("2"), t("2025-01-01")], vec![t("1"), t("2025-01-01")]],
    );
    let keep = |params: &[(&str, &str)]| {
        let (out, _) = run_for_test("DuplicateFilter", params, vec![("Input", table.clone())]).unwrap();
        port(&out, "Unique").features.iter().map(|f| f.attrs[1].to_text()).collect::<Vec<_>>()
    };
    assert_eq!(keep(&[("key", "id")]), ["2024-01-01", "2025-01-01"]);
    assert_eq!(keep(&[("key", "id"), ("keep", "largest"), ("keep_by", "date")]), ["2026-05-01", "2025-01-01"]);
    assert_eq!(keep(&[("key", "id"), ("keep", "smallest"), ("keep_by", "date")]), ["2024-01-01", "2025-01-01"]);
    assert_eq!(keep(&[("key", "id"), ("keep", "last")]), ["2025-01-01", "2025-01-01"]);
}

#[test]
fn points_from_x_and_y_get_a_height() {
    let table = texts(&["x", "y", "z"], vec![vec![t("1"), t("2"), t("3,5")], vec![t("4"), t("5"), t("")]]);
    let (out, notes) = run_for_test("PointCreator", &[("x", "x"), ("y", "y"), ("z", "z"), ("crs", "EPSG:3006")], vec![("Input", table)]).unwrap();
    let p = port(&out, "Points");
    assert_eq!(p.features[0].heights().map(|h| h.to_vec()), Some(vec![3.5]));
    assert!(p.features[1].heights().is_none());
    assert!(notes.warnings.iter().any(|w| w.contains("flat")), "{:?}", notes);
}

#[test]
fn split_areas_with_lines_cuts_where_a_line_runs_across() {
    let field = shapes(vec![("field", square(0.0, 0.0, 10.0)), ("untouched", square(20.0, 0.0, 5.0))]);
    let road = shapes(vec![
        ("road", geo::Geometry::LineString(line_string![(x: 5.0, y: -1.0), (x: 5.0, y: 11.0)])),
        ("stub", geo::Geometry::LineString(line_string![(x: 21.0, y: 2.0), (x: 22.0, y: 2.0)])),
    ]);
    let (out, _) = run_for_test("AreaSplitter", &[("part", "part")], vec![("Areas", field), ("Lines", road)]).unwrap();
    let a = port(&out, "Areas");
    assert_eq!(names(a), ["field", "field", "untouched"]);
    let areas: Vec<f64> = a.features.iter().map(|f| f.geom.as_ref().unwrap().unsigned_area()).collect();
    assert!((areas[0] - 50.0).abs() < 1e-6 && (areas[1] - 50.0).abs() < 1e-6, "{:?}", areas);
    assert!((areas[2] - 25.0).abs() < 1e-6, "a line that does not run across leaves it whole");
    let part = a.field_index("part").unwrap();
    assert_eq!(a.features[1].attrs[part], Value::Int(2));
}

#[test]
fn line_crossings_with_the_attributes_of_both() {
    let roads = shapes(vec![
        ("E20", geo::Geometry::LineString(line_string![(x: 0.0, y: 5.0), (x: 20.0, y: 5.0)])),
        ("Rv40", geo::Geometry::LineString(line_string![(x: 0.0, y: 8.0), (x: 20.0, y: 8.0)])),
    ]);
    let rivers = shapes(vec![("Säveån", geo::Geometry::LineString(line_string![(x: 10.0, y: 0.0), (x: 10.0, y: 20.0)]))]);
    let (out, _) = run_for_test("LineIntersector", &[], vec![("Lines", roads.clone()), ("Other", rivers)]).unwrap();
    let p = port(&out, "Points");
    assert_eq!(p.len(), 2);
    assert_eq!(p.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["name", "other_name"]);
    assert_eq!(p.features[0].attrs[1], t("Säveån"));
    // With each other: the two roads never cross.
    let (out, _) = run_for_test("LineIntersector", &[], vec![("Lines", roads)]).unwrap();
    assert_eq!(port(&out, "Points").len(), 0);
}

#[test]
fn add_vertices_sample_and_random_points() {
    let line = one(geo::Geometry::LineString(line_string![(x: 0.0, y: 0.0), (x: 100.0, y: 0.0)]));
    let (out, _) = run_for_test("Densifier", &[("distance", "10")], vec![("Input", line)]).unwrap();
    assert_eq!(crate::geom::vertex_count(out[0].1.features[0].geom.as_ref().unwrap()), 11);

    let rows = texts(&["n"], (0..100).map(|i| vec![t(&i.to_string())]).collect());
    let take = |params: &[(&str, &str)]| {
        let (out, _) = run_for_test("RandomSampler", params, vec![("Input", rows.clone())]).unwrap();
        (port(&out, "Sample").features.iter().map(|f| f.attrs[0].to_text()).collect::<Vec<_>>(), port(&out, "Rest").len())
    };
    let (a, rest) = take(&[("how", "count"), ("value", "10"), ("seed", "7")]);
    assert_eq!((a.len(), rest), (10, 90));
    assert_eq!(take(&[("how", "count"), ("value", "10"), ("seed", "7")]).0, a, "the same seed takes the same");
    let nums: Vec<i64> = a.iter().map(|s| s.parse().unwrap()).collect();
    assert!(nums.windows(2).all(|w| w[0] < w[1]), "the order is kept");
    assert_eq!(take(&[("how", "percent"), ("value", "25")]).0.len(), 25);
    assert_eq!(take(&[("how", "every"), ("value", "20")]).0, ["0", "20", "40", "60", "80"]);

    let mut areas = shapes(vec![("a", square(0.0, 0.0, 10.0)), ("b", square(100.0, 0.0, 10.0))]);
    areas.fields.push(Field::new("people", FieldType::Int));
    areas.features[0].attrs.push(Value::Int(30));
    areas.features[1].attrs.push(Value::Int(5));
    let (out, _) = run_for_test("RandomPointsInArea", &[("count_from", "people")], vec![("Areas", areas)]).unwrap();
    let p = port(&out, "Points");
    assert_eq!(p.len(), 35);
    use geo::Contains;
    assert!(p
        .features
        .iter()
        .filter(|f| f.attrs[0] == t("b"))
        .all(|f| matches!(square(100.0, 0.0, 10.0), geo::Geometry::Polygon(ref s) if s.contains(f.geom.as_ref().unwrap()))));
    assert_eq!(p.features[29].attrs[2], Value::Int(30));
}

#[test]
fn contour_lines_can_be_smoothed() {
    let p = node_type("ContourGenerator").map(|t| t.params.iter().any(|p| p.key == "smooth"));
    assert_eq!(p, Some(true));
}

#[test]
fn lines_are_split_every_so_many_metres_or_in_equal_parts() {
    use geo::{Euclidean, Length};
    // An L of 250 m: 150 east, then 100 north.
    let l = geo::Geometry::LineString(line_string![(x: 0.0, y: 0.0), (x: 150.0, y: 0.0), (x: 150.0, y: 100.0)]);
    let lengths = |params: &[(&str, &str)]| -> Vec<f64> {
        let (out, _) = run_for_test("LineSplitter", params, vec![("Lines", one(l.clone()))]).unwrap();
        port(&out, "Lines")
            .features
            .iter()
            .map(|f| match f.geom.as_ref().unwrap() {
                geo::Geometry::LineString(p) => (Euclidean.length(p) * 1000.0).round() / 1000.0,
                _ => panic!(),
            })
            .collect()
    };
    // Pieces of 100 m from the start, across the corner; the last is what is left.
    assert_eq!(lengths(&[("at", "length"), ("length", "100")]), [100.0, 100.0, 50.0]);
    // A length that goes up in the line a whole number of times leaves no piece of nothing.
    assert_eq!(lengths(&[("at", "length"), ("length", "125")]), [125.0, 125.0]);
    assert_eq!(lengths(&[("at", "parts"), ("pieces", "4")]), [62.5, 62.5, 62.5, 62.5]);
    let (out, _) = run_for_test("LineSplitter", &[("at", "parts"), ("pieces", "2"), ("part", "part")], vec![("Lines", one(l.clone()))]).unwrap();
    let lines = port(&out, "Lines");
    let at = lines.field_index("part").unwrap();
    assert_eq!(lines.features.iter().map(|f| f.attrs[at].clone()).collect::<Vec<_>>(), [Value::Int(1), Value::Int(2)]);
    // The second half begins halfway, 125 m along the first leg.
    match lines.features[1].geom.as_ref().unwrap() {
        geo::Geometry::LineString(p) => assert_eq!((p.0[0].x, p.0[0].y), (125.0, 0.0)),
        _ => panic!(),
    }
    assert!(run_for_test("LineSplitter", &[("at", "length"), ("length", "0")], vec![("Lines", one(l))]).is_err());
}

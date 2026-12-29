//! Tests of version 0.97.6.

use super::*;

/// A model laid out once is laid out the same again, so that Tidy the layout in the Model
/// menu does nothing to a model where nothing lies over anything else.
#[test]
fn a_model_laid_out_twice_is_laid_out_as_once() {
    let mut models = Vec::new();
    super::tests0975::models_in(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples"), &mut models);
    for path in models {
        let mut ws = crate::run::Workspace::load(&path).unwrap();
        crate::tidy::tidy(&mut ws).unwrap();
        let once = ws.to_json();
        crate::tidy::tidy(&mut ws).unwrap();
        assert_eq!(ws.to_json(), once, "{}", path.display());
    }
}

/// OpenFreeMap is a background map without settings, of vector tiles, for Draw map too, and
/// what leaves the computer says where it goes.
#[test]
fn openfreemap_is_built_in() {
    let m = crate::basemap::find("openfreemap").unwrap();
    assert_eq!((m.name.as_str(), m.kind.as_str()), ("OpenFreeMap", "vector"));
    assert_eq!(crate::basemap::find("OpenFreeMap").unwrap().url, "https://tiles.openfreemap.org/planet");
    assert!(m.attribution.contains("OpenStreetMap"));
    assert_eq!(crate::basemap::find("osm").unwrap().kind, "xyz");
    assert!(super::map::BASEMAPS.iter().any(|b| b.0 == "openfreemap"));
    let ws = crate::run::Workspace::from_json(
        r#"{"format": "ographis/1", "nodes": [{"id": "m", "type": "MapRenderer", "x": 0, "y": 0, "params": {"background": "map", "basemap": "openfreemap"}}], "edges": []}"#,
    )
    .unwrap();
    let hosts: Vec<String> = crate::outbound::of(&ws).into_iter().map(|d| d.host).collect();
    assert_eq!(hosts, ["tiles.openfreemap.org"]);
}

/// Maps side by side have the background map or picture under each of them, are in the order
/// asked for, and a legend that would be alone in a row of its own goes in a band under them.
#[test]
fn maps_side_by_side_have_their_background_and_order() {
    use crate::model::{Feature, Field, FieldType, Table, Value};
    let square = |x: f64| {
        geo::Geometry::Polygon(geo::Polygon::new(geo::LineString::from(vec![(x, 0.0), (x + 100.0, 0.0), (x + 100.0, 100.0), (x, 100.0), (x, 0.0)]), vec![]))
    };
    // Tuesday to the west, Sunday to the east; Tuesday first, though Sunday comes first by name.
    let t = Table {
        fields: vec![Field::new("occasion", FieldType::Text)],
        crs: Some(3006),
        features: vec![
            Feature::new(vec![Value::Text("Tuesday".into())], Some(square(0.0))),
            Feature::new(vec![Value::Text("Sunday".into())], Some(square(300.0))),
        ],
        ..Default::default()
    };
    let dir = std::env::temp_dir().join(format!("og-multiples-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let picture = dir.join("green.png");
    image::RgbaImage::from_pixel(64, 16, image::Rgba([40, 160, 60, 255])).save(&picture).unwrap();
    let p: Params = [
        ("width", serde_json::json!("1000")),
        ("margin", serde_json::json!("2")),
        ("background", serde_json::json!("picture")),
        ("background_picture", serde_json::json!(picture.to_string_lossy())),
        ("multiples_by", serde_json::json!("occasion")),
        ("multiples_columns", serde_json::json!("2")),
        ("multiples_order", serde_json::json!("data")),
        ("legend", serde_json::json!("bottom-right")),
        ("title", serde_json::json!("Two occasions")),
        ("subtitle", serde_json::json!("A line under the title")),
        ("layers", serde_json::json!([{"from": "test:Layers", "name": "Zones", "fill": "#ff0000", "stroke": "none"}])),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let (out, notes) = run_for_test_with("MapRenderer", p, vec![("Layers", t)]).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!notes.warnings.iter().any(|w| w.contains("background")), "{:?}", notes.warnings);
    let img = out.iter().find(|o| o.0 == "Map").unwrap().1.image.as_ref().unwrap().clone();
    let px = |x: usize, y: usize| [img.rgba[(y * img.width + x) * 4], img.rgba[(y * img.width + x) * 4 + 1], img.rgba[(y * img.width + x) * 4 + 2]];
    // A row through the middle of the maps: find where red and green are.
    let red = |c: [u8; 3]| c[0] > 200 && c[1] < 80;
    let green = |c: [u8; 3]| c[1] > 120 && c[0] < 90;
    let row = (0..img.height).find(|&y| (0..img.width).filter(|&x| red(px(x, y))).count() > 20).expect("a row with a zone");
    let reds: Vec<usize> = (0..img.width).filter(|&x| red(px(x, row))).collect();
    let (half, w) = (img.width / 2, img.width);
    // In the left map the zone is at its west end, in the right map at its east end.
    assert!(reds.iter().any(|&x| x < w / 8) && reds.iter().any(|&x| x > w * 7 / 8), "{:?}", (reds.first(), reds.last()));
    assert!(!reds.iter().any(|&x| x > w * 3 / 8 && x < half), "the left map has only Tuesday, to the west");
    // The picture is under both maps.
    assert!(green(px(w / 4, row)) && green(px(w * 3 / 4, row)), "{:?} {:?}", px(w / 4, row), px(w * 3 / 4, row));
    // One row of maps and the legend under it: not a second row as high as the maps.
    let map_rows: Vec<usize> = (0..img.height).filter(|&y| green(px(w / 4, y))).collect();
    let map_h = map_rows.last().unwrap() - map_rows.first().unwrap();
    assert!(img.height < map_rows.last().unwrap() + map_h, "{} {:?}", img.height, (map_rows.first(), map_rows.last()));
    // The line under the title is above the maps, and not on them.
    assert!(*map_rows.first().unwrap() > 60, "{:?}", map_rows.first());
}

/// A tool with nothing on the stream it works on says nothing about the features on its other
/// ports, such as Join by location with every feature of Features joined before it: a model
/// that catches what an earlier join missed then runs without a warning.
#[test]
fn nothing_on_the_main_port_is_not_a_warning() {
    let ws = crate::run::Workspace::from_json(
        r#"{"format": "ographis/1", "nodes": [
            {"id": "point", "type": "FeatureCreator", "x": 0, "y": 0, "params": {"kind": "point", "coordinates": "5 5", "crs": "3006"}},
            {"id": "area", "type": "FeatureCreator", "x": 0, "y": 200, "params": {"kind": "polygon", "coordinates": "0 0 10 0 10 10 0 10 0 0", "crs": "3006"}},
            {"id": "first", "type": "SpatialJoiner", "x": 300, "y": 0, "params": {"relation": "within", "prefix": "area_"}},
            {"id": "again", "type": "SpatialJoiner", "x": 600, "y": 0, "params": {"relation": "near", "distance": "100", "prefix": "area_"}}],
          "edges": [{"from": ["point", "Output"], "to": ["first", "Features"]}, {"from": ["area", "Output"], "to": ["first", "Join"]},
                    {"from": ["first", "Unjoined"], "to": ["again", "Features"]}, {"from": ["area", "Output"], "to": ["again", "Join"]}]}"#,
    )
    .unwrap();
    let result = crate::run::run(&ws, None, &std::env::temp_dir());
    assert_eq!(result.output("first", "Joined").unwrap().count(), 1);
    assert_eq!(result.warnings, 0, "{:?}", result.log.iter().map(|l| &l.msg).collect::<Vec<_>>());
}

/// Gather in grid cells: points in squares that start at multiples of the size, a cell for each
/// group on a border, the count and the sum, and the middle weighed by the people.
#[test]
fn points_are_gathered_in_squares_with_a_weighed_middle() {
    use crate::model::{Feature, Field, FieldType, Table, Value};
    let mut table =
        Table { fields: vec![Field::new("municipality", FieldType::Text), Field::new("people", FieldType::Int)], crs: Some(3006), ..Default::default() };
    let t = |s: &str| Value::Text(s.into());
    for (m, p, x, y) in [("A", 30, 100.0, 100.0), ("A", 10, 900.0, 500.0), ("B", 5, 500.0, 500.0), ("A", 7, 2500.0, 1500.0)] {
        table.features.push(Feature::new(vec![t(m), Value::Int(p)], Some(geo::Geometry::Point(geo::Point::new(x, y)))));
    }
    let params = [("size", "1000"), ("group_by", "municipality"), ("figures", "people: sum"), ("weight", "people")];
    let (out, notes) = crate::nodes::run_for_test("GridAggregator", &params, vec![("Input", table.clone())]).unwrap();
    assert!(notes.warnings.is_empty(), "{:?}", notes.warnings);
    let cells = &out.iter().find(|o| o.0 == "Cells").unwrap().1;
    let names: Vec<&str> = cells.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["municipality", "cell", "count", "people_sum", "middle_x", "middle_y"]);
    // South to north, then west to east; A and B share a square but get a cell each.
    let rows: Vec<(String, String, i64)> =
        cells.features.iter().map(|f| (f.attrs[0].to_text(), f.attrs[1].to_text(), f.attrs[2].as_f64().unwrap() as i64)).collect();
    assert_eq!(rows, [("A".into(), "0_0".into(), 2), ("B".into(), "0_0".into(), 1), ("A".into(), "2000_1000".into(), 1)]);
    let a = &cells.features[0];
    assert_eq!(a.attrs[3].as_f64(), Some(40.0));
    assert_eq!((a.attrs[4].as_f64().unwrap(), a.attrs[5].as_f64().unwrap()), (300.0, 200.0), "weighed: (30·100 + 10·900) / 40");
    use geo::BoundingRect;
    let b = a.geom.as_ref().unwrap().bounding_rect().unwrap();
    assert_eq!((b.min().x, b.min().y, b.max().x, b.max().y), (0.0, 0.0, 1000.0, 1000.0));
    let middles = &out.iter().find(|o| o.0 == "Middles").unwrap().1;
    assert_eq!(middles.features[0].geom, Some(geo::Geometry::Point(geo::Point::new(300.0, 200.0))));
    // Hexagons: each point lies in the hexagon of its cell, and points close together share one.
    let mut many = Table { fields: vec![Field::new("people", FieldType::Int)], crs: Some(3006), ..Default::default() };
    for k in 0..400 {
        let (x, y) = ((k * 37 % 997) as f64 * 7.3, (k * 53 % 991) as f64 * 6.1);
        many.features.push(Feature::new(vec![Value::Int(1)], Some(geo::Geometry::Point(geo::Point::new(x, y)))));
    }
    let (out, _) = crate::nodes::run_for_test("GridAggregator", &[("size", "800"), ("shape", "hexagon")], vec![("Input", many.clone())]).unwrap();
    let cells = &out.iter().find(|o| o.0 == "Cells").unwrap().1;
    let total: i64 = cells.features.iter().map(|f| f.attrs[1].as_f64().unwrap() as i64).sum();
    assert_eq!(total, 400, "every point in one cell");
    use geo::Contains;
    for f in &many.features {
        let Some(geo::Geometry::Point(pt)) = f.geom else { unreachable!() };
        let holding = cells.features.iter().filter(|c| matches!(&c.geom, Some(geo::Geometry::Polygon(h)) if h.contains(&pt))).count();
        assert!(holding <= 1, "a point in more than one hexagon");
    }
    let inside = many
        .features
        .iter()
        .filter(|f| {
            let Some(geo::Geometry::Point(pt)) = f.geom else { return false };
            cells.features.iter().any(|c| matches!(&c.geom, Some(geo::Geometry::Polygon(h)) if h.contains(&pt)))
        })
        .count();
    assert_eq!(inside, 400, "each point lies in the hexagon of its cell");
}

/// A junction gathers wires: what comes in on its wires goes out as it is, all together, to
/// as many tools as are connected; and it is drawn small, without words.
#[test]
fn a_junction_passes_on_what_its_wires_bring() {
    let ws = crate::run::Workspace::from_json(
        r#"{"format": "ographis/1", "nodes": [
            {"id": "a", "type": "FeatureCreator", "x": 0, "y": 0, "params": {"kind": "point", "coordinates": "1 1", "crs": "3006", "name": "A"}},
            {"id": "b", "type": "FeatureCreator", "x": 0, "y": 200, "params": {"kind": "point", "coordinates": "2 2", "crs": "3006", "name": "B"}},
            {"id": "gather", "type": "Junction", "x": 300, "y": 100},
            {"id": "first", "type": "Sorter", "x": 500, "y": 0, "params": {"sort_keys": [["name", "descending"]]}},
            {"id": "second", "type": "Counter", "x": 500, "y": 200}],
          "edges": [{"from": ["a", "Output"], "to": ["gather", "Input"]}, {"from": ["b", "Output"], "to": ["gather", "Input"]},
                    {"from": ["gather", "Output"], "to": ["first", "Input"]}, {"from": ["gather", "Output"], "to": ["second", "Input"]}]}"#,
    )
    .unwrap();
    let result = crate::run::run(&ws, None, &std::env::temp_dir());
    assert_eq!(result.warnings, 0, "{:?}", result.log.iter().map(|l| &l.msg).collect::<Vec<_>>());
    let out = result.output("gather", "Output").unwrap();
    assert_eq!(out.count(), 2);
    let sorted = result.output("first", "Sorted").unwrap();
    let k = sorted.field_index("name").unwrap();
    assert_eq!(sorted.features.iter().map(|f| f.attrs[k].to_text()).collect::<Vec<_>>(), ["B", "A"]);
    assert!(result.output("second", "Output").is_some_and(|t| t.count() == 2));
    let boxes = crate::modelpic::boxes(&ws).unwrap();
    let junction = boxes.iter().find(|b| b.0 == "gather").unwrap().1;
    let sorter = boxes.iter().find(|b| b.0 == "first").unwrap().1;
    assert!(junction[2] < 40.0 && junction[3] < 40.0, "small: {:?}", junction);
    assert!(sorter[2] > 80.0);
    assert!(crate::modelpic::draw(&ws, 1.0).is_ok());
}

/// A layer of a map keeps its settings when its wire is led through a junction: the stream
/// is still that of the tool it comes from. A junction that gathers several wires is a layer
/// of its own.
#[test]
fn a_layer_led_through_a_junction_keeps_its_settings() {
    let model = |via: &str| {
        format!(
            r#"{{"format": "ographis/1", "nodes": [
            {{"id": "a", "type": "FeatureCreator", "x": 0, "y": 0, "params": {{"kind": "point", "coordinates": "1 1", "crs": "3006"}}}},
            {{"id": "b", "type": "FeatureCreator", "x": 0, "y": 200, "params": {{"kind": "point", "coordinates": "2 2", "crs": "3006"}}}},
            {{"id": "j1", "type": "Junction", "x": 200, "y": 0}},
            {{"id": "j2", "type": "Junction", "x": 300, "y": 0}},
            {{"id": "map", "type": "MapRenderer", "x": 500, "y": 0, "params": {{"width": "200", "layers": [
                {{"from": "a:Output", "show": false}}, {{"from": "b:Output", "show": false}}]}}}}],
          "edges": [{{"from": ["a", "Output"], "to": ["j1", "Input"]}}, {{"from": ["j1", "Output"], "to": ["j2", "Input"]}},
                    {via}
                    {{"from": ["b", "Output"], "to": ["map", "Layers"]}}]}}"#
        )
    };
    // Through two junctions, a is still a, and hidden as its row says: so is every layer.
    let ws = crate::run::Workspace::from_json(&model(r#"{"from": ["j2", "Output"], "to": ["map", "Layers"]},"#)).unwrap();
    let result = crate::run::run(&ws, None, &std::env::temp_dir());
    assert!(result.log.iter().any(|l| l.msg.contains("Every layer is hidden")), "{:?}", result.log.iter().map(|l| &l.msg).collect::<Vec<_>>());
    // A junction with two wires in is a stream of its own, drawn in the default look.
    let ws =
        crate::run::Workspace::from_json(&model(r#"{"from": ["b", "Output"], "to": ["j2", "Input"]}, {"from": ["j2", "Output"], "to": ["map", "Layers"]},"#))
            .unwrap();
    let result = crate::run::run(&ws, None, &std::env::temp_dir());
    assert!(result.output("map", "Map").is_some(), "{:?}", result.log.iter().map(|l| &l.msg).collect::<Vec<_>>());
}

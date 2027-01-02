//! Tests of what came in 0.97.5: the way of least cost in Cost distance, made-up terrain,
//! degrees and minutes in the edge of a map, names of icons in the legend, the settings of
//! old maps kept in a model, and the warning of og check about an opacity from 0 to 1.

use super::*;
use crate::model::{Feature, Field, FieldType, Grid, Table, Value};
use geo::Geometry;

fn port<'a>(out: &'a Outputs, name: &str) -> &'a Table {
    &out.iter().find(|o| o.0 == name).unwrap_or_else(|| panic!("no port {}", name)).1
}

fn places(points: &[(f64, f64, &str)]) -> Table {
    Table {
        fields: vec![Field::new("name", FieldType::Text)],
        crs: Some(3006),
        features: points.iter().map(|(x, y, n)| Feature::new(vec![Value::Text(n.to_string())], Some(Geometry::Point(geo::Point::new(*x, *y))))).collect(),
        ..Default::default()
    }
}

#[test]
fn cost_distance_finds_the_way_of_least_cost_around_what_cannot_be_crossed() {
    // Ten by ten cells of 10 m, a wall down the middle with a gap at the bottom.
    let (w, h) = (10usize, 10usize);
    let mut values = vec![1.0f32; w * h];
    for r in 0..8 {
        values[r * w + 5] = f32::NAN;
    }
    let cost =
        Grid { width: w, height: h, values, geotransform: [0.0, 10.0, 0.0, 100.0, 0.0, -10.0], crs: Some(3006), bands: Vec::new(), meta: Default::default() };
    let from = places(&[(15.0, 95.0, "Start")]);
    // One place on the other side of the wall, one off the raster.
    let to = places(&[(85.0, 95.0, "Goal"), (500.0, 500.0, "Away")]);
    let (out, notes) = run_for_test("CostDistance", &[], vec![("Cost", cost.into_table()), ("From", from), ("To", to)]).unwrap();
    let paths = port(&out, "Paths");
    assert_eq!(paths.features.len(), 1);
    assert!(notes.warnings.iter().any(|n| n.contains("1 of the places on To")), "{:?}", notes.warnings);
    let Some(Geometry::LineString(l)) = &paths.features[0].geom else { panic!("not a line") };
    // It starts at the start, goes down through the gap and ends at the goal.
    assert_eq!(l.0.first().map(|c| (c.x, c.y)), Some((15.0, 95.0)));
    assert_eq!(l.0.last().map(|c| (c.x, c.y)), Some((85.0, 95.0)));
    assert!(l.0.iter().any(|c| c.x == 55.0 && c.y < 25.0), "{:?}", l.0);
    // Straight runs are one segment: far fewer points than cells passed.
    assert!(l.0.len() < 8, "{:?}", l.0);
    let k = paths.field_index("cost").unwrap();
    assert!(paths.features[0].attrs[k].as_f64().unwrap() > 140.0);
    assert_eq!(paths.features[0].attrs[paths.field_index("name").unwrap()].to_text(), "Goal");
    // A start on an empty cell starts beside it.
    let from = places(&[(55.0, 95.0, "On the wall")]);
    let cost = Grid {
        values: {
            let mut v = vec![1.0f32; w * h];
            v[5] = f32::NAN;
            v
        },
        ..Grid {
            width: w,
            height: h,
            values: Vec::new(),
            geotransform: [0.0, 10.0, 0.0, 100.0, 0.0, -10.0],
            crs: Some(3006),
            bands: Vec::new(),
            meta: Default::default(),
        }
    };
    let (out, _) = run_for_test("CostDistance", &[], vec![("Cost", cost.into_table()), ("From", from), ("To", places(&[(95.0, 5.0, "Corner")]))]).unwrap();
    assert_eq!(port(&out, "Paths").features.len(), 1);
}

#[test]
fn made_up_terrain_is_the_same_for_the_same_seed_and_an_island_has_sea_around_it() {
    let island = |seed: &str| {
        let (out, notes) = run_for_test(
            "TerrainMaker",
            &[("bbox", "0, 0, 6000, 4000"), ("crs", "EPSG:3006"), ("cell", "50"), ("shape", "island"), ("height", "500"), ("seed", seed)],
            vec![],
        )
        .unwrap();
        assert!(notes.info.iter().any(|n| n.contains("120 × 80 cells")), "{:?}", notes.info);
        port(&out, "Raster").grid.as_ref().unwrap().as_ref().clone()
    };
    let a = island("7");
    assert_eq!((a.width, a.height), (120, 80));
    assert_eq!(a.values, island("7").values);
    assert_ne!(a.values, island("8").values);
    let (lo, hi) = a.range().unwrap();
    assert!(lo < 0.0 && (400.0..=520.0).contains(&hi), "{} to {}", lo, hi);
    // The edges are sea, the middle land.
    let edge: Vec<f32> = (0..a.width).map(|c| a.values[c]).chain((0..a.width).map(|c| a.values[(a.height - 1) * a.width + c])).collect();
    assert!(edge.iter().filter(|v| **v < 0.0).count() > edge.len() * 9 / 10);
    assert!(a.values[40 * a.width + 60] > 0.0);
    // Degrees are refused.
    assert!(run_for_test("TerrainMaker", &[("bbox", "11, 57, 12, 58"), ("crs", "EPSG:4326")], vec![]).is_err());
}

#[test]
fn degrees_are_written_with_minutes_and_seconds_where_the_lines_need_them() {
    assert_eq!(map::minutes_text(5.25, 0.25), "5°15′");
    assert_eq!(map::minutes_text(6.0, 0.25), "6°");
    assert_eq!(map::minutes_text(5.125, 0.125), "5°7′30″");
    assert_eq!(map::minutes_text(57.5, 0.5), "57°30′");
}

#[test]
fn icons_get_names_of_their_own_in_the_legend() {
    let spec = crate::mapdraw::IconSpec {
        name: String::new(),
        by: "symbol".into(),
        style: String::new(),
        names: "castle=City, religious-christian = Town\nvillage=".into(),
    };
    assert_eq!(spec.legend_name("castle"), "City");
    assert_eq!(spec.legend_name("religious-christian"), "Town");
    // Without a name, or with an empty one, the value itself.
    assert_eq!(spec.legend_name("village"), "village");
    assert_eq!(spec.legend_name("harbor"), "harbor");
}

#[test]
fn the_settings_of_old_maps_are_kept_in_the_model() {
    let mut p = Params::new();
    p.insert(
        "layers".into(),
        serde_json::json!([
            {"from": "roses:Output", "compass": "both", "compass_lines": 16, "size": 200},
            {"from": "heights:Output", "raster": "molehills", "raster_above": 250},
            {"from": "towns:Output", "icon_by": "symbol", "icon_names": "castle=City", "label": "name", "label_font": "fonts/Old.ttf"}
        ]),
    );
    let rows = map_layers(&p);
    assert_eq!((rows[0].style.compass.as_str(), rows[0].style.compass_lines), ("both", 16));
    assert_eq!(rows[1].raster.above, Some(250.0));
    assert_eq!(rows[2].icon.names, "castle=City");
    assert_eq!(rows[2].labels.font, "fonts/Old.ttf");
    let back = map_layers_json(&rows);
    assert_eq!(back[0]["compass"], "both");
    assert_eq!(back[0]["compass_lines"], 16);
    assert_eq!(back[1]["raster_above"], 250.0);
    assert_eq!(back[2]["icon_names"], "castle=City");
    assert_eq!(back[2]["label_font"], "fonts/Old.ttf");
}

#[test]
fn og_check_warns_about_an_opacity_from_0_to_1() {
    let found = crate::reference::check(
        r##"{"nodes": [{"id": "map", "type": "MapRenderer", "params": {"layers": [
        {"from": "forest:Output", "fill": "#b9c08e", "opacity": 0.9}, {"from": "lakes:Output", "opacity": 85}]}}], "edges": []}"##,
    );
    let warned: Vec<&str> = found.iter().filter(|f| f.message.contains("opacity")).map(|f| f.message.as_str()).collect();
    assert_eq!(warned.len(), 1, "{:?}", warned);
    assert!(warned[0].contains("Did you mean 90?"), "{}", warned[0]);
    assert!(found.iter().all(|f| !f.error));
}

#[test]
fn a_raster_is_drawn_only_above_a_value() {
    // Heights 0 to the west, 100 to the east: only the east half is drawn.
    let (w, h) = (20usize, 10usize);
    let values = (0..w * h).map(|i| if i % w < 10 { 0.0 } else { 100.0 }).collect();
    let g =
        Grid { width: w, height: h, values, geotransform: [0.0, 10.0, 0.0, 100.0, 0.0, -10.0], crs: Some(3006), bands: Vec::new(), meta: Default::default() };
    let p: Params = [
        ("width", serde_json::json!("200")),
        ("margin", serde_json::json!("0")),
        ("background", serde_json::json!("#ffffff")),
        ("layers", serde_json::json!([{"from": "test:Layers", "raster": "ramp", "raster_min": 0, "raster_max": 100, "raster_above": 0}])),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let (out, _) = run_for_test_with("MapRenderer", p, vec![("Layers", g.into_table())]).unwrap();
    let img = port(&out, "Map").image.as_ref().unwrap().clone();
    let px = |x: usize, y: usize| &img.rgba[(y * img.width + x) * 4..(y * img.width + x) * 4 + 3];
    assert_eq!(px(30, 50), &[255, 255, 255], "the west is not drawn");
    assert_ne!(px(170, 50), &[255, 255, 255], "the east is");
}

#[test]
fn an_inset_can_be_a_rectangle_of_the_map() {
    assert_eq!(map::rectangle_of("2632600, 1154800, 2637600, 1160800"), Some([2632600.0, 1154800.0, 2637600.0, 1160800.0]));
    assert_eq!(map::rectangle_of("10 20 30 40"), Some([10.0, 20.0, 30.0, 40.0]));
    // An expression, or a rectangle the wrong way round, is not one.
    assert_eq!(map::rectangle_of("name = 'Mürren'"), None);
    assert_eq!(map::rectangle_of("30, 20, 10, 40"), None);
}

#[test]
fn the_settings_of_geological_maps_are_kept_in_the_model() {
    let mut p = Params::new();
    p.insert(
        "layers".into(),
        serde_json::json!([
            {"from": "rocks:Output", "color_by": "unit", "ramp": "own", "color_values": [["", "none", "MESOZOIC"], ["J1", "#42aed0", "Early Jurassic"], ["other", "#cccccc"]]},
            {"from": "faults:Output", "dash": "thrust", "extrude_by": "height", "extrude_shadow": true, "waterlines_in": true},
            {"from": "streets:Output", "label": "name", "label_size_min": 7, "label_unique": 90, "label_weight": 600}
        ]),
    );
    let rows = map_layers(&p);
    let own = &rows[0].theme.own;
    assert_eq!(own.len(), 3);
    assert_eq!(own[0].colour[3], 0, "a heading has no colour");
    assert_eq!(own[1].key, crate::thematic::ClassKey::Value("J1".into()));
    assert_eq!(own[2].key, crate::thematic::ClassKey::Other);
    assert!(rows[1].style.extrude_shadow && rows[1].style.waterlines_in && rows[1].style.dash == "thrust");
    assert_eq!((rows[2].labels.size_min, rows[2].labels.unique, rows[2].labels.weight), (7.0, 90.0, 600.0));
    let back = map_layers_json(&rows);
    assert_eq!(back[0]["color_values"][0], serde_json::json!(["", "none", "MESOZOIC"]));
    assert_eq!(back[0]["color_values"][1], serde_json::json!(["J1", "#42aed0", "Early Jurassic"]));
    assert_eq!(back[0]["color_values"][2], serde_json::json!(["other", "#cccccc"]));
    assert_eq!(back[1]["extrude_by"], "height");
    assert_eq!(back[2]["label_unique"], 90.0);
}

#[test]
fn a_profile_is_coloured_by_the_areas_it_crosses() {
    let mut rocks = Table { fields: vec![Field::new("unit", FieldType::Text)], crs: Some(27700), ..Default::default() };
    for (x0, x1, u) in [(0.0, 400.0, "Ale"), (400.0, 1000.0, "J1")] {
        rocks.features.push(Feature::new(vec![Value::Text(u.into())], Some(Geometry::Polygon(geo::Rect::new((x0, 0.0), (x1, 100.0)).to_polygon()))));
    }
    let style = crate::mapdraw::LayerStyle { fill: Some([200, 200, 200, 255]), ..Default::default() };
    let spec = crate::thematic::ThemeSpec {
        color_by: "unit".into(),
        ramp: "own".into(),
        own: vec![
            crate::thematic::OwnClass { key: crate::thematic::ClassKey::Value("Ale".into()), colour: [240, 4, 127, 255], label: String::new() },
            crate::thematic::OwnClass { key: crate::thematic::ClassKey::Value("J1".into()), colour: [66, 174, 208, 255], label: String::new() },
        ],
        ..Default::default()
    };
    let theme = crate::thematic::prepare(&rocks, &style, &spec).unwrap();
    let line = geo::LineString::from(vec![(0.0, 50.0), (1000.0, 50.0)]);
    let bands = super::map::bands_along(&rocks, &style, Some(&theme), &line, 1000.0);
    assert_eq!(bands.len(), 2, "{:?}", bands);
    assert_eq!((bands[0].2, bands[0].3.as_str()), ([240, 4, 127, 255], "Ale"));
    assert!((bands[0].1 - 400.0).abs() < 2.0 && (bands[1].1 - 1000.0).abs() < 1e-6);
    assert_eq!(bands[1].3, "J1");
}

/// Every model under a folder, and the folders in it.
pub(super) fn models_in(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            models_in(&path, out);
        } else if path.extension().is_some_and(|e| e == "ographis") {
            out.push(path);
        }
    }
}

#[test]
fn no_example_has_anything_over_anything_on_its_canvas() {
    let mut models = Vec::new();
    models_in(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples"), &mut models);
    assert!(models.len() > 100, "{}", models.len());
    for path in models {
        let ws = crate::run::Workspace::load(&path).unwrap();
        let over = crate::tidy::overlaps(&ws).unwrap();
        assert!(over.is_empty(), "in {}: {:?}. og tidy lays a model out", path.display(), over);
    }
}

#[test]
fn a_model_laid_out_keeps_its_order_and_its_groups() {
    // Three nodes in a row, the middle one with a long comment, so near that they cover each
    // other; a group around the first two and a note above them.
    let mut ws = crate::run::Workspace::from_json(
        r#"{"format": "ographis/1", "nodes": [
            {"id": "a", "type": "Tester", "x": 0, "y": 100, "params": {"test": "kind = 'house' AND height > 10 AND name IS NOT NULL"}},
            {"id": "b", "type": "Tester", "x": 60, "y": 110, "comment": "A comment of many words, which is wrapped at the width of its node"},
            {"id": "c", "type": "Tester", "x": 120, "y": 100},
            {"id": "d", "type": "Tester", "x": 0, "y": 160}],
          "edges": [{"from": ["a", "Passed"], "to": ["b", "Input"]}, {"from": ["b", "Passed"], "to": ["c", "Input"]}],
          "groups": [{"name": "First", "x": -20, "y": 40, "w": 200, "h": 240}],
          "notes": [{"text": "What the model does", "x": 0, "y": -200}]}"#,
    )
    .unwrap();
    assert!(!crate::tidy::overlaps(&ws).unwrap().is_empty());
    crate::tidy::tidy(&mut ws).unwrap();
    assert_eq!(crate::tidy::overlaps(&ws).unwrap(), Vec::<(String, String)>::new());
    let at = |id: &str| ws.nodes.iter().find(|n| n.id == id).map(|n| (n.x, n.y)).unwrap();
    // The columns in their order, the first row in line, and d under a.
    assert!(at("a").0 < at("b").0 && at("b").0 < at("c").0, "{:?}", ws.nodes);
    assert_eq!(at("a").1, at("c").1);
    assert!(at("d").0 == at("a").0 && at("d").1 > at("a").1);
    // The group still holds a and d, which were in it, and the note stays above them all.
    let g = &ws.groups[0];
    for id in ["a", "d"] {
        let (x, y) = at(id);
        assert!(x > g.x && y > g.y && x < g.x + g.w && y < g.y + g.h, "{} {:?}", id, g);
    }
    assert!(ws.notes[0].y < at("a").1 - 100.0);
}

#[test]
fn a_short_comment_is_no_wider_than_its_words() {
    let ws = crate::run::Workspace::from_json(
        r#"{"format": "ographis/1", "nodes": [
            {"id": "a", "type": "Tester", "x": 0, "y": 0, "comment": "Its name"},
            {"id": "b", "type": "Tester", "x": 0, "y": 400,
             "comment": "A comment of many words, which is wrapped at the width of its node and fills it"}],
          "edges": []}"#,
    )
    .unwrap();
    let boxes = crate::modelpic::boxes(&ws).unwrap();
    let short = boxes[0].2.unwrap();
    assert!(short[2] < 80.0, "{:?}", short);
    let wide = boxes[1].2.unwrap();
    assert!(wide[2] > 150.0 && wide[2] <= boxes[1].1[2].max(170.0), "{:?}", wide);
}

#[test]
fn tiles_with_cells_wider_than_high_are_put_together_without_losing_rows() {
    // Two tiles in degrees as in the far north: cells twice as wide as high, each row its
    // own height, as a slope.
    let tile = |x0: f64| crate::model::Grid {
        bands: Vec::new(),
        meta: Default::default(),
        width: 4,
        height: 6,
        values: (0..24).map(|i| (i / 4) as f32).collect(),
        geotransform: [x0, 0.5, 0.0, 68.0, 0.0, -0.25],
        crs: Some(4326),
    };
    let (a, b) = (tile(12.0), tile(14.0));
    let g = crate::model::Grid::mosaic(&[&a, &b], 1_000_000).unwrap();
    assert_eq!((g.width, g.height), (8, 6));
    assert_eq!(g.cell_size(), (0.5, 0.25));
    // Every row of the tiles is there, in order.
    let column: Vec<f32> = (0..6).map(|r| g.values[r * 8 + 5]).collect();
    assert_eq!(column, vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
}

#[test]
fn a_scene_looks_at_the_point_it_is_given() {
    // A terrain of 40 by 40 cells with a hill in one corner.
    let (w, h) = (40usize, 40usize);
    let values: Vec<f32> = (0..w * h)
        .map(|i| {
            let (c, r) = ((i % w) as f32, (i / w) as f32);
            (300.0 - ((c - 8.0).powi(2) + (r - 8.0).powi(2)) * 4.0).max(0.0)
        })
        .collect();
    let terrain = || Grid {
        width: w,
        height: h,
        values: values.clone(),
        geotransform: [0.0, 10.0, 0.0, 400.0, 0.0, -10.0],
        crs: Some(3006),
        bands: Vec::new(),
        meta: Default::default(),
    };
    let render = |aim: &str| {
        let mut params = vec![("width", "64"), ("height", "40"), ("quality", "4"), ("denoise", "false"), ("zoom", "300")];
        if !aim.is_empty() {
            params.push(("aim", aim));
        }
        run_for_test("SceneRenderer", &params, vec![("Terrain", terrain().into_table())])
            .map(|(out, _)| port(&out, "Image").image.as_deref().unwrap().rgba.clone())
    };
    let middle = render("").unwrap();
    let hill = render("85 315").unwrap();
    assert_ne!(middle, hill, "looking at the hill shows another picture than looking at the middle");
    let wrong = render("the hill").unwrap_err();
    assert!(wrong.0.contains("Look at"), "{}", wrong.0);
}

#[test]
fn a_node_made_wider_on_the_canvas_is_as_wide_in_the_picture_of_the_model() {
    let ws = |width: &str| {
        crate::run::Workspace::from_json(&format!(
            r#"{{"format": "ographis/1", "nodes": [{{"id": "a", "type": "Tester", "x": 0, "y": 0{},
                "params": {{"test": "kind = 'house' AND height > 10 AND name IS NOT NULL AND floors >= 3 AND roof IN ('gable', 'hipped')"}}}}], "edges": []}}"#,
            width
        ))
        .unwrap()
    };
    let plain = crate::modelpic::boxes(&ws("")).unwrap()[0].1;
    let wide = crate::modelpic::boxes(&ws(r#", "width": 420"#)).unwrap()[0].1;
    assert!(wide[2] >= 436.0, "as wide as given, with the margins: {:?}", wide);
    assert!(wide[3] < plain[3], "the settings on fewer lines: {:?} {:?}", plain, wide);
    // And kept when the model is written again.
    assert!(ws(r#", "width": 420"#).to_json().contains("\"width\": 420"));
}

#[test]
fn connections_that_cross_are_told_and_parted_by_the_order_of_the_ports() {
    // The area to clip by comes from above and the features from below, into a Clipper whose
    // first input is Clipper: the two connections cross, until the ports are turned around.
    let model = |order: &str| {
        crate::run::Workspace::from_json(&format!(
            r#"{{"format": "ographis/1", "nodes": [
                {{"id": "area", "type": "FeatureCreator", "x": 0, "y": 0}},
                {{"id": "roads", "type": "FeatureCreator", "x": 0, "y": 300}},
                {{"id": "clip", "type": "Clipper", "x": 400, "y": 150, "params": {{{}}}}}],
              "edges": [{{"from": ["roads", "Output"], "to": ["clip", "Clipper"]}}, {{"from": ["area", "Output"], "to": ["clip", "Clippee"]}}]}}"#,
            order
        ))
        .unwrap()
    };
    let crossed = crate::tidy::crossings(&model("")).unwrap();
    assert_eq!(crossed.len(), 1, "{:?}", crossed);
    assert!(crossed[0].0.contains("roads:Output → clip:Clipper"), "{:?}", crossed);
    let parted = model(r#""_port_order": {"in": ["Clippee", "Clipper"]}"#);
    assert!(crate::tidy::crossings(&parted).unwrap().is_empty());
    // A connection drawn under a node it does not belong to is told too.
    let under = crate::run::Workspace::from_json(
        r#"{"format": "ographis/1", "nodes": [
            {"id": "a", "type": "Tester", "x": 0, "y": 0},
            {"id": "b", "type": "Tester", "x": 300, "y": 0},
            {"id": "c", "type": "Tester", "x": 600, "y": 0}],
          "edges": [{"from": ["a", "Passed"], "to": ["c", "Input"]}]}"#,
    )
    .unwrap();
    assert_eq!(crate::tidy::hidden_wires(&under).unwrap(), vec![("a:Passed → c:Input".to_string(), "b".to_string())]);
}

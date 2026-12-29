//! What came in 0.97.0.

use crate::common::*;
use eframe::egui;
use og_gui::App;

/// A call is picked from the description of an API, and HTTP request is filled in with it.
#[test]
fn a_call_from_an_api_description_fills_in_http_request() {
    let dir = example_copy();
    std::fs::write(
        dir.join("api.json"),
        r#"{"openapi": "3.0.0", "info": {"title": "Towns"}, "servers": [{"url": "https://api.example.se/v1"}],
            "paths": {"/towns/{code}": {"get": {"summary": "One town", "parameters": [{"name": "code", "in": "path", "required": true}],
            "responses": {"200": {"content": {"application/json": {}}}}}}}}"#,
    )
    .unwrap();
    std::fs::write(dir.join("api.ographis"), r#"{"format": "ographis/1", "nodes": [{"id": "web", "type": "HttpCaller", "x": 0, "y": 0, "params": {}}]}"#)
        .unwrap();
    let mut app = App::new();
    app.load(&dir.join("api.ographis")).unwrap();
    app.map.set_tile_source(NO_TILES);
    let mut h = harness_for(app, egui::Theme::Light);
    h.state_mut().focus_node("web");
    h.run_steps(3);
    h.get_by_label("From an API description…").click();
    h.run_steps(3);
    h.state_mut().api_pick.as_mut().expect("the window is open").source = dir.join("api.json").to_string_lossy().into_owned();
    h.run_steps(2);
    h.get_by_label("Read").click();
    for _ in 0..50 {
        h.run_steps(2);
        if h.state().api_pick.as_ref().is_some_and(|p| p.got.is_some() || p.error.is_some()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    h.run_steps(3);
    assert!(h.query_by_label("/towns/{code}").is_some(), "the calls are listed");
    shot(&mut h, "0970-api-description");
    h.get_by_label("Use").click();
    h.run_steps(3);
    let param = |h: &Harness<'_, App>, key: &str| h.state().snarl.nodes().find(|n| n.id == "web").and_then(|n| n.params.get(key).cloned()).unwrap_or_default();
    assert_eq!(param(&h, "url"), "'https://api.example.se/v1/towns/' || code");
    assert_eq!(param(&h, "headers"), "Accept: application/json");
    assert!(h.state().api_pick.is_none(), "the window closes");
}

/// What leaves the computer is listed host by host, and Offline is shown while runs are offline.
#[test]
fn what_leaves_the_computer_is_listed_and_offline_is_shown() {
    let dir = example_copy();
    std::fs::write(
        dir.join("out.ographis"),
        r#"{"format": "ographis/1", "nodes": [{"id": "web", "type": "HttpCaller", "name": "Towns", "x": 0, "y": 0, "params": {"url": "https://api.example.se/v1/towns"}},
            {"id": "local", "type": "Reader", "x": 0, "y": 200, "params": {"path": "places.geojson"}}]}"#,
    )
    .unwrap();
    let mut app = App::new();
    app.load(&dir.join("out.ographis")).unwrap();
    app.map.set_tile_source(NO_TILES);
    let mut h = harness_for(app, egui::Theme::Light);
    h.run_steps(3);
    h.state_mut().outbound_open = true;
    h.run_steps(3);
    assert!(h.query_by_label("api.example.se").is_some());
    // Once on the canvas and once in the list, as a link to the node.
    assert!(h.query_all_by_label("Towns").count() >= 2);
    shot(&mut h, "0970-what-leaves");
    h.get_by_label("Close").click();
    h.run_steps(2);
    assert!(h.query_by_label("Offline").is_none());
    og_engine::web::set_offline(true);
    h.run_steps(3);
    let shown = h.query_by_label("Offline").is_some();
    og_engine::web::set_offline(false);
    assert!(shown, "the bar says that runs are offline");
}

/// The theme is light from the start, and dark or as the system when the settings say so, at
/// once (0.97.3).
#[test]
fn the_theme_follows_the_settings() {
    let mut h = harness(egui::Theme::Light, NO_TILES);
    h.run_steps(3);
    assert!(!h.ctx.global_style().visuals.dark_mode, "light from the start");
    h.state_mut().settings.other.insert("theme".into(), serde_json::json!("dark"));
    h.run_steps(3);
    assert!(h.ctx.global_style().visuals.dark_mode, "dark when chosen");
    assert_eq!(h.ctx.options(|o| o.theme_preference), egui::ThemePreference::Dark);
    shot(&mut h, "0973-dark-canvas");
    h.state_mut().open_settings();
    h.run_steps(3);
    assert!(h.query_by_label("Theme").is_some(), "the choice is under General");
    shot(&mut h, "0973-dark-settings");
    h.state_mut().settings_window = None;
    h.state_mut().open_help(Some("Bufferer"));
    h.run_steps(5);
    shot(&mut h, "0973-dark-help");
    h.state_mut().settings.other.insert("theme".into(), serde_json::json!("system"));
    h.run_steps(3);
    assert_eq!(h.ctx.options(|o| o.theme_preference), egui::ThemePreference::System);
    h.state_mut().settings.other.insert("theme".into(), serde_json::json!("light"));
    h.run_steps(3);
    assert!(!h.ctx.global_style().visuals.dark_mode, "light again");
}

#[test]
fn nothing_lies_over_anything_on_the_canvas_of_an_example() {
    // The models the tests have their own copies of are left out: those are made to be clicked.
    let fixtures: Vec<String> = std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/models"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let mut names = Vec::new();
    for dir in ["", "apis/"] {
        for entry in std::fs::read_dir(root().join("examples").join(dir)).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".ographis") && !fixtures.contains(&name) {
                names.push(format!("{}{}", dir, name));
            }
        }
    }
    assert!(names.len() > 100, "{}", names.len());
    names.sort();
    for name in names {
        let mut h = harness_with(&name, egui::Theme::Light, NO_TILES);
        h.state_mut().fit_to_view();
        h.run_steps(8);
        let ids: Vec<String> = h.state().workspace().nodes.iter().map(|n| n.id.clone()).collect();
        let mut boxes = Vec::new();
        for id in &ids {
            boxes.push((id.clone(), h.state().node_rect(id).unwrap_or_else(|| panic!("{}: {} was not drawn", name, id))));
            if let Some(c) = h.state().comment_rect(id) {
                boxes.push((format!("the comment of {}", id), c));
            }
        }
        for (k, (a, ra)) in boxes.iter().enumerate() {
            for (b, rb) in &boxes[k + 1..] {
                assert!(!ra.shrink(0.5).intersects(rb.shrink(0.5)), "in {}, {} lies over {}: {:?} {:?}", name, a, b, ra, rb);
            }
        }
        if name == "bruges_live.ographis" {
            shot(&mut h, "0975-bruges-apart");
        }
        // Each model was opened in a copy of the examples of its own, which is not needed after.
        let copy =
            h.state().path.clone().and_then(|p| {
                p.ancestors().find(|a| a.file_name().is_some_and(|n| n.to_string_lossy().starts_with("og-gui-examples-"))).map(|a| a.to_path_buf())
            });
        drop(h);
        if let Some(dir) = copy {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[test]
fn a_node_is_made_wider_or_narrower_by_its_right_edge() {
    let mut h = harness(egui::Theme::Light, NO_TILES);
    h.run_steps(4);
    let id = graph_id(&h, "towns");
    let node = h.state().snarl[id].id.clone();
    h.state_mut().snarl[id]
        .params
        .insert("test".into(), serde_json::Value::String("population > 10000 AND name IS NOT NULL AND kommun IN ('Borås', 'Alingsås', 'Vänersborg')".into()));
    h.run_steps(4);
    let before = h.state().node_rect(&node).unwrap();
    // Dragged out to the right by 120 points on the screen, from just outside the edge.
    let at = h.state().graph_to_screen(egui::pos2(before.right() + 3.0, before.center().y + 10.0));
    drag(&mut h, at, at + egui::vec2(120.0, 0.0), egui::PointerButton::Primary);
    h.run_steps(4);
    let wider = h.state().node_rect(&node).unwrap();
    assert!(wider.width() > before.width() + 40.0, "{:?} {:?}", before, wider);
    shot(&mut h, "0975-wider-node");
    // Kept in the model, and given back when it is opened.
    let w = h.state().workspace().nodes.iter().find(|n| n.id == node).and_then(|n| n.width).unwrap();
    assert!(w > 168.0, "{}", w);
    // The menu of the node lets it be as wide as it needs again.
    let at = h.state().graph_to_screen(egui::pos2(wider.left() + 30.0, wider.top() + 8.0));
    right_click_at(&mut h, at);
    h.run_steps(3);
    h.get_by_label("As wide as it needs").click();
    h.run_steps(4);
    assert!(h.state().workspace().nodes.iter().find(|n| n.id == node).unwrap().width.is_none());
}

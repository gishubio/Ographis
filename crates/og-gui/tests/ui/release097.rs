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

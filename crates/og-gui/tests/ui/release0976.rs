//! Tests of version 0.97.6: the layout tidied from the Model menu.

use crate::common::*;
use eframe::egui;

#[test]
fn the_model_menu_tidies_the_layout_and_undo_puts_it_back() {
    let mut h = harness(egui::Theme::Light, NO_TILES);
    h.run_steps(4);
    // Two nodes put on top of each other.
    let ids: Vec<String> = h.state().workspace().nodes.iter().map(|n| n.id.clone()).collect();
    let (a, b) = (ids[0].clone(), ids[1].clone());
    let (na, nb) = (graph_id(&h, &a), graph_id(&h, &b));
    let at = h.state().snarl.get_node_info(na).unwrap().pos;
    h.state_mut().snarl.get_node_info_mut(nb).unwrap().pos = at + egui::vec2(10.0, 10.0);
    h.run_steps(4);
    let before = h.state().workspace();
    assert!(!og_engine::tidy::overlaps(&before).unwrap().is_empty(), "the two nodes lie over each other");
    h.get_by_label("Model").click();
    h.run_steps(3);
    h.get_by_label("Tidy the layout").click();
    h.run_steps(4);
    let after = h.state().workspace();
    assert!(og_engine::tidy::overlaps(&after).unwrap().is_empty(), "{:?}", og_engine::tidy::overlaps(&after));
    // On the canvas too, as it is drawn.
    let (ra, rb) = (h.state().node_rect(&a).unwrap(), h.state().node_rect(&b).unwrap());
    assert!(!ra.intersects(rb), "{:?} {:?}", ra, rb);
    assert!(h.state().message().unwrap_or_default().starts_with("Laid out"), "{:?}", h.state().message());
    // Only the places changed: the same nodes, settings and wires.
    assert_eq!(before.nodes.len(), after.nodes.len());
    assert_eq!(before.edges.len(), after.edges.len());
    for (x, y) in before.nodes.iter().zip(&after.nodes) {
        assert_eq!((&x.id, &x.params), (&y.id, &y.params));
    }
    shot(&mut h, "0976-tidied");
    // One step to undo.
    h.state_mut().undo();
    h.run_steps(4);
    let back = h.state().workspace();
    let place = |ws: &og_engine::run::Workspace, id: &str| ws.nodes.iter().find(|n| n.id == id).map(|n| (n.x, n.y)).unwrap();
    assert_eq!(place(&back, &b), place(&before, &b));
    // A model where nothing lies over anything else is left as it is.
    h.state_mut().redo();
    h.run_steps(4);
    let tidy = h.state().workspace().to_json();
    h.state_mut().tidy_layout();
    h.run_steps(3);
    assert_eq!(h.state().workspace().to_json(), tidy);
    assert_eq!(h.state().message(), Some("Nothing lies over anything else, so nothing was moved."));
}

/// A server of vector tiles as OpenFreeMap: a TileJSON at /planet, and the same made-up tile
/// at every place, for the tiles of level 10 and above that pictures are drawn from.
fn vector_tile_server() -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (kept, here) = (asked.clone(), base.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (kept, here) = (kept.clone(), here.clone());
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                if reader.read_line(&mut first).unwrap_or(0) == 0 {
                    return;
                }
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                }
                let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                kept.lock().unwrap().push(path.clone());
                let body = if path == "/planet" {
                    format!(r#"{{"tilejson":"3.0.0","tiles":["{}/t/{{z}}/{{x}}/{{y}}.pbf"],"maxzoom":14}}"#, here).into_bytes()
                } else {
                    og_engine::vectorbase::made_up_tile()
                };
                let mut s = stream;
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            });
        }
    });
    (base, asked)
}

#[test]
fn openfreemap_is_a_background_map_and_vector_tiles_are_drawn_under_the_map() {
    let (url, asked) = vector_tile_server();
    let mut h = harness(egui::Theme::Light, NO_TILES);
    h.state_mut().settings.maps.push(og_engine::settings::BackgroundMap {
        name: "Vector tiles".into(),
        kind: "vector".into(),
        url: format!("{}/planet", url),
        attribution: "© The made-up tiles".into(),
        ..Default::default()
    });
    h.state_mut().run_blocking();
    h.state_mut().focus_node("areas_sweref");
    settle(&mut h);
    // OpenFreeMap is in the list under the map, beside OpenStreetMap and one's own.
    let combo = h.get_by_value("OpenStreetMap").rect().center();
    click_at(&mut h, combo);
    h.run_steps(2);
    assert!(h.query_by_label("OpenFreeMap").is_some(), "OpenFreeMap is built in");
    click_text(&mut h, "Vector tiles", 0, false);
    for _ in 0..6 {
        settle(&mut h);
    }
    assert_eq!(h.state().map.background.as_deref(), Some("Vector tiles"));
    assert!(h.state().map.shows_tiles(), "the tiles are drawn, so the map is laid over them");
    let asked = asked.lock().unwrap().clone();
    assert_eq!(asked.first().map(String::as_str), Some("/planet"), "{:?}", asked);
    assert!(asked.iter().any(|p| p.starts_with("/t/") && p.ends_with(".pbf")), "{:?}", asked);
    shot(&mut h, "0976-vector-background");
    // The map to start with can be OpenFreeMap.
    let mut s = h.state().settings.clone();
    s.other.insert("default_background".into(), serde_json::json!("openfreemap"));
    assert_eq!(og_gui::settings::default_background(&s), "openfreemap");
}

/// A junction on the canvas: small, without words, its two ports side by side, and what
/// passes is shown by a click on its output.
#[test]
fn a_junction_is_small_and_passes_on_what_comes_in() {
    let dir = scratch("junction");
    std::fs::write(
        dir.join("junction.ographis"),
        r#"{"format": "ographis/1", "nodes": [
            {"id": "a", "type": "FeatureCreator", "x": 40, "y": 60, "params": {"kind": "point", "coordinates": "1 1", "crs": "3006", "name": "A"}},
            {"id": "b", "type": "FeatureCreator", "x": 40, "y": 260, "params": {"kind": "point", "coordinates": "2 2", "crs": "3006", "name": "B"}},
            {"id": "gather", "type": "Junction", "x": 320, "y": 190},
            {"id": "first", "type": "Sorter", "x": 480, "y": 60, "params": {"sort_keys": [["name", "descending"]]}},
            {"id": "second", "type": "Counter", "x": 480, "y": 300}],
          "edges": [{"from": ["a", "Output"], "to": ["gather", "Input"]}, {"from": ["b", "Output"], "to": ["gather", "Input"]},
                    {"from": ["gather", "Output"], "to": ["first", "Input"]}, {"from": ["gather", "Output"], "to": ["second", "Input"]}]}"#,
    )
    .unwrap();
    let mut app = App::new();
    app.load(&dir.join("junction.ographis")).unwrap();
    app.map.set_tile_source(NO_TILES);
    let mut h = harness_for(app, egui::Theme::Light);
    h.run_steps(6);
    let ctx = h.ctx.clone();
    h.state_mut().run(&ctx);
    wait_for_run(&mut h);
    h.run_steps(4);
    let r = h.state().node_rect("gather").unwrap();
    let sorter = h.state().node_rect("first").unwrap();
    assert!(r.width() < 60.0 && r.height() < 50.0, "small: {:?}", r);
    assert!(sorter.width() > r.width() * 2.0);
    assert!(h.state().result.as_ref().unwrap().nodes["gather"].outputs["Output"].count() == 2);
    shot(&mut h, "0976-junction");
    // A click on its output, beside the right edge under the strip, shows what passes.
    let o = h.state().graph_to_screen(egui::pos2(r.right() - 17.0, r.bottom() - 9.0));
    click_at(&mut h, o);
    h.run_steps(4);
    assert_eq!(h.state().view.node.as_deref(), Some("gather"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Folding a node in with the arrow in its header is a step of its own: Ctrl+Z folds it out
/// again, Ctrl+Y in, and a change made after it is undone without touching the fold. The
/// wheel takes the canvas out to a tenth, to see the whole of a large model.
#[test]
fn folding_a_node_is_undone_and_redone_and_the_canvas_zooms_far_out() {
    let mut h = harness_with("lines.ographis", egui::Theme::Light, NO_TILES);
    h.run_steps(6);
    let id = h.state().workspace().nodes[0].id.clone();
    let open = |h: &Harness<'_, App>| h.state().workspace().nodes.iter().find(|n| n.id == id).is_some_and(|n| !n.collapsed);
    assert!(open(&h));
    let r = h.state().node_rect(&id).unwrap();
    // The arrow sits first in the header.
    let arrow = h.state().graph_to_screen(egui::pos2(r.left() + 14.0, r.top() + 13.0));
    click_at(&mut h, arrow);
    h.run_steps(6);
    assert!(!open(&h), "folded in by the arrow");
    assert!(h.state().can_undo());
    // A change after the fold: a node moved.
    let other = h.state().workspace().nodes[1].id.clone();
    let before = h.state().node_rect(&other).unwrap();
    let grip = h.state().graph_to_screen(egui::pos2(before.center().x, before.top() + 12.0));
    drag(&mut h, grip, grip + egui::vec2(60.0, 40.0), egui::PointerButton::Primary);
    h.run_steps(6);
    let moved = |h: &Harness<'_, App>| (h.state().node_rect(&other).unwrap().min - before.min).length() > 20.0;
    assert!(moved(&h));
    h.state_mut().undo();
    h.run_steps(4);
    assert!(!moved(&h) && !open(&h), "the move is undone, the fold stays");
    h.state_mut().undo();
    h.run_steps(4);
    assert!(open(&h), "then the fold is undone");
    h.state_mut().redo();
    h.run_steps(4);
    assert!(!open(&h), "and done again");
    h.state_mut().redo();
    h.run_steps(4);
    assert!(moved(&h) && !open(&h));

    // Far out: below the third the canvas stopped at before.
    let at = h.state().canvas_rect().center();
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(2);
    for _ in 0..40 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -120.0),
            phase: egui::TouchPhase::Move,
            modifiers: Default::default(),
        });
        h.run_steps(1);
    }
    h.run_steps(6);
    let scale = h.state().canvas_scale();
    assert!((0.099..0.15).contains(&scale), "zoomed out to {}", scale);
    shot(&mut h, "0976-zoomed-far-out");
}

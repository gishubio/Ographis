//! The pictures of before and after on the help pages of tools: each tool run on the data of
//! the examples, and what goes in and what comes out drawn as maps of the same extent.
//! The cases are in help_pictures.json beside this file. They are made again by hand, when a
//! tool or the drawing of maps changes:
//!
//!     cargo test -p og-gdal --test help_pictures -- --ignored
//!
//! (OG_PICTURES_ONLY=Bufferer,Clipper makes only those) and written to
//! crates/og-gui/assets/help, where the program takes them from.
//!
//! A case names the tool, the files it reads from the examples, helper nodes that pick or
//! prepare what goes in, the settings of the tool, which stream goes into which port, and
//! the layers of the two maps: each a stream as "node:Port", a style by name, and an opacity
//! if not full. Both maps get every stream of the case, those they do not show unseen, so
//! that the extent is the same.

use og_engine::{run, Workspace};
use og_gdal::GdalBackend;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// The styles of the layers, by name: what goes in in blue and green, what comes out in
/// orange and red, and a second stream out in purple.
fn style(name: &str) -> Value {
    let v = match name {
        "line" => json!({"stroke": "#4a6fa5", "width": 2}),
        "thin" => json!({"stroke": "#4a6fa5", "width": 1}),
        "area" => json!({"fill": "#dfe7d0", "stroke": "#6b8f47", "width": 1}),
        "frame" => json!({"fill": "none", "stroke": "#6b8f47", "width": 1.5, "dash": "dashed"}),
        "point" => json!({"fill": "#4a6fa5", "stroke": "#ffffff", "width": 1, "size": 9}),
        "other_point" => json!({"fill": "#6b8f47", "stroke": "#ffffff", "width": 1, "size": 9}),
        "other_line" => json!({"stroke": "#6b8f47", "width": 2}),
        "result_area" => json!({"fill": "#f3c98b", "stroke": "#b9770e", "width": 1.2}),
        "result_line" => json!({"stroke": "#c0392b", "width": 2}),
        "result_point" => json!({"fill": "#c0392b", "stroke": "#ffffff", "width": 1, "size": 9}),
        "second_area" => json!({"fill": "#d7c4e6", "stroke": "#7d3c98", "width": 1.2}),
        "second_line" => json!({"stroke": "#7d3c98", "width": 2}),
        "second_point" => json!({"fill": "#7d3c98", "stroke": "#ffffff", "width": 1, "size": 9}),
        "raster" | "" => json!({}),
        // Heights in the colours of a map, and how much in those of heat.
        "heights" => json!({"raster_ramp": "terrain"}),
        "heat" => json!({"raster_ramp": "heat"}),
        // Each feature in the colour of an attribute, so that parts that touch are told
        // apart: "parts_area:name".
        other if other.starts_with("parts_area:") => {
            json!({"color_by": &other[11..], "ramp": "categories", "stroke": "#5d4037", "width": 1})
        }
        other if other.starts_with("parts_line:") => json!({"color_by": &other[11..], "ramp": "categories", "width": 3}),
        other if other.starts_with("parts_point:") => {
            json!({"color_by": &other[12..], "ramp": "categories", "stroke": "#ffffff", "width": 1, "size": 8})
        }
        other => {
            // A style written out, as JSON.
            serde_json::from_str(other).unwrap_or_else(|_| panic!("no style {}", other))
        }
    };
    v
}

/// Where the pictures go, and where the examples are.
fn folders() -> (PathBuf, PathBuf) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    (root.join("crates/og-gui/assets/help"), root.join("examples"))
}

/// A stream "node:Port" as node and port.
fn stream(s: &str) -> (&str, &str) {
    s.split_once(':').unwrap_or((s, "Output"))
}

/// The layers of one map: those it shows with their styles, and the other streams of the
/// case unseen. A case lists them from the bottom up, as they are drawn; the map lists them
/// top first.
fn layers(shown: &[Value], all: &[(String, bool)]) -> Value {
    let mut out = Vec::new();
    let named: Vec<&str> = shown.iter().filter_map(|l| l[0].as_str()).collect();
    for l in shown.iter().rev() {
        let mut v = style(l[1].as_str().unwrap_or(""));
        v["from"] = l[0].clone();
        if let Some(o) = l.get(2) {
            v["opacity"] = o.clone();
        }
        out.push(v);
    }
    // The unseen at the bottom: they only give the extent.
    for (s, raster) in all {
        if !named.contains(&s.as_str()) {
            let mut l = if *raster { json!({"opacity": 0}) } else { json!({"fill": "none", "stroke": "none", "width": 0}) };
            l["from"] = json!(s);
            out.push(l);
        }
    }
    Value::Array(out)
}

/// The model of a case: readers, helpers, the tool, and the maps before and after, written
/// as PNG.
fn model(c: &Value, examples: &Path, out_dir: &Path) -> Value {
    let tool = c["tool"].as_str().unwrap();
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let mut rasters = Vec::new();
    for (id, file) in c["read"].as_object().cloned().unwrap_or_default() {
        let file = file.as_str().unwrap();
        let mut params = json!({"path": examples.join(file).to_string_lossy().replace('\\', "/")});
        // A raster is read as a grid of values.
        if file.ends_with(".tif") {
            params["raster_as"] = json!("grid");
            rasters.push(format!("{}:Output", id));
        }
        nodes.push(json!({"id": id, "type": "Reader", "params": params}));
    }
    let wire = |edges: &mut Vec<Value>, from: &str, to: &str, port: &str| {
        let (n, p) = stream(from);
        edges.push(json!({"from": [n, p], "to": [to, port]}));
    };
    for h in c["helpers"].as_array().cloned().unwrap_or_default() {
        let id = h["id"].as_str().unwrap().to_string();
        nodes.push(json!({"id": id, "type": h["type"], "params": h.get("params").cloned().unwrap_or(json!({}))}));
        for (port, from) in h["in"].as_object().cloned().unwrap_or_default() {
            wire(&mut edges, from.as_str().unwrap(), &id, &port);
        }
    }
    nodes.push(json!({"id": "tool", "type": tool, "params": c.get("params").cloned().unwrap_or(json!({}))}));
    for (port, from) in c["into"].as_object().cloned().unwrap_or_default() {
        // A port may take several streams.
        let froms = match from {
            Value::Array(a) => a.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
            v => vec![v.as_str().unwrap().to_string()],
        };
        for f in froms {
            wire(&mut edges, &f, "tool", &port);
        }
    }
    let before = c["before"].as_array().cloned().unwrap_or_default();
    let after = c["after"].as_array().cloned().unwrap_or_default();
    // Every stream of the case, once, and whether it is a raster: those that come out of the
    // tool are rasters when the case says so.
    let raster_out: Vec<String> = c["raster_out"].as_array().cloned().unwrap_or_default().iter().filter_map(|v| v.as_str().map(String::from)).collect();
    let mut all: Vec<(String, bool)> = Vec::new();
    for l in before.iter().chain(after.iter()) {
        let s = l[0].as_str().unwrap().to_string();
        if !all.iter().any(|a| a.0 == s) {
            let raster = rasters.contains(&s) || raster_out.contains(&s);
            all.push((s, raster));
        }
    }
    for (m, shown) in [("before", &before), ("after", &after)] {
        // A raster covers what is under it: a map that shows one does not get the others
        // unseen, which would only be drawn over.
        let shows_raster = shown.iter().any(|l| all.iter().any(|a| a.1 && l[0] == a.0.as_str()));
        let used: Vec<(String, bool)> =
            if shows_raster { all.iter().filter(|a| shown.iter().any(|l| l[0] == a.0.as_str()) || !a.1).cloned().collect() } else { all.clone() };
        let mut params = Map::new();
        params.insert("width".into(), json!("440"));
        params.insert("margin".into(), json!("4"));
        params.insert("background".into(), json!("#ffffff"));
        params.insert("layers".into(), layers(shown, &used));
        nodes.push(json!({"id": m, "type": "MapRenderer", "params": params}));
        for (s, _) in &used {
            wire(&mut edges, s, m, "Layers");
        }
        let png = format!("{}_png", m);
        nodes.push(json!({"id": png, "type": "Writer", "params": {"path": out_dir.join(format!("{}-{}.png", tool, m)).to_string_lossy().replace('\\', "/")}}));
        edges.push(json!({"from": [m, "Map"], "to": [png, "Input"]}));
    }
    json!({"nodes": nodes, "edges": edges})
}

#[test]
#[ignore]
fn help_pictures() {
    let (out_dir, examples) = folders();
    std::fs::create_dir_all(&out_dir).unwrap();
    let cases: Vec<Value> = serde_json::from_str(include_str!("help_pictures.json")).unwrap();
    let b = GdalBackend::new();
    let only = std::env::var("OG_PICTURES_ONLY").ok();
    let mut failed = Vec::new();
    for c in &cases {
        let tool = c["tool"].as_str().unwrap();
        if only.as_deref().is_some_and(|o| !o.split(',').any(|x| x == tool)) {
            continue;
        }
        let ws = Workspace::from_json(&model(c, &examples, &out_dir).to_string()).unwrap();
        let dir = std::env::temp_dir().join(format!("og-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let r = run(&ws, Some(&b), &dir);
        let errors: Vec<String> = r.nodes.iter().filter_map(|(id, n)| n.error.as_ref().map(|e| format!("{}: {}", id, e))).collect();
        if !errors.is_empty() {
            failed.push(format!("{}: {:?}", tool, errors));
        }
        let outs: Vec<String> = r.nodes.get("tool").map(|n| n.outputs.iter().map(|(p, t)| format!("{} {}", p, t.count())).collect()).unwrap_or_default();
        println!("{}: {}", tool, outs.join(", "));
        // Only the pictures are kept: not where they lie, which a map written as PNG has too.
        for m in ["before", "after"] {
            for extra in ["pgw", "png.aux.xml"] {
                let _ = std::fs::remove_file(out_dir.join(format!("{}-{}.{}", tool, m, extra)));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn every_case_is_a_tool_once() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("help_pictures.json")).unwrap();
    let mut seen = std::collections::HashSet::new();
    for c in &cases {
        let tool = c["tool"].as_str().unwrap();
        assert!(og_engine::node_type(tool).is_some(), "{} is not a tool", tool);
        assert!(seen.insert(tool), "{} twice", tool);
    }
}

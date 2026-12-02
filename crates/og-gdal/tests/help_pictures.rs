//! The pictures of before and after on the help pages of tools: each tool run on the data of
//! the examples, and what goes in and what comes out drawn as maps of the same extent.
//! They are made again by hand, when a tool or the drawing of maps changes:
//!
//!     cargo test -p og-gdal --test help_pictures -- --ignored
//!
//! and written to crates/og-gui/assets/help, where the program takes them from.

use og_engine::{run, Workspace};
use og_gdal::GdalBackend;
use std::path::PathBuf;

/// A tool, the inputs and settings it gets, and what to draw: the readers (id, file), the
/// node with its settings, the port into it for each reader, the port out to draw, and the
/// styles of what goes in and what comes out.
struct Case {
    tool: &'static str,
    readers: &'static [(&'static str, &'static str)],
    params: &'static str,
    into: &'static [(&'static str, &'static str)],
    out: &'static str,
    before: &'static str,
    after: &'static str,
}

const LINE: &str = r##""stroke": "#4a6fa5", "width": 2"##;
const AREA: &str = r##""fill": "#dfe7d0", "stroke": "#6b8f47", "width": 1"##;
const POINT: &str = r##""fill": "#c0392b", "stroke": "#ffffff", "width": 1, "size": 6"##;
const RESULT_AREA: &str = r##""fill": "#f3c98b", "stroke": "#b9770e", "width": 1.2"##;
const RESULT_LINE: &str = r##""stroke": "#c0392b", "width": 2"##;

const CASES: &[Case] = &[
    Case {
        tool: "Bufferer",
        readers: &[("roads", "made_up_roads.geojson")],
        params: r#"{"distance": "400"}"#,
        into: &[("roads", "Input")],
        out: "Buffered",
        before: LINE,
        after: RESULT_AREA,
    },
    Case {
        tool: "Dissolver",
        readers: &[("districts", "made_up_districts.geojson")],
        params: "{}",
        into: &[("districts", "Input")],
        out: "Dissolved",
        before: AREA,
        after: RESULT_AREA,
    },
    Case {
        tool: "Generalizer",
        readers: &[("districts", "made_up_districts.geojson")],
        params: r#"{"tolerance": "400", "topology": "true"}"#,
        into: &[("districts", "Input")],
        out: "Generalized",
        before: AREA,
        after: RESULT_AREA,
    },
    Case {
        tool: "ShapeRounder",
        readers: &[("districts", "made_up_districts.geojson")],
        params: r#"{"radius": "400"}"#,
        into: &[("districts", "Input")],
        out: "Rounded",
        before: AREA,
        after: RESULT_AREA,
    },
    Case {
        tool: "ConvexHuller",
        readers: &[("houses", "made_up_houses.geojson")],
        params: "{}",
        into: &[("houses", "Input")],
        out: "Output",
        before: AREA,
        after: RESULT_AREA,
    },
    Case {
        tool: "ConcaveHuller",
        readers: &[("houses", "made_up_houses.geojson")],
        params: r#"{"concavity": "1"}"#,
        into: &[("houses", "Input")],
        out: "Output",
        before: AREA,
        after: RESULT_AREA,
    },
    Case {
        tool: "BuildingGeneralizer",
        readers: &[("houses", "made_up_houses.geojson")],
        params: r#"{"join": "12"}"#,
        into: &[("houses", "Buildings")],
        out: "Generalized",
        before: AREA,
        after: RESULT_AREA,
    },
    Case {
        tool: "VoronoiDiagrammer",
        readers: &[("places", "places.geojson")],
        params: "{}",
        into: &[("places", "Points")],
        out: "Polygons",
        before: POINT,
        after: RESULT_AREA,
    },
    Case {
        tool: "H3Indexer",
        readers: &[("houses", "made_up_houses.geojson")],
        params: r#"{"resolution": "10", "as": "count"}"#,
        into: &[("houses", "Input")],
        out: "Output",
        before: AREA,
        after: RESULT_AREA,
    },
    Case {
        tool: "PointsAlongLines",
        readers: &[("rivers", "made_up_rivers.geojson")],
        params: r#"{"distance": "600"}"#,
        into: &[("rivers", "Lines")],
        out: "Points",
        before: LINE,
        after: POINT,
    },
    Case {
        tool: "LineOffsetter",
        readers: &[("rivers", "made_up_rivers.geojson")],
        params: r#"{"distance": "250"}"#,
        into: &[("rivers", "Lines")],
        out: "Lines",
        before: LINE,
        after: RESULT_LINE,
    },
    Case {
        tool: "Clipper",
        readers: &[("roads", "made_up_roads.geojson"), ("districts", "made_up_districts.geojson")],
        params: "{}",
        into: &[("roads", "Clippee"), ("districts", "Clipper")],
        out: "Inside",
        before: LINE,
        after: RESULT_LINE,
    },
    Case {
        tool: "ContourGenerator",
        readers: &[("heights", "islands_heights.tif")],
        params: r#"{"interval": "20"}"#,
        into: &[("heights", "Heights")],
        out: "Contours",
        before: "",
        after: RESULT_LINE,
    },
    Case {
        tool: "TerrainAnalyzer",
        readers: &[("heights", "islands_heights.tif")],
        params: r#"{"measure": "slope"}"#,
        into: &[("heights", "Heights")],
        out: "Raster",
        before: "",
        after: "",
    },
];

/// Where the pictures go, and where the examples are.
fn folders() -> (PathBuf, PathBuf) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    (root.join("crates/og-gui/assets/help"), root.join("examples"))
}

/// The model of a case: readers, the tool, and the maps before and after, written as PNG.
fn model(c: &Case, examples: &std::path::Path, out_dir: &std::path::Path) -> String {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for (id, file) in c.readers {
        // A raster is read as a grid of heights.
        let grid = if file.ends_with(".tif") { r#", "raster_as": "grid""# } else { "" };
        nodes.push(format!(
            r#"{{"id": "{}", "type": "Reader", "params": {{"path": "{}"{}}}}}"#,
            id,
            examples.join(file).to_string_lossy().replace('\\', "/"),
            grid
        ));
    }
    // Clip by a few districts only, so that something is left out.
    let mut into: Vec<(String, String)> = c.into.iter().map(|(a, b)| (format!("{}:Output", a), b.to_string())).collect();
    if c.tool == "Clipper" {
        nodes.push(r#"{"id": "some", "type": "Tester", "params": {"test": "name < 'M'"}}"#.into());
        edges.push(r#"{"from": ["districts", "Output"], "to": ["some", "Input"]}"#.to_string());
        into = vec![("roads:Output".into(), "Clippee".into()), ("some:Passed".into(), "Clipper".into())];
    }
    nodes.push(format!(r#"{{"id": "tool", "type": "{}", "params": {}}}"#, c.tool, c.params));
    for (from, port) in &into {
        let (n, p) = from.split_once(':').unwrap();
        edges.push(format!(r#"{{"from": ["{}", "{}"], "to": ["tool", "{}"]}}"#, n, p, port));
    }
    let first = c.readers[0].0;
    let style = |s: &str| if s.is_empty() { String::new() } else { format!(", {}", s) };
    let hidden = r##", "fill": "none", "stroke": "none", "width": 0"##;
    // A raster covers the same extent before and after, and covers what is under it: it is
    // drawn alone. Contour lines are drawn over the heights, paler.
    let raster_in = c.readers[0].1.ends_with(".tif");
    let raster_out = c.tool == "TerrainAnalyzer";
    // Before: what goes in, with what comes out unseen so that the extent is the same.
    let before_layers = if raster_in {
        format!(r#"[{{"from": "{}:Output"}}]"#, first)
    } else {
        format!(r#"[{{"from": "tool:{}"{}}}, {{"from": "{}:Output"{}}}]"#, c.out, hidden, first, style(c.before))
    };
    // After: what comes out, over what went in, paler.
    let after_layers = if raster_out {
        format!(r#"[{{"from": "tool:{}"}}]"#, c.out)
    } else {
        format!(r#"[{{"from": "tool:{}"{}}}, {{"from": "{}:Output"{}, "opacity": 35}}]"#, c.out, style(c.after), first, style(c.before))
    };
    let map = |id: &str, layers: &str| {
        format!(r##"{{"id": "{}", "type": "MapRenderer", "params": {{"width": "440", "margin": "4", "background": "#ffffff", "layers": {}}}}}"##, id, layers)
    };
    nodes.push(map("before", &before_layers));
    nodes.push(map("after", &after_layers));
    for m in ["before", "after"] {
        // Each map gets only what it draws.
        if !(m == "before" && raster_in) {
            edges.push(format!(r#"{{"from": ["tool", "{}"], "to": ["{}", "Layers"]}}"#, c.out, m));
        }
        if !(m == "after" && raster_out) {
            edges.push(format!(r#"{{"from": ["{}", "Output"], "to": ["{}", "Layers"]}}"#, first, m));
        }
        nodes.push(format!(
            r#"{{"id": "{m}_png", "type": "Writer", "params": {{"path": "{}"}}}}"#,
            out_dir.join(format!("{}-{}.png", c.tool, m)).to_string_lossy().replace('\\', "/")
        ));
        edges.push(format!(r#"{{"from": ["{m}", "Map"], "to": ["{m}_png", "Input"]}}"#));
    }
    format!(r#"{{"nodes": [{}], "edges": [{}]}}"#, nodes.join(",\n"), edges.join(",\n"))
}

#[test]
#[ignore]
fn help_pictures() {
    let (out_dir, examples) = folders();
    std::fs::create_dir_all(&out_dir).unwrap();
    let b = GdalBackend::new();
    let only = std::env::var("OG_PICTURES_ONLY").ok();
    for c in CASES {
        if only.as_deref().is_some_and(|o| !o.split(',').any(|x| x == c.tool)) {
            continue;
        }
        let ws = Workspace::from_json(&model(c, &examples, &out_dir)).unwrap();
        let dir = std::env::temp_dir().join(format!("og-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let r = run(&ws, Some(&b), &dir);
        let errors: Vec<String> = r.nodes.iter().filter_map(|(id, n)| n.error.as_ref().map(|e| format!("{}: {}", id, e))).collect();
        assert!(errors.is_empty(), "{}: {:?}", c.tool, errors);
        println!("{}: {} features out", c.tool, r.output("tool", c.out).map_or(0, |t| t.count()));
        // Only the pictures are kept: not where they lie, which a map written as PNG has too.
        for m in ["before", "after"] {
            for extra in ["pgw", "png.aux.xml"] {
                let _ = std::fs::remove_file(out_dir.join(format!("{}-{}.{}", c.tool, m, extra)));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! A large file through a model in chunks: an input that reads its file a chunk of
//! features at a time, the tools after it that each take one feature at a time, and the
//! outputs that write GeoPackage or CSV, the first chunk making the file and the others
//! added to it. So a file larger than the memory can go through, as long as nothing on
//! the way needs all of it at once, as a sort or a dissolve does.

use crate::nodes::{node_type, writer_file, Group, Params};
use crate::run::{Edge, Workspace};
use std::collections::{HashMap, HashSet};

/// How many features a chunk holds.
pub const CHUNK: usize = 100_000;

/// Whether a tool, with these settings, makes what comes out of a feature from that
/// feature alone, so that it can take a large file a chunk at a time and give the same as
/// all at once.
pub fn one_at_a_time(kind: &str, params: &Params) -> bool {
    let get = |k: &str| params.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    // The number of a feature, $id, goes on from chunk to chunk only in the tools that are
    // told where the chunk begins.
    let numbered = params.values().any(|v| v.as_str().is_some_and(|s| s.contains("$id")));
    match kind {
        "Tester" | "AttributeCreator" => true,
        _ if numbered => false,
        "ValueFilter"
        | "DateTimeStamper"
        | "Rounder"
        | "ValueMapper"
        | "SubstringExtractor"
        | "StringConcatenator"
        | "CaseChanger"
        | "StringReplacer"
        | "AttributeManager"
        | "AttributeKeeper"
        | "CrsSetter"
        | "Force2D"
        | "Offsetter"
        | "XySwapper"
        | "LineReverser"
        | "GeometryRemover"
        | "PolygonToLine"
        | "GeometryFilter"
        | "DimensionFilter"
        | "AreaCalculator"
        | "CenterPointReplacer"
        | "Bufferer"
        | "HoleRemover"
        | "ShapeRounder"
        | "Densifier"
        | "LineEndsExtractor"
        | "BoundsExtractor"
        | "CoordinateExtractor"
        | "GeometryToText"
        | "GeometryFromText"
        | "PointCreator"
        | "CoordinateParser"
        | "CoordinateReprojector"
        | "Deaggregator"
        | "LineOffsetter"
        | "LineExtender"
        | "GeometryValidator"
        | "Reprojector" => true,
        // Around the middle of all features together needs them all.
        "Scaler" | "Rotator" => get("around") != "all",
        // Neighbours kept together need to see their neighbours.
        "Generalizer" => get("topology") != "true",
        _ => false,
    }
}

/// The formats an output can write a chunk at a time, adding each to what is there.
pub fn writes_in_chunks(ext: &str) -> bool {
    matches!(ext, "gpkg" | "csv" | "txt" | "tsv")
}

/// Why an output, with these settings, cannot write a large file a chunk at a time; None
/// when it can.
fn output_hindrance(params: &Params) -> Option<String> {
    let get = |k: &str| params.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let path = get("path");
    if path.is_empty() {
        return Some("it has no file yet".into());
    }
    // A file or a layer for each value of an attribute is named by {attribute}.
    if path.contains('{') || get("layer").contains('{') {
        return Some("it writes a file or a layer for each value of an attribute".into());
    }
    // A file that is to be kept as it is would get the later chunks added to it.
    if get("mode") == "keep" {
        return Some("it keeps a file that is there as it is".into());
    }
    let format = get("format");
    let file = writer_file(&path, Some(&format).filter(|f| !f.is_empty()).map(|f| f.as_str()));
    let ext = std::path::Path::new(&file).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let special = matches!(format.as_str(), "gsheet" | "postgis" | "json" | "geopdf" | "qgis" | "sld" | "webmap");
    if special || !writes_in_chunks(&ext) {
        let what = if ext.is_empty() || special { format.clone() } else { format!(".{}", ext) };
        return Some(format!("it writes {}, which cannot be added to a chunk at a time; GeoPackage and CSV can", what));
    }
    None
}

/// An input and the nodes after it that can go through a chunk at a time.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Chain {
    /// The input, by its place among the nodes.
    pub root: usize,
    /// The nodes after it, in the order they run.
    pub members: Vec<usize>,
}

/// The chains of a model: for each input whose every node downstream takes one feature at
/// a time, or writes in chunks, or is View, and gets nothing from elsewhere. `live` are the
/// connections that carry data, and those by which a node takes a value from the data of
/// another, which have no ports. `order` is the order the nodes run in.
pub(crate) fn chains(ws: &Workspace, live: &[&Edge], order: &[usize]) -> HashMap<usize, Chain> {
    order
        .iter()
        .filter(|&&root| {
            ws.nodes[root].kind == "Reader" && !ws.nodes[root].disabled && ws.nodes[root].params.get("parts").and_then(|v| v.as_str()) != Some("never")
        })
        .filter_map(|&root| chain_of(ws, live, order, root).ok().map(|c| (root, c)))
        .collect()
}

/// The chain after an input, or why the input must read its file whole: the first thing on
/// the way that needs all features at once, in the order the nodes run.
pub(crate) fn chain_of(ws: &Workspace, live: &[&Edge], order: &[usize], root: usize) -> std::result::Result<Chain, String> {
    let ids: HashMap<&str, usize> = ws.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let n = &ws.nodes[root];
    if live.iter().any(|e| e.to.0 == n.id) {
        return Err("it gets its files from another node".into());
    }
    // All that is downstream of the input.
    let mut down: HashSet<usize> = HashSet::new();
    let mut todo = vec![root];
    while let Some(x) = todo.pop() {
        for e in live.iter().filter(|e| e.from.0 == ws.nodes[x].id) {
            let Some(&t) = ids.get(e.to.0.as_str()) else { continue };
            // A value taken from the data, rather than the data itself.
            if e.from.1.is_empty() {
                return Err(format!("{} takes a value from its data", ws.nodes[t].label()));
            }
            if down.insert(t) {
                todo.push(t);
            }
        }
    }
    if down.is_empty() {
        return Err("nothing is connected to it".into());
    }
    let members: Vec<usize> = order.iter().copied().filter(|i| down.contains(i)).collect();
    let mut writers = 0;
    for &t in &members {
        let m = &ws.nodes[t];
        let name = m.label();
        let Some(ty) = node_type(&m.kind) else {
            return Err(format!("{} is of a type this version does not know", name));
        };
        if m.disabled {
            return Err(format!("{} is turned off", name));
        }
        if m.kind == "Writer" {
            writers += 1;
            if let Some(why) = output_hindrance(&m.params) {
                return Err(format!("{} cannot write in chunks: {}", name, why));
            }
        } else if m.kind != "Viewer" {
            if ty.group != Group::Transformer {
                return Err(format!("{} needs all features at once", name));
            }
            if ty.inputs.len() != 1 {
                return Err(format!("{} brings together more than one stream", name));
            }
            if !one_at_a_time(&m.kind, &m.params) {
                return Err(format!("{} needs all features at once", name));
            }
        }
        // Everything that comes in comes from the chain.
        if let Some(e) = live.iter().filter(|e| e.to.0 == m.id).find(|e| !ids.get(e.from.0.as_str()).is_some_and(|f| *f == root || down.contains(f))) {
            let other = ids.get(e.from.0.as_str()).map(|f| ws.nodes[*f].label().to_string()).unwrap_or_else(|| e.from.0.clone());
            return Err(format!("{} also gets features from {}", name, other));
        }
    }
    if writers == 0 {
        return Err("nothing after it writes a file".into());
    }
    Ok(Chain { root, members })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws(json: &str) -> Workspace {
        Workspace::from_json(json).unwrap()
    }

    fn plan(w: &Workspace) -> HashMap<usize, Chain> {
        let live: Vec<&Edge> = w.edges.iter().collect();
        let order: Vec<usize> = (0..w.nodes.len()).collect();
        chains(w, &live, &order)
    }

    #[test]
    fn a_chain_of_tools_that_take_one_feature_at_a_time() {
        let w = ws(r#"{"nodes": [
            {"id": "in", "type": "Reader", "params": {"path": "big.gpkg"}},
            {"id": "t", "type": "Tester", "params": {"test": "x > 1"}},
            {"id": "c", "type": "AttributeCreator", "params": {"name": "n", "expression": "$id"}},
            {"id": "out", "type": "Writer", "params": {"path": "out.gpkg"}},
            {"id": "csv", "type": "Writer", "params": {"path": "failed", "format": "csv"}}
        ], "edges": [
            {"from": ["in", "Output"], "to": ["t", "Input"]},
            {"from": ["t", "Passed"], "to": ["c", "Input"]},
            {"from": ["c", "Output"], "to": ["out", "Input"]},
            {"from": ["t", "Failed"], "to": ["csv", "Input"]}
        ]}"#);
        assert_eq!(plan(&w).get(&0).map(|c| c.members.clone()), Some(vec![1, 2, 3, 4]));
    }

    #[test]
    fn what_needs_all_at_once_keeps_the_input_whole() {
        let base = r#"{"nodes": [
            {"id": "in", "type": "Reader", "params": {"path": "big.gpkg"}},
            {"id": "t", "type": "KIND", "params": {PARAMS}},
            {"id": "out", "type": "Writer", "params": {"path": "OUT"}}
        ], "edges": [
            {"from": ["in", "Output"], "to": ["t", "Input"]},
            {"from": ["t", "Output"], "to": ["out", "Input"]}
        ]}"#;
        let with = |kind: &str, params: &str, out: &str| ws(&base.replace("KIND", kind).replace("PARAMS", params).replace("OUT", out));
        assert!(plan(&with("Sorter", r#""sort_keys": "x""#, "out.gpkg")).is_empty());
        assert!(plan(&with("Dissolver", "", "out.gpkg")).is_empty());
        assert!(plan(&with("Scaler", r#""around": "all""#, "out.gpkg")).is_empty());
        assert!(!plan(&with("Scaler", r#""around": "each""#, "out.gpkg")).is_empty());
        assert!(plan(&with("ValueMapper", r#""attribute": "$id""#, "out.gpkg")).is_empty());
        // Formats that cannot be added to a chunk at a time, and a file for each value.
        assert!(plan(&with("Reprojector", "", "out.geojson")).is_empty());
        assert!(plan(&with("Reprojector", "", "out/{kind}.gpkg")).is_empty());
        assert!(!plan(&with("Reprojector", "", "out.csv")).is_empty());
        let kept = ws(&base.replace("KIND", "Reprojector").replace("PARAMS", "").replace(r#""path": "OUT""#, r#""path": "out.csv", "mode": "keep""#));
        assert!(plan(&kept).is_empty());
    }

    #[test]
    fn why_an_input_is_read_whole() {
        let w = ws(r#"{"nodes": [
            {"id": "in", "type": "Reader", "params": {"path": "big.gpkg"}},
            {"id": "t", "type": "Tester", "params": {"test": "x > 1"}},
            {"id": "s", "type": "Sorter", "name": "Sort by year", "params": {"sort_keys": "year"}},
            {"id": "out", "type": "Writer", "name": "Roads", "params": {"path": "roads.geojson"}}
        ], "edges": [
            {"from": ["in", "Output"], "to": ["t", "Input"]},
            {"from": ["t", "Passed"], "to": ["out", "Input"]},
            {"from": ["t", "Failed"], "to": ["s", "Input"]}
        ]}"#);
        let live: Vec<&Edge> = w.edges.iter().collect();
        let why = chain_of(&w, &live, &[0, 1, 2, 3], 0).unwrap_err();
        assert_eq!(why, "Sort by year needs all features at once");
        let why = chain_of(&w, &live, &[0, 1, 3, 2], 0).unwrap_err();
        assert_eq!(why, "Roads cannot write in chunks: it writes .geojson, which cannot be added to a chunk at a time; GeoPackage and CSV can");
    }

    #[test]
    fn a_stream_that_also_goes_elsewhere_or_comes_from_elsewhere() {
        let w = ws(r#"{"nodes": [
            {"id": "in", "type": "Reader", "params": {"path": "big.gpkg"}},
            {"id": "other", "type": "Reader", "params": {"path": "small.gpkg"}},
            {"id": "out", "type": "Writer", "params": {"path": "out.gpkg"}},
            {"id": "map", "type": "MapRenderer", "params": {}}
        ], "edges": [
            {"from": ["in", "Output"], "to": ["out", "Input"]},
            {"from": ["other", "Output"], "to": ["out", "Input"]},
            {"from": ["other", "Output"], "to": ["map", "Layers"]}
        ]}"#);
        // The output gets the other input too, and the other input goes to a map.
        assert!(plan(&w).is_empty());
        let w = ws(r#"{"nodes": [
            {"id": "in", "type": "Reader", "params": {"path": "big.gpkg", "parts": "never"}},
            {"id": "out", "type": "Writer", "params": {"path": "out.gpkg"}}
        ], "edges": [{"from": ["in", "Output"], "to": ["out", "Input"]}]}"#);
        assert!(plan(&w).is_empty());
    }
}

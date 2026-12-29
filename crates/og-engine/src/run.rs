//! The workspace format and the execution. A workspace is a JSON file with nodes and connections.

use crate::io::{Backend, Notes};
use crate::model::{fmt_count, fmt_duration, GbError, Result, Table};
use crate::nodes::{self, node_type, Inputs, NodeCtx, Params, P};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

pub const FORMAT: &str = "ographis/1";
/// The format name from before the program was renamed. Such files are still read.
/// Earlier names of the program, whose model files are read as they are.
const OLD_FORMAT_PREFIXES: &[&str] = &["geobobbo/", "flodesbanken/"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default)]
    pub name: String,
    /// What the model does, in a few lines, shown when it is opened.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    /// Named boxes that hold nodes together on the canvas. They do not affect the run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<GroupBox>,
    /// Free-standing notes on the canvas. They do not affect the run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    /// The ids of readers and writers in the order the user has put them in the
    /// navigator. Those that are not listed come after, by name. Does not affect the run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub navigator: Vec<String>,
    /// Named values that the settings of the nodes use as $(name).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<Variable>,
    /// Whether the results of the latest run are kept for running parts of the model.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cache: bool,
}

/// A named value of a model. Wherever a setting says $(name), the value is put in its place
/// when the model runs: in paths, expressions, values and names.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Variable {
    pub name: String,
    #[serde(default)]
    pub value: String,
    /// Asked for in the program before each run, with the value as it is offered.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ask: bool,
}

/// Whether a text can be the name of a variable: letters, digits and _, not starting with a digit.
pub fn is_variable_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_') && chars.all(|c| c.is_alphanumeric() || c == '_')
}

/// Puts the values of the variables in place of $(name) in a text. A name that is not
/// defined is an error that names it.
pub fn expand_variables(text: &str, vars: &[Variable]) -> Result<String> {
    if !text.contains("$(") {
        return Ok(text.to_string());
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("$(") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        match after.find(')') {
            Some(end) if is_variable_name(after[..end].trim()) || vars.iter().any(|v| v.name == after[..end].trim()) => {
                let name = after[..end].trim();
                match vars.iter().find(|v| v.name == name) {
                    Some(v) => out.push_str(&v.value),
                    None => {
                        let known: Vec<&str> = vars.iter().map(|v| v.name.as_str()).collect();
                        let hint = if known.is_empty() { "The model has no variables.".to_string() } else { format!("The model has: {}.", known.join(", ")) };
                        return Err(GbError(format!("The variable {} is not defined. {} Variables are set in the Model menu.", name, hint)));
                    }
                }
                rest = &after[end + 1..];
            }
            // Not a variable, such as a $( in a text: kept as it is.
            _ => {
                out.push_str("$(");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// The settings of a node with the variables put in, everywhere a text is found.
pub fn expand_params(params: &Params, vars: &[Variable]) -> Result<Params> {
    // An input that reads within the rectangle of the variables gets them as its sides.
    if params.get("within").and_then(|v| v.as_str()) == Some("variables") {
        let mut p = params.clone();
        for (k, v) in [("min_x", "xmin"), ("min_y", "ymin"), ("max_x", "xmax"), ("max_y", "ymax")] {
            p.insert(k.to_string(), serde_json::Value::String(format!("$({})", v)));
        }
        return expand_params_as_they_are(&p, vars);
    }
    expand_params_as_they_are(params, vars)
}

fn expand_params_as_they_are(params: &Params, vars: &[Variable]) -> Result<Params> {
    fn walk(v: &serde_json::Value, vars: &[Variable]) -> Result<serde_json::Value> {
        // The model inside a tool puts in its own variables when it runs.
        Ok(match v {
            serde_json::Value::String(s) => serde_json::Value::String(expand_variables(s, vars)?),
            serde_json::Value::Array(a) => serde_json::Value::Array(a.iter().map(|x| walk(x, vars)).collect::<Result<_>>()?),
            serde_json::Value::Object(o) => serde_json::Value::Object(o.iter().map(|(k, x)| Ok((k.clone(), walk(x, vars)?))).collect::<Result<_>>()?),
            other => other.clone(),
        })
    }
    params.iter().map(|(k, v)| Ok((k.clone(), if k == "tool" && v.is_object() { v.clone() } else { walk(v, vars)? }))).collect()
}

/// The values a node takes from the data of other nodes: $(node.attribute) in its settings,
/// as the id of the other node and the name of the attribute. The node runs after the other,
/// and the value is that of the first feature that has the attribute.
pub fn data_refs(n: &Node, ws: &Workspace) -> Vec<(String, String)> {
    fn texts<'a>(v: &'a serde_json::Value, out: &mut Vec<&'a str>) {
        match v {
            serde_json::Value::String(s) => out.push(s),
            serde_json::Value::Array(a) => a.iter().for_each(|x| texts(x, out)),
            serde_json::Value::Object(o) => o.values().for_each(|x| texts(x, out)),
            _ => {}
        }
    }
    let mut all = Vec::new();
    for (k, v) in &n.params {
        if k != "tool" {
            texts(v, &mut all);
        }
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for text in all {
        let mut rest = text;
        while let Some(at) = rest.find("$(") {
            let after = &rest[at + 2..];
            let Some(end) = after.find(')') else { break };
            if let Some((id, attr)) = after[..end].trim().split_once('.') {
                let pair = (id.trim().to_string(), attr.trim().to_string());
                if !attr.trim().is_empty() && id.trim() != n.id && ws.nodes.iter().any(|m| m.id == pair.0) && !out.contains(&pair) {
                    out.push(pair);
                }
            }
            rest = &after[end + 1..];
        }
    }
    out
}

/// The value of an attribute in what a node gave: the first feature of the first of its
/// outputs that has the attribute.
fn value_from(r: &NodeResult, ports: &[String], attr: &str) -> std::result::Result<String, String> {
    let mut seen = false;
    for port in ports {
        let Some(t) = r.outputs.get(port) else { continue };
        let Some(col) = t.field_index(attr) else { continue };
        seen = true;
        if let Some(f) = t.features.first() {
            return Ok(f.attrs.get(col).map(|v| v.to_text()).unwrap_or_default());
        }
    }
    Err(if seen { "it gave no features".to_string() } else { format!("it has no attribute {}", attr) })
}

/// The variables with the values a node takes from the data of other nodes, as far as an
/// earlier run tells them; a value not known yet is 1, so that an expression can be checked.
pub fn variables_with_data(n: &Node, ws: &Workspace, earlier: Option<&RunResult>) -> Vec<Variable> {
    let mut out = ws.variables.clone();
    for (from, attr) in data_refs(n, ws) {
        let other = ws.nodes.iter().find(|m| m.id == from).expect("a node that is there");
        let ports = node_type(&other.kind).map(|t| t.outputs_for(&other.params)).unwrap_or_default();
        let value = earlier.and_then(|r| r.nodes.get(&from)).and_then(|r| value_from(r, &ports, &attr).ok()).unwrap_or_else(|| "1".into());
        out.push(Variable { name: format!("{}.{}", from, attr), value, ask: false });
    }
    out
}

/// The variables, and with them the values a node takes from the data of other nodes.
fn with_data_values(n: &Node, ws: &Workspace, results: &HashMap<String, NodeResult>, vars: &[Variable]) -> Result<Vec<Variable>> {
    let refs = data_refs(n, ws);
    if refs.is_empty() {
        return Ok(vars.to_vec());
    }
    let mut out = vars.to_vec();
    for (from, attr) in refs {
        let other = ws.nodes.iter().find(|m| m.id == from).expect("a node that is there");
        let ports = node_type(&other.kind).map(|t| t.outputs_for(&other.params)).unwrap_or_default();
        let Some(r) = results.get(&from) else {
            return Err(GbError(format!("$({}.{}) needs {} to run first, and it did not.", from, attr, other.label())));
        };
        match value_from(r, &ports, &attr) {
            Ok(value) => out.push(Variable { name: format!("{}.{}", from, attr), value, ask: false }),
            Err(why) => return Err(GbError(format!("$({}.{}) takes a value from {}, but {}.", from, attr, other.label(), why))),
        }
    }
    Ok(out)
}

/// Is a variable by this name a password or something like it, which is not shown in logs?
pub fn is_secret(name: &str) -> bool {
    let n = name.to_lowercase();
    ["password", "passwd", "pwd", "secret", "token", "lösenord", "losenord", "apikey", "api_key"].iter().any(|w| n.contains(w))
}

impl Workspace {
    /// Sets a variable, or adds it if the model does not have it. For values given from
    /// the outside, such as on the command line.
    pub fn set_variable(&mut self, name: &str, value: &str) {
        match self.variables.iter_mut().find(|v| v.name == name) {
            Some(v) => v.value = value.to_string(),
            None => self.variables.push(Variable { name: name.to_string(), value: value.to_string(), ask: false }),
        }
    }
}

/// A named box on the canvas. Position and size are in canvas coordinates.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GroupBox {
    #[serde(default)]
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// One of the colour names the program knows. Empty means the default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// Whether the nodes inside follow when the box is moved.
    #[serde(default = "yes")]
    pub locked: bool,
}

/// A free-standing note on the canvas.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Note {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    /// The width of a note that has been resized, and the height of its text area.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
}

fn yes() -> bool {
    true
}

fn default_format() -> String {
    FORMAT.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    /// Position on the canvas. Does not affect the run.
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub params: Params,
    /// A comment about the node, shown with it on the canvas. Does not affect the run.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// Where the box with the comment is: x and y from the upper left corner of the node,
    /// width and height. Without it the box stands above the node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment_box: Option<[f64; 4]>,
    /// How wide the settings of the node are written on the canvas, when the node has been
    /// made wider or narrower by its right edge. Without it they wrap at a width of their
    /// own. Does not affect the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// A disabled node does not run and lets nothing through.
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
    /// Folded to its title on the canvas. Does not affect the run.
    #[serde(default, skip_serializing_if = "is_false")]
    pub collapsed: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Node {
    /// The name of the node, or the name of its tool if it has none of its own.
    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            crate::nodes::node_type(&self.kind).map_or(&self.kind, |t| t.title)
        } else {
            &self.name
        }
    }
}

/// A tool that became a choice in another: its type and title then, the type it is now, the
/// settings it gets, the settings that changed their names, and the ports that did: in and
/// out. A port out that is two now sends what went out on it to both.
struct Merged {
    old: &'static str,
    old_title: &'static str,
    new: &'static str,
    set: &'static [(&'static str, &'static str)],
    rename: &'static [(&'static str, &'static str)],
    ports_in: &'static [(&'static str, &'static str)],
    ports_out: &'static [(&'static str, &'static [&'static str])],
}

/// The tools that became choices in others in 0.96.8.
const MERGED: &[Merged] = &[
    Merged {
        old: "Intersector",
        old_title: "Intersect",
        new: "Clipper",
        set: &[("each", "each")],
        rename: &[],
        ports_in: &[("Input", "Clippee"), ("Overlay", "Clipper")],
        ports_out: &[("Intersection", &["Inside"])],
    },
    Merged {
        old: "PointCounter",
        old_title: "Count points in polygons",
        new: "SpatialJoiner",
        set: &[("mode", "count"), ("relation", "intersects")],
        rename: &[("name", "count")],
        ports_in: &[("Polygons", "Features"), ("Points", "Join")],
        ports_out: &[("Polygons", &["Joined"])],
    },
    Merged { old: "RasterGeneralizer", old_title: "Generalize raster", new: "RasterResampler", set: &[], rename: &[], ports_in: &[], ports_out: &[] },
    Merged {
        old: "BoundingBoxAccumulator",
        old_title: "Bounding box of all",
        new: "BoundingBoxReplacer",
        set: &[("for", "together")],
        rename: &[],
        ports_in: &[],
        ports_out: &[],
    },
    Merged {
        old: "LengthCalculator",
        old_title: "Calculate length",
        new: "AreaCalculator",
        set: &[("what", "length")],
        rename: &[("name", "length_name"), ("unit", "length_unit")],
        ports_in: &[],
        ports_out: &[],
    },
    Merged {
        old: "ZonalStatistics",
        old_title: "Zonal statistics",
        new: "RasterSampler",
        set: &[("areas", "stats")],
        rename: &[],
        ports_in: &[("Zones", "Features")],
        ports_out: &[],
    },
    Merged { old: "JsonFlattener", old_title: "Flatten JSON", new: "JsonExtractor", set: &[], rename: &[], ports_in: &[], ports_out: &[] },
    Merged {
        old: "LineExploder",
        old_title: "Split lines into segments",
        new: "LineSplitter",
        set: &[("at", "corners")],
        rename: &[("number", "part")],
        ports_in: &[("Input", "Lines")],
        ports_out: &[("Output", &["Lines", "Other"])],
    },
    Merged {
        old: "RangeMapper",
        old_title: "Classify by range",
        new: "Classifier",
        set: &[],
        rename: &[],
        ports_in: &[],
        ports_out: &[("Output", &["Classified"])],
    },
];

/// The nodes of a tool that became a choice in another made into that one, with their
/// settings and connections.
fn absorb(ws: &mut Workspace, m: &Merged) {
    let ids: Vec<String> = ws.nodes.iter().filter(|n| n.kind == m.old).map(|n| n.id.clone()).collect();
    if ids.is_empty() {
        return;
    }
    for n in ws.nodes.iter_mut().filter(|n| n.kind == m.old) {
        let p = &mut n.params;
        for (from, to) in m.rename {
            if let Some(v) = p.remove(*from) {
                p.insert(to.to_string(), v);
            }
        }
        // What each had as its own default, where the tool it is now has another.
        let has = |p: &serde_json::Map<String, serde_json::Value>, k: &str| p.get(k).and_then(|v| v.as_str()).is_some_and(|v| !v.trim().is_empty());
        match m.old {
            "PointCounter" if !has(p, "count") => {
                p.insert("count".into(), serde_json::json!("point_count"));
            }
            "LineExploder" if !has(p, "part") => {
                p.insert("part".into(), serde_json::json!("segment"));
            }
            "RasterGeneralizer" => {
                if !has(p, "method") {
                    p.insert("method".into(), serde_json::json!("mean"));
                }
                if !has(p, "factor") {
                    p.insert("factor".into(), serde_json::json!("2"));
                }
            }
            "RangeMapper" => {
                let result = p.remove("result").and_then(|v| v.as_str().map(str::to_string)).filter(|r| !r.trim().is_empty()).unwrap_or_else(|| "class".into());
                match p.get("method").and_then(|v| v.as_str()).unwrap_or("own") {
                    // Equal intervals and as many in each wrote the name of the range; the
                    // number of the class comes beside it now.
                    "equal" | "quantile" => {
                        p.insert("label_name".into(), serde_json::json!(result));
                        p.insert("name".into(), serde_json::json!(format!("{}_number", result)));
                    }
                    _ => {
                        p.insert("method".into(), serde_json::json!("ranges"));
                        p.insert("name".into(), serde_json::json!(result));
                    }
                }
            }
            _ => {}
        }
        for (k, v) in m.set {
            p.insert(k.to_string(), serde_json::json!(v));
        }
        n.kind = m.new.to_string();
        // A node without a name of its own is named by the tool it was.
        if n.name.is_empty() {
            n.name = m.old_title.to_string();
        }
    }
    let mut more = Vec::new();
    for e in &mut ws.edges {
        if ids.contains(&e.to.0) {
            if let Some((_, to)) = m.ports_in.iter().find(|(from, _)| *from == e.to.1) {
                e.to.1 = to.to_string();
            }
        }
        if ids.contains(&e.from.0) {
            if let Some((_, to)) = m.ports_out.iter().find(|(from, _)| *from == e.from.1) {
                e.from.1 = to[0].to_string();
                for other in &to[1..] {
                    let mut copy = e.clone();
                    copy.from.1 = other.to_string();
                    more.push(copy);
                }
            }
        }
    }
    ws.edges.extend(more);
}

/// The name a node was given by the program, in the words used today. Before the tools were
/// named by what they do a new node was called "Sorter" or "Sorter_2", and now "Sort" or
/// "Sort 2". Any other name is one the user chose, and gives None.
pub fn default_name_today(kind: &str, name: &str) -> Option<String> {
    let t = crate::nodes::node_type(kind)?;
    let number = |rest: &str, sep: char| rest.strip_prefix(sep).filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())).map(str::to_string);
    // The name of the type with a space is how 0.52 numbered inputs and outputs.
    for (base, sep) in [(t.title, ' '), (t.name, '_'), (t.name, ' ')] {
        let Some(rest) = name.strip_prefix(base) else { continue };
        if rest.is_empty() {
            return Some(t.title.to_string());
        }
        if let Some(k) = number(rest, sep) {
            return Some(format!("{} {}", t.title, k));
        }
    }
    None
}

/// A connection from an output port to an input port: `[node id, port name]`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Edge {
    pub from: (String, String),
    pub to: (String, String),
    /// A disabled connection lets nothing through, as if it were not there, but stays in
    /// the model to be turned on again.
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
    /// Points the connection is drawn through on the canvas, so that it can go around
    /// things. Only for how it looks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
}

impl Edge {
    pub fn new(from: (String, String), to: (String, String)) -> Edge {
        Edge { from, to, disabled: false, points: Vec::new() }
    }
}

impl Workspace {
    pub fn from_json(text: &str) -> Result<Workspace> {
        let ws: Workspace = serde_json::from_str(text).map_err(|e| GbError(format!("The model file cannot be read: {}", e)))?;
        let mut ws = ws;
        if OLD_FORMAT_PREFIXES.iter().any(|p| ws.format.starts_with(p)) {
            ws.format = FORMAT.to_string();
        }
        if !ws.format.starts_with("ographis/") {
            return Err(GbError(format!("Unknown format: {}. Expected {}.", ws.format, FORMAT)));
        }
        for n in &mut ws.nodes {
            if let Some(name) = default_name_today(&n.kind, &n.name) {
                n.name = name;
            }
            // Before 0.97.1 the background maps of CARTO were built in; since August 2026 CARTO
            // asks a key of its own for them, and draws a mark over the map without one. A
            // model that chose one gets OpenStreetMap: CARTO with a key is one's own map.
            if matches!(n.params.get("basemap").and_then(|v| v.as_str()), Some("carto_light" | "carto_dark" | "carto_voyager")) {
                n.params.insert("basemap".into(), serde_json::json!("osm"));
            }
            // Before 0.75 an input could be bound to the variables xmin, ymin, xmax and ymax
            // by a choice of its own. Now the sides of the rectangle name them.
            // Before 0.75 the tags of OpenStreetMap were all attributes or none.
            if n.params.get("osm_tags").and_then(|v| v.as_str()) == Some("true") {
                n.params.insert("osm_tags".into(), serde_json::json!("common"));
            }
            if n.kind == "Reader" && n.params.get("within").and_then(|v| v.as_str()) == Some("variables") {
                n.params.insert("within".into(), serde_json::json!("rectangle"));
                for (k, v) in [("min_x", "$(xmin)"), ("min_y", "$(ymin)"), ("max_x", "$(xmax)"), ("max_y", "$(ymax)")] {
                    let empty = n.params.get(k).and_then(|x| x.as_str()).is_none_or(|x| x.trim().is_empty());
                    if empty {
                        n.params.insert(k.into(), serde_json::json!(v));
                    }
                }
            }
        }
        // Before 0.95.2 Filter point cloud gave the classes ticked on Points; now each gets a
        // port of its own unless asked. A model connected to Points keeps it.
        let on_points: Vec<String> = ws.edges.iter().filter(|e| e.from.1 == "Points").map(|e| e.from.0.clone()).collect();
        for n in ws.nodes.iter_mut().filter(|n| n.kind == "PointCloudFilter" && !n.params.contains_key("class_ports")) {
            if on_points.contains(&n.id) {
                n.params.insert("class_ports".into(), serde_json::json!("no"));
            }
        }
        // Before 0.94 the files named in an attribute were read by a tool of their own; now
        // an Input does it, with the stream on its port Paths. Rasters were read as grids.
        let file_readers: Vec<String> = ws.nodes.iter().filter(|n| n.kind == "AttributeFileReader").map(|n| n.id.clone()).collect();
        for n in ws.nodes.iter_mut().filter(|n| n.kind == "AttributeFileReader") {
            n.kind = "Reader".into();
            if let Some(a) = n.params.remove("attribute") {
                n.params.insert("path_attribute".into(), a);
            }
            n.params.entry("raster_as").or_insert_with(|| serde_json::json!("grid"));
        }
        for e in &mut ws.edges {
            if e.to.1 == "Input" && file_readers.contains(&e.to.0) {
                e.to.1 = "Paths".into();
            }
        }
        // Before 0.77 Join by location took only polygons, on a port of that name, and placed
        // a line or an area by one point on it.
        let joiners: Vec<String> = ws.nodes.iter().filter(|n| n.kind == "SpatialJoiner").map(|n| n.id.clone()).collect();
        for n in ws.nodes.iter_mut().filter(|n| n.kind == "SpatialJoiner") {
            n.params.entry("relation").or_insert_with(|| serde_json::json!("point"));
        }
        for e in &mut ws.edges {
            if e.to.1 == "Polygons" && joiners.contains(&e.to.0) {
                e.to.1 = "Join".into();
            }
        }
        // Before 0.96.8 a raster was clipped by a tool of its own, with the raster on Raster,
        // the areas on Areas and what it kept, inside or outside, on Raster. Now Clip does it.
        let raster_clips: Vec<(String, bool)> = ws
            .nodes
            .iter()
            .filter(|n| n.kind == "RasterClipper")
            .map(|n| (n.id.clone(), n.params.get("keep").and_then(|v| v.as_str()) == Some("outside")))
            .collect();
        for n in ws.nodes.iter_mut().filter(|n| n.kind == "RasterClipper") {
            n.kind = "Clipper".into();
            n.params.remove("keep");
            // The name still says what it does.
            if n.name.is_empty() {
                n.name = "Clip raster".into();
            }
        }
        for e in &mut ws.edges {
            if raster_clips.iter().any(|(id, _)| *id == e.to.0) {
                match e.to.1.as_str() {
                    "Raster" => e.to.1 = "Clippee".into(),
                    "Areas" => e.to.1 = "Clipper".into(),
                    _ => {}
                }
            }
            if let Some((_, outside)) = raster_clips.iter().find(|(id, _)| *id == e.from.0) {
                if e.from.1 == "Raster" {
                    e.from.1 = if *outside { "Outside" } else { "Inside" }.into();
                }
            }
        }
        // Before 0.96.8 these were tools of their own; now each is a choice in another. A
        // node keeps its name, which still says what it does.
        for m in MERGED {
            absorb(&mut ws, m);
        }
        let mut seen = std::collections::HashSet::new();
        for n in &ws.nodes {
            if !seen.insert(n.id.as_str()) {
                return Err(GbError(format!("Two nodes have the same id: {}.", n.id)));
            }
        }
        Ok(ws)
    }
    pub fn load(path: &Path) -> Result<Workspace> {
        let text = std::fs::read_to_string(path).map_err(|e| GbError(format!("Cannot read {}: {}", path.display(), e)))?;
        Workspace::from_json(&text)
    }
    pub fn to_json(&self) -> String {
        // The settings of each node in alphabetical order, so that a model saved twice is
        // the same file, whatever order the settings were made in.
        let mut ws = self.clone();
        for n in &mut ws.nodes {
            n.params.sort_keys();
        }
        serde_json::to_string_pretty(&ws).expect("a model can always be written as JSON")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Ok,
    Warn,
    Error,
    Skipped,
    /// The node is switched off by the user.
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub level: Level,
    pub node: Option<String>,
    pub msg: String,
}

#[derive(Debug, Clone, Default)]
pub struct NodeResult {
    pub status: Status,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    /// What came out of each output port. Kept so that it can be inspected afterwards.
    pub outputs: HashMap<String, Arc<Table>>,
    /// What came in on each input port, after several connections were merged.
    pub inputs: HashMap<String, Arc<Table>>,
    /// The files a writer wrote.
    pub files: Vec<PathBuf>,
    /// The files a reader read.
    pub sources: Vec<PathBuf>,
    pub ms: f64,
    /// What the node was run with: its settings, what came in, and the date of the file
    /// read. A result with the same key can be used again instead of running the node.
    pub key: u64,
    /// The result was taken from the cache of an earlier run.
    pub cached: bool,
    /// Outputs let go to make room in memory, by port, with how many features each had.
    pub let_go: HashMap<String, usize>,
    /// When a large file went through the node in chunks: how many features came in and
    /// went out on each port in all. What is kept in `inputs` and `outputs` is the first
    /// chunk.
    pub chunked: HashMap<String, usize>,
}

impl NodeResult {
    /// Lets go of what came out of the node, keeping how many features each port had.
    pub fn let_go_of_outputs(&mut self) {
        for (port, t) in self.outputs.drain() {
            self.let_go.insert(port, t.count());
        }
    }
}

#[derive(Debug, Clone)]
pub struct RunResult {
    pub nodes: HashMap<String, NodeResult>,
    pub log: Vec<LogEntry>,
    pub order: Vec<String>,
    pub errors: usize,
    pub warnings: usize,
    pub ms: f64,
}

impl RunResult {
    pub fn output(&self, node: &str, port: &str) -> Option<&Arc<Table>> {
        self.nodes.get(node).and_then(|r| r.outputs.get(port))
    }
}

/// Every input of a node is connected to something, and nothing came in on any of them.
fn starved_of_all(inputs: &HashMap<&str, Arc<Table>>, parts: &[nodes::Part]) -> bool {
    (!inputs.is_empty() || !parts.is_empty()) && inputs.values().all(|t| t.count() == 0) && parts.iter().all(|p| p.table.count() == 0)
}

/// An error about an attribute or a picture that is not there, as when nothing came in to
/// bring it.
fn is_missing_attribute(msg: &str) -> bool {
    msg.starts_with("There is no attribute") || msg.contains("nothing came in") || msg.starts_with("The stream has no image")
}

fn finish(results: &mut HashMap<String, NodeResult>, report: &RefCell<&mut dyn FnMut(Progress)>, id: &str, result: NodeResult) {
    (report.borrow_mut())(Progress::Finished { id, result: &result });
    results.insert(id.to_string(), result);
}

/// Hands the lines of the log that have not been reported yet to the one who follows the run.
fn flush(log: &[LogEntry], sent: &mut usize, report: &RefCell<&mut dyn FnMut(Progress)>) {
    for entry in &log[(*sent).min(log.len())..] {
        (report.borrow_mut())(Progress::Log { entry });
    }
    *sent = log.len();
}

/// The step at which a long read is written in the log: every tenth when the total is known
/// and large, otherwise every half million.
fn progress_step(verb: &str, done: u64, total: Option<u64>) -> Option<u64> {
    // Collecting positions: each reading is worth a line, and listening one every 15 s.
    if verb.starts_with("readings") {
        return Some(done);
    }
    if verb.starts_with("seconds listened") {
        return Some(done / 15);
    }
    // Reading is quick per feature, so only large reads are worth the lines. Other steps,
    // such as web requests, take long for each one.
    let large = match verb {
        "read" => 100_000,
        // A file read by its size: only one of several megabytes.
        "read the file" => 5_000_000,
        "rendered" => 1,
        // Files from the web each take long, so each is worth a line.
        "files" | "files kept" | "fetched files for" | "read files for" => 1,
        _ => 20,
    };
    match total {
        Some(t) if t >= large => Some(done * 10 / t.max(1)),
        Some(_) => None,
        // Each page of a web service takes long: every one is worth a line.
        None if verb == "pages" => Some(done),
        None => Some(done / 500_000),
    }
}

/// The time a step has left, worked out from how long the part done took, as words to add
/// to a line of progress: " · about 2 min left". Nothing until there is enough to go by.
pub fn time_left(took: std::time::Duration, done: u64, total: u64) -> String {
    if done == 0 || done >= total || took < std::time::Duration::from_secs(3) {
        return String::new();
    }
    let left = took.as_secs_f64() * (total - done) as f64 / done as f64;
    let words = if left < 60.0 {
        format!("{} s", ((left / 5.0).ceil() * 5.0).max(5.0) as u64)
    } else if left < 3600.0 {
        format!("{} min", (left / 60.0).round().max(1.0) as u64)
    } else {
        let m = (left / 60.0).round() as u64;
        format!("{} h {} min", m / 60, m % 60)
    };
    format!(" · about {} left", words)
}

/// Seconds as minutes and seconds: 2 min 05 s, or 45 s.
fn fmt_secs(s: u64) -> String {
    if s >= 60 {
        format!("{} min {:02} s", s / 60, s % 60)
    } else {
        format!("{} s", s)
    }
}

/// A line of progress: how far a step has come, of how much, and how long it has left.
fn progress_line(label: &str, verb: &str, done: u64, total: Option<u64>, took: std::time::Duration) -> String {
    let left = total.map_or(String::new(), |t| time_left(took, done, t));
    match total {
        // A file read by its size says how much of it is read.
        Some(t) if verb == "read the file" => format!("{}: read {} % of the file{}", label, (done * 100 / t.max(1)).min(100), left),
        Some(t) if verb == "rendered" => format!("{}: rendered {} % of the picture{}", label, (done * 100 / t.max(1)).min(100), left),
        // A step that counts features: "sent requests for 40 of 200 features".
        Some(t) if verb == "read" || verb.ends_with(" for") => {
            format!("{}: {} {} of {} features ({} %){}", label, verb, fmt_count(done), fmt_count(t), (done * 100 / t.max(1)).min(100), left)
        }
        // Listening for a while: how long, of how long, and what has come.
        Some(t) if verb.starts_with("seconds listened") => {
            let rest = verb.split_once(" · ").map_or("", |v| v.1);
            format!("{}: listened {} of {} ({} %){} · {}", label, fmt_secs(done), fmt_secs(t), (done * 100 / t.max(1)).min(100), left, rest)
        }
        // A count with what has come after it: "3 of 60 readings (5 %) · about 9 min left · 118 records…".
        Some(t) if verb.contains(" · ") => {
            let (noun, rest) = verb.split_once(" · ").unwrap_or((verb, ""));
            format!("{}: {} of {} {} ({} %){} · {}", label, fmt_count(done), fmt_count(t), noun, (done * 100 / t.max(1)).min(100), left, rest)
        }
        // A step that counts something else, which the verb names: "3 of 12 files".
        Some(t) => format!("{}: {} of {} {} ({} %){}", label, fmt_count(done), fmt_count(t), verb, (done * 100 / t.max(1)).min(100), left),
        None if verb == "pages" => format!("{}: {} so far", label, if done == 1 { "1 page".to_string() } else { format!("{} pages", fmt_count(done)) }),
        None => format!("{}: {} {} features so far", label, verb, fmt_count(done)),
    }
}

/// What a run reports while it is going on.
pub enum Progress<'a> {
    /// The node is about to run.
    Started { id: &'a str },
    /// The node is done, with or without success.
    Finished { id: &'a str, result: &'a NodeResult },
    /// A line was written in the log. Lines come as they are written, also while a node is
    /// at work, such as how far a large file has been read.
    Log { entry: &'a LogEntry },
    /// Memory ran short, and what came out of these nodes was let go to make room: their
    /// results keep their counts, but not their data.
    LetGo { ids: &'a [String] },
}

/// Runs a workspace. An error in a node only stops what is downstream of it.
pub fn run(ws: &Workspace, backend: Option<&dyn Backend>, base_dir: &Path) -> RunResult {
    run_with(ws, backend, base_dir, &mut |_| {})
}

/// Runs a workspace and reports each node as it starts and finishes, so that a user
/// interface can show the counts while the run is going on.
pub fn run_with(ws: &Workspace, backend: Option<&dyn Backend>, base_dir: &Path, report: &mut dyn FnMut(Progress)) -> RunResult {
    run_stoppable(ws, backend, base_dir, report, &std::sync::atomic::AtomicBool::new(false))
}

/// Runs a workspace as `run_with` does, and stops when `stop` is set: the node at work is
/// broken off where it can be, and those that have not run are skipped. What has already
/// been done keeps its results.
pub fn run_stoppable(
    ws: &Workspace,
    backend: Option<&dyn Backend>,
    base_dir: &Path,
    report: &mut dyn FnMut(Progress),
    stop: &std::sync::atomic::AtomicBool,
) -> RunResult {
    run_opts(ws, backend, base_dir, report, RunOptions { stop: Some(stop), ..Default::default() })
}

/// How a run is done. The default runs every node, and cannot be stopped or paused.
#[derive(Default)]
pub struct RunOptions<'a> {
    /// Set to stop the run. The node at work is broken off where it can be.
    pub stop: Option<&'a std::sync::atomic::AtomicBool>,
    /// Set to pause the run, and cleared to go on. It waits between nodes and in long steps.
    pub pause: Option<&'a std::sync::atomic::AtomicBool>,
    /// The nodes to run. Those they need are run too, or taken from the cache. Nodes that
    /// are neither are left out of the result. None runs every node.
    pub fresh: Option<HashSet<String>>,
    /// Results of an earlier run. A node that is not among `fresh`, and has a result here
    /// with the key it has now, is not run again.
    pub cache: Option<&'a HashMap<String, NodeResult>>,
    /// Every node is in the run, not only those `fresh` needs: `fresh` then only says which
    /// must run, and the rest come from the cache when they have not changed.
    pub everything: bool,
    /// A trial run: every input reads at most this many features, or fewer if it is set to.
    pub sample: Option<usize>,
    /// What came out of a node is let go as soon as every node it feeds has run, as on the
    /// command line, where nothing looks at it afterwards. The largest step then sets the
    /// peak of memory, not all of them together. The results keep their counts and files.
    pub lean: bool,
}

/// Lets go of the outputs that every node they feed has used, and of what came in to the
/// nodes that have run.
/// Gives the nodes whose outputs were let go.
fn let_go(results: &mut HashMap<String, NodeResult>, live: &[&Edge], done: &HashSet<String>) -> Vec<String> {
    let mut gone = Vec::new();
    for (id, r) in results.iter_mut() {
        if !done.contains(id) {
            continue;
        }
        r.inputs.clear();
        if !r.outputs.is_empty() && live.iter().filter(|e| &e.from.0 == id).all(|e| done.contains(&e.to.0)) {
            r.let_go_of_outputs();
            gone.push(id.clone());
        }
    }
    gone
}

/// The model with every input set to read at most `n` features: a trial run. An input set
/// to fewer keeps its own number.
pub fn sampled(ws: &Workspace, n: usize) -> Workspace {
    let mut ws = ws.clone();
    for node in &mut ws.nodes {
        let Some(t) = node_type(&node.kind) else { continue };
        if t.group != nodes::Group::Reader || !t.params.iter().any(|p| p.key == "limit") {
            continue;
        }
        let own = node
            .params
            .get("limit")
            .and_then(|v| v.as_str().map(|s| s.trim().replace([' ', '\u{a0}'], "")).or_else(|| v.as_u64().map(|n| n.to_string())))
            .and_then(|s| s.parse::<usize>().ok());
        let limit = own.map_or(n, |o| o.min(n));
        node.params.insert("limit".into(), serde_json::json!(limit.to_string()));
    }
    ws
}

/// The nodes that the given ones get their data from, directly or further up, not
/// counting themselves.
pub fn upstream_of(ws: &Workspace, of: &HashSet<String>) -> HashSet<String> {
    let mut found: HashSet<String> = HashSet::new();
    let mut todo: Vec<String> = of.iter().cloned().collect();
    while let Some(id) = todo.pop() {
        let mut from: Vec<String> = ws.edges.iter().filter(|e| e.to.0 == id).map(|e| e.from.0.clone()).collect();
        if let Some(n) = ws.nodes.iter().find(|n| n.id == id) {
            from.extend(data_refs(n, ws).into_iter().map(|r| r.0));
        }
        for f in from {
            if !of.contains(&f) && found.insert(f.clone()) {
                todo.push(f);
            }
        }
    }
    found
}

/// The nodes that get data from the given one, directly or further down, not counting
/// itself.
pub fn downstream_of(ws: &Workspace, id: &str) -> HashSet<String> {
    let mut found: HashSet<String> = HashSet::new();
    let mut todo = vec![id.to_string()];
    while let Some(id) = todo.pop() {
        let takers: Vec<&str> = ws.nodes.iter().filter(|n| data_refs(n, ws).iter().any(|r| r.0 == id)).map(|n| n.id.as_str()).collect();
        for to in ws.edges.iter().filter(|e| e.from.0 == id).map(|e| e.to.0.as_str()).chain(takers) {
            if to != id && found.insert(to.to_string()) {
                todo.push(to.to_string());
            }
        }
    }
    found.remove(id);
    found
}

/// A key for each node that changes when anything that decides its result changes: its
/// type and settings, the variables, whether it is switched off, what is connected to it
/// and the keys of those nodes, and for an input the time its file was last changed.
pub fn node_keys(ws: &Workspace, base_dir: &Path) -> HashMap<String, u64> {
    fn key_of(id: &str, ws: &Workspace, base_dir: &Path, keys: &mut HashMap<String, u64>, busy: &mut HashSet<String>) -> u64 {
        if let Some(k) = keys.get(id) {
            return *k;
        }
        let Some(n) = ws.nodes.iter().find(|n| n.id == id) else { return 0 };
        // A loop has no key of its own.
        if !busy.insert(id.to_string()) {
            return 0;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        n.kind.hash(&mut h);
        n.disabled.hash(&mut h);
        let params = expand_params(&n.params, &ws.variables).unwrap_or_else(|_| n.params.clone());
        serde_json::to_string(&params).unwrap_or_default().hash(&mut h);
        // A tool that reads a file, such as Input or Departures from GTFS, runs again when the
        // file has changed.
        let reads_file = n.kind == "Reader"
            || crate::nodes::node_type(&n.kind)
                .is_some_and(|t| t.params.iter().any(|p| p.key == "path" && matches!(p.kind, crate::nodes::ParamKind::FileOpen)));
        if reads_file {
            if let Some(path) = params.get("path").and_then(|p| p.as_str()).filter(|p| !p.contains("://")) {
                let file = base_dir.join(path);
                if let Ok(t) = std::fs::metadata(&file).and_then(|m| m.modified()) {
                    t.hash(&mut h);
                }
            }
        }
        let mut incoming: Vec<(&str, &str, u64)> = Vec::new();
        for e in ws.edges.iter().filter(|e| e.to.0 == id && !e.disabled) {
            let k = key_of(&e.from.0, ws, base_dir, keys, busy);
            incoming.push((e.to.1.as_str(), e.from.1.as_str(), k));
        }
        for (from, attr) in data_refs(n, ws) {
            let k = key_of(&from, ws, base_dir, keys, busy);
            incoming.push(("$", "", k));
            attr.hash(&mut h);
        }
        incoming.sort();
        incoming.hash(&mut h);
        busy.remove(id);
        let k = h.finish();
        keys.insert(id.to_string(), k);
        k
    }
    let mut keys = HashMap::new();
    let mut busy = HashSet::new();
    for n in &ws.nodes {
        key_of(&n.id, ws, base_dir, &mut keys, &mut busy);
    }
    keys
}

/// Runs a workspace with the given options: stopped, paused, only some of the nodes, and
/// with results of an earlier run used again where nothing has changed.
pub fn run_opts(ws: &Workspace, backend: Option<&dyn Backend>, base_dir: &Path, report: &mut dyn FnMut(Progress), opts: RunOptions) -> RunResult {
    let never = std::sync::atomic::AtomicBool::new(false);
    let still = std::sync::atomic::AtomicBool::new(false);
    let stop = opts.stop.unwrap_or(&never);
    let gate = nodes::Gate { stop, pause: opts.pause.unwrap_or(&still) };
    // Set when memory is too short to go on: the run ends as if stopped.
    let short = std::cell::Cell::new(false);
    let stopped = || short.get() || !gate.going();
    let owned;
    let ws = match opts.sample {
        Some(n) => {
            owned = sampled(ws, n);
            &owned
        }
        None => ws,
    };
    let keys = node_keys(ws, base_dir);
    let scope: Option<HashSet<String>> = opts.fresh.as_ref().filter(|_| !opts.everything).map(|f| {
        let mut all = upstream_of(ws, f);
        all.extend(f.iter().cloned());
        all
    });
    let in_scope = |id: &str| scope.as_ref().is_none_or(|s| s.contains(id));
    let must_run = |id: &str| opts.fresh.as_ref().is_none_or(|f| f.contains(id));
    let mut written: Vec<LogEntry> = Vec::new();
    let mut not_run = 0usize;
    let report: RefCell<&mut dyn FnMut(Progress)> = RefCell::new(report);
    let report = &report;
    let mut sent = 0usize;
    let t0 = Instant::now();
    let now = chrono::Local::now().naive_local();
    let mut log: Vec<LogEntry> = Vec::new();
    let mut results: HashMap<String, NodeResult> = HashMap::new();
    let (mut errors, mut warnings) = (0usize, 0usize);
    let ids: HashMap<&str, usize> = ws.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    if let Some(n) = opts.sample {
        log.push(LogEntry {
            level: Level::Warn,
            node: None,
            msg: format!("A trial run: every input reads at most the first {} features.", fmt_count(n as u64)),
        });
        warnings += 1;
    }
    // Where the run sends requests, or that it sends none.
    {
        let settings = crate::settings::current().ok();
        let reached: Vec<crate::outbound::Destination> =
            ws.nodes.iter().filter(|n| in_scope(&n.id)).flat_map(|n| crate::outbound::of_node(n, settings.as_ref())).collect();
        let hosts = crate::outbound::hosts(&reached);
        if crate::web::offline() {
            let msg = if hosts.is_empty() {
                "Running offline: nothing leaves the computer.".to_string()
            } else {
                format!("Running offline: nothing is sent, so the nodes that reach {} will stop.", hosts.join(", "))
            };
            log.push(LogEntry { level: Level::Info, node: None, msg });
        } else if !hosts.is_empty() {
            log.push(LogEntry { level: Level::Info, node: None, msg: format!("This run reaches beyond the computer: {}", hosts.join(", ")) });
        }
    }

    // Connections that point to nodes or ports that do not exist give an error on the target node.
    let mut bad_edges: HashMap<&str, String> = HashMap::new();
    let mut live: Vec<&Edge> = Vec::new();
    for e in ws.edges.iter().filter(|e| !e.disabled) {
        let (from, to) = (ids.get(e.from.0.as_str()), ids.get(e.to.0.as_str()));
        let problem = match (from, to) {
            (None, _) => Some(format!("A connection starts at the node {}, which does not exist.", e.from.0)),
            (_, None) => {
                log.push(LogEntry {
                    level: Level::Warn,
                    node: None,
                    msg: format!("A connection goes to the node {}, which does not exist. It was skipped.", e.to.0),
                });
                warnings += 1;
                continue;
            }
            (Some(&f), Some(&t)) => {
                let (ft, tt) = (node_type(&ws.nodes[f].kind), node_type(&ws.nodes[t].kind));
                if ft.is_some_and(|x| !x.outputs_for(&ws.nodes[f].params).contains(&e.from.1)) {
                    Some(format!("There is no output port {} on {}.", e.from.1, ws.nodes[f].label()))
                } else if tt.is_some_and(|x| !x.inputs_for(&ws.nodes[t].params).contains(&e.to.1.as_str())) {
                    Some(format!("There is no input port {} on {}.", e.to.1, ws.nodes[t].label()))
                } else {
                    None
                }
            }
        };
        match problem {
            Some(p) => {
                bad_edges.entry(e.to.0.as_str()).or_insert(p);
            }
            None => live.push(e),
        }
    }

    // A node that takes a value from the data of another runs after it, as if connected.
    let ref_edges: Vec<Edge> = ws
        .nodes
        .iter()
        .filter(|n| !n.disabled)
        .flat_map(|n| data_refs(n, ws).into_iter().map(move |(from, _)| Edge::new((from, String::new()), (n.id.clone(), String::new()))))
        .collect();
    live.extend(ref_edges.iter());
    // Topological order. Nodes that are left over are part of a loop.
    let mut indeg: Vec<usize> = vec![0; ws.nodes.len()];
    for e in &live {
        indeg[ids[e.to.0.as_str()]] += 1;
    }
    let mut queue: std::collections::VecDeque<usize> = (0..ws.nodes.len()).filter(|i| indeg[*i] == 0).collect();
    let mut order: Vec<usize> = Vec::new();
    while let Some(i) = queue.pop_front() {
        order.push(i);
        for e in live.iter().filter(|e| ids[e.from.0.as_str()] == i) {
            let t = ids[e.to.0.as_str()];
            indeg[t] -= 1;
            if indeg[t] == 0 {
                queue.push_back(t);
            }
        }
    }
    // Make zip file packs what the others wrote, so it runs after them all.
    let (zips, rest): (Vec<usize>, Vec<usize>) = order.into_iter().partition(|i| ws.nodes[*i].kind == "ZipWriter");
    let mut order = rest;
    order.extend(zips);
    // Inputs whose files can go through the model a chunk at a time, with the nodes after them.
    let chains = crate::chunks::chains(ws, &live, &order);
    let mut streamed: HashSet<String> = HashSet::new();
    let fail = |msg: String| NodeResult {
        status: Status::Error,
        error: Some(msg),
        warnings: vec![],
        outputs: HashMap::new(),
        inputs: HashMap::new(),
        files: vec![],
        sources: vec![],
        ms: 0.0,
        ..Default::default()
    };
    for (i, n) in ws.nodes.iter().enumerate() {
        if !order.contains(&i) && in_scope(&n.id) {
            let msg = "The node is part of a loop and cannot run.".to_string();
            log.push(LogEntry { level: Level::Error, node: Some(n.id.clone()), msg: format!("{}: {}", n.label(), msg) });
            finish(&mut results, report, &n.id, fail(msg));
            errors += 1;
        }
    }

    // The nodes that are switched off, and those that rest because of them.
    let mut idle: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut done: HashSet<String> = HashSet::new();
    // The results stay to be looked at, unless memory runs short: then what is done is let
    // go, as on the command line, rather than the program being taken down.
    let mut lean = opts.lean;
    for &i in &order {
        let memory = if stopped() { None } else { crate::memory::now() };
        if !lean && memory.is_some_and(|m| m.low()) {
            lean = true;
            log.push(LogEntry {
                level: Level::Warn,
                node: None,
                msg: format!(
                    "Memory is short, {} left: what came out of the nodes that are done is let go as the run goes on, to make room. Their counts stay; a node run again shows its data.",
                    memory.map(|m| m.describe()).unwrap_or_default()
                ),
            });
            warnings += 1;
            flush(&log, &mut sent, report);
        }
        if lean {
            let gone = let_go(&mut results, &live, &done);
            if !gone.is_empty() && !opts.lean {
                (report.borrow_mut())(Progress::LetGo { ids: &gone });
            }
        }
        if memory.is_some_and(|m| m.too_low()) {
            // What was let go is freed by the one who follows the run too, a moment later.
            let mut left = memory;
            for _ in 0..30 {
                if left.is_none_or(|m| !m.too_low()) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
                left = crate::memory::now();
            }
            if let Some(m) = left.filter(|m| m.too_low()) {
                short.set(true);
                log.push(LogEntry {
                    level: Level::Error,
                    node: None,
                    msg: format!(
                        "Stopped: only {} of memory is left, and the next node would likely take the program down. Close other programs, or run the model with og run, which keeps less.",
                        m.describe()
                    ),
                });
                errors += 1;
                flush(&log, &mut sent, report);
            }
        }
        done.insert(ws.nodes[i].id.clone());
        let n = &ws.nodes[i];
        if !in_scope(&n.id) {
            continue;
        }
        // Run already, a chunk at a time, with the input before it.
        if streamed.contains(&n.id) {
            continue;
        }
        let push_error = |log: &mut Vec<LogEntry>, msg: String| {
            log.push(LogEntry { level: Level::Error, node: Some(n.id.clone()), msg: format!("{}: {}", n.label(), msg) });
        };
        let ty = match node_type(&n.kind) {
            Some(t) => t,
            None => {
                let msg = format!("Unknown node type: {}.", n.kind);
                push_error(&mut log, msg.clone());
                finish(&mut results, report, &n.id, fail(msg));
                errors += 1;
                continue;
            }
        };
        if let Some(msg) = bad_edges.get(n.id.as_str()) {
            push_error(&mut log, msg.clone());
            finish(&mut results, report, &n.id, fail(msg.clone()));
            errors += 1;
            continue;
        }
        let nothing = |status: Status, why: &str| NodeResult {
            status,
            error: Some(why.to_string()),
            warnings: vec![],
            outputs: HashMap::new(),
            inputs: HashMap::new(),
            files: vec![],
            sources: vec![],
            ms: 0.0,
            ..Default::default()
        };
        if stopped() {
            finish(&mut results, report, &n.id, nothing(Status::Skipped, "Stopped before it ran."));
            idle.insert(n.id.as_str());
            not_run += 1;
            continue;
        }
        if n.disabled {
            log.push(LogEntry { level: Level::Info, node: Some(n.id.clone()), msg: format!("{}: disabled", n.label()) });
            finish(&mut results, report, &n.id, nothing(Status::Disabled, "The node is disabled."));
            idle.insert(n.id.as_str());
            continue;
        }
        // A result from an earlier run, made with the same settings and the same data.
        let reusable = opts
            .cache
            .filter(|_| !must_run(&n.id))
            .and_then(|c| c.get(&n.id))
            .filter(|r| r.key == keys.get(&n.id).copied().unwrap_or(0) && r.key != 0 && matches!(r.status, Status::Ok | Status::Warn));
        let fed = live.iter().filter(|e| e.to.0 == n.id).all(|e| results.get(&e.from.0).is_some_and(|r| matches!(r.status, Status::Ok | Status::Warn)));
        if let (Some(old), true) = (reusable, fed) {
            let mut r = old.clone();
            r.cached = true;
            let ports = ty.outputs_for(&n.params);
            let counts: Vec<String> = ports
                .iter()
                .map(|p| {
                    let c = fmt_count(r.outputs.get(p).map_or(0, |t| t.len()) as u64);
                    if ports.len() > 1 {
                        format!("{} {}", p, c)
                    } else {
                        c
                    }
                })
                .collect();
            let msg =
                if counts.is_empty() { format!("{}: from the cache", n.label()) } else { format!("{}: {} out, from the cache", n.label(), counts.join(", ")) };
            log.push(LogEntry { level: Level::Info, node: Some(n.id.clone()), msg });
            finish(&mut results, report, &n.id, r);
            continue;
        }
        // A large file, through the chain after its input a chunk at a time.
        if let Some(chain) = chains.get(&i) {
            let all_run = chain.members.iter().all(|&m| {
                let id = ws.nodes[m].id.as_str();
                in_scope(id) && !bad_edges.contains_key(id) && !ws.nodes[m].disabled
            });
            if all_run {
                flush(&log, &mut sent, report);
                let mut tally = (0usize, 0usize);
                let handled =
                    run_in_chunks(ws, chain, &live, backend, base_dir, now, gate, report, &mut results, &mut log, &mut sent, &mut written, &mut tally);
                if let Some(handled) = handled {
                    errors += tally.0;
                    warnings += tally.1;
                    streamed.extend(handled);
                    continue;
                }
            }
        }
        flush(&log, &mut sent, report);
        (report.borrow_mut())(Progress::Started { id: &n.id });
        // How far a long step has come, written in the log as it goes.
        let steps: RefCell<Vec<LogEntry>> = RefCell::new(Vec::new());
        let last = std::cell::Cell::new((String::new(), u64::MAX));
        let began = std::time::Instant::now();
        let progress = |verb: &str, done: u64, total: Option<u64>| {
            let Some(step) = progress_step(verb, done, total) else { return };
            let (last_verb, last_step) = last.take();
            let same = last_verb == verb && last_step == step;
            last.set((verb.to_string(), step));
            if same || (step == 0 && total.is_some()) || (total.is_none() && done == 0) {
                return;
            }
            let msg = progress_line(n.label(), verb, done, total, began.elapsed());
            let entry = LogEntry { level: Level::Info, node: Some(n.id.clone()), msg };
            (report.borrow_mut())(Progress::Log { entry: &entry });
            steps.borrow_mut().push(entry);
        };
        // A line of its own in the log, written at once, such as from a model run by this one.
        let say = |level: Level, msg: &str| {
            let entry = LogEntry { level, node: Some(n.id.clone()), msg: msg.to_string() };
            (report.borrow_mut())(Progress::Log { entry: &entry });
            steps.borrow_mut().push(entry);
        };
        let mut ctx = NodeCtx {
            say: &say,
            backend,
            base_dir,
            node_name: n.label(),
            notes: Notes::default(),
            files: Vec::new(),
            sources: Vec::new(),
            now,
            progress: &progress,
            gate,
            parts: Vec::new(),
            open_ports: ty.inputs_for(&n.params).into_iter().filter(|port| !live.iter().any(|e| e.to.0 == n.id && e.to.1 == *port)).collect(),
            written: if n.kind == "ZipWriter" {
                ws.nodes
                    .iter()
                    .filter(|m| m.kind != "ZipWriter" && node_type(&m.kind).is_some_and(|t| t.group == nodes::Group::Writer))
                    .filter_map(|m| results.get(&m.id).map(|r| (m.label().to_string(), r.files.clone())))
                    .flat_map(|(label, files)| files.into_iter().map(move |f| (label.clone(), f)))
                    .collect()
            } else {
                Vec::new()
            },
            variables: &ws.variables,
            chunk: 0,
            rows_before: 0,
        };
        let started = Instant::now();
        let mut inputs: Inputs = HashMap::new();
        let mut blocked = false;
        // A port whose every connection comes from something that is switched off.
        let mut starved: Option<&str> = None;
        // A port of a writer that nothing is connected to.
        let mut unfed: Option<&str> = None;
        let mut failure: Option<String> = None;
        let in_ports = ty.inputs_for(&n.params);
        for port in &in_ports {
            // A port of an input, such as Paths, is only there when something is connected:
            // otherwise the input reads its own file.
            if ty.group == nodes::Group::Reader && !live.iter().any(|e| e.to.0 == n.id && e.to.1 == *port) {
                continue;
            }
            let mut tables = Vec::new();
            let mut off = 0;
            if ty.group == nodes::Group::Writer && !live.iter().any(|e| e.to.0 == n.id && e.to.1 == *port) {
                unfed = Some(port);
            }
            for e in live.iter().filter(|e| e.to.0 == n.id && e.to.1 == *port) {
                match results.get(&e.from.0) {
                    // What is switched off sends nothing, and that is not a failure.
                    Some(_) if idle.contains(e.from.0.as_str()) => off += 1,
                    Some(r) if r.status != Status::Error && r.status != Status::Skipped => {
                        let table = r.outputs.get(&e.from.1).cloned().unwrap_or_default();
                        if nodes::keeps_apart(&n.kind, port) {
                            // Through junctions, the stream is still that of the tool it comes from.
                            let (from_node, from_port) = nodes::junction::origin(
                                &e.from.0,
                                &e.from.1,
                                &|j| ws.edges.iter().filter(|w| w.to.0 == j).map(|w| (w.from.0.clone(), w.from.1.clone())).collect(),
                                &|j| ws.nodes.iter().any(|x| x.id == j && nodes::junction::is_junction(&x.kind)),
                            );
                            let source = ws.nodes.iter().find(|x| x.id == from_node);
                            let many = source.and_then(|x| node_type(&x.kind)).is_some_and(|t| t.outputs_for(&source.expect("found").params).len() > 1);
                            let name = source.map_or(from_node.clone(), |x| x.label().to_string());
                            let label = if many { format!("{} · {}", name, from_port) } else { name };
                            let heading = match source {
                                Some(x) if x.name.is_empty() && !x.comment.trim().is_empty() && !x.comment.contains('\n') && x.comment.trim().len() <= 80 => {
                                    x.comment.trim().to_string()
                                }
                                _ => label.clone(),
                            };
                            ctx.parts.push(nodes::Part { port, from: format!("{}:{}", from_node, from_port), label, heading, table });
                            continue;
                        }
                        tables.push(table);
                    }
                    _ => blocked = true,
                }
            }
            if tables.is_empty() && off > 0 && !ctx.parts.iter().any(|x| x.port == *port) {
                starved = Some(port);
            }
            match nodes::merge_tables(tables, backend, "incoming streams", &mut ctx.notes) {
                Ok(t) => {
                    inputs.insert(port, t);
                }
                Err(e) => {
                    failure = Some(e.0);
                    inputs.insert(port, Arc::new(Table::default()));
                }
            }
        }
        if blocked {
            log.push(LogEntry { level: Level::Warn, node: Some(n.id.clone()), msg: format!("{}: skipped because a node upstream failed", n.label()) });
            warnings += 1;
            finish(
                &mut results,
                report,
                &n.id,
                NodeResult {
                    status: Status::Skipped,
                    error: Some("Skipped because a node upstream failed.".into()),
                    warnings: vec![],
                    outputs: HashMap::new(),
                    inputs: HashMap::new(),
                    files: vec![],
                    sources: vec![],
                    ms: 0.0,
                    ..Default::default()
                },
            );
            continue;
        }
        if let Some(port) = unfed {
            // A writer with nothing connected would write an empty file over a good one.
            let why = format!("Skipped because nothing is connected to {}.", port);
            log.push(LogEntry { level: Level::Info, node: Some(n.id.clone()), msg: format!("{}: skipped, since nothing is connected to {}", n.label(), port) });
            finish(&mut results, report, &n.id, nothing(Status::Skipped, &why));
            idle.insert(n.id.as_str());
            continue;
        }
        if let Some(port) = starved {
            // Running on nothing would write empty files over good ones. So the node rests.
            let why = format!("Skipped because what feeds {} is disabled.", port);
            log.push(LogEntry { level: Level::Info, node: Some(n.id.clone()), msg: format!("{}: skipped, since what feeds {} is disabled", n.label(), port) });
            finish(&mut results, report, &n.id, nothing(Status::Skipped, &why));
            idle.insert(n.id.as_str());
            continue;
        }
        // A tool that works on features gets the points of a point cloud as features.
        if !crate::cloud::takes_clouds(&n.kind) {
            for t in inputs.values_mut() {
                if t.points.is_some() {
                    *t = crate::cloud::as_features(t, &mut ctx.notes);
                }
            }
            for part in ctx.parts.iter_mut() {
                if part.table.points.is_some() {
                    part.table = crate::cloud::as_features(&part.table, &mut ctx.notes);
                }
            }
        }
        let merge_failed = failure.is_some();
        let outcome = match failure {
            Some(msg) => Err(GbError(msg)),
            None => match with_data_values(n, ws, &results, &ws.variables).and_then(|vars| expand_params(&n.params, &vars)) {
                Ok(params) if ty.rejects(&n.params) => nodes::run_rejecting(ty, &P::new(&params, ty.params), &inputs, &mut ctx),
                Ok(params) => {
                    // An input that would read its file in chunks says why it reads it whole.
                    if n.kind == "Reader" {
                        match whole_why(ws, &live, &order, i, &P::new(&params, ty.params), base_dir) {
                            Some((true, why)) => ctx.notes.warn(why),
                            Some((false, why)) => ctx.notes.info(why),
                            None => {}
                        }
                    }
                    crate::crash::guarded(n.label(), || (ty.run)(&P::new(&params, ty.params), &inputs, &mut ctx))
                }
                Err(e) => Err(e),
            },
        };
        let took = started.elapsed().as_secs_f64() * 1000.0;
        // The steps were reported as they came, so they are not sent again.
        let steps = steps.take();
        let reported_all = sent == log.len();
        log.extend(steps);
        if reported_all {
            sent = log.len();
        }
        let kept_inputs: HashMap<String, Arc<Table>> = inputs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        match outcome {
            // Broken off because the run was stopped. Not an error in the node.
            Err(_) if stopped() => {
                log.push(LogEntry { level: Level::Warn, node: Some(n.id.clone()), msg: format!("{}: stopped after {}", n.label(), fmt_duration(took)) });
                let mut r = nothing(Status::Skipped, "Stopped while it ran.");
                r.inputs = kept_inputs;
                r.ms = took;
                finish(&mut results, report, &n.id, r);
                idle.insert(n.id.as_str());
                not_run += 1;
            }
            // Nothing came in, and the node stopped on an attribute that only the features
            // would have brought: it passes nothing on, as if it had run, so that a request that
            // went to Failed does not turn into a row of errors further on.
            Err(e) if !merge_failed && starved_of_all(&inputs, &ctx.parts) && is_missing_attribute(&e.0) => {
                // What it said is kept, in case the name is wrong also when features come.
                let msg = format!("{}: nothing came in, so nothing went out. It said: {}", n.label(), e.0);
                log.push(LogEntry { level: Level::Info, node: Some(n.id.clone()), msg });
                let outputs: HashMap<String, Arc<Table>> =
                    ty.outputs_for(&n.params).into_iter().map(|p| (p, Arc::new(inputs.values().next().map(|t| t.like()).unwrap_or_default()))).collect();
                let mut r = nothing(Status::Ok, "");
                r.error = None;
                r.outputs = outputs;
                r.inputs = kept_inputs;
                r.ms = took;
                r.warnings = ctx.notes.warnings;
                finish(&mut results, report, &n.id, r);
            }
            Err(e) => {
                push_error(&mut log, e.0.clone());
                errors += 1;
                finish(
                    &mut results,
                    report,
                    &n.id,
                    NodeResult {
                        status: Status::Error,
                        error: Some(e.0),
                        warnings: ctx.notes.warnings,
                        outputs: HashMap::new(),
                        inputs: kept_inputs,
                        files: vec![],
                        sources: ctx.sources,
                        ms: took,
                        ..Default::default()
                    },
                );
            }
            Ok(mut outs) => {
                // Geometry to 2D leaves the 3D model behind on purpose.
                if n.kind != "Force2D" {
                    carry_models(&inputs, &mut outs);
                }
                let outputs: HashMap<String, Arc<Table>> = outs.into_iter().map(|(k, v)| (k.to_string(), Arc::new(v))).collect();
                let parts = &ctx.parts;
                let count = |port: &&str, map: &HashMap<String, Arc<Table>>| {
                    // A port that keeps its streams apart counts what came in on all of them.
                    let apart: usize = parts.iter().filter(|x| x.port == *port).map(|x| x.table.count()).sum();
                    fmt_count((map.get(*port).map_or(0, |t| t.count()) + apart) as u64)
                };
                let named = |ports: &[&str], labels: &[String], map: &HashMap<String, Arc<Table>>| {
                    ports
                        .iter()
                        .zip(labels)
                        .map(|(p, label)| if ports.len() > 1 { format!("{} {}", label, count(p, map)) } else { count(p, map) })
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let ports = ty.outputs_for(&n.params);
                // Ports named after values are quoted in the log, so that "1" 6 is not read as 16.
                let shown: Vec<String> =
                    ports.iter().enumerate().map(|(i, p)| if ty.ports.is_some() && i + 1 < ports.len() { format!("\"{}\"", p) } else { p.clone() }).collect();
                let ports: Vec<&str> = ports.iter().map(|p| p.as_str()).collect();
                let mut msg = format!("{}: ", n.label());
                // View writes nothing; it only keeps what comes in to be looked at.
                let writer = ty.group == nodes::Group::Writer && n.kind != "Viewer";
                let mut wrote = String::new();
                // The ports something came in on: an input with nothing on Paths has none.
                let fed: Vec<&str> = if ty.group == nodes::Group::Reader {
                    in_ports.iter().copied().filter(|p| kept_inputs.contains_key(*p)).collect()
                } else {
                    in_ports.clone()
                };
                if writer {
                    // An output says how much it wrote.
                    let input = kept_inputs.get("Input");
                    let layers = parts.iter().filter(|x| x.port == "Layers").count();
                    wrote = match input {
                        _ if ty.inputs == ["Layers"] => format!("{} {}", layers, if layers == 1 { "layer" } else { "layers" }),
                        _ if ty.inputs == ["Sections"] => {
                            let n = parts.iter().filter(|x| x.port == "Sections").count();
                            format!("{} {}", n, if n == 1 { "section" } else { "sections" })
                        }
                        _ if ty.inputs == ["Pictures"] => {
                            let n = parts.iter().filter(|x| x.port == "Pictures" && x.table.image.is_some()).count();
                            format!("{} {}", n, if n == 1 { "picture" } else { "pictures" })
                        }
                        Some(t) if t.image.is_some() => "an image".to_string(),
                        Some(t) if t.points.is_some() => format!("{} points", fmt_count(t.count() as u64)),
                        Some(t) => format!("{} {}", fmt_count(t.len() as u64), if t.len() == 1 { "feature" } else { "features" }),
                        None => "nothing".to_string(),
                    };
                    msg += &format!("{} written", wrote.trim_start_matches("an "));
                } else if n.kind == "Viewer" {
                    msg = n.label().to_string();
                } else if !fed.is_empty() {
                    let labels: Vec<String> = fed.iter().map(|p| p.to_string()).collect();
                    msg += &format!("{} in", named(&fed, &labels, &kept_inputs));
                }
                if !fed.is_empty() && !ports.is_empty() {
                    msg += " → ";
                }
                if !ports.is_empty() {
                    msg += &format!("{} out", named(&ports, &shown, &outputs));
                }
                // The files that go with another, such as a world file, are not named.
                let companion = |f: &PathBuf| {
                    let name = f.to_string_lossy().to_lowercase();
                    [".aux.xml", ".pgw", ".jgw"].iter().any(|e| name.ends_with(e))
                };
                let names: Vec<String> =
                    ctx.files.iter().filter(|f| !companion(f)).map(|f| f.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()).collect();
                for f in &names {
                    msg += &format!(" → {}", f);
                }
                if writer {
                    let to = if names.is_empty() { String::new() } else { format!(" to {}", names.join(", ")) };
                    written.push(LogEntry { level: Level::Info, node: Some(n.id.clone()), msg: format!("{} wrote {}{}", n.label(), wrote, to) });
                }
                // Data that vanishes without a word is the hardest to find: features came in
                // and nothing went out, or an input read nothing, and the tool said nothing
                // about it. Then the log says so, at the first node where it happens.
                if ctx.notes.warnings.is_empty() && n.kind != "Viewer" {
                    let came: usize = fed.iter().filter_map(|p| kept_inputs.get(*p)).map(|t| t.count()).sum();
                    let held_more = |t: &Table| t.image.is_some() || t.grid.is_some() || t.mesh.is_some() || t.series.is_some();
                    let went: usize = outputs.values().map(|t| t.count()).sum::<usize>() + parts.iter().map(|x| x.table.count()).sum::<usize>();
                    let other = outputs.values().any(|t| held_more(t)) || parts.iter().any(|x| held_more(&x.table));
                    if writer {
                        let input = kept_inputs.get("Input");
                        if input.is_some_and(|t| t.count() == 0 && !held_more(t)) && ty.inputs == ["Input"] {
                            ctx.notes.warn("Nothing came in, so nothing was written.".to_string());
                        }
                    } else if !ports.is_empty() && went == 0 && !other {
                        // With nothing on its first port, the stream it works on, a tool such
                        // as Join by location has nothing to send on, however much the others
                        // hold: the features of Join are what the stream is matched against.
                        let main_empty =
                            ty.inputs.len() > 1 && ty.inputs.first().and_then(|p| kept_inputs.get(*p)).is_none_or(|t| t.count() == 0 && !held_more(t));
                        if came > 0 && !main_empty {
                            ctx.notes.warn(format!(
                                "{} came in, but nothing went out. Look at the settings, or at the attributes and coordinate system of what came in.",
                                if came == 1 { "1 feature".to_string() } else { format!("{} features", fmt_count(came as u64)) }
                            ));
                        } else if ty.group == nodes::Group::Reader && fed.is_empty() {
                            ctx.notes.warn("Nothing was read. Is the file, layer or answer empty, or does a filter or an extent leave nothing?".to_string());
                        }
                    }
                }
                // What a node keeps in memory, when it is much, so that it can be found.
                let held: usize = outputs.values().map(|t| t.approx_bytes()).sum();
                if held > 500_000_000 {
                    ctx.notes.info(format!("about {} MB in memory", fmt_count((held / 1_000_000) as u64)));
                }
                if !ctx.notes.info.is_empty() {
                    msg += &format!(" · {}", ctx.notes.info.join(", "));
                }
                msg += &format!(" ({})", fmt_duration(took));
                log.push(LogEntry { level: Level::Info, node: Some(n.id.clone()), msg });
                for w in &ctx.notes.warnings {
                    log.push(LogEntry { level: Level::Warn, node: Some(n.id.clone()), msg: format!("{}: {}", n.label(), w) });
                    warnings += 1;
                }
                let status = if ctx.notes.warnings.is_empty() { Status::Ok } else { Status::Warn };
                finish(
                    &mut results,
                    report,
                    &n.id,
                    NodeResult {
                        status,
                        error: None,
                        warnings: ctx.notes.warnings,
                        outputs,
                        inputs: kept_inputs,
                        files: ctx.files,
                        sources: ctx.sources,
                        ms: took,
                        ..Default::default()
                    },
                );
            }
        }
    }

    if opts.lean {
        let_go(&mut results, &live, &done);
    }
    // Each output and what it wrote, together at the end.
    log.extend(written);
    for (id, r) in results.iter_mut() {
        r.key = keys.get(id).copied().unwrap_or(0);
    }
    let ran = ws.nodes.iter().filter(|n| in_scope(&n.id)).count();
    let total = t0.elapsed().as_secs_f64() * 1000.0;
    let how = if stopped() && not_run > 0 {
        format!("stopped, {} {} did not run", not_run, if not_run == 1 { "node" } else { "nodes" })
    } else if errors > 0 {
        format!("ended with {} {}", errors, if errors == 1 { "error" } else { "errors" })
    } else {
        "finished".to_string()
    };
    log.push(LogEntry {
        level: if errors > 0 {
            Level::Error
        } else if stopped() && not_run > 0 {
            Level::Warn
        } else {
            Level::Info
        },
        node: None,
        msg: format!(
            "Run {}: {} {}, {} {}, {}",
            how,
            ran,
            if ran == 1 { "node" } else { "nodes" },
            warnings,
            if warnings == 1 { "warning" } else { "warnings" },
            fmt_duration(total)
        ),
    });
    flush(&log, &mut sent, report);
    RunResult { nodes: results, log, order: order.iter().map(|i| ws.nodes[*i].id.clone()).collect(), errors, warnings, ms: total }
}

/// A stream that keeps some of the features of one with a 3D model, as they were, as a filter
/// or a sort does, keeps their part of the model too: so that the buildings of a city model
/// that pass a test can be rendered, without every such tool having to know of models.
pub(crate) fn carry_models(inputs: &crate::nodes::Inputs, outs: &mut crate::nodes::Outputs) {
    let sources: Vec<&Table> = inputs
        .values()
        .map(|t| t.as_ref())
        .filter(|t| t.mesh.as_ref().is_some_and(|m| m.objects.len() == t.features.len()) && t.features.len() <= 500_000)
        .collect();
    if sources.is_empty() || outs.iter().all(|(_, o)| o.mesh.is_some() || o.features.is_empty()) {
        return;
    }
    // A feature is found again by its attributes and geometry; where a tool changed the
    // attributes, as Keep attributes or Calculate do, by its geometry alone, when every
    // feature has one.
    let key = |f: &crate::model::Feature| format!("{:?}|{:?}", f.attrs, f.geom);
    let shape = |f: &crate::model::Feature| format!("{:?}", f.geom);
    for src in sources {
        let index = |by: &dyn Fn(&crate::model::Feature) -> String| {
            let mut rows_of: HashMap<String, std::collections::VecDeque<usize>> = HashMap::new();
            for (i, f) in src.features.iter().enumerate() {
                rows_of.entry(by(f)).or_default().push_back(i);
            }
            rows_of
        };
        let names = src.field_names();
        let all_shaped = src.features.iter().all(|f| f.geom.is_some());
        let (by_all, mut by_shape) = (index(&key), None);
        for (_, out) in outs.iter_mut() {
            if out.mesh.is_some() || out.features.is_empty() {
                continue;
            }
            let same_fields = out.field_names() == names;
            if !same_fields && !(all_shaped && out.features.iter().all(|f| f.geom.is_some())) {
                continue;
            }
            let (mut taken, by): (_, &dyn Fn(&crate::model::Feature) -> String) =
                if same_fields { (by_all.clone(), &key) } else { (by_shape.get_or_insert_with(|| index(&shape)).clone(), &shape) };
            let rows: Option<Vec<usize>> = out.features.iter().map(|f| taken.get_mut(&by(f)).and_then(|q| q.pop_front())).collect();
            if let (Some(rows), Some(m)) = (rows, src.mesh.as_ref()) {
                out.mesh = Some(Arc::new(m.pick(&rows)));
            }
        }
    }
}

/// A node of a chain, and what has come of it over the chunks so far.
struct Link<'w> {
    node: &'w Node,
    ty: &'static nodes::NodeType,
    params: Params,
    /// What came in and went out with the first chunk, kept to look at.
    first_in: HashMap<String, Arc<Table>>,
    first_out: HashMap<String, Arc<Table>>,
    /// How many features came in and went out on each port, over all chunks.
    came: HashMap<String, usize>,
    went: HashMap<String, usize>,
    /// The attributes of each output port, as the first chunk made them.
    schema: HashMap<String, Vec<crate::model::Field>>,
    info: Vec<String>,
    warnings: Vec<String>,
    lines: Vec<LogEntry>,
    files: Vec<PathBuf>,
    ms: f64,
    /// The features that came in before the chunk at hand.
    rows: usize,
}

/// Makes a chunk fit the attributes the first chunk set: whole numbers among decimals
/// become decimals, anything becomes text where the first made text. What would change a
/// type that has been written, such as decimals where whole numbers were, is an error.
fn fit_chunk(first: &[crate::model::Field], t: &mut Table, before: usize, tool: &str) -> std::result::Result<(), String> {
    use crate::model::{coerce, FieldType};
    let names = |f: &[crate::model::Field]| f.iter().map(|x| x.name.clone()).collect::<Vec<_>>();
    if names(first) != names(&t.fields) {
        return Err(format!(
            "The attributes changed after {} features, when the file went through in chunks: the first chunk made {}, a later one {}. Set Read in parts to Never in the input, so that it is read whole.",
            fmt_count(before as u64),
            names(first).join(", "),
            names(&t.fields).join(", ")
        ));
    }
    for (k, f) in first.iter().enumerate() {
        let now = t.fields[k].ty;
        if now == f.ty {
            continue;
        }
        let fits = matches!((f.ty, now), (FieldType::Real, FieldType::Int) | (FieldType::Text, _));
        if !fits {
            let word = |ty: FieldType| match ty {
                FieldType::Int => "whole numbers",
                FieldType::Real => "decimal numbers",
                FieldType::Text => "text",
            };
            return Err(format!(
                "{} became {} after {} features in {}, but the first chunk of the file made it {}, and so it was written. Set Read in parts to Never in the input, so that it is read whole, or make the values of one kind from the start.",
                f.name,
                word(now),
                fmt_count(before as u64),
                tool,
                word(f.ty)
            ));
        }
        t.fields[k].ty = f.ty;
        for feat in t.features.iter_mut() {
            let v = std::mem::replace(&mut feat.attrs[k], crate::model::Value::Null);
            feat.attrs[k] = coerce(v, f.ty);
        }
    }
    Ok(())
}

/// Runs an input and the chain after it a chunk of features at a time, when the input asks
/// for it or its file would not fit in memory. None, having done nothing, when the chain is
/// run as usual instead; otherwise the nodes it ran.
#[allow(clippy::too_many_arguments)]
fn run_in_chunks(
    ws: &Workspace,
    chain: &crate::chunks::Chain,
    live: &[&Edge],
    backend: Option<&dyn Backend>,
    base_dir: &Path,
    now: chrono::NaiveDateTime,
    gate: nodes::Gate,
    report: &RefCell<&mut dyn FnMut(Progress)>,
    results: &mut HashMap<String, NodeResult>,
    log: &mut Vec<LogEntry>,
    sent: &mut usize,
    written: &mut Vec<LogEntry>,
    tally: &mut (usize, usize),
) -> Option<Vec<String>> {
    use crate::chunks::CHUNK;
    let root = &ws.nodes[chain.root];
    let rty = node_type(&root.kind)?;
    let expanded =
        |n: &Node, results: &HashMap<String, NodeResult>| with_data_values(n, ws, results, &ws.variables).and_then(|vars| expand_params(&n.params, &vars)).ok();
    let root_params = expanded(root, results)?;
    let rp = P::new(&root_params, rty.params);
    let (file, size) = nodes::file_for_parts(&rp, base_dir)?;
    if !chunks_wanted(rp.get("parts").as_deref(), size) {
        return None;
    }
    let mut links: Vec<Link> = Vec::new();
    for &m in &chain.members {
        let node = &ws.nodes[m];
        links.push(Link {
            node,
            ty: node_type(&node.kind)?,
            params: expanded(node, results)?,
            first_in: HashMap::new(),
            first_out: HashMap::new(),
            came: HashMap::new(),
            went: HashMap::new(),
            schema: HashMap::new(),
            info: Vec::new(),
            warnings: Vec::new(),
            lines: Vec::new(),
            files: Vec::new(),
            ms: 0.0,
            rows: 0,
        });
    }
    // The members that write, checked again with the values of the variables in their paths.
    if links.iter().any(|l| l.node.kind == "Writer" && !crate::chunks::writes_in_chunks(&nodes::ext_of(Path::new(&writer_file_of(&l.params))))) {
        return None;
    }
    (report.borrow_mut())(Progress::Started { id: &root.id });
    let began = Instant::now();
    let steps: RefCell<Vec<LogEntry>> = RefCell::new(Vec::new());
    let say = |level: Level, msg: &str| {
        let entry = LogEntry { level, node: Some(root.id.clone()), msg: msg.to_string() };
        (report.borrow_mut())(Progress::Log { entry: &entry });
        steps.borrow_mut().push(entry);
    };
    let quiet = |_: &str, _: u64, _: Option<u64>| {};
    let mut rctx = NodeCtx {
        say: &say,
        backend,
        base_dir,
        node_name: root.label(),
        notes: Notes::default(),
        files: Vec::new(),
        sources: Vec::new(),
        now,
        progress: &quiet,
        gate,
        parts: Vec::new(),
        open_ports: Vec::new(),
        written: Vec::new(),
        variables: &ws.variables,
        chunk: 0,
        rows_before: 0,
    };
    let shown = file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let mut chunks = 0usize;
    let mut read = 0usize;
    let mut first_root: Option<Arc<Table>> = None;
    // The member that failed, by its place in the chain, and why.
    let mut failed: Option<(usize, String)> = None;
    let mut last_said = Instant::now();
    let outcome = nodes::read_in_parts(&rp, &mut rctx, &file, CHUNK, &mut |table: Table| -> Result<bool> {
        if chunks > 0 && table.is_empty() {
            return Ok(true);
        }
        let k = chunks;
        chunks += 1;
        if k == 0 {
            say(
                Level::Info,
                &format!("{}: {} is read in chunks of {} features, which go through the model one at a time", root.label(), shown, fmt_count(CHUNK as u64)),
            );
        }
        let before = read;
        read += table.len();
        let table = Arc::new(table);
        if k == 0 {
            first_root = Some(table.clone());
        }
        let mut outs: HashMap<String, HashMap<String, Arc<Table>>> = HashMap::new();
        outs.insert(root.id.clone(), HashMap::from([("Output".to_string(), table)]));
        for (mi, l) in links.iter_mut().enumerate() {
            let mut inputs: Inputs = HashMap::new();
            for port in l.ty.inputs_for(&l.params) {
                let tables: Vec<Arc<Table>> = live
                    .iter()
                    .filter(|e| e.to.0 == l.node.id && e.to.1 == port)
                    .filter_map(|e| outs.get(&e.from.0).and_then(|o| o.get(&e.from.1)).cloned())
                    .collect();
                if tables.is_empty() {
                    continue;
                }
                let merged = if tables.len() == 1 {
                    tables.into_iter().next().expect("one")
                } else {
                    match nodes::merge_tables(tables, backend, "incoming streams", &mut Notes::default()) {
                        Ok(t) => t,
                        Err(e) => {
                            failed = Some((mi, e.0));
                            return Ok(false);
                        }
                    }
                };
                *l.came.entry(port.to_string()).or_default() += merged.len();
                inputs.insert(port, merged);
            }
            let rows_in: usize = inputs.values().map(|t| t.len()).sum();
            if k == 0 {
                l.first_in = inputs.iter().map(|(p, t)| (p.to_string(), t.clone())).collect();
            }
            // View keeps the first chunk to look at.
            if l.node.kind == "Viewer" && k > 0 {
                l.rows += rows_in;
                continue;
            }
            let lines: RefCell<Vec<(Level, String)>> = RefCell::new(Vec::new());
            let say_m = |level: Level, msg: &str| lines.borrow_mut().push((level, msg.to_string()));
            let mut ctx = NodeCtx {
                say: &say_m,
                backend,
                base_dir,
                node_name: l.node.label(),
                notes: Notes::default(),
                files: Vec::new(),
                sources: Vec::new(),
                now,
                progress: &quiet,
                gate,
                parts: Vec::new(),
                open_ports: Vec::new(),
                written: Vec::new(),
                variables: &ws.variables,
                chunk: k,
                rows_before: l.rows,
            };
            let p = P::new(&l.params, l.ty.params);
            let t0 = Instant::now();
            let result = if l.ty.rejects(&l.params) {
                nodes::run_rejecting(l.ty, &p, &inputs, &mut ctx)
            } else {
                crate::crash::guarded(l.node.label(), || (l.ty.run)(&p, &inputs, &mut ctx))
            };
            l.ms += t0.elapsed().as_secs_f64() * 1000.0;
            l.rows += rows_in;
            for (level, msg) in lines.take() {
                if !l.lines.iter().any(|x| x.msg == msg) {
                    l.lines.push(LogEntry { level, node: Some(l.node.id.clone()), msg });
                }
            }
            for i in ctx.notes.info {
                if !l.info.contains(&i) {
                    l.info.push(i);
                }
            }
            for w in ctx.notes.warnings {
                if !l.warnings.contains(&w) {
                    l.warnings.push(w);
                }
            }
            for f in ctx.files {
                if !l.files.contains(&f) {
                    l.files.push(f);
                }
            }
            match result {
                Err(e) => {
                    failed = Some((mi, e.0));
                    return Ok(false);
                }
                Ok(o) => {
                    let mut ports = HashMap::new();
                    for (name, mut t) in o {
                        let name = name.to_string();
                        match l.schema.get(&name) {
                            None => {
                                l.schema.insert(name.clone(), t.fields.clone());
                            }
                            Some(first) => {
                                if let Err(e) = fit_chunk(first, &mut t, before, l.node.label()) {
                                    failed = Some((mi, e));
                                    return Ok(false);
                                }
                            }
                        }
                        *l.went.entry(name.clone()).or_default() += t.len();
                        let t = Arc::new(t);
                        if k == 0 {
                            l.first_out.insert(name.clone(), t.clone());
                        }
                        ports.insert(name, t);
                    }
                    outs.insert(l.node.id.clone(), ports);
                }
            }
        }
        if last_said.elapsed().as_secs() >= 5 {
            last_said = Instant::now();
            say(
                Level::Info,
                &format!(
                    "{}: {} features through the model, in {} chunks ({})",
                    root.label(),
                    fmt_count(read as u64),
                    chunks,
                    fmt_duration(began.elapsed().as_secs_f64() * 1000.0)
                ),
            );
        }
        Ok(gate.going())
    });
    let reader_error = match outcome {
        // The backend could not read the file in chunks, and nothing was read.
        Ok(false) => return None,
        Ok(true) => None,
        Err(e) => Some(e.0),
    };
    let stopped = !gate.going() && reader_error.is_none() && failed.is_none();
    // The lines said on the way were reported as they came.
    let reported_all = *sent == log.len();
    log.extend(steps.take());
    if reported_all {
        *sent = log.len();
    }
    let mut handled = vec![root.id.clone()];
    let took = began.elapsed().as_secs_f64() * 1000.0;
    // The input.
    {
        let mut warnings = rctx.notes.warnings.clone();
        let (status, error) = match (&reader_error, stopped) {
            (Some(e), _) => (Status::Error, Some(e.clone())),
            (None, true) => (Status::Skipped, Some("Stopped while it ran.".to_string())),
            _ => (if warnings.is_empty() { Status::Ok } else { Status::Warn }, None),
        };
        let mut info = rctx.notes.info.clone();
        info.push(format!(
            "read in {} {} of at most {}; the first is kept to look at",
            chunks,
            if chunks == 1 { "chunk" } else { "chunks" },
            fmt_count(CHUNK as u64)
        ));
        match &error {
            Some(e) if status == Status::Error => {
                log.push(LogEntry { level: Level::Error, node: Some(root.id.clone()), msg: format!("{}: {}", root.label(), e) });
                tally.0 += 1;
            }
            _ => log.push(LogEntry {
                level: Level::Info,
                node: Some(root.id.clone()),
                msg: format!("{}: {} out · {} ({})", root.label(), fmt_count(read as u64), info.join(", "), fmt_duration(took)),
            }),
        }
        for w in &warnings {
            log.push(LogEntry { level: Level::Warn, node: Some(root.id.clone()), msg: format!("{}: {}", root.label(), w) });
            tally.1 += 1;
        }
        let empty = first_root.clone().unwrap_or_default();
        finish(
            results,
            report,
            &root.id,
            NodeResult {
                status,
                error,
                warnings: std::mem::take(&mut warnings),
                outputs: HashMap::from([("Output".to_string(), empty)]),
                inputs: HashMap::new(),
                files: Vec::new(),
                sources: rctx.sources.clone(),
                ms: took,
                chunked: HashMap::from([("Output".to_string(), read)]),
                ..Default::default()
            },
        );
    }
    // The nodes after it.
    let broken = failed.as_ref().map(|f| f.0);
    for (mi, l) in links.into_iter().enumerate() {
        let n = l.node;
        handled.push(n.id.clone());
        log.extend(l.lines);
        let ports = l.ty.outputs_for(&l.params);
        let writer = l.ty.group == nodes::Group::Writer && n.kind != "Viewer";
        let result = if broken == Some(mi) {
            let why = failed.as_ref().map(|f| f.1.clone()).unwrap_or_default();
            log.push(LogEntry { level: Level::Error, node: Some(n.id.clone()), msg: format!("{}: {}", n.label(), why) });
            tally.0 += 1;
            NodeResult { status: Status::Error, error: Some(why), warnings: l.warnings, inputs: l.first_in, ms: l.ms, ..Default::default() }
        } else if reader_error.is_some() || broken.is_some() || stopped {
            let why = if stopped {
                "Stopped while it ran.".to_string()
            } else {
                "Stopped, because a node of the chain it is in failed while the file went through in chunks. What it wrote is not whole.".to_string()
            };
            log.push(LogEntry { level: Level::Warn, node: Some(n.id.clone()), msg: format!("{}: {}", n.label(), why.to_lowercase().trim_end_matches('.')) });
            tally.1 += 1;
            NodeResult { status: Status::Skipped, error: Some(why), inputs: l.first_in, files: l.files, ms: l.ms, ..Default::default() }
        } else {
            let mut msg = format!("{}: ", n.label());
            let count = |map: &HashMap<String, usize>, port: &str| fmt_count(map.get(port).copied().unwrap_or(0) as u64);
            let came: usize = l.came.values().sum();
            let names: Vec<String> = l.files.iter().map(|f| f.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()).collect();
            if writer {
                let wrote = format!("{} {}", fmt_count(came as u64), if came == 1 { "feature" } else { "features" });
                msg += &format!("{} written", wrote);
                let to = if names.is_empty() { String::new() } else { format!(" to {}", names.join(", ")) };
                written.push(LogEntry { level: Level::Info, node: Some(n.id.clone()), msg: format!("{} wrote {}{}", n.label(), wrote, to) });
            } else if n.kind == "Viewer" {
                msg = n.label().to_string();
            } else {
                msg += &format!("{} in", fmt_count(came as u64));
                if !ports.is_empty() {
                    let outs: Vec<String> =
                        ports.iter().map(|p| if ports.len() > 1 { format!("{} {}", p, count(&l.went, p)) } else { count(&l.went, p) }).collect();
                    msg += &format!(" → {} out", outs.join(", "));
                }
            }
            for f in &names {
                msg += &format!(" → {}", f);
            }
            let mut info = l.info.clone();
            info.push(format!("in {} {}", chunks, if chunks == 1 { "chunk" } else { "chunks" }));
            msg += &format!(" · {} ({})", info.join(", "), fmt_duration(l.ms));
            log.push(LogEntry { level: Level::Info, node: Some(n.id.clone()), msg });
            for w in &l.warnings {
                log.push(LogEntry { level: Level::Warn, node: Some(n.id.clone()), msg: format!("{}: {}", n.label(), w) });
                tally.1 += 1;
            }
            // Ports that nothing came out of in the first chunk are there, empty.
            let mut outputs = l.first_out;
            for p in &ports {
                outputs.entry(p.clone()).or_insert_with(|| Arc::new(l.first_in.values().next().map(|t| t.like()).unwrap_or_default()));
            }
            let mut chunked = l.came.clone();
            chunked.extend(l.went.clone());
            NodeResult {
                status: if l.warnings.is_empty() { Status::Ok } else { Status::Warn },
                error: None,
                warnings: l.warnings,
                outputs,
                inputs: l.first_in,
                files: l.files,
                ms: l.ms,
                chunked,
                ..Default::default()
            }
        };
        finish(results, report, &n.id, result);
    }
    Some(handled)
}

/// Whether an input reads its file in chunks by its setting: always, or when the file
/// would not fit in memory.
fn chunks_wanted(mode: Option<&str>, size: u64) -> bool {
    match mode {
        Some("always") => true,
        Some("never") => false,
        // A file takes several times its size in memory once read.
        _ => match crate::memory::now() {
            Some(m) => size.saturating_mul(6) > m.left,
            None => size > 2 << 30,
        },
    }
}

/// Why an input that would read its file in chunks reads it whole: what in the model, or
/// in its file, needs all at once. A warning when the file may not fit in memory, a note
/// when the input was told to read in chunks always. None when it was not to.
fn whole_why(ws: &Workspace, live: &[&Edge], order: &[usize], root: usize, p: &P, base_dir: &Path) -> Option<(bool, String)> {
    let mode = p.get("parts");
    if mode.as_deref() == Some("never") {
        return None;
    }
    let always = mode.as_deref() == Some("always");
    let Some((file, size)) = nodes::file_for_parts(p, base_dir) else {
        return always.then(|| {
            (
                false,
                "read whole: only one file on this computer, with one layer, of GeoPackage, Shapefile, FlatGeobuf, GeoJSON, GML, SQLite, MapInfo or CSV can be read in chunks"
                    .to_string(),
            )
        });
    };
    if !chunks_wanted(mode.as_deref(), size) {
        return None;
    }
    let why = match crate::chunks::chain_of(ws, live, order, root) {
        Err(why) => why,
        // A chain that did not run in chunks: not all of it was to run now.
        Ok(_) => "not all that comes after it runs now".to_string(),
    };
    let shown = file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    Some(if always {
        (false, format!("{} is read whole, as {}", shown, why))
    } else {
        (true, format!("{} may not fit in memory, but is read whole, as {}. Change that, and it goes through in chunks", shown, why))
    })
}

/// The file an output writes, as its settings say.
fn writer_file_of(params: &Params) -> String {
    let get = |k: &str| params.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    nodes::writer_file(&get("path"), Some(get("format")).filter(|f| !f.is_empty()).as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn progress_says_how_much_is_left() {
        let s = Duration::from_secs;
        assert_eq!(time_left(s(1), 1, 10), "", "too soon to tell");
        assert_eq!(time_left(s(10), 0, 10), "");
        assert_eq!(time_left(s(10), 10, 10), "", "done");
        assert_eq!(time_left(s(10), 5, 10), " · about 10 s left");
        assert_eq!(time_left(s(30), 1, 10), " · about 5 min left");
        assert_eq!(time_left(s(600), 1, 10), " · about 1 h 30 min left");
        assert_eq!(progress_line("Fetch geodata", "files", 3, Some(12), s(9)), "Fetch geodata: 3 of 12 files (25 %) · about 30 s left");
        assert_eq!(progress_line("HTTP request", "sent requests for", 40, Some(200), s(1)), "HTTP request: sent requests for 40 of 200 features (20 %)");
        assert_eq!(progress_line("Input", "read", 500_000, None, s(1)), "Input: read 500 000 features so far");
        assert_eq!(
            progress_line("Collect positions", "readings · 118 records in this one, 3 new positions, 240 positions of 120 vehicles in all", 3, Some(60), s(20)),
            "Collect positions: 3 of 60 readings (5 %) · about 6 min left · 118 records in this one, 3 new positions, 240 positions of 120 vehicles in all"
        );
        assert_eq!(
            progress_line("Collect positions", "seconds listened · 40 positions of 6 ships", 75, Some(900), s(75)),
            "Collect positions: listened 1 min 15 s of 15 min 00 s (8 %) · about 14 min left · 40 positions of 6 ships"
        );
        assert_eq!(progress_step("readings · x", 7, Some(60)), Some(7));
        assert_eq!(progress_step("seconds listened · x", 44, Some(900)), Some(2));
        assert_eq!(progress_line("HTTP request", "pages", 3, None, s(1)), "HTTP request: 3 pages so far");
        assert_eq!(progress_step("pages", 3, None), Some(3), "every page is a line");
        assert_eq!(progress_line("HTTP request", "pages", 1, None, s(1)), "HTTP request: 1 page so far");
    }
}

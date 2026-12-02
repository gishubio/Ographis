//! The JSON tools: flatten JSON into attributes, a feature per element of a list, values by
//! their path, JSON-stat as a table, and JSON built from attributes.

use super::*;
use crate::json::{self, Lists, Step};
use crate::model::{err, fmt_count, infer_type, Feature, Field, GbError, Result, Table, Value};
use geo::Geometry;
use serde_json::{Map, Value as Json};

pub(super) const LISTS: &[(&str, &str)] = &[("text", "As JSON text in one attribute"), ("columns", "An attribute per element: name.0, name.1, …")];
pub(super) const GEOMETRY: &[(&str, &str)] = &[("none", "Left out"), ("geojson", "As GeoJSON, in geometry"), ("wkt", "As WKT, in geometry")];
pub(super) const GATHER: &[(&str, &str)] =
    &[("each", "An object for each feature"), ("all", "One list of all the features"), ("group", "A list for each value of an attribute")];

/// The JSON in an attribute of a feature. Empty gives None; text that is not JSON an error.
pub(super) fn json_of(v: &Value) -> std::result::Result<Option<Json>, String> {
    match v {
        Value::Null => Ok(None),
        Value::Text(t) if t.trim().is_empty() => Ok(None),
        Value::Text(t) => json::parse(t).map(Some).map_err(|e| e.0),
        other => Ok(Some(json::from_value(other, false))),
    }
}

/// Puts new attributes on a feature. A name that the stream has already gets the name of the
/// JSON attribute in front: adress.ort becomes svar.adress.ort.
/// The feature a row of a list starts from: without the JSON it came from, when that is not
/// kept. An answer of megabytes would otherwise be copied once for every element of its list,
/// which for every stop of a journey planner is more memory than a computer has.
fn bare(f: &Feature, drop: Option<usize>) -> Feature {
    match drop {
        Some(at) => Feature {
            z: f.z.clone(),
            geom: f.geom.clone(),
            attrs: f.attrs.iter().enumerate().map(|(i, v)| if i == at { Value::Null } else { v.clone() }).collect(),
        },
        None => f.clone(),
    }
}

pub(super) fn add_columns(base: &Table, rows: Vec<(Feature, Vec<(String, Value)>)>, source: &str, drop: Option<usize>) -> Table {
    let mut names: Vec<String> = Vec::new();
    let mut index = std::collections::HashMap::new();
    let taken = |n: &str| base.fields.iter().enumerate().any(|(i, f)| Some(i) != drop && f.name == n);
    let rows: Vec<(Feature, Vec<(String, Value)>)> = rows
        .into_iter()
        .map(|(f, cols)| {
            let cols = cols.into_iter().map(|(k, v)| (if taken(&k) { format!("{}.{}", source, k) } else { k }, v)).collect();
            (f, cols)
        })
        .collect();
    for (_, cols) in &rows {
        for (k, _) in cols {
            if !index.contains_key(k) {
                index.insert(k.clone(), names.len());
                names.push(k.clone());
            }
        }
    }
    let kept: Vec<usize> = (0..base.fields.len()).filter(|i| Some(*i) != drop).collect();
    let mut features = Vec::with_capacity(rows.len());
    for (f, cols) in rows {
        let mut attrs: Vec<Value> = kept.iter().map(|i| f.attrs[*i].clone()).collect();
        let mut extra = vec![Value::Null; names.len()];
        for (k, v) in cols {
            extra[index[&k]] = v;
        }
        attrs.extend(extra);
        features.push(Feature { z: f.z, attrs, geom: f.geom });
    }
    let mut fields: Vec<Field> = kept.iter().map(|i| base.fields[*i].clone()).collect();
    for (k, name) in names.iter().enumerate() {
        let at = kept.len() + k;
        fields.push(Field::new(name.clone(), infer_type(features.iter().map(|f| &f.attrs[at]))));
    }
    Table { fields, features, ..base.like() }
}

// ---------- All the values of JSON, for Extract JSON values (Flatten JSON before 0.96.8) ----------

/// Every value of the JSON in an attribute into attributes of their own.
fn flatten_all(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let attr = p.need("attribute", "Choose the attribute that holds the JSON.")?;
    let at = table.need_field(&attr)?;
    let lists = if p.get("lists").as_deref() == Some("columns") { Lists::Columns } else { Lists::Text };
    let prefix = p.get("prefix").unwrap_or_default();
    let prefix = prefix.trim_end_matches('.');
    let drop = if p.flag("keep") { None } else { Some(at) };
    let mut rows = Vec::new();
    let mut failed = table.like();
    failed.fields.push(Field::new("json_error", crate::model::FieldType::Text));
    for f in &table.features {
        match json_of(&f.attrs[at]) {
            Ok(v) => {
                let mut cols = Vec::new();
                if let Some(v) = v {
                    json::flatten(&v, prefix, lists, &mut cols);
                }
                // A plain value gets the name of the attribute it came from.
                if cols.len() == 1 && cols[0].0 == "value" && prefix.is_empty() {
                    cols[0].0 = format!("{}.value", attr);
                }
                rows.push((f.clone(), cols));
            }
            Err(e) => {
                let mut g = f.clone();
                g.attrs.push(Value::Text(e));
                failed.features.push(g);
            }
        }
    }
    let out = add_columns(table, rows, &attr, drop);
    let added = out.fields.len() + usize::from(drop.is_some()) - table.fields.len();
    ctx.notes.info(format!("{} attributes from {}", fmt_count(added as u64), attr));
    Ok(vec![("Output".into(), out), ("Failed".into(), failed)])
}

// ---------- Explode JSON list ----------

pub(super) const EXPLODE_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "attribute", label: "JSON in", kind: ParamKind::Attribute("Input"), default: "", hint: "The attribute with the list, or with JSON that holds it" },
    ParamSpec {
        key: "path",
        label: "List at",
        kind: ParamKind::Text,
        default: "",
        hint: "Where the list is in the JSON, such as mottagningar or data.items. Empty: the attribute is the list. Several lists of the same length, separated by commas, are taken in step: hourly.time, hourly.temperature_2m",
    },
    ParamSpec {
        key: "prefix",
        label: "Prefix",
        kind: ParamKind::Text,
        default: "",
        hint: "Put before the names of the values of each element. Empty uses the names in the JSON, and a name the stream has already gets the name of the list in front",
    },
    ParamSpec {
        key: "index_attr",
        label: "Number the elements",
        kind: ParamKind::OptionalName("element"),
        default: "",
        hint: "The place of each element in its list, from 0, in an attribute",
    },
    ParamSpec {
        key: "objects",
        label: "Objects in an element",
        kind: ParamKind::Choice(OBJECTS),
        default: "flatten",
        hint: "Kept whole as JSON when they are to be read as a whole: a GeoJSON area for Geometry from text, or an object to explode or extract from later",
    },
    ParamSpec { key: "keep", label: "Keep the JSON attribute", kind: ParamKind::Choice(YES_NO), default: "false", hint: "" },
];

pub(super) const EXPLODE_XML_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "attribute", label: "XML in", kind: ParamKind::Attribute("Input"), default: "", hint: "The attribute with the XML, such as the answer of a web service" },
    ParamSpec {
        key: "path",
        label: "Elements at",
        kind: ParamKind::Text,
        default: "",
        hint: "The path of element names to the elements to make features of, from the outermost element, such as svar.mottagning: a feature for each mottagning in svar. Empty: the elements within the outermost",
    },
    ParamSpec {
        key: "prefix",
        label: "Prefix",
        kind: ParamKind::Text,
        default: "",
        hint: "Put before the names of the values of each element. Empty uses the names in the XML, and a name the stream has already gets the name of the element in front",
    },
    ParamSpec {
        key: "index_attr",
        label: "Number the elements",
        kind: ParamKind::OptionalName("element"),
        default: "",
        hint: "The place of each element among the others, from 0, in an attribute",
    },
    ParamSpec {
        key: "prefixes",
        label: "Prefixes of names",
        kind: ParamKind::Choice(PREFIXES),
        default: "drop",
        hint: "Kept, when two elements have the same name in different namespaces, such as gml:name and name. The path then has them too",
    },
    ParamSpec { key: "keep", label: "Keep the XML attribute", kind: ParamKind::Choice(YES_NO), default: "false", hint: "" },
];

/// What becomes of an object in an element of a list.
const OBJECTS: &[(&str, &str)] = &[
    ("flatten", "An attribute per value: adress.ort"),
    ("geojson", "An attribute per value, but GeoJSON kept whole"),
    ("json", "Kept whole, as JSON in one attribute: adress"),
];

/// Whether an object is GeoJSON: a geometry, a feature or a collection of them.
fn is_geojson(v: &Json) -> bool {
    match v.get("type").and_then(|t| t.as_str()) {
        Some("Feature" | "FeatureCollection" | "GeometryCollection") => true,
        Some("Point" | "MultiPoint" | "LineString" | "MultiLineString" | "Polygon" | "MultiPolygon") => v.get("coordinates").is_some(),
        _ => false,
    }
}

/// An attribute per value, all the way down, but GeoJSON kept whole as JSON text.
fn flatten_but_geojson(v: &Json, prefix: &str, out: &mut Vec<(String, Value)>) {
    match v {
        Json::Object(o) if !o.is_empty() && !(is_geojson(v) && !prefix.is_empty()) => {
            for (k, x) in o {
                let k = json::clean_key(k);
                flatten_but_geojson(x, &if prefix.is_empty() { k } else { format!("{}.{}", prefix, k) }, out);
            }
        }
        other => out.push((if prefix.is_empty() { "value".to_string() } else { prefix.to_string() }, json::to_value(other))),
    }
}

/// The values of an object one level down, with what is in them kept as JSON text.
fn top_level(v: &Json, prefix: &str, out: &mut Vec<(String, Value)>) {
    if let Json::Object(o) = v {
        for (k, x) in o {
            let k = json::clean_key(k);
            out.push((if prefix.is_empty() { k } else { format!("{}.{}", prefix, k) }, json::to_value(x)));
        }
    }
}

pub(super) fn run_explode(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    explode(p, inp, ctx, &|v| json_of(v).ok().flatten(), "JSON")
}

/// Explode XML list: the elements of the same name at a place in XML, a feature for each, as
/// Explode JSON list does with a list. One element alone is a list of one.
pub(super) fn run_explode_xml(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let keep = p.get("prefixes").as_deref() == Some("keep");
    explode(
        p,
        inp,
        ctx,
        &|v| match v {
            Value::Text(t) => crate::xml::to_json_with(t, keep).ok(),
            _ => None,
        },
        "XML",
    )
}

fn explode(p: &P, inp: &Inputs, ctx: &mut NodeCtx, read: &dyn Fn(&Value) -> Option<Json>, what: &str) -> Result<Outputs> {
    let table = input(inp, "Input");
    let attr = p.need("attribute", &format!("Choose the attribute that holds the {} with the list.", what))?;
    let at = table.need_field(&attr)?;
    let path_text = p.get("path").unwrap_or_default();
    // Several lists in step, as the time series of SMHI and Open-Meteo: a row for each place.
    if path_text.contains(',') {
        return explode_in_step(p, table, at, &path_text, ctx, read);
    }
    let xml = what == "XML";
    let path = json::parse_path(&path_text)?;
    // The name the values of a list of plain values get: the last name in the path, or the attribute.
    let list_name = path.iter().rev().find_map(|s| if let Step::Key(k) = s { Some(k.clone()) } else { None }).unwrap_or_else(|| attr.clone());
    let prefix = p.get("prefix").unwrap_or_default();
    let prefix = prefix.trim_end_matches('.').to_string();
    let index_attr = p.get("index_attr").filter(|s| !s.is_empty());
    let drop = if p.flag("keep") { None } else { Some(at) };
    let objects = p.get("objects").unwrap_or_else(|| "flatten".into());
    let mut rows = Vec::new();
    let mut other = table.like();
    for f in &table.features {
        let list = read(&f.attrs[at]).and_then(|v| json::get(&v, &path).cloned()).map(|l| match l {
            // In XML an element that comes once is no list, but a list of one.
            Json::Object(_) if xml => Json::Array(vec![l]),
            l => l,
        });
        let Some(Json::Array(items)) = list.filter(|l| matches!(l, Json::Array(a) if !a.is_empty())) else {
            other.features.push(f.clone());
            continue;
        };
        let from = bare(f, drop);
        for (i, item) in items.iter().enumerate() {
            let mut cols = Vec::new();
            if let Some(name) = &index_attr {
                cols.push((name.clone(), Value::Int(i as i64)));
            }
            match item {
                Json::Object(_) if objects == "json" => top_level(item, &prefix, &mut cols),
                Json::Object(_) if objects == "geojson" => flatten_but_geojson(item, &prefix, &mut cols),
                Json::Object(_) => json::flatten(item, &prefix, Lists::Text, &mut cols),
                plain => cols.push((if prefix.is_empty() { list_name.clone() } else { prefix.clone() }, json::to_value(plain))),
            }
            rows.push((from.clone(), cols));
        }
    }
    let n = rows.len();
    let out = add_columns(table, rows, &list_name, drop);
    ctx.notes.info(format!("{} elements", fmt_count(n as u64)));
    if !other.is_empty() {
        ctx.notes.info(format!("{} without a list to Other", fmt_count(other.len() as u64)));
    }
    Ok(vec![("Exploded".into(), out), ("Other".into(), other)])
}

/// Explodes several lists side by side: element 0 of each in the first row, 1 in the next.
/// A shorter list gives empty values at the end.
pub(super) fn explode_in_step(p: &P, table: &Table, at: usize, paths_text: &str, ctx: &mut NodeCtx, read: &dyn Fn(&Value) -> Option<Json>) -> Result<Outputs> {
    let paths: Vec<(String, Vec<Step>)> =
        paths_text.split(',').map(|t| t.trim()).filter(|t| !t.is_empty()).map(|t| Ok((name_of_path(t), json::parse_path(t)?))).collect::<Result<_>>()?;
    let prefix = p.get("prefix").unwrap_or_default();
    let prefix = prefix.trim_end_matches('.').to_string();
    let index_attr = p.get("index_attr").filter(|s| !s.is_empty());
    let drop = if p.flag("keep") { None } else { Some(at) };
    let attr = table.fields[at].name.clone();
    let (mut rows, mut other) = (Vec::new(), table.like());
    for f in &table.features {
        let v = match read(&f.attrs[at]) {
            Some(v) => v,
            None => {
                other.features.push(f.clone());
                continue;
            }
        };
        let lists: Vec<Option<&Vec<Json>>> = paths.iter().map(|(_, path)| json::get(&v, path).and_then(|l| l.as_array())).collect();
        let n = lists.iter().map(|l| l.map_or(0, |l| l.len())).max().unwrap_or(0);
        if n == 0 {
            other.features.push(f.clone());
            continue;
        }
        let from = bare(f, drop);
        for i in 0..n {
            let mut cols = Vec::new();
            if let Some(name) = &index_attr {
                cols.push((name.clone(), Value::Int(i as i64)));
            }
            for ((name, _), list) in paths.iter().zip(&lists) {
                let name = if prefix.is_empty() { name.clone() } else { format!("{}.{}", prefix, name) };
                match list.and_then(|l| l.get(i)) {
                    Some(item @ Json::Object(_)) => json::flatten(item, &name, Lists::Text, &mut cols),
                    Some(plain) => cols.push((name, json::to_value(plain))),
                    None => cols.push((name, Value::Null)),
                }
            }
            rows.push((from.clone(), cols));
        }
    }
    let n = rows.len();
    let out = add_columns(table, rows, &attr, drop);
    ctx.notes.info(format!("{} rows from {} lists side by side", fmt_count(n as u64), paths.len()));
    Ok(vec![("Exploded".into(), out), ("Other".into(), other)])
}

// ---------- JSON-stat to table ----------

pub(super) const STAT_MISSING: &[(&str, &str)] = &[("keep", "Kept, with an empty value"), ("skip", "Left out")];

pub(super) const JSONSTAT_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "attribute",
        label: "JSON-stat in",
        kind: ParamKind::Attribute("Input"),
        default: "",
        hint: "The attribute with the answer from SCB, Eurostat or another service that gives JSON-stat, such as _response from HTTP request",
    },
    ParamSpec {
        key: "labels",
        label: "Names of the categories",
        kind: ParamKind::Choice(YES_NO),
        default: "true",
        hint: "Such as Borås next to 1490, in Region_label",
    },
    ParamSpec {
        key: "columns_from",
        label: "Columns from",
        kind: ParamKind::Text,
        default: "",
        hint: "A dimension whose categories become columns, such as Tid for a column per year or ContentsCode for one per measure. Empty gives a row per value",
    },
    ParamSpec { key: "missing", label: "Values that are missing", kind: ParamKind::Choice(STAT_MISSING), default: "keep", hint: "" },
];

pub(super) fn run_jsonstat(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let attr = p.need("attribute", "Choose the attribute that holds the JSON-stat.")?;
    let at = table.need_field(&attr)?;
    let layout = crate::jsonstat::Layout {
        columns_from: p.get("columns_from").filter(|c| !c.trim().is_empty()),
        skip_missing: p.get("missing").as_deref() == Some("skip"),
        labels: p.get("labels").as_deref() != Some("false"),
    };
    let mut rows = Vec::new();
    let mut failed = table.like();
    failed.fields.push(Field::new("json_error", crate::model::FieldType::Text));
    let mut fail = |f: &Feature, why: String| {
        let mut g = f.clone();
        g.attrs.push(Value::Text(why));
        failed.features.push(g);
    };
    for f in &table.features {
        let v = match json_of(&f.attrs[at]) {
            Ok(Some(v)) => v,
            Ok(None) => continue,
            Err(e) => {
                fail(f, e);
                continue;
            }
        };
        if !crate::jsonstat::is_jsonstat(&v) {
            fail(f, "This is JSON, but not JSON-stat. Ask the service for json-stat2 (SCB) or the statistics API (Eurostat).".into());
            continue;
        }
        match crate::jsonstat::to_table(&v, &layout) {
            Ok(t) => {
                let names = t.field_names();
                let from = bare(f, Some(at));
                for g in t.features {
                    rows.push((from.clone(), names.iter().cloned().zip(g.attrs).collect::<Vec<_>>()));
                }
            }
            Err(e) => fail(f, e.0),
        }
    }
    let n = rows.len();
    let out = add_columns(table, rows, &attr, Some(at));
    // Codes, such as 0114 or 2025, stay text.
    let out = keep_codes_as_text(out, table.fields.len().saturating_sub(1));
    ctx.notes.info(format!("{} rows of statistics", fmt_count(n as u64)));
    Ok(vec![("Output".into(), out), ("Failed".into(), failed)])
}

/// The new columns that hold only codes in text are kept as text, though they look like numbers.
pub(super) fn keep_codes_as_text(mut t: Table, from: usize) -> Table {
    for i in from..t.fields.len() {
        let all_text = t.features.iter().all(|f| matches!(f.attrs[i], Value::Text(_) | Value::Null));
        if all_text {
            t.fields[i].ty = crate::model::FieldType::Text;
        }
    }
    t
}

// ---------- Extract JSON values ----------

pub(super) const EXTRACT_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "attribute", label: "JSON in", kind: ParamKind::Attribute("Input"), default: "", hint: "The attribute with JSON text" },
    ParamSpec {
        key: "paths",
        label: "Values to take",
        kind: ParamKind::JsonPaths("Input", "attribute"),
        default: "",
        hint: "A path and the attribute it goes to, such as adress.ort or kontakter[0].telefon. An empty name takes the last part of the path. An object or a list is taken as JSON text. None takes them all: {\"adress\": {\"ort\": \"Borås\"}} gives adress.ort",
    },
    ParamSpec {
        key: "lists",
        label: "Lists",
        kind: ParamKind::Choice(LISTS),
        default: "text",
        hint: "When all are taken. For a feature per element, use Explode JSON list",
    },
    ParamSpec {
        key: "prefix",
        label: "Prefix",
        kind: ParamKind::Text,
        default: "",
        hint: "When all are taken: put before the new names, such as svar. Empty uses the names in the JSON, and a name the stream has already gets the name of the attribute in front",
    },
    ParamSpec { key: "keep", label: "Keep the JSON attribute", kind: ParamKind::Choice(YES_NO), default: "false", hint: "When all are taken" },
];

pub(super) const XML_EXTRACT_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "attribute", label: "XML in", kind: ParamKind::Attribute("Input"), default: "", hint: "The attribute with XML text, such as the answer of a web service" },
    ParamSpec {
        key: "paths",
        label: "Values to take",
        kind: ParamKind::JsonPaths("Input", "attribute"),
        default: "",
        hint: "A path of element names and the attribute it goes to, such as Fastighet.Adress.Ort or Fastighet.Tel[1], from the outermost element. An XML attribute is taken by its name, as Fastighet.id. An empty name takes the last part of the path",
    },
    ParamSpec {
        key: "prefixes",
        label: "Prefixes of names",
        kind: ParamKind::Choice(PREFIXES),
        default: "drop",
        hint: "Kept, when two elements have the same name in different namespaces, such as gml:name and name. The paths then have them too",
    },
];

pub(super) const PREFIXES: &[(&str, &str)] = &[("drop", "Left off, as Fastighet"), ("keep", "Kept, as reg:Fastighet")];

/// The rows of path and name, as they are stored: a JSON list of [path, name].
pub fn json_paths_of(params: &Params, key: &str) -> Vec<(String, String)> {
    let Some(Json::Array(rows)) = params.get(key) else { return Vec::new() };
    rows.iter()
        .filter_map(|r| {
            let a = r.as_array()?;
            let path = a.first()?.as_str()?.trim().to_string();
            let name = a.get(1).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            Some((path, name)).filter(|(p, _)| !p.is_empty())
        })
        .collect()
}

/// The name a path gives when no name is set: its last name, with [n] left off.
pub fn name_of_path(path: &str) -> String {
    match json::parse_path(path) {
        Ok(steps) => steps.iter().rev().find_map(|s| if let Step::Key(k) = s { Some(k.clone()) } else { None }).unwrap_or_else(|| "value".into()),
        Err(_) => path.to_string(),
    }
}

pub(super) fn run_extract(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    if json_paths_of(p.values, "paths").is_empty() {
        return flatten_all(p, inp, ctx);
    }
    let table = input(inp, "Input");
    let attr = p.need("attribute", "Choose the attribute that holds the JSON.")?;
    let at = table.need_field(&attr)?;
    extract_values(p, table, at, &json_of, "json_error", ctx)
}

/// Extract XML values: the XML in the attribute read as JSON is, and the values taken from it
/// by their paths, as Extract JSON values does. The XML stays as it came.
pub(super) fn run_xml_extract(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let attr = p.need("attribute", "Choose the attribute that holds the XML.")?;
    let at = table.need_field(&attr)?;
    let keep = p.get("prefixes").as_deref() == Some("keep");
    let parse = |v: &Value| -> std::result::Result<Option<Json>, String> {
        let text = v.to_text();
        if v.is_null() || text.trim().is_empty() {
            return Ok(None);
        }
        crate::xml::to_json_with(&text, keep).map(Some).map_err(|e| e.0)
    };
    extract_values(p, table, at, &parse, "xml_error", ctx)
}

/// The values at the paths of the form, from what `parse` makes of the attribute at `at`,
/// into attributes; features whose attribute cannot be read go to Failed with why.
fn extract_values(
    p: &P,
    table: &crate::model::Table,
    at: usize,
    parse: &dyn Fn(&Value) -> std::result::Result<Option<Json>, String>,
    error_name: &str,
    ctx: &mut NodeCtx,
) -> Result<Outputs> {
    let rows = json_paths_of(p.values, "paths");
    if rows.is_empty() {
        return err("Add a path for each value to take, such as adress.ort.");
    }
    let mut wanted: Vec<(Vec<Step>, String)> = Vec::new();
    for (path, name) in &rows {
        let steps = json::parse_path(path)?;
        let name = if name.is_empty() { name_of_path(path) } else { name.clone() };
        if wanted.iter().any(|w| w.1 == name) {
            return err(format!("Two values go to {}. Give one of them another name.", name));
        }
        wanted.push((steps, name));
    }
    let mut out = table.clone();
    let mut failed = table.like();
    failed.fields.push(Field::new(error_name, crate::model::FieldType::Text));
    let mut values: Vec<Vec<Value>> = vec![Vec::new(); wanted.len()];
    let mut kept = Vec::new();
    let mut missing = 0usize;
    for f in &table.features {
        match parse(&f.attrs[at]) {
            Ok(v) => {
                for (k, (steps, _)) in wanted.iter().enumerate() {
                    let got = v.as_ref().and_then(|v| json::get(v, steps)).map(json::to_value).unwrap_or(Value::Null);
                    if got.is_null() {
                        missing += 1;
                    }
                    values[k].push(got);
                }
                kept.push(f.clone());
            }
            Err(e) => {
                let mut g = f.clone();
                g.attrs.push(Value::Text(e));
                failed.features.push(g);
            }
        }
    }
    out.features = kept;
    for ((_, name), vals) in wanted.iter().zip(values) {
        let ty = infer_type(vals.iter());
        match out.field_index(name) {
            Some(i) => {
                out.fields[i].ty = ty;
                for (f, v) in out.features.iter_mut().zip(vals) {
                    f.attrs[i] = v;
                }
            }
            None => {
                out.fields.push(Field::new(name.clone(), ty));
                for (f, v) in out.features.iter_mut().zip(vals) {
                    f.attrs.push(v);
                }
            }
        }
    }
    if missing > 0 {
        ctx.notes.info(format!("{} values were not there and are empty", fmt_count(missing as u64)));
    }
    Ok(vec![("Output".into(), out), ("Failed".into(), failed)])
}

// ---------- Build JSON ----------

pub(super) const BUILD_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "attributes",
        label: "Attributes",
        kind: ParamKind::Attributes("Input"),
        default: "",
        hint: "The attributes to put in. Empty puts in all of them",
    },
    ParamSpec { key: "result", label: "Write to", kind: ParamKind::Text, default: "json", hint: "The attribute that gets the JSON text" },
    ParamSpec {
        key: "gather",
        label: "Make",
        kind: ParamKind::Choice(GATHER),
        default: "each",
        hint:
            "A list gathers the objects of the features, all of them or those with the same value, into one feature each, as a web service wants a list of many",
    },
    ParamSpec {
        key: "gather_by",
        label: "Lists by",
        kind: ParamKind::Attribute("Input"),
        default: "",
        hint: "The attribute whose values each get a list. The list's feature keeps the value",
    },
    ParamSpec {
        key: "list_name",
        label: "List under the name",
        kind: ParamKind::Text,
        default: "",
        hint: "Puts the list in an object under this name, such as {\"features\": [...]}. Empty writes the list as it is",
    },
    ParamSpec {
        key: "nest",
        label: "Names with a dot as objects",
        kind: ParamKind::Choice(YES_NO),
        default: "true",
        hint: "adress.gata and adress.ort become \"adress\": {\"gata\": …, \"ort\": …}, as Extract JSON values takes them apart",
    },
    ParamSpec {
        key: "parse",
        label: "JSON text as JSON",
        kind: ParamKind::Choice(YES_NO),
        default: "true",
        hint: "An attribute that holds a JSON object or list is put in as such, not as text",
    },
    ParamSpec { key: "geometry", label: "Geometry", kind: ParamKind::Choice(GEOMETRY), default: "none", hint: "In the coordinates of the stream" },
    ParamSpec { key: "pretty", label: "Over several lines", kind: ParamKind::Choice(YES_NO), default: "false", hint: "Easier to read, longer" },
];

/// Puts a value in an object at a dotted name, making the objects on the way.
pub(super) fn insert_nested(obj: &mut Map<String, Json>, name: &str, v: Json) {
    match name.split_once('.') {
        Some((head, rest)) if !head.is_empty() && !rest.is_empty() => {
            let inner = obj.entry(head.to_string()).or_insert_with(|| Json::Object(Map::new()));
            if !inner.is_object() {
                // A plain value is there already under that name: the dotted name is kept whole.
                obj.insert(name.to_string(), v);
                return;
            }
            if let Json::Object(o) = inner {
                insert_nested(o, rest, v);
            }
        }
        _ => {
            obj.insert(name.to_string(), v);
        }
    }
}

/// A geometry as GeoJSON.
pub fn geojson(g: &Geometry<f64>) -> Json {
    use serde_json::json;
    let pt = |c: geo::Coord<f64>| json!([c.x, c.y]);
    let line = |l: &geo::LineString<f64>| Json::Array(l.0.iter().map(|c| pt(*c)).collect());
    let poly = |p: &geo::Polygon<f64>| Json::Array(std::iter::once(p.exterior()).chain(p.interiors()).map(line).collect());
    match g {
        Geometry::Point(p) => json!({"type": "Point", "coordinates": pt(p.0)}),
        Geometry::MultiPoint(m) => json!({"type": "MultiPoint", "coordinates": m.0.iter().map(|p| pt(p.0)).collect::<Vec<_>>()}),
        Geometry::LineString(l) => json!({"type": "LineString", "coordinates": line(l)}),
        Geometry::Line(l) => json!({"type": "LineString", "coordinates": [pt(l.start), pt(l.end)]}),
        Geometry::MultiLineString(m) => json!({"type": "MultiLineString", "coordinates": m.0.iter().map(line).collect::<Vec<_>>()}),
        Geometry::Polygon(p) => json!({"type": "Polygon", "coordinates": poly(p)}),
        Geometry::MultiPolygon(m) => json!({"type": "MultiPolygon", "coordinates": m.0.iter().map(poly).collect::<Vec<_>>()}),
        Geometry::Rect(r) => geojson(&Geometry::Polygon(r.to_polygon())),
        Geometry::Triangle(t) => geojson(&Geometry::Polygon(t.to_polygon())),
        Geometry::GeometryCollection(c) => json!({"type": "GeometryCollection", "geometries": c.0.iter().map(geojson).collect::<Vec<_>>()}),
    }
}

/// A feature as a JSON object: its attributes of `idx`, names with a dot as objects when
/// `nest`, JSON text as JSON when `parse`, and its geometry as GeoJSON or WKT when asked.
pub fn feature_object(table: &crate::model::Table, f: &crate::model::Feature, idx: &[usize], nest: bool, parse: bool, geometry: &str) -> Json {
    let mut obj = Map::new();
    for &i in idx {
        let v = json::from_value(&f.attrs[i], parse);
        let name = &table.fields[i].name;
        if nest {
            insert_nested(&mut obj, name, v);
        } else {
            obj.insert(name.clone(), v);
        }
    }
    match geometry {
        "geojson" => {
            obj.insert("geometry".into(), f.geom.as_ref().map_or(Json::Null, geojson));
        }
        "wkt" => {
            let text = f.geom.as_ref().map(|g| match f.heights() {
                Some(z) => crate::geom::wkt_z(g, z),
                None => wkt::ToWkt::wkt_string(g),
            });
            obj.insert("geometry".into(), text.map_or(Json::Null, Json::String));
        }
        _ => {}
    }
    Json::Object(obj)
}

/// A list of objects, as it is, or in an object under a name.
pub fn list_under(items: Vec<Json>, name: &str) -> Json {
    if name.trim().is_empty() {
        Json::Array(items)
    } else {
        let mut o = Map::new();
        o.insert(name.trim().to_string(), Json::Array(items));
        Json::Object(o)
    }
}

pub(super) fn run_build(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let gather = p.get("gather").unwrap_or_else(|| "each".into());
    if gather != "each" {
        return gather_build(p, table, &gather, ctx);
    }
    let chosen = p.list("attributes");
    let idx: Vec<usize> =
        if chosen.is_empty() { (0..table.fields.len()).collect() } else { chosen.iter().map(|n| table.need_field(n)).collect::<Result<_>>()? };
    let result = p.get("result").filter(|r| !r.trim().is_empty()).unwrap_or_else(|| "json".into());
    let (nest, parse, pretty) = (p.get("nest").as_deref() != Some("false"), p.get("parse").as_deref() != Some("false"), p.flag("pretty"));
    let geometry = p.get("geometry").unwrap_or_else(|| "none".into());
    let mut texts = Vec::with_capacity(table.len());
    for f in &table.features {
        let v = feature_object(table, f, &idx, nest, parse, &geometry);
        let text = if pretty { serde_json::to_string_pretty(&v) } else { serde_json::to_string(&v) }.map_err(|e| GbError(e.to_string()))?;
        texts.push(Value::Text(text));
    }
    let mut out = table.clone();
    match out.field_index(&result) {
        Some(i) => {
            out.fields[i].ty = crate::model::FieldType::Text;
            for (f, t) in out.features.iter_mut().zip(texts) {
                f.attrs[i] = t;
            }
        }
        None => {
            out.fields.push(Field::new(result.clone(), crate::model::FieldType::Text));
            for (f, t) in out.features.iter_mut().zip(texts) {
                f.attrs.push(t);
            }
        }
    }
    ctx.notes.info(format!("{} attributes in {}", idx.len(), result));
    Ok(vec![("Output".into(), out)])
}

pub(super) const BUILD_XML_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "attributes",
        label: "Attributes",
        kind: ParamKind::Attributes("Input"),
        default: "",
        hint: "The attributes to put in. Names with a dot become elements within elements, as adress.ort; a name starting with @ an XML attribute, as @id or adress.@typ; #text the text of an element. Empty puts in all of them",
    },
    ParamSpec { key: "result", label: "Write to", kind: ParamKind::Text, default: "xml", hint: "The attribute that gets the XML text" },
    ParamSpec { key: "element", label: "Element of a feature", kind: ParamKind::Text, default: "feature", hint: "Such as Fastighet, or soap:Body with a namespace" },
    ParamSpec {
        key: "gather",
        label: "Make",
        kind: ParamKind::Choice(&[("each", "An element for each feature"), ("all", "One document of all the features"), ("group", "A document for each value of an attribute")]),
        default: "each",
        hint: "",
    },
    ParamSpec { key: "gather_by", label: "Documents by", kind: ParamKind::Attribute("Input"), default: "", hint: "The attribute whose values each get a document. Its feature keeps the value" },
    ParamSpec { key: "outer", label: "Outer element", kind: ParamKind::Text, default: "features", hint: "Around the elements of the features, when they are gathered" },
    ParamSpec {
        key: "namespaces",
        label: "Namespaces",
        kind: ParamKind::Text,
        default: "",
        hint: "Such as soap=http://schemas.xmlsoap.org/soap/envelope/, one by one with ;, and an address alone for names without a prefix. On the outermost element",
    },
    ParamSpec {
        key: "geometry",
        label: "Geometry",
        kind: ParamKind::Choice(&[("none", "Left out"), ("wkt", "As WKT, in geometry")]),
        default: "none",
        hint: "In the coordinates of the stream",
    },
    ParamSpec { key: "declaration", label: "With <?xml ...?> first", kind: ParamKind::Choice(YES_NO), default: "false", hint: "Some services want it, most do without" },
    ParamSpec { key: "pretty", label: "Over several lines", kind: ParamKind::Choice(YES_NO), default: "false", hint: "Easier to read, longer" },
];

/// Build XML: the attributes as an XML element in an attribute, as Build JSON makes JSON, or
/// gathered into documents.
pub(super) fn run_build_xml(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let chosen = p.list("attributes");
    let idx: Vec<usize> =
        if chosen.is_empty() { (0..table.fields.len()).collect() } else { chosen.iter().map(|n| table.need_field(n)).collect::<Result<_>>()? };
    let result = p.get("result").filter(|r| !r.trim().is_empty()).unwrap_or_else(|| "xml".into());
    let element = p.get("element").filter(|r| !r.trim().is_empty()).unwrap_or_else(|| "feature".into());
    let outer = p.get("outer").filter(|r| !r.trim().is_empty()).unwrap_or_else(|| "features".into());
    let ns = crate::xml::namespaces(&p.get("namespaces").unwrap_or_default())?;
    let (declaration, pretty) = (p.flag("declaration"), p.flag("pretty"));
    let geometry = p.get("geometry").unwrap_or_else(|| "none".into());
    let gather = p.get("gather").unwrap_or_else(|| "each".into());
    let object = |f: &crate::model::Feature| feature_object(table, f, &idx, true, true, &geometry);
    if gather == "each" {
        let mut out = table.clone();
        let at = match out.field_index(&result) {
            Some(i) => {
                out.fields[i].ty = crate::model::FieldType::Text;
                i
            }
            None => {
                out.fields.push(Field::new(result.clone(), crate::model::FieldType::Text));
                out.features.iter_mut().for_each(|f| f.attrs.push(Value::Null));
                out.fields.len() - 1
            }
        };
        for (f, src) in out.features.iter_mut().zip(&table.features) {
            f.attrs[at] = Value::Text(crate::xml::document(None, &element, &[object(src)], &ns, declaration, pretty));
        }
        ctx.notes.info(format!("{} attributes in {}", idx.len(), result));
        return Ok(vec![("Output".into(), out)]);
    }
    let by = if gather == "group" {
        let a = p.need("gather_by", "Choose the attribute whose values each get a document.")?;
        Some(table.need_field(&a)?)
    } else {
        None
    };
    let mut groups: Vec<(Value, Vec<usize>)> = Vec::new();
    for (row, f) in table.features.iter().enumerate() {
        let key = by.map_or(Value::Null, |i| f.attrs[i].clone());
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.1.push(row),
            None => groups.push((key, vec![row])),
        }
    }
    let mut out = table.like();
    out.fields = Vec::new();
    if let Some(i) = by {
        out.fields.push(table.fields[i].clone());
    }
    out.fields.push(Field::new(result.clone(), crate::model::FieldType::Text));
    out.fields.push(Field::new("count", crate::model::FieldType::Int));
    for (key, rows) in &groups {
        let items: Vec<Json> = rows.iter().map(|r| object(&table.features[*r])).collect();
        let mut attrs = Vec::new();
        if by.is_some() {
            attrs.push(key.clone());
        }
        attrs.push(Value::Text(crate::xml::document(Some(&outer), &element, &items, &ns, declaration, pretty)));
        attrs.push(Value::Int(rows.len() as i64));
        out.features.push(crate::model::Feature { attrs, geom: None, z: None });
    }
    ctx.notes.info(format!("{} documents", fmt_count(out.len() as u64)));
    Ok(vec![("Output".into(), out)])
}

/// Build JSON as lists: one feature with all the objects, or one for each value of an
/// attribute, which keeps the value.
fn gather_build(p: &P, table: &crate::model::Table, gather: &str, ctx: &mut NodeCtx) -> Result<Outputs> {
    let chosen = p.list("attributes");
    let idx: Vec<usize> =
        if chosen.is_empty() { (0..table.fields.len()).collect() } else { chosen.iter().map(|n| table.need_field(n)).collect::<Result<_>>()? };
    let result = p.get("result").filter(|r| !r.trim().is_empty()).unwrap_or_else(|| "json".into());
    let (nest, parse, pretty) = (p.get("nest").as_deref() != Some("false"), p.get("parse").as_deref() != Some("false"), p.flag("pretty"));
    let geometry = p.get("geometry").unwrap_or_else(|| "none".into());
    let name = p.get("list_name").unwrap_or_default();
    let by = if gather == "group" {
        let a = p.need("gather_by", "Choose the attribute whose values each get a list.")?;
        Some((table.need_field(&a)?, a))
    } else {
        None
    };
    // The groups in the order their values first come.
    let mut groups: Vec<(Value, Vec<usize>)> = Vec::new();
    for (row, f) in table.features.iter().enumerate() {
        let key = by.as_ref().map_or(Value::Null, |(i, _)| f.attrs[*i].clone());
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.1.push(row),
            None => groups.push((key, vec![row])),
        }
    }
    let mut out = table.like();
    out.fields = Vec::new();
    if let Some((i, _)) = &by {
        out.fields.push(table.fields[*i].clone());
    }
    out.fields.push(Field::new(result.clone(), crate::model::FieldType::Text));
    out.fields.push(Field::new("count", crate::model::FieldType::Int));
    for (key, rows) in &groups {
        let items: Vec<Json> = rows.iter().map(|r| feature_object(table, &table.features[*r], &idx, nest, parse, &geometry)).collect();
        let v = list_under(items, &name);
        let text = if pretty { serde_json::to_string_pretty(&v) } else { serde_json::to_string(&v) }.map_err(|e| GbError(e.to_string()))?;
        let mut attrs = Vec::new();
        if by.is_some() {
            attrs.push(key.clone());
        }
        attrs.push(Value::Text(text));
        attrs.push(Value::Int(rows.len() as i64));
        out.features.push(crate::model::Feature { attrs, geom: None, z: None });
    }
    match &by {
        Some((_, a)) => ctx.notes.info(format!("{} lists, one for each value of {}", fmt_count(groups.len() as u64), a)),
        None => ctx.notes.info(format!("one list of {} objects", fmt_count(table.len() as u64))),
    }
    if table.is_empty() {
        ctx.notes.warn("No features came in, so there is nothing to put in a list.");
    }
    Ok(vec![("Output".into(), out)])
}

/// The tools of this module, for the registry in mod.rs.
pub(super) const TYPES: &[NodeType] = &[
    NodeType {
        name: "JsonExploder",
        title: "Explode JSON list",
        hidden: false,
        group: Group::Transformer,
        category: "JSON",
        desc: "Makes a feature of each element of a list in JSON, with the attributes of the feature it came from and the values of the element, such as one feature per clinic of a hospital. Features without a list, or with an empty one, go to Other.",
        inputs: &["Input"],
        outputs: &["Exploded", "Other"],
        ports: None,
        params: EXPLODE_PARAMS,
        run: run_explode,
        summary: |p| match (p.get("attribute"), p.get("path")) {
            (Some(a), Some(path)) => format!("{} · {}", a, path),
            (Some(a), None) => a,
            _ => "no attribute chosen".into(),
        },
    },
    NodeType {
        name: "JsonExtractor",
        title: "Extract JSON values",
        hidden: false,
        group: Group::Transformer,
        category: "JSON",
        desc: "Takes values out of the JSON in an attribute into attributes: those chosen, each by its path, such as adress.ort or kontakter[0].telefon, or all of them, so that the stream is a plain table, which was Flatten JSON before 0.96.8. A value that is not there is left empty. Features whose attribute is not JSON go to Failed.",
        inputs: &["Input"],
        outputs: &["Output", "Failed"],
        ports: None,
        params: EXTRACT_PARAMS,
        run: run_extract,
        summary: |p| {
            let rows = json_paths_of(p.values, "paths");
            match rows.as_slice() {
                [] => "no paths".into(),
                [one] => one.0.clone(),
                many => format!("{} values", many.len()),
            }
        },
    },
    NodeType {
        name: "XmlExtractor",
        title: "Extract XML values",
        hidden: false,
        group: Group::Transformer,
        category: "XML",
        desc: "Takes chosen values out of the XML in an attribute, such as the answer of a web service, each by its path of element names, such as Fastighet.Adress.Ort or Fastighet.Tel[1], into attributes. An XML attribute is taken by its name. A value that is not there is left empty. Features whose attribute is not XML go to Failed.",
        inputs: &["Input"],
        outputs: &["Output", "Failed"],
        ports: None,
        params: XML_EXTRACT_PARAMS,
        run: run_xml_extract,
        summary: |p| {
            let rows = json_paths_of(p.values, "paths");
            match rows.as_slice() {
                [] => "no paths".into(),
                [one] => one.0.clone(),
                many => format!("{} values", many.len()),
            }
        },
    },
    NodeType {
        name: "JsonStatReader",
        title: "JSON-stat to table",
        hidden: false,
        group: Group::Transformer,
        category: "JSON",
        desc: "Makes a table of statistics in JSON-stat, as SCB (PxWeb), Eurostat, Folkhälsomyndigheten and other statistics agencies give them: a row for each value with the code and the name of each category, such as region, sex and year, or with the categories of one dimension as columns. Answers that are not JSON-stat go to Failed.",
        inputs: &["Input"],
        outputs: &["Output", "Failed"],
        ports: None,
        params: JSONSTAT_PARAMS,
        run: run_jsonstat,
        summary: |p| match p.get("columns_from").filter(|c| !c.trim().is_empty()) {
            Some(c) => format!("columns from {}", c),
            None => "a row per value".into(),
        },
    },
    NodeType {
        name: "XmlExploder",
        title: "Explode XML list",
        hidden: false,
        group: Group::Transformer,
        category: "XML",
        desc: "Makes a feature of each element of the same name at a place in XML in an attribute, such as each mottagning in the answer of a web service, with the elements within it and its XML attributes as attributes. Those without such elements go to Other.",
        inputs: &["Input"],
        outputs: &["Exploded", "Other"],
        ports: None,
        params: EXPLODE_XML_PARAMS,
        run: run_explode_xml,
        summary: |p| p.get("path").unwrap_or_default(),
    },
    NodeType {
        name: "XmlBuilder",
        title: "Build XML",
        hidden: false,
        group: Group::Transformer,
        category: "XML",
        desc: "Writes attributes as XML in an attribute of its own, as Build JSON writes JSON: names with a dot as elements within elements, names starting with @ as XML attributes, lists in JSON as the element again, and namespaces on the outermost element. For a web service that wants XML, such as the body of a SOAP request to HTTP request, or a document for each value.",
        inputs: &["Input"],
        outputs: &["Output"],
        ports: None,
        params: BUILD_XML_PARAMS,
        run: run_build_xml,
        summary: |p| {
            let e = p.get("element").unwrap_or_else(|| "feature".into());
            match p.list("attributes").len() {
                0 => format!("<{}>, all attributes", e),
                n => format!("<{}>, {} attributes", e, n),
            }
        },
    },
    NodeType {
        name: "JsonBuilder",
        title: "Build JSON",
        hidden: false,
        group: Group::Transformer,
        category: "JSON",
        desc: "Writes attributes as a JSON object in an attribute of its own: all of them or the ones chosen, names with a dot as nested objects, and the geometry as GeoJSON if you want it. For sending on to a web service, or for writing as text.",
        inputs: &["Input"],
        outputs: &["Output"],
        ports: None,
        params: BUILD_PARAMS,
        run: run_build,
        summary: |p| {
            let what = match p.list("attributes").len() {
                0 => "all attributes".to_string(),
                n => format!("{} attributes", n),
            };
            format!("{} → {}", what, p.get("result").unwrap_or_else(|| "json".into()))
        },
    },
];

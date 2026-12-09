//! Check against XSD, added in 0.97.2: XML files checked against an XML Schema, such as a
//! delivery to an authority that must follow its schema, each fault with its line.

use super::*;
use crate::model::{err, fmt_count, Feature, Field, FieldType, Table, Value};
use std::path::{Path, PathBuf};

const PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "path",
        label: "XML files",
        kind: ParamKind::Source,
        default: "",
        hint: "An XML file, such as deliveries/plan.xml, or a folder or a pattern, such as deliveries/*.gml, for every file that matches",
    },
    ParamSpec {
        key: "xsd",
        label: "Schema",
        kind: ParamKind::FileOpen,
        default: "",
        hint: "The XML Schema (.xsd) the files are to follow; the schemas it takes in are found beside it. Empty: the one each file names in xsi:schemaLocation or xsi:noNamespaceSchemaLocation, as a file beside it",
    },
];

/// The files the setting names: a file, or those in a folder or matching a pattern.
fn files_of(p: &P, ctx: &NodeCtx) -> Result<Vec<PathBuf>> {
    let Some(path) = p.get("path").filter(|x| !x.trim().is_empty()) else {
        return err("Choose the XML file, or a folder or a pattern of files, to check.");
    };
    let full = ctx.resolve(path.trim());
    if full.is_file() {
        return Ok(vec![full]);
    }
    let name = full.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (dir, pattern) = if name.contains(['*', '?']) {
        (full.parent().map(Path::to_path_buf).unwrap_or_default(), name)
    } else if full.is_dir() {
        (full.clone(), "*.xml".to_string())
    } else {
        return err(format!("{} is not there.", full.display()));
    };
    let mut files = Vec::new();
    super::input::list_matching(&dir, std::slice::from_ref(&pattern), false, &mut files)?;
    files.retain(|f| f.is_file());
    files.sort();
    if files.is_empty() {
        return err(format!("No files match {} in {}.", pattern, dir.display()));
    }
    Ok(files)
}

/// The schema a file names itself, as a path beside it: the last part of xsi:schemaLocation,
/// which pairs namespaces with places, or xsi:noNamespaceSchemaLocation.
fn named_schema(xml: &Path) -> Option<PathBuf> {
    let mut head = String::new();
    let mut f = std::fs::File::open(xml).ok()?;
    let mut buf = vec![0u8; 64 * 1024];
    let n = std::io::Read::read(&mut f, &mut buf).ok()?;
    head.push_str(&String::from_utf8_lossy(&buf[..n]));
    let value = |attr: &str| -> Option<String> {
        let at = head.find(attr)? + attr.len();
        let rest = head[at..].trim_start().strip_prefix('=')?.trim_start();
        let quote = rest.chars().next()?;
        let rest = &rest[1..];
        Some(rest[..rest.find(quote)?].to_string())
    };
    let place = value("noNamespaceSchemaLocation").or_else(|| value("schemaLocation").and_then(|v| v.split_whitespace().nth(1).map(str::to_string)))?;
    if place.starts_with("http://") || place.starts_with("https://") {
        let file = place.rsplit('/').next()?.to_string();
        let beside = xml.parent()?.join(&file);
        return beside.is_file().then_some(beside);
    }
    let beside = xml.parent()?.join(place);
    beside.is_file().then_some(beside)
}

fn run_xsd(p: &P, _inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let b = ctx.backend.ok_or_else(|| GbError("Checking XML against a schema needs the GDAL support, which is not loaded.".into()))?;
    let files = files_of(p, ctx)?;
    let given = p.get("xsd").filter(|x| !x.trim().is_empty()).map(|x| ctx.resolve(x.trim()));
    if let Some(x) = &given {
        if !x.is_file() {
            return err(format!("The schema {} is not there.", x.display()));
        }
    }
    let mut checked = Table {
        fields: vec![
            Field::new("file", FieldType::Text),
            Field::new("schema", FieldType::Text),
            Field::new("valid", FieldType::Int),
            Field::new("faults", FieldType::Int),
        ],
        ..Default::default()
    };
    let mut remarks = Table {
        fields: vec![
            Field::new("file", FieldType::Text),
            Field::new("line", FieldType::Int),
            Field::new("column", FieldType::Int),
            Field::new("message", FieldType::Text),
        ],
        ..Default::default()
    };
    let (mut valid, mut faults) = (0usize, 0usize);
    for (k, f) in files.iter().enumerate() {
        if ctx.stopped() {
            return err(crate::model::STOPPED);
        }
        (ctx.progress)("files", k as u64, Some(files.len() as u64));
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let Some(xsd) = given.clone().or_else(|| named_schema(f)) else {
            ctx.notes.warn(format!("{} names no schema beside it, and none is given, so it was not checked.", name));
            checked.features.push(Feature::new(vec![Value::Text(name), Value::Null, Value::Null, Value::Null], None));
            continue;
        };
        let found = b.validate_xml(f, &xsd)?;
        let schema = xsd.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if found.is_empty() {
            valid += 1;
        }
        faults += found.len();
        checked.features.push(Feature::new(
            vec![Value::Text(name.clone()), Value::Text(schema), Value::Int(i64::from(found.is_empty())), Value::Int(found.len() as i64)],
            None,
        ));
        for (line, col, msg) in found {
            remarks.features.push(Feature::new(vec![Value::Text(name.clone()), Value::Int(line as i64), Value::Int(col as i64), Value::Text(msg)], None));
        }
    }
    ctx.notes.info(format!("{} of {} files follow their schema; {} faults", fmt_count(valid as u64), fmt_count(files.len() as u64), fmt_count(faults as u64)));
    if faults > 0 {
        ctx.notes.warn(format!(
            "{} files do not follow their schema: see Remarks.",
            fmt_count((checked.features.iter().filter(|f| f.attrs[2] == Value::Int(0)).count()) as u64)
        ));
    }
    Ok(vec![("Files".into(), checked), ("Remarks".into(), remarks)])
}

pub(super) const TYPES: &[NodeType] = &[NodeType {
    name: "XsdChecker",
    title: "Check against XSD",
    hidden: false,
    group: Group::Reader,
    category: "XML",
    desc: "Checks XML files, such as GML or a delivery to an authority, against an XML Schema (.xsd), by libxml2 through GDAL: the schema given, or the one each file names beside it. Files tells for each file whether it follows its schema (valid 1, or 0) and how many faults it has; Remarks has a row for each fault, with its line, its column and what is wrong.",
    inputs: &[],
    outputs: &["Files", "Remarks"],
    ports: None,
    params: PARAMS,
    run: run_xsd,
    summary: |p| p.get("xsd").map(|f| f.rsplit(['/', '\\']).next().unwrap_or("").to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "the schema each file names".into()),
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_names_its_schema_beside_it() {
        let dir = std::env::temp_dir().join(format!("og-xsd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("plan.xsd"), "<xs:schema xmlns:xs=\"http://www.w3.org/2001/XMLSchema\"/>").unwrap();
        let x = dir.join("a.xml");
        std::fs::write(&x, r#"<plan xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:schemaLocation="http://example.org/plan https://example.org/schemas/plan.xsd"/>"#).unwrap();
        assert_eq!(named_schema(&x), Some(dir.join("plan.xsd")));
        std::fs::write(&x, r#"<plan xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:noNamespaceSchemaLocation='plan.xsd'/>"#).unwrap();
        assert_eq!(named_schema(&x), Some(dir.join("plan.xsd")));
        std::fs::write(&x, "<plan/>").unwrap();
        assert_eq!(named_schema(&x), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

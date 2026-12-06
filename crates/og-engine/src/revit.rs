//! Revit projects (.rvt), read without Revit: rvt-rs (Apache-2.0) reads the file and writes
//! its building as IFC4, which the reader of IFC then reads as any IFC file, with its storeys,
//! property sets and materials, and the IFC check, IDS and BCF after it. What rvt-rs had to
//! approximate or leave out, and how well it reads the release of Revit the file is from, goes
//! to the log.

use crate::io::Notes;
use crate::model::{GbError, Result};
use std::path::Path;

/// The IFC4 text of a Revit project.
pub fn to_ifc(path: &Path, notes: &mut Notes, say: &dyn Fn(crate::run::Level, &str)) -> Result<Vec<u8>> {
    use rvt::ifc::RvtDocExporter;
    let started = std::time::Instant::now();
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut rf = rvt::RevitFile::open(path).map_err(|e| GbError(format!("{} cannot be read as a Revit file: {}", name, e)))?;
    let done = RvtDocExporter.export_with_diagnostics(&mut rf).map_err(|e| GbError(format!("The building in {} cannot be read: {}", name, e)))?;
    let step = rvt::ifc::write_step(&done.model);
    let d = serde_json::to_value(&done.diagnostics).unwrap_or_default();
    if d.pointer("/exported/building_elements").and_then(|v| v.as_u64()) == Some(0) {
        let release = d.pointer("/input/revit_version").and_then(|v| v.as_u64()).map(|r| format!("Revit {} ", r)).unwrap_or_default();
        return Err(GbError(format!(
            "No building elements could be read from {}, a {}project: rvt-rs found its storeys but nothing on them. It reads the elements of Revit 2024 and 2025 best",
            name, release
        )));
    }
    for line in lines_of(&d) {
        match line {
            (true, l) => notes.warn(l),
            (false, l) => notes.info(l),
        }
    }
    say(crate::run::Level::Info, &format!("{}: read with rvt-rs {} and written as IFC4 in {:.1} s", name, version(), started.elapsed().as_secs_f64()));
    Ok(step.into_bytes())
}

/// The version of rvt-rs, as Cargo.toml pins it.
fn version() -> &'static str {
    "0.27.0"
}

/// What the log says of a reading, from the diagnostics of rvt-rs: the release of Revit and
/// how well it is read, how many elements came out, and what was approximated or left out.
/// True for a warning.
fn lines_of(d: &serde_json::Value) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let at = |p: &str| d.pointer(p);
    let num = |p: &str| at(p).and_then(|v| v.as_u64()).unwrap_or(0);
    let release = at("/input/revit_version").and_then(|v| v.as_u64());
    let status = at("/input/release_support/status").and_then(|v| v.as_str()).unwrap_or("");
    if let Some(r) = release {
        let how = match status {
            "supported" | "full" => "fully read".to_string(),
            "partial" => "partly read: elements as their bounding boxes in places".to_string(),
            "experimental" => "read experimentally: check the elements and their shapes before relying on them".to_string(),
            "" => "read".to_string(),
            other => other.replace('_', " "),
        };
        out.push((status == "experimental", format!("Revit {}, {}", r, how)));
    }
    let elements = num("/exported/building_elements");
    let boxes = num("/exported/bounding_box_bodies");
    let storeys = num("/exported/storey_count");
    let materials = num("/exported/material_count");
    out.push((false, format!("{} building elements on {} storeys, {} materials", elements, storeys, materials)));
    if boxes > 0 {
        out.push((true, format!("{} of {} elements are their bounding boxes, as their shapes could not be read", boxes, elements)));
    }
    for w in at("/warnings").and_then(|w| w.as_array()).into_iter().flatten().filter_map(|w| w.as_str()) {
        out.push((true, w.to_string()));
    }
    let unsupported: Vec<String> =
        at("/unsupported_features").and_then(|w| w.as_array()).into_iter().flatten().filter_map(|w| w.as_str()).map(|s| s.replace('_', " ")).collect();
    if !unsupported.is_empty() {
        out.push((false, format!("Not read: {}", unsupported.join(", "))));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_rvt_rs_says_goes_to_the_log() {
        let d: serde_json::Value = serde_json::from_str(
            r#"{"input": {"revit_version": 2026, "release_support": {"status": "experimental"}},
                "exported": {"building_elements": 127, "bounding_box_bodies": 47, "storey_count": 4, "material_count": 149},
                "warnings": ["Revit 2026 is read experimentally"], "unsupported_features": ["schema_field_wall_instances"]}"#,
        )
        .unwrap();
        let l = super::lines_of(&d);
        assert_eq!(l[0], (true, "Revit 2026, read experimentally: check the elements and their shapes before relying on them".to_string()));
        assert_eq!(l[1].1, "127 building elements on 4 storeys, 149 materials");
        assert!(l[2].0 && l[2].1.starts_with("47 of 127"));
        assert_eq!(l.last().unwrap().1, "Not read: schema field wall instances");
    }
}

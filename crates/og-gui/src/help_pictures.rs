//! The pictures of before and after on the help pages of tools, made by running each tool
//! on the data of the examples (crates/og-gdal/tests/help_pictures.rs and the cases in
//! help_pictures.json beside it), and kept in the program.

/// A tool, by its name in files, and its pictures before and after, as PNG: all that are in
/// assets/help, as build.rs finds them.
pub const PICTURES: &[(&str, &[u8], &[u8])] = include!(concat!(env!("OUT_DIR"), "/help_pictures.rs"));

/// The pictures of a tool, if it has them.
pub fn of(tool: &str) -> Option<(&'static [u8], &'static [u8])> {
    PICTURES.iter().find(|p| p.0 == tool).map(|p| (p.1, p.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_is_a_png_of_a_tool_and_every_file_is_listed() {
        for (tool, before, after) in PICTURES {
            assert!(og_engine::node_type(tool).is_some(), "{} is not a tool", tool);
            for bytes in [before, after] {
                assert!(image::load_from_memory_with_format(bytes, image::ImageFormat::Png).is_ok(), "{}", tool);
            }
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/help");
        for f in std::fs::read_dir(dir).unwrap().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            let tool = name.rsplit_once('-').map(|x| x.0).unwrap_or("");
            assert!(PICTURES.iter().any(|p| p.0 == tool), "{} is not listed", name);
        }
    }

    #[test]
    fn every_case_has_its_pictures() {
        // The cases the pictures are made from, so that a new one is not forgotten.
        let cases = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../og-gdal/tests/help_pictures.json")).unwrap();
        let cases: Vec<serde_json::Value> = serde_json::from_str(&cases).unwrap();
        for c in &cases {
            let tool = c["tool"].as_str().unwrap();
            assert!(of(tool).is_some(), "{} has no pictures: run the help_pictures test of og-gdal", tool);
        }
        assert_eq!(cases.len(), PICTURES.len(), "a picture without a case");
    }
}

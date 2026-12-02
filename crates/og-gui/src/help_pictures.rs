//! The pictures of before and after on the help pages of tools, made by running each tool
//! on the data of the examples (crates/og-gdal/tests/help_pictures.rs), and kept in the
//! program.

/// A tool, by its name in files, and its pictures before and after, as PNG.
pub const PICTURES: &[(&str, &[u8], &[u8])] = &[
    ("Bufferer", include_bytes!("../assets/help/Bufferer-before.png"), include_bytes!("../assets/help/Bufferer-after.png")),
    ("BuildingGeneralizer", include_bytes!("../assets/help/BuildingGeneralizer-before.png"), include_bytes!("../assets/help/BuildingGeneralizer-after.png")),
    ("Clipper", include_bytes!("../assets/help/Clipper-before.png"), include_bytes!("../assets/help/Clipper-after.png")),
    ("ConcaveHuller", include_bytes!("../assets/help/ConcaveHuller-before.png"), include_bytes!("../assets/help/ConcaveHuller-after.png")),
    ("ContourGenerator", include_bytes!("../assets/help/ContourGenerator-before.png"), include_bytes!("../assets/help/ContourGenerator-after.png")),
    ("ConvexHuller", include_bytes!("../assets/help/ConvexHuller-before.png"), include_bytes!("../assets/help/ConvexHuller-after.png")),
    ("Dissolver", include_bytes!("../assets/help/Dissolver-before.png"), include_bytes!("../assets/help/Dissolver-after.png")),
    ("Generalizer", include_bytes!("../assets/help/Generalizer-before.png"), include_bytes!("../assets/help/Generalizer-after.png")),
    ("H3Indexer", include_bytes!("../assets/help/H3Indexer-before.png"), include_bytes!("../assets/help/H3Indexer-after.png")),
    ("LineOffsetter", include_bytes!("../assets/help/LineOffsetter-before.png"), include_bytes!("../assets/help/LineOffsetter-after.png")),
    ("PointsAlongLines", include_bytes!("../assets/help/PointsAlongLines-before.png"), include_bytes!("../assets/help/PointsAlongLines-after.png")),
    ("ShapeRounder", include_bytes!("../assets/help/ShapeRounder-before.png"), include_bytes!("../assets/help/ShapeRounder-after.png")),
    ("TerrainAnalyzer", include_bytes!("../assets/help/TerrainAnalyzer-before.png"), include_bytes!("../assets/help/TerrainAnalyzer-after.png")),
    ("VoronoiDiagrammer", include_bytes!("../assets/help/VoronoiDiagrammer-before.png"), include_bytes!("../assets/help/VoronoiDiagrammer-after.png")),
];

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
}

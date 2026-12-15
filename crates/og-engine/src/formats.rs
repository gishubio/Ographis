//! What Ographis reads and writes, and with what: GDAL, or code of its own, with the
//! libraries it uses. For the page about the formats that goes with the program.

/// One format or kind of source.
pub struct Format {
    pub name: &'static str,
    /// The file extensions, or how it is named, such as a database.
    pub files: &'static str,
    /// What reads it, or empty when it is not read.
    pub read: &'static str,
    /// What writes it, or empty when it is not written.
    pub write: &'static str,
    pub note: &'static str,
}

const GDAL: &str = "GDAL";
const OWN: &str = "Ographis";

pub const FORMATS: &[Format] = &[
    Format { name: "GeoPackage", files: ".gpkg", read: GDAL, write: GDAL, note: "Layers in one file; a layer that is written replaces only itself" },
    Format { name: "Shapefile", files: ".shp", read: GDAL, write: GDAL, note: "A stream with several geometry types is written as several files" },
    Format { name: "GeoJSON", files: ".geojson", read: GDAL, write: GDAL, note: "" },
    Format { name: "FlatGeobuf", files: ".fgb", read: GDAL, write: GDAL, note: "" },
    Format { name: "SpatiaLite", files: ".sqlite, .db", read: GDAL, write: "", note: "" },
    Format { name: "PostGIS", files: "tables in PostgreSQL", read: GDAL, write: GDAL, note: "With a primary key, schema and geometry type as asked" },
    Format {
        name: "SQL Server",
        files: "tables in Microsoft SQL Server",
        read: GDAL,
        write: GDAL,
        note: "Through ODBC, with geometry, a spatial index and a primary key; with a password or the login of Windows",
    },
    Format {
        name: "OpenStreetMap from Overpass",
        files: "an Overpass server on the web",
        read: OWN,
        write: "",
        note: "Within a rectangle, made smaller when it is larger than allowed",
    },
    Format {
        name: "KML and KMZ",
        files: ".kml, .kmz",
        read: GDAL,
        write: GDAL,
        note: "For Google Earth. Written in WGS 84 degrees, each feature a placemark named by its name attribute, with the others in its data; KMZ is the same zipped",
    },
    Format {
        name: "GML",
        files: ".gml, .xsd",
        read: GDAL,
        write: GDAL,
        note: "GML 3.2 in the coordinate system of the stream, with its schema in an .xsd beside it. CityGML is an output format of its own",
    },
    Format {
        name: "Nautical charts, S-57 (ENC)",
        files: ".000 and its updates .001, .002 …",
        read: GDAL,
        write: "",
        note: "Every object class as one stream, each feature with its class by code and by name, such as DEPARE, Depth area; or one class chosen as a layer. Updates are applied, and each sounding is a point with its depth",
    },
    Format {
        name: "Bathymetry, BAG and S-102",
        files: ".bag, .h5",
        read: GDAL,
        write: "",
        note: "Depth and its uncertainty as two named bands of a grid",
    },
    Format {
        name: "MapInfo, File geodatabase",
        files: ".tab, .gdb",
        read: GDAL,
        write: "",
        note: "As far as the GDAL that is installed reads them",
    },
    Format {
        name: "OpenStreetMap",
        files: ".osm.pbf, .osm",
        read: GDAL,
        write: "",
        note: "Points, lines, areas and relations, with the common tags as attributes",
    },
    Format {
        name: "Vector tiles (Mapbox Vector Tiles)",
        files: ".mbtiles, .pmtiles, a folder of tiles, {z}/{x}/{y}.pbf on the web",
        read: "GDAL and Ographis",
        write: OWN,
        note: "As MapLibre draws maps from, at a zoom level; the pieces of a feature that the tiles cut apart are put together again. PMTiles on the web are read where they are. PMTiles are written, one layer for the zoom levels asked. Not yet the newer MapLibre Tile (MLT)",
    },
    Format {
        name: "GTFS timetables",
        files: ".zip, a folder with stops.txt",
        read: GDAL,
        write: "",
        note: "Stops, routes, trips as lines, the shapes, stop times and calendars as layers",
    },
    Format {
        name: "NetCDF and Zarr data cubes",
        files: ".nc, .zarr",
        read: GDAL,
        write: "",
        note: "Each variable a layer; the steps of time as attributes named after their dates, or one step as a grid or a picture",
    },
    Format {
        name: "GPS tracks (GPX)",
        files: ".gpx",
        read: GDAL,
        write: GDAL,
        note: "Tracks, routes and waypoints from a GPS: the first that the file has, or the layer chosen. Written in degrees, points as waypoints and lines as tracks, with the heights",
    },
    Format {
        name: "Photos with their places",
        files: ".jpg, .jpeg without a world file",
        read: "Ographis (kamadak-exif)",
        write: "",
        note: "A point where each was taken, from its Exif: the time, the height, the direction and the camera",
    },
    Format { name: "OGC API Features, WFS", files: "web services", read: GDAL, write: "", note: "Page by page, only what lies in a rectangle if asked" },
    Format { name: "ArcGIS feature services", files: "web services", read: "GDAL (ESRIJSON)", write: "", note: "Layer by layer" },
    Format {
        name: "WCS, coverage services",
        files: "web services",
        read: GDAL,
        write: "",
        note: "A coverage as a raster, only the part within a rectangle and at the cell size asked for; the coverages are the layers",
    },
    Format {
        name: "CAD drawings",
        files: ".dxf, .dwg",
        read: "GDAL and Ographis; DWG through acadrust",
        write: "acadrust",
        note: "Layers, colours, line types, texts and block attributes as attributes; the header by Ographis. DWG from AutoCAD R13 to 2018 and later is made DXF by acadrust and read as one. Written as AutoCAD 2010, 2013 or 2018, from a template with its layers, line types and blocks, the attributes of blocks filled in",
    },
    Format { name: "CSV and text", files: ".csv, .txt, .tsv", read: OWN, write: OWN, note: "Coordinates or WKT in columns, encodings and separators" },
    Format {
        name: "Excel",
        files: ".xlsx",
        read: GDAL,
        write: "Ographis (umya-spreadsheet)",
        note: "Written with a font, a locked top row, widths and colours",
    },
    Format { name: "LibreOffice Calc", files: ".ods", read: GDAL, write: "Ographis (spreadsheet-ods)", note: "As Excel" },
    Format {
        name: "GeoParquet",
        files: ".parquet",
        read: "Ographis (Apache Parquet)",
        write: "Ographis (Apache Parquet)",
        note: "Uncompressed, Snappy, Zstandard, LZ4, gzip and Brotli. Written as GeoParquet 1.1 with Zstandard and a box for each row, which readers skip parts of the file by",
    },
    Format {
        name: "GeoArrow",
        files: ".arrow, .feather, .arrows",
        read: "Ographis (Apache Arrow)",
        write: "Ographis (Apache Arrow)",
        note: "Arrow IPC files and streams, also compressed, with the geometry as WKB or in the native layouts of GeoArrow. Written with Zstandard, the geometry as WKB and the coordinate system in the metadata",
    },
    Format {
        name: "DuckDB",
        files: ".duckdb, .ddb",
        read: "Ographis (DuckDB)",
        write: "Ographis (DuckDB)",
        note: "With DuckDB built in: tables as layers, or a query in their place, also on Parquet, CSV and JSON files. The geometry as GEOMETRY, with the coordinate system as the comment of its column",
    },
    Format {
        name: "JSON",
        files: ".json, web addresses",
        read: OWN,
        write: OWN,
        note: "Flattened, exploded and picked by path; JSON-stat from statistics offices. Written as a list of objects, JSON Lines or one object, and built in the model with Build JSON",
    },
    Format {
        name: "XML",
        files: ".xml",
        read: OWN,
        write: OWN,
        note: "Read as records found in it, as JSON is, and a large file record by record as it streams by; values picked by path with Extract XML values; written with an element for each feature and for each attribute",
    },
    Format {
        name: "MP4 video",
        files: ".mp4",
        read: "",
        write: OWN,
        note: "The frames of an animation as AV1 video, free of royalties, from Draw map or Render 3D scene with Frames by, at so many frames a second: plays in browsers, VLC and on newer computers and phones",
    },
    Format {
        name: "BCF",
        files: ".bcf, .bcfzip",
        read: "",
        write: OWN,
        note: "BCF 2.1 issues about a BIM model, for Solibri, BIMcollab, Revit and other viewers: a topic for each feature, with the objects selected by GlobalId and a viewpoint on them, such as what fails Check against IDS",
    },
    Format {
        name: "LandXML",
        files: ".xml",
        read: OWN,
        write: OWN,
        note: "Surfaces as a 3D model of triangles, points with their codes and heights, and alignments as lines with their arcs; written from a TIN and from points",
    },
    Format {
        name: "Google Sheets",
        files: "the address of a sheet",
        read: OWN,
        write: OWN,
        note: "A sheet shared with a link is read as it is; a private one is read and written with a Google service account that it is shared with",
    },
    Format {
        name: "GeoTIFF and other rasters, heights from SRTM, DTED and GTOPO30",
        files: ".tif, .jp2, .asc, .hgt, .dt1, .dem, .bil and others",
        read: GDAL,
        write: GDAL,
        note: "Cloud Optimized GeoTIFF read over the web and written; grids of values and pictures. Heights as ASCII grids (.asc), XYZ text (.xyz, also when the points are not on a regular grid, then as points), SRTM (.hgt), DTED (.dt0, .dt1, .dt2), and GTOPO30, SRTM30 and GMTED as a .dem or .bil with its .hdr",
    },
    Format {
        name: "PNG and JPEG pictures",
        files: ".png, .jpg",
        read: GDAL,
        write: GDAL,
        note: "Maps, charts and 3D scenes, with a world file when they have coordinates",
    },
    Format {
        name: "WebP pictures",
        files: ".webp",
        read: GDAL,
        write: GDAL,
        note: "Smaller than PNG and JPEG, with see-through parts kept; at a quality, or every pixel kept at 100. A world file (.wpw) when they have coordinates, which Ographis also reads",
    },
    Format {
        name: "Moving pictures (GIF)",
        files: ".gif",
        read: "",
        write: OWN,
        note: "The pages of a map series, or the pictures of a sun study or a day in 3D, one after another",
    },
    Format {
        name: "SVG drawings",
        files: ".svg",
        read: "",
        write: OWN,
        note: "Maps and charts as shapes, sharp at any size",
    },
    Format {
        name: "QGIS projects",
        files: ".qgz, .qgs",
        read: "",
        write: OWN,
        note: "The layers with their look, the features in a GeoPackage beside it and pictures as GeoTIFF",
    },
    Format {
        name: "SLD styles",
        files: ".sld",
        read: "",
        write: OWN,
        note: "The look of each layer for GeoServer and other map servers: colours, classes, sizes after a number, labels and scales",
    },
    Format {
        name: "Web maps",
        files: "index.html",
        read: "",
        write: OWN,
        note: "A folder to open in a browser or put on a web server: Leaflet or MapLibre GL, the layers with their look, a legend and popups, the features as GeoJSON or PMTiles",
    },
    Format {
        name: "Reports",
        files: ".html, .pdf",
        read: "",
        write: OWN,
        note: "From Report: a title, texts of one's own, pictures and tables",
    },
    Format { name: "PDF", files: ".pdf", read: "", write: GDAL, note: "A map on a page of a size, or a GeoSpatial PDF with layers" },
    Format {
        name: "IFC building models",
        files: ".ifc",
        read: OWN,
        write: "",
        note: "IFC2x3 and IFC4: extrusions, breps, advanced breps with curved surfaces, openings and property sets",
    },
    Format {
        name: "Revit projects",
        files: ".rvt",
        read: OWN,
        write: "",
        note: "Read without Revit by rvt-rs and written as IFC4 for the reader of IFC: best Revit 2024 and 2025, 2023 partly, 2026 and 2027 experimentally. No families (.rfa)",
    },
    Format {
        name: "CityGML and CityJSON",
        files: ".gml, .city.json, .jsonl",
        read: OWN,
        write: OWN,
        note: "Buildings and other city objects in their levels of detail. Buildings are written as CityGML 2.0 in LoD1, or LoD2 with ground, walls and roofs",
    },
    Format { name: "OBJ", files: ".obj", read: OWN, write: OWN, note: "With materials and textures" },
    Format { name: "glTF", files: ".gltf, .glb", read: OWN, write: OWN, note: "Written as .glb around an origin kept in the file" },
    Format {
        name: "3D printing",
        files: ".stl, .3mf",
        read: OWN,
        write: OWN,
        note: "Written in millimetres at a scale, standing on the plate; 3MF with an object for each feature and its colours. Read placed as other 3D models",
    },
    Format {
        name: "STEP",
        files: ".step, .stp",
        read: OWN,
        write: OWN,
        note: "Written as faceted solids, coloured, in millimetres; read where the faces are flat with straight edges or triangles, as from 3D printing and AP242",
    },
    Format {
        name: "OpenUSD",
        files: ".usda, .usdz",
        read: "",
        write: OWN,
        note: "3D models, lines and points, with a layer for each value of an attribute and variants by another, the coordinate system and origin in the metadata; .usdz packed with its textures",
    },
    Format {
        name: "3D Tiles",
        files: "tileset.json",
        read: OWN,
        write: OWN,
        note: "Batched and instanced models, from a folder or the web. Written as 3D Tiles 1.1 with glTF tiles, placed on the globe",
    },
    Format {
        name: "3D walk-through",
        files: "scene.glb in a folder",
        read: "",
        write: OWN,
        note: "A page with three.js and the model in it: walk at the height of the eyes, following the ground and stopped by walls, or fly; click an object for its attributes; the sun and shadows at a date and time",
    },
    Format {
        name: "AR on the table",
        files: "model.glb and model.usdz in a folder",
        read: "",
        write: OWN,
        note: "A page for the web with the model on it, made small, such as 50 cm across: on a phone or a tablet it is put on a table through the camera, by AR Quick Look on iPhone and iPad and Scene Viewer or WebXR on Android, through <model-viewer>; with a QR code to the page",
    },
    Format { name: "Point clouds", files: ".las, .laz, .copc.laz", read: "Ographis (las, laz-rs)", write: "Ographis (las, laz-rs)", note: "COPC read from the web part by part. Written as LAS 1.4 with classes, intensity, returns and colours" },
    Format {
        name: "Gaussian splats",
        files: ".ply, .spz",
        read: OWN,
        write: OWN,
        note: "Scenes of splats from photos, placed on the map by an origin, a turn, a scale and the axis that points up; shown in 3D with map data; made from point clouds. PLY of plain points too",
    },
    Format { name: "E57 scans", files: ".e57", read: "Ographis (e57)", write: "", note: "Terrestrial and mobile laser scans: every scan placed by its pose, with colours and intensity, read as one point cloud" },
    Format {
        name: "Charts as web pages",
        files: ".html",
        read: "",
        write: OWN,
        note: "From Draw chart: the values under the pointer, sorted as the reader wants",
    },
    Format { name: "PowerPoint", files: ".pptx", read: "", write: OWN, note: "A slide for each picture, from Slides" },
    Format { name: "LibreOffice Impress", files: ".odp", read: "", write: OWN, note: "As PowerPoint" },
    Format { name: "Zip files", files: ".zip", read: OWN, write: OWN, note: "Read: the files in them. Written: what the outputs of a model wrote" },
    Format { name: "Pictures of models", files: ".png, .jpg, .webp, .pdf", read: "", write: OWN, note: "The canvas of a model, from the File menu or og picture" },
];

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The formats as text, for the command line.
pub fn text() -> String {
    let mut out = String::new();
    let w = FORMATS.iter().map(|f| f.name.chars().count()).max().unwrap_or(10);
    out.push_str(&format!("{:w$}  {:28}  {:28}  {}\n", "Format", "Reads", "Writes", "Files", w = w));
    for f in FORMATS {
        let r = if f.read.is_empty() { "–" } else { f.read };
        let wr = if f.write.is_empty() { "–" } else { f.write };
        out.push_str(&format!("{:w$}  {:28}  {:28}  {}\n", f.name, r, wr, f.files, w = w));
    }
    out
}

/// The formats as a web page of its own, to go with the program.
pub fn html(version: &str, gdal: &str) -> String {
    let mut rows = String::new();
    for f in FORMATS {
        let cell = |s: &str| {
            if s.is_empty() {
                "<td class=\"no\">–</td>".to_string()
            } else {
                let class = if s.starts_with("GDAL") { "gdal" } else { "own" };
                format!("<td><span class=\"tag {}\">{}</span></td>", class, esc(s))
            }
        };
        rows.push_str(&format!(
            "<tr><th scope=\"row\">{}<div class=\"files\">{}</div></th>{}{}<td class=\"note\">{}</td></tr>\n",
            esc(f.name),
            esc(f.files),
            cell(f.read),
            cell(f.write),
            esc(f.note)
        ));
    }
    let reads = FORMATS.iter().filter(|f| !f.read.is_empty()).count();
    let writes = FORMATS.iter().filter(|f| !f.write.is_empty()).count();
    let own = FORMATS.iter().filter(|f| f.read.starts_with(OWN) || f.write.starts_with(OWN)).count();
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Ographis formats</title>
<style>
:root {{ --bg: #f4f7f6; --surface: #ffffff; --ink: #14201d; --muted: #55645f; --line: #c6d1cd; --gdal: #dbe7f6; --gdal-ink: #1c5596; --own: #d9efe1; --own-ink: #1f6a3d; }}
@media (prefers-color-scheme: dark) {{ :root {{ --bg: #0f1514; --surface: #1b2423; --ink: #e3ebe8; --muted: #97a6a2; --line: #2d3937; --gdal: #16263c; --gdal-ink: #8db8ec; --own: #163222; --own-ink: #7bcb9a; }} }}
body {{ margin: 0; background: var(--bg); color: var(--ink); font: 15px/1.45 "Segoe UI", system-ui, sans-serif; }}
main {{ max-width: 1100px; margin: 0 auto; padding: 28px 16px 40px; }}
h1 {{ margin: 0 0 4px; font-size: 1.8em; }}
p.lead {{ color: var(--muted); margin: 0 0 18px; max-width: 70ch; }}
.sum {{ display: flex; gap: 12px; flex-wrap: wrap; margin-bottom: 18px; }}
.sum div {{ background: var(--surface); border: 1px solid var(--line); border-radius: 8px; padding: 8px 14px; }}
.sum b {{ font-size: 1.4em; display: block; }}
.wrap {{ overflow-x: auto; background: var(--surface); border: 1px solid var(--line); border-radius: 10px; }}
table {{ border-collapse: collapse; width: 100%; min-width: 720px; }}
th, td {{ text-align: left; vertical-align: top; padding: 9px 12px; border-bottom: 1px solid var(--line); }}
thead th {{ position: sticky; top: 0; background: var(--surface); font-size: .85em; color: var(--muted); text-transform: uppercase; letter-spacing: .04em; }}
tbody th {{ font-weight: 600; }}
.files {{ font-weight: 400; color: var(--muted); font-size: .85em; }}
.tag {{ display: inline-block; padding: 1px 8px; border-radius: 10px; font-size: .85em; white-space: nowrap; }}
.gdal {{ background: var(--gdal); color: var(--gdal-ink); }}
.own {{ background: var(--own); color: var(--own-ink); }}
td.no {{ color: var(--muted); }}
td.note {{ color: var(--muted); font-size: .9em; }}
footer {{ color: var(--muted); font-size: .85em; margin-top: 14px; }}
</style>
</head>
<body>
<main>
<h1>What Ographis reads and writes</h1>
<p class="lead">Each format with what handles it: <span class="tag gdal">GDAL</span>, the geodata library installed with the program, or <span class="tag own">Ographis</span>, code of the program's own, with the library it uses in brackets.</p>
<div class="sum"><div><b>{reads}</b>read</div><div><b>{writes}</b>written</div><div><b>{own}</b>by Ographis itself</div></div>
<div class="wrap">
<table>
<thead><tr><th scope="col">Format</th><th scope="col">Reads</th><th scope="col">Writes</th><th scope="col">Notes</th></tr></thead>
<tbody>
{rows}</tbody>
</table>
</div>
<footer>Ographis {version} · {gdal}. Which further formats GDAL reads depends on how it was built; <code>og info</code> tells whether a file can be read.</footer>
</main>
</body>
</html>
"#,
        reads = reads,
        writes = writes,
        own = own,
        rows = rows,
        version = esc(version),
        gdal = esc(gdal)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_format_the_program_offers_is_on_the_page() {
        // What a writer can be told to write, and what an output can, by extension.
        let page = html("0", "GDAL");
        let listed = |ext: &str| FORMATS.iter().any(|f| f.files.split(", ").any(|x| x.trim_start_matches('.') == ext) && !f.write.is_empty());
        for (ext, _) in crate::nodes::WRITER_FORMATS.iter().chain(crate::nodes::OUTPUT_FORMATS) {
            match *ext {
                "" | "geopdf" | "postgis" | "tif" | "cog" | "gsheet" => {}
                "landxml" => assert!(listed("xml")),
                "citygml" => assert!(listed("gml")),
                "3dtiles" => assert!(listed("tileset.json")),
                "qgis" => assert!(listed("qgz")),
                "webmap" => assert!(listed("index.html")),
                "walk" => assert!(FORMATS.iter().any(|f| f.name == "3D walk-through")),
                "ar" => assert!(FORMATS.iter().any(|f| f.name == "AR on the table")),
                e => assert!(listed(e), "{} is not on the page", e),
            }
        }
        assert!(page.contains("<td><span class=\"tag gdal\">GDAL</span></td>") && page.contains("prefers-color-scheme: dark"));
        assert!(page.contains("SQL Server") && page.contains("Overpass"));
        // Each kind of input named for the user has a row.
        for item in crate::nodes::READ_FORMATS {
            let first = item.split(['(', ',']).next().unwrap().trim().to_lowercase();
            let key = first.split_whitespace().next().unwrap().to_string();
            assert!(
                FORMATS.iter().any(|f| f.name.to_lowercase().contains(&key) || f.files.to_lowercase().contains(&key))
                    || ["files", "zip", "postgis"].contains(&key.as_str()),
                "{} is not on the page",
                item
            );
        }
    }
}

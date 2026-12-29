//! GDAL backend: reads everything GDAL can open as vector data, writes GeoPackage,
//! Shapefile, GeoJSON and spreadsheets, and reprojects between coordinate systems with PROJ.

mod cube;
mod db;
mod dxf;
mod pdf;
pub mod raster;
mod s57;
mod services;
pub mod sheets;
mod stream;
mod wcs;
mod xml_formats;
mod xyz;

use gdal::errors::CplErrType;
use gdal::spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef};
use gdal::vector::{
    geometry_type_has_m, geometry_type_has_z, geometry_type_to_name, FieldDefn, FieldValue, Geometry as OgrGeometry, LayerAccess, LayerOptions, OGRFieldType,
    OGRwkbGeometryType, ToGdal,
};
use gdal::{Dataset, DatasetOptions, DriverManager, GdalOpenFlags};
use og_engine::geom::{self, Family};
use og_engine::io::{is_raster, Backend, CrsInfo, FieldSize, HttpAnswer, LayerInfo, Notes, ReadOpts, WriteOpts};
use og_engine::model::{coerce, Feature, Field, FieldType, GbError, Result, Table, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Once;

thread_local! {
    /// Warnings that GDAL emits while a file is read or written. GDAL reports on the thread
    /// that does the work, so each thread has its own list and a run is not handed the
    /// warnings of something that goes on elsewhere in the program.
    static GDAL_MESSAGES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn gerr(what: impl std::fmt::Display, e: gdal::errors::GdalError) -> GbError {
    // GDAL's own wording, without the numbers of its error classes around it.
    let text = e.to_string();
    let text = match text.find("error msg: '") {
        Some(at) => text[at + 12..].trim_end().trim_end_matches('\'').trim().to_string(),
        None => text,
    };
    GbError(format!("{}: {}", what, text.trim()))
}

pub(crate) fn drain_messages(notes: &mut Notes) {
    for msg in GDAL_MESSAGES.with(|m| std::mem::take(&mut *m.borrow_mut())) {
        notes.warn(format!("GDAL: {}", msg));
    }
}

/// The latest message GDAL gave in this thread, if any.
pub(crate) fn last_gdal_error() -> Option<String> {
    GDAL_MESSAGES.with(|m| m.borrow().last().cloned())
}

/// How many messages GDAL has given in this thread, to forget those after it with
/// `forget_messages_after`, when what they were about was tried again another way and worked.
pub(crate) fn message_count() -> usize {
    GDAL_MESSAGES.with(|m| m.borrow().len())
}

pub(crate) fn forget_messages_after(n: usize) {
    GDAL_MESSAGES.with(|m| m.borrow_mut().truncate(n));
}

pub(crate) fn clear_messages() {
    GDAL_MESSAGES.with(|m| m.borrow_mut().clear());
}

/// A drawing with its 3D bodies added as a 3D model, and a note of what they are.
fn with_bodies(t: Table, bodies: Vec<og_engine::dwg::Body>, report: og_engine::dwg::BodyReport, notes: &mut Notes) -> Table {
    // What the drawing has that is not read at all.
    if !report.left_out.is_empty() {
        let list: Vec<String> = report.left_out.iter().map(|(k, n)| format!("{} {}", n, k)).collect();
        notes.warn(format!("Not read from the drawing: {}.", list.join(", ")));
    }
    if bodies.is_empty() && report.curved_faces == 0 && report.unread_solids == 0 {
        return t;
    }
    let n = bodies.len();
    let tris: usize = bodies.iter().map(|b| b.tris.len()).sum();
    let t = og_engine::dwg::add_bodies(t, bodies);
    // The meshes that GDAL could not read are now in the 3D model.
    if n > 0 {
        notes.warnings.retain(|w| !w.contains("have a geometry type that is not supported"));
    }
    if n > 0 {
        notes.info(format!("{} 3D faces, meshes, solids, regions and surfaces as a 3D model of {} triangles", n, og_engine::model::fmt_count(tris as u64)));
    }
    if report.curved_faces > 0 {
        notes.warn(format!(
            "{} free-form faces of 3D solids, such as splines, are not made into triangles yet and are left out; the flat and the round faces are there.",
            report.curved_faces
        ));
    }
    if report.unread_solids > 0 {
        notes.warn(format!("{} 3D solids could not be read and are left out.", report.unread_solids));
    }
    t
}

/// XML checked against an XML Schema by libxml2, through CPLValidateXML of GDAL.
mod xsd_check {
    use og_engine::model::{GbError, Result};
    use std::cell::RefCell;
    use std::ffi::{c_char, c_int, CStr, CString};
    use std::path::Path;

    thread_local! {
        /// What libxml2 found, by way of GDAL, while one file is checked.
        static FOUND: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "C" fn collect(_class: gdal_sys::CPLErr::Type, _num: c_int, msg: *const c_char) {
        if msg.is_null() {
            return;
        }
        // SAFETY: GDAL hands a text that ends in a zero, alive for this call.
        let text = unsafe { CStr::from_ptr(msg) }.to_string_lossy().into_owned();
        FOUND.with(|f| {
            let mut f = f.borrow_mut();
            if f.len() < 100_000 {
                f.push(text);
            }
        });
    }

    /// The line, the column and the words of a message such as
    /// "XML validation failed: /data/a.xml:12:0:Element 'b': This element is not expected."
    fn place_of(msg: &str, file: &str) -> (u64, u64, String) {
        let rest = msg.trim().trim_start_matches("XML validation failed:").trim().trim_start_matches("libXML:").trim();
        let rest = rest.strip_prefix(file).unwrap_or(rest);
        let mut parts = rest.trim_start_matches(':').splitn(3, ':');
        let (a, b, c) = (parts.next(), parts.next(), parts.next());
        match (a.and_then(|x| x.trim().parse::<u64>().ok()), b.and_then(|x| x.trim().parse::<u64>().ok()), c) {
            (Some(line), Some(col), Some(words)) => (line, col, words.trim().to_string()),
            (Some(line), _, _) => (line, 0, b.into_iter().chain(c).collect::<Vec<_>>().join(":").trim().to_string()),
            _ => (0, 0, rest.trim().to_string()),
        }
    }

    pub fn validate(xml: &Path, xsd: &Path) -> Result<Vec<(u64, u64, String)>> {
        let file = xml.to_string_lossy().into_owned();
        let (x, s) = (
            CString::new(file.clone()).map_err(|_| GbError("The name of the XML file cannot be passed on.".into()))?,
            CString::new(xsd.to_string_lossy().into_owned()).map_err(|_| GbError("The name of the schema cannot be passed on.".into()))?,
        );
        FOUND.with(|f| f.borrow_mut().clear());
        // SAFETY: the handler is pushed and popped around the one call on this thread, and
        // both names live through it.
        let ok = unsafe {
            gdal_sys::CPLPushErrorHandler(Some(collect));
            let ok = gdal_sys::CPLValidateXML(x.as_ptr(), s.as_ptr(), std::ptr::null_mut());
            gdal_sys::CPLPopErrorHandler();
            ok
        };
        let found: Vec<String> = FOUND.with(|f| std::mem::take(&mut *f.borrow_mut()));
        if let Some(m) = found.iter().find(|m| m.contains("libxml2") && (m.contains("not available") || m.contains("without"))) {
            return Err(GbError(format!("This GDAL cannot check XML against a schema: {}", m.trim())));
        }
        if let Some(m) = found.iter().find(|m| m.contains("Cannot parse") && m.contains(&*xsd.to_string_lossy())) {
            return Err(GbError(format!("The schema cannot be read: {}", m.trim())));
        }
        let mut out: Vec<(u64, u64, String)> = found.iter().map(|m| place_of(m, &file)).collect();
        if ok == 0 && out.is_empty() {
            out.push((0, 0, "The file does not follow the schema.".into()));
        }
        Ok(out)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn messages_give_their_line_and_column() {
            let m = "XML validation failed: /data/a.xml:12:0:Element 'b': This element is not expected.";
            assert_eq!(super::place_of(m, "/data/a.xml"), (12, 0, "Element 'b': This element is not expected.".into()));
            // As GDAL 3.8 has it, with the line only.
            let m = "libXML: /data/a.xml:3: Element 'area': 'large' is not a valid value of the atomic type 'xs:decimal'.";
            assert_eq!(super::place_of(m, "/data/a.xml"), (3, 0, "Element 'area': 'large' is not a valid value of the atomic type 'xs:decimal'.".into()));
            assert_eq!(super::place_of("Something else", "/data/a.xml"), (0, 0, "Something else".into()));
        }
    }
}

pub struct GdalBackend;

/// One step of the self-test: what was tried and how it went.
pub struct Check {
    pub what: String,
    pub result: std::result::Result<String, String>,
}

impl GdalBackend {
    /// Starts GDAL. Looks for PROJ and GDAL data next to the program, so that a folder
    /// with the program and its data files can be moved without environment variables.
    pub fn new() -> GdalBackend {
        // The error handler and the search paths apply to the whole process and are
        // therefore set only once. Replacing the error handler while another thread is
        // working in GDAL can crash the program.
        static START: Once = Once::new();
        START.call_once(Self::start);
        GdalBackend
    }

    fn start() {
        // GDAL loads libspatialite into every SQLite and GeoPackage connection, and when one is
        // closed libspatialite cleans up libxml2 for the whole process. Another thread reading
        // GML, KML or XML at that moment can then crash, as a double free. Ographis uses none
        // of the SQL functions of SpatiaLite: GDAL reads its files without the library.
        let _ = gdal::config::set_config_option("SPATIALITE_LOAD", "FALSE");
        // Files read where they are on the web, such as the photos of Lantmäteriet: parts
        // next to each other fetched together, several at once over one connection, and what
        // has been fetched kept for a while. Each only when not set already, so that it can
        // still be changed from outside.
        for (key, value) in [
            ("GDAL_HTTP_MERGE_CONSECUTIVE_RANGES", "YES"),
            ("GDAL_HTTP_MULTIPLEX", "YES"),
            ("VSI_CACHE", "TRUE"),
            ("VSI_CACHE_SIZE", "100000000"),
            ("CPL_VSIL_CURL_CACHE_SIZE", "200000000"),
            // GeoPackage and SQLite: a cache of up to 256 MB, so that a large layer and its
            // spatial index are built in memory rather than read back from the file as they
            // grow. A million points were written a fifth faster.
            ("OGR_SQLITE_CACHE", "256"),
            // A service that is busy for a moment, as answers 429, 502, 503 and 504 say, is
            // asked again a few times, waiting a little longer each time, rather than the
            // pages after it being left out.
            ("GDAL_HTTP_MAX_RETRY", "3"),
            ("GDAL_HTTP_RETRY_DELAY", "2"),
        ] {
            if std::env::var_os(key).is_none() && gdal::config::get_config_option(key, "").unwrap_or_default().is_empty() {
                let _ = gdal::config::set_config_option(key, value);
            }
        }
        gdal::config::set_error_handler(|class, _num, msg| {
            if matches!(class, CplErrType::Warning | CplErrType::Failure) {
                GDAL_MESSAGES.with(|m| {
                    let mut m = m.borrow_mut();
                    if m.len() < 20 && !m.iter().any(|x| x == msg) {
                        m.push(msg.to_string());
                    }
                });
            }
        });
        if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
            // A folder made by build.cmd -Package has proj\proj.db next to the program. Its
            // own data then wins over variables set for the whole computer, as PostGIS and
            // QGIS like to set PROJ_LIB, GDAL_DATA and GDAL_DRIVER_PATH to versions of their
            // own that do not fit.
            let packaged = dir.join("proj").join("proj.db").exists();
            if packaged || (std::env::var_os("PROJ_DATA").is_none() && std::env::var_os("PROJ_LIB").is_none()) {
                for cand in ["proj", "share/proj", "proj-data"] {
                    let p = dir.join(cand);
                    if p.join("proj.db").exists() {
                        if let Ok(c) = CString::new(p.to_string_lossy().as_bytes()) {
                            let list = [c.as_ptr(), std::ptr::null()];
                            unsafe { gdal_sys::OSRSetPROJSearchPaths(list.as_ptr()) };
                        }
                        break;
                    }
                }
            }
            // The grids of the geoid that come with Ographis: beside the program in a folder
            // made by build.cmd -Package, or in data/proj-grids of the source, up to six folders
            // above, as the tests of Rust 1.100 are built in target/debug/build/og-gdal/…/out.
            let grids = dir.ancestors().take(8).flat_map(|a| [a.join("proj-grids"), a.join("data").join("proj-grids")]).find(|p| p.is_dir());
            if let Some(grids) = grids {
                add_proj_search_path(&grids);
            }
            if packaged || std::env::var_os("GDAL_DATA").is_none() {
                for cand in ["gdal-data", "share/gdal", "gdal"] {
                    let p = dir.join(cand);
                    if p.join("gdalvrt.xsd").exists() || p.join("gcs.csv").exists() || p.join("ogr_fields_override.schema.json").exists() {
                        let _ = gdal::config::set_config_option("GDAL_DATA", &p.to_string_lossy());
                        break;
                    }
                }
            }
            if packaged {
                // Only the plugins that came with the folder, or none: those of another GDAL
                // can stop the program.
                let plugins = dir.join("gdalplugins");
                let path = if plugins.is_dir() { plugins.to_string_lossy().into_owned() } else { "disable".to_string() };
                let _ = gdal::config::set_config_option("GDAL_DRIVER_PATH", &path);
                // The certificates GDAL's curl checks web addresses against.
                let certs = dir.join("curl-ca-bundle.crt");
                if certs.exists() && std::env::var_os("CURL_CA_BUNDLE").is_none() {
                    let _ = gdal::config::set_config_option("CURL_CA_BUNDLE", &certs.to_string_lossy());
                }
            }
        }
    }

    /// Self-test for a new installation: are the formats there, does PROJ find its
    /// database, and does a known point get the right coordinates?
    pub fn doctor(&self) -> Vec<Check> {
        let mut out = Vec::new();
        out.push(Check { what: "GDAL".into(), result: Ok(gdal::version::VersionInfo::release_name()) });
        for (driver, label) in [
            ("GPKG", "GeoPackage"),
            ("ESRI Shapefile", "Shapefile"),
            ("GeoJSON", "GeoJSON"),
            ("GTiff", "GeoTIFF"),
            ("PNG", "PNG"),
            ("JPEG", "JPEG"),
            ("WEBP", "WebP"),
            ("PDF", "PDF"),
            ("XLSX", "Excel (reading)"),
            ("ODS", "LibreOffice Calc (reading)"),
            ("PostgreSQL", "PostGIS (for later)"),
        ] {
            out.push(Check {
                what: format!("Format: {}", label),
                result: DriverManager::get_driver_by_name(driver).map(|_| "available".to_string()).map_err(|_| "missing from this GDAL build".to_string()),
            });
        }
        clear_messages();
        let proj = SpatialRef::from_epsg(3006);
        let hint = "PROJ cannot find proj.db. Put the proj folder next to the program or set the environment variable PROJ_DATA.";
        out.push(Check {
            what: "PROJ database".into(),
            result: match &proj {
                Ok(s) => Ok(s.name().unwrap_or_else(|| "EPSG:3006".into())),
                Err(_) => Err(hint.to_string()),
            },
        });
        if proj.is_ok() {
            // Gothenburg, roughly at Gustaf Adolfs torg.
            let (mut xs, mut ys) = (vec![11.9746], vec![57.7089]);
            out.push(Check {
                what: "Reprojection WGS 84 → SWEREF 99 TM".into(),
                result: match self.transform(4326, 3006, &mut xs, &mut ys) {
                    Ok(()) if (xs[0] - 319_758.3).abs() < 1.0 && (ys[0] - 6_400_326.0).abs() < 1.0 => Ok(format!("{:.1} E, {:.1} N", xs[0], ys[0])),
                    Ok(()) => Err(format!("wrong answer: {:.1} E, {:.1} N (expected about 319758 E, 6400326 N)", xs[0], ys[0])),
                    Err(e) => Err(e.0),
                },
            });
            // The same place 60 m above the ellipsoid, in RH 2000 with the grid that comes along.
            let mut zs = [60.0];
            out.push(Check {
                what: "Heights: the ellipsoid → RH 2000".into(),
                result: match self.transform_heights(3006, "ellipsoid", "5613", &[319_758.3], &[6_400_326.0], &mut zs, false) {
                    Ok(()) if (20.0..28.0).contains(&zs[0]) => Ok(format!("60 m above the ellipsoid is {:.2} m in RH 2000", zs[0])),
                    Ok(()) => Err(format!("wrong answer: {:.2} m (expected about 24 m)", zs[0])),
                    Err(e) => Err(format!("{} The folder proj-grids should be beside the program.", e.0)),
                },
            });
        }
        clear_messages();
        out
    }
}

impl Default for GdalBackend {
    fn default() -> Self {
        GdalBackend::new()
    }
}

pub(crate) fn ext_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn is_spreadsheet(ext: &str) -> bool {
    matches!(ext, "xlsx" | "xlsm" | "ods")
}

/// Tells GDAL whether the first row of a sheet holds the column names, for as long as the
/// value lives. GDAL also has an open option for this, but it only reaches the first sheet
/// of a workbook, so the setting is made for the thread instead.
struct Headers;

const HEADER_OPTIONS: [&str; 2] = ["OGR_XLSX_HEADERS", "OGR_ODS_HEADERS"];

impl Headers {
    fn set(first_row_has_names: bool) -> Headers {
        for key in HEADER_OPTIONS {
            let _ = gdal::config::set_thread_local_config_option(key, if first_row_has_names { "FORCE" } else { "DISABLE" });
        }
        Headers
    }
}

impl Drop for Headers {
    fn drop(&mut self) {
        for key in HEADER_OPTIONS {
            let _ = gdal::config::clear_thread_local_config_option(key);
        }
    }
}

/// A name that Excel accepts for a sheet: at most 31 characters and none of [ ] : * ? / \.
pub fn sheet_name(wanted: &str) -> String {
    let clean: String = wanted.trim().chars().map(|c| if "[]:*?/\\".contains(c) { '_' } else { c }).take(31).collect();
    let clean = clean.trim_matches('\'').trim().to_string();
    if clean.is_empty() {
        "Sheet1".to_string()
    } else {
        clean
    }
}

/// GDAL's name for a character encoding.
fn gdal_encoding(label: &str) -> String {
    match label.trim().to_lowercase().as_str() {
        "utf-8" | "utf8" | "utf-8-bom" => "UTF-8".into(),
        "windows-1252" | "cp1252" | "1252" | "ansi" => "CP1252".into(),
        "iso-8859-1" | "latin1" | "latin-1" => "ISO-8859-1".into(),
        other => match other.strip_prefix("windows-") {
            Some(n) => format!("CP{}", n),
            None => other.to_uppercase(),
        },
    }
}

pub(crate) fn epsg_of(srs: &SpatialRef) -> Option<u32> {
    let code = |s: &SpatialRef| if s.auth_name().as_deref() == Some("EPSG") { s.auth_code().ok().filter(|c| *c > 0).map(|c| c as u32) } else { None };
    if let Some(c) = code(srs) {
        return Some(c);
    }
    // Longitude and latitude on WGS 84, as OGC API Features gives them: EPSG:4326 with the
    // axes east and north, as Ographis has them always.
    if srs.name().is_some_and(|n| n.contains("CRS84")) || srs.to_wkt().is_ok_and(|w| w.contains("\"CRS84\"")) {
        return Some(4326);
    }
    let mut copy = srs.clone();
    if copy.auto_identify_epsg().is_ok() {
        if let Some(c) = code(&copy) {
            return Some(c);
        }
    }
    // Places with heights of their own, as a BAG of depths has them: the system of the places.
    if unsafe { gdal_sys::OSRIsCompound(srs.to_c_hsrs()) } != 0 {
        let horizontal = srs
            .to_projjson()
            .ok()
            .and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok())
            .and_then(|j| j.get("components").and_then(|c| c.get(0)).cloned())
            .and_then(|h| SpatialRef::from_definition(&h.to_string()).ok());
        if let Some(h) = horizontal {
            if let Some(c) = epsg_of(&h) {
                return Some(c);
            }
        }
    }
    // Last resort: let PROJ look for a system that matches, and accept only confident hits.
    unsafe {
        let mut n: std::ffi::c_int = 0;
        let mut conf: *mut std::ffi::c_int = std::ptr::null_mut();
        let matches = gdal_sys::OSRFindMatches(srs.to_c_hsrs(), std::ptr::null_mut(), &mut n, &mut conf);
        let mut found = None;
        if !matches.is_null() && n > 0 && !conf.is_null() && *conf >= 90 {
            let first = *matches;
            let name = gdal_sys::OSRGetAuthorityName(first, std::ptr::null());
            let c = gdal_sys::OSRGetAuthorityCode(first, std::ptr::null());
            if !name.is_null() && !c.is_null() && CStr::from_ptr(name).to_bytes() == b"EPSG" {
                found = CStr::from_ptr(c).to_str().ok().and_then(|s| s.parse::<u32>().ok());
            }
        }
        if !matches.is_null() {
            gdal_sys::OSRFreeSRSArray(matches);
        }
        if !conf.is_null() {
            gdal_sys::VSIFree(conf.cast());
        }
        found
    }
}

pub(crate) fn field_type(ty: OGRFieldType::Type) -> FieldType {
    match ty {
        OGRFieldType::OFTInteger | OGRFieldType::OFTInteger64 => FieldType::Int,
        OGRFieldType::OFTReal => FieldType::Real,
        _ => FieldType::Text,
    }
}

/// A repaired geometry keeps to the kind it was: a repaired area that GDAL returns as a
/// collection with stray lines or points keeps only its areas, and so on.
fn keep_family(fixed: geo::Geometry<f64>, was: &geo::Geometry<f64>) -> geo::Geometry<f64> {
    let family = geom::family(was);
    match fixed {
        geo::Geometry::GeometryCollection(c) => {
            let parts: Vec<geo::Geometry<f64>> = c.0.into_iter().filter(|p| geom::family(p) == family).collect();
            match family {
                Family::Area => {
                    let polys: Vec<geo::Polygon<f64>> = parts
                        .into_iter()
                        .flat_map(|p| match p {
                            geo::Geometry::Polygon(x) => vec![x],
                            geo::Geometry::MultiPolygon(m) => m.0,
                            _ => vec![],
                        })
                        .collect();
                    if polys.len() == 1 {
                        geo::Geometry::Polygon(polys.into_iter().next().unwrap())
                    } else {
                        geo::Geometry::MultiPolygon(geo::MultiPolygon::new(polys))
                    }
                }
                _ if parts.len() == 1 => parts.into_iter().next().unwrap(),
                _ => geo::Geometry::GeometryCollection(geo::GeometryCollection::new_from(parts)),
            }
        }
        other => other,
    }
}

pub(crate) struct GeomStats {
    pub z: usize,
    pub m: usize,
    pub curves: usize,
    pub failed: usize,
}

/// The heights of an OGR geometry with Z, coordinate by coordinate in the order of
/// `og_engine::geom::coords`. None for a flat one, or one with curves, which are made of other
/// points when they are straightened.
pub(crate) fn ogr_heights(g: &OgrGeometry) -> Option<Vec<f64>> {
    if unsafe { g.c_geometry() }.is_null() || g.is_empty() || !geometry_type_has_z(g.geometry_type()) {
        return None;
    }
    if unsafe { gdal_sys::OGR_G_HasCurveGeometry(g.c_geometry(), 0) != 0 } {
        return None;
    }
    fn walk(g: &OgrGeometry, out: &mut Vec<f64>) {
        let parts = g.geometry_count();
        if parts > 0 {
            for i in 0..parts {
                walk(&g.get_geometry(i), out);
            }
        } else {
            for i in 0..g.point_count() {
                out.push(g.get_point(i as i32).2);
            }
        }
    }
    let mut out = Vec::new();
    walk(g, &mut out);
    Some(out)
}

/// Turns an OGR geometry into 2D and straight lines, and then into `geo`.
pub(crate) fn to_geo(g: &OgrGeometry, stats: &mut GeomStats) -> Option<geo::Geometry<f64>> {
    // A feature without geometry can come as a geometry that points at nothing.
    if unsafe { g.c_geometry() }.is_null() || g.is_empty() {
        return None;
    }
    let mut owned = g.clone();
    let ty = owned.geometry_type();
    if geometry_type_has_m(ty) {
        stats.m += 1;
        unsafe { gdal_sys::OGR_G_SetMeasured(owned.c_geometry(), 0) };
    }
    if geometry_type_has_z(ty) {
        stats.z += 1;
        owned.flatten_to_2d();
    }
    let curved = unsafe { gdal_sys::OGR_G_HasCurveGeometry(owned.c_geometry(), 0) != 0 };
    if curved {
        stats.curves += 1;
        let wkb = unsafe {
            let lin = gdal_sys::OGR_G_GetLinearGeometry(owned.c_geometry(), 0.0, std::ptr::null_mut());
            if lin.is_null() {
                stats.failed += 1;
                return None;
            }
            let size = gdal_sys::OGR_G_WkbSize(lin);
            let mut buf = vec![0u8; size.max(0) as usize];
            let rc = gdal_sys::OGR_G_ExportToWkb(lin, gdal_sys::OGRwkbByteOrder::wkbNDR, buf.as_mut_ptr());
            gdal_sys::OGR_G_DestroyGeometry(lin);
            if rc != gdal_sys::OGRErr::OGRERR_NONE {
                stats.failed += 1;
                return None;
            }
            buf
        };
        owned = match OgrGeometry::from_wkb(&wkb) {
            Ok(g) => g,
            Err(_) => {
                stats.failed += 1;
                return None;
            }
        };
    }
    match owned.to_geo() {
        Ok(g) => Some(geom::normalize(g)),
        Err(_) => {
            stats.failed += 1;
            None
        }
    }
}

/// Whether a zip file or a folder is GTFS, the timetables of public transport: stops.txt
/// and trips.txt at its top.
pub fn is_gtfs(path: &Path) -> bool {
    if og_engine::nodes::is_gtfs_folder(path) {
        return true;
    }
    if ext_of(path) != "zip" || !path.is_file() {
        return false;
    }
    let root = format!("/vsizip/{}", path.to_string_lossy().replace('\\', "/"));
    let names: Vec<String> = gdal::vsi::read_dir(&root, false).unwrap_or_default().iter().map(|e| e.to_string_lossy().to_lowercase()).collect();
    names.iter().any(|n| n == "stops.txt") && names.iter().any(|n| n == "trips.txt")
}

/// The name GDAL opens the file by. A zip file is opened without unpacking: the folder in
/// it that holds the Shapefiles, or else the first data file in it. GTFS by its driver.
pub(crate) fn gdal_path(path: &Path) -> PathBuf {
    if is_gtfs(path) {
        return PathBuf::from(format!("GTFS:{}", path.to_string_lossy()));
    }
    if ext_of(path) != "zip" || !path.is_file() {
        return path.to_path_buf();
    }
    let root = format!("/vsizip/{}", path.to_string_lossy().replace('\\', "/"));
    let entries = xyz::zip_entries(path);
    if let Some(shp) = entries.iter().find(|e| e.ext() == "shp") {
        // All the Shapefiles in that folder become layers.
        let dir = shp.gdal.rsplit_once('/').map(|d| d.0).unwrap_or(&root);
        return PathBuf::from(if dir.len() < root.len() { root.as_str() } else { dir });
    }
    const DATA: [&str; 9] = ["gpkg", "geojson", "json", "gml", "kml", "tab", "xlsx", "ods", "csv"];
    match entries.iter().find(|e| DATA.contains(&e.ext().as_str())) {
        Some(file) => PathBuf::from(&file.gdal),
        None => PathBuf::from(root),
    }
}

/// The kinds of data file that a zip file is looked into for.
const ZIP_DATA: [&str; 19] =
    ["shp", "gpkg", "geojson", "json", "gml", "kml", "tab", "xlsx", "ods", "csv", "fgb", "sqlite", "tif", "parquet", "dxf", "dwg", "gpx", "xyz", "asc"];

/// The file in a zip file to read: the one asked for by name, path or pattern. Without one,
/// as gdal_path chooses, with a note when the zip holds more data files to choose from.
pub(crate) fn zip_member(path: &Path, asked: Option<&str>, notes: &mut Notes) -> Result<Option<PathBuf>> {
    if ext_of(path) != "zip" || !path.is_file() || (asked.is_none() && is_gtfs(path)) {
        return Ok(None);
    }
    let root = format!("/vsizip/{}", path.to_string_lossy().replace('\\', "/"));
    let entries = xyz::zip_entries(path);
    let data: Vec<&xyz::Entry> = entries.iter().filter(|e| ZIP_DATA.contains(&e.ext().as_str())).collect();
    let shown = |list: &[&xyz::Entry]| list.iter().map(|d| d.shown.as_str()).collect::<Vec<_>>().join(", ");
    match asked {
        Some(want) => {
            let want = want.replace('\\', "/");
            let found = entries
                .iter()
                .find(|e| e.shown == want)
                .or_else(|| entries.iter().find(|e| og_engine::nodes::wildcard_match(&want, &e.shown) || og_engine::nodes::wildcard_match(&want, e.name())));
            match found {
                Some(e) if e.ext() == "shp" && want.contains('*') => {
                    // All the Shapefiles of that folder, as layers.
                    let dir = e.gdal.rsplit_once('/').map(|d| d.0).unwrap_or(&root);
                    Ok(Some(PathBuf::from(if dir.len() < root.len() { root.as_str() } else { dir })))
                }
                Some(e) => Ok(Some(PathBuf::from(&e.gdal))),
                None => Err(GbError(format!(
                    "{} holds no file {}. It holds: {}.",
                    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    want,
                    if data.is_empty() { shown(&entries.iter().collect::<Vec<_>>()) } else { shown(&data) }
                ))),
            }
        }
        None => {
            let shps = data.iter().filter(|d| d.ext() == "shp").count();
            if data.len() > shps.max(1) {
                let read = gdal_path(path).to_string_lossy().into_owned();
                let read = match data.iter().find(|d| d.gdal == read) {
                    Some(d) => d.shown.clone(),
                    None => "the Shapefiles".to_string(),
                };
                notes.info(format!(
                    "{} holds {} data files: {}. Read {}; choose another with File in the zip",
                    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    data.len(),
                    shown(&data),
                    read
                ));
            }
            Ok(None)
        }
    }
}

pub(crate) fn open(path: &Path, update: bool, open_options: &[String]) -> Result<Dataset> {
    let shown = path;
    let path = &gdal_path(path);
    og_engine::web::check_offline(&path.to_string_lossy())?;
    let refs: Vec<&str> = open_options.iter().map(|s| s.as_str()).collect();
    let flags = GdalOpenFlags::GDAL_OF_VECTOR | if update { GdalOpenFlags::GDAL_OF_UPDATE } else { GdalOpenFlags::GDAL_OF_READONLY };
    Dataset::open_ex(path, DatasetOptions { open_flags: flags, open_options: if refs.is_empty() { None } else { Some(&refs) }, ..Default::default() })
        .map_err(|e| GbError(format!("Cannot open {} as vector data: {}", shown.display(), e)))
}

/// Reads the features of a layer, or of the result of a query, into a table.
pub(crate) fn read_layer<L: LayerAccess>(layer: &mut L, opts: &ReadOpts, notes: &mut Notes, progress: &dyn Fn(u64, Option<u64>) -> bool) -> Result<Table> {
    let mut whole = None;
    read_layer_parts(layer, opts, notes, progress, usize::MAX, &mut |t| {
        whole = Some(t);
        Ok(true)
    })?;
    Ok(whole.expect("the last part is always handed on"))
}

/// Reads the features of a layer in parts of at most `size`, each handed to `each` as it
/// is read; the last part, which may be empty, always is. `each` answers whether to go on.
pub(crate) fn read_layer_parts<L: LayerAccess>(
    layer: &mut L,
    opts: &ReadOpts,
    notes: &mut Notes,
    progress: &dyn Fn(u64, Option<u64>) -> bool,
    size: usize,
    each: &mut dyn FnMut(Table) -> Result<bool>,
) -> Result<()> {
    let has_geom_column = layer.defn().geom_fields().count() > 0;
    let mut crs = None;
    if has_geom_column {
        // GeoPackage marks layers without a coordinate system as "Undefined …". That counts as not stated.
        let declared =
            layer.spatial_ref().filter(|s| !s.is_local() && !s.name().is_some_and(|n| n.starts_with("Undefined") || n.eq_ignore_ascii_case("unknown")));
        crs = match declared {
            Some(srs) => match epsg_of(&srs) {
                Some(c) => Some(c),
                None => match opts.crs {
                    Some(c) => {
                        notes.warn(format!(
                            "The coordinate system of the file ({}) could not be recognised as an EPSG code. The input's setting EPSG:{} is used.",
                            srs.name().unwrap_or_else(|| "unnamed".into()),
                            c
                        ));
                        Some(c)
                    }
                    None => {
                        return Err(GbError(format!(
                            "The coordinate system of the file ({}) could not be recognised as an EPSG code. Set crs in the input.",
                            srs.name().unwrap_or_else(|| "unnamed".into())
                        )))
                    }
                },
            },
            None => match opts.crs {
                Some(c) => Some(c),
                None if opts.allow_no_crs => None,
                None => return Err(GbError("The file states no coordinate system. Set crs in the input, for example EPSG:3006.".into())),
            },
        };
    }
    // Only what reaches into a rectangle: GDAL leaves the rest unread, through the spatial
    // index where the file has one.
    if let (Some((rect, rect_crs)), true) = (opts.within, has_geom_column) {
        let r = match (rect_crs, crs) {
            (Some(from), Some(to)) if from != to => {
                // The corners and the middles of the sides, so that a turned rectangle is covered.
                let (x0, y0, x1, y1) = (rect[0], rect[1], rect[2], rect[3]);
                let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                let mut xs = vec![x0, x1, x1, x0, mx, mx, x0, x1];
                let mut ys = vec![y0, y0, y1, y1, y0, y1, my, my];
                let (s, t) = (srs_from_epsg(from)?, srs_from_epsg(to)?);
                let ct = CoordTransform::new(&s, &t).map_err(|e| gerr(format!("Cannot reproject from EPSG:{} to EPSG:{}", from, to), e))?;
                ct.transform_coords(&mut xs, &mut ys, &mut [])
                    .map_err(|_| GbError("The rectangle cannot be reprojected to the coordinate system of the data.".into()))?;
                let fold = |v: &[f64], f: fn(f64, f64) -> f64, s: f64| v.iter().copied().fold(s, f);
                [
                    fold(&xs, f64::min, f64::INFINITY),
                    fold(&ys, f64::min, f64::INFINITY),
                    fold(&xs, f64::max, f64::NEG_INFINITY),
                    fold(&ys, f64::max, f64::NEG_INFINITY),
                ]
            }
            _ => rect,
        };
        layer.set_spatial_filter_rect(r[0], r[1], r[2], r[3]);
    }
    if let Some(w) = opts.filter.as_deref().filter(|w| !w.trim().is_empty()) {
        layer.set_attribute_filter(w).map_err(|e| gerr(format!("The condition {} could not be used", w), e))?;
    }
    let all: Vec<(String, OGRFieldType::Type)> = layer.defn().fields().map(|f| (f.name(), f.field_type())).collect();
    // Only the columns asked for: GDAL is told to leave the others, and a database then
    // does not send them.
    let wanted: Vec<usize> = match &opts.columns {
        Some(cols) => {
            let missing: Vec<&String> = cols.iter().filter(|c| !all.iter().any(|(n, _)| n.eq_ignore_ascii_case(c))).collect();
            if !missing.is_empty() {
                return Err(GbError(format!(
                    "There is no column {} here. There are: {}.",
                    missing.iter().map(|m| m.as_str()).collect::<Vec<_>>().join(", "),
                    all.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")
                )));
            }
            let ignored: Vec<CString> =
                all.iter().filter(|(n, _)| !cols.iter().any(|c| c.eq_ignore_ascii_case(n))).filter_map(|(n, _)| CString::new(n.as_str()).ok()).collect();
            let mut ptrs: Vec<*const std::ffi::c_char> = ignored.iter().map(|c| c.as_ptr()).collect();
            ptrs.push(std::ptr::null());
            // SAFETY: the layer is valid, and the names live until the call returns.
            unsafe {
                gdal_sys::OGR_L_SetIgnoredFields(layer.c_layer(), ptrs.as_mut_ptr());
            }
            (0..all.len()).filter(|i| cols.iter().any(|c| c.eq_ignore_ascii_case(&all[*i].0))).collect()
        }
        None => (0..all.len()).collect(),
    };
    let defs: Vec<(usize, String, OGRFieldType::Type)> = wanted.iter().map(|i| (*i, all[*i].0.clone(), all[*i].1)).collect();
    let mut fields: Vec<Field> = defs.iter().map(|(_, n, t)| Field::new(n.clone(), field_type(*t))).collect();
    // A key column of its own name, as when an attribute was made the primary key, is read
    // as the first attribute. The usual fid and ogc_fid are only the numbers of the rows.
    // SAFETY: the layer is valid, and GDAL owns the name it hands back.
    let key_column = unsafe {
        let p = gdal_sys::OGR_L_GetFIDColumn(layer.c_layer());
        if p.is_null() {
            String::new()
        } else {
            std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    };
    let own_key = !key_column.is_empty()
        && !["fid", "ogc_fid", "objectid", "rowid"].iter().any(|k| key_column.eq_ignore_ascii_case(k))
        && !all.iter().any(|(n, _)| n.eq_ignore_ascii_case(&key_column));
    if own_key {
        fields.insert(0, Field::new(key_column.clone(), FieldType::Int));
    }
    let mut stats = GeomStats { z: 0, m: 0, curves: 0, failed: 0 };
    // The number of features, when the format knows it without reading them all.
    let total = layer.try_feature_count().map(|t| opts.limit.map_or(t, |l| t.min(l as u64)));
    let mut features = Vec::with_capacity(total.unwrap_or(0).min(50_000_000).min(size as u64) as usize);
    // The features read so far, in all parts.
    let mut count = 0usize;
    let part = |features: Vec<Feature>, fields: &[Field]| Table {
        mesh: None,
        points: None,
        series: None,
        fields: fields.to_vec(),
        crs,
        features,
        raster: false,
        image: None,
        grid: None,
    };
    for f in layer.features() {
        if opts.limit.is_some_and(|l| count >= l) {
            break;
        }
        if features.len() >= size {
            let full = std::mem::replace(&mut features, Vec::with_capacity(size.min(1 << 20)));
            drain_messages(notes);
            if !each(part(full, &fields))? {
                return Ok(());
            }
        }
        if count.is_multiple_of(1_000) && !progress(count as u64, total) {
            drain_messages(notes);
            return Err(GbError(og_engine::model::STOPPED.into()));
        }
        let mut attrs = Vec::with_capacity(defs.len() + 1);
        if own_key {
            attrs.push(f.fid().map_or(Value::Null, |v| Value::Int(v as i64)));
        }
        let shift = own_key as usize;
        for (k, (i, _, kind)) in defs.iter().enumerate() {
            let i = *i;
            // Some formats, Excel among them, leave an empty value unset instead of null.
            // The binding only looks for null, and would hand back 0 or an empty text.
            let set = unsafe { gdal_sys::OGR_F_IsFieldSetAndNotNull(f.c_feature(), i as std::ffi::c_int) } != 0;
            // A time of day, as in GTFS, and the lists the binding has no value for are read
            // as the text GDAL gives them.
            let as_text = matches!(
                *kind,
                OGRFieldType::OFTTime | OGRFieldType::OFTIntegerList | OGRFieldType::OFTInteger64List | OGRFieldType::OFTRealList | OGRFieldType::OFTStringList
            );
            let read = if !set {
                None
            } else if as_text {
                f.field_as_string(i).ok().flatten().map(FieldValue::StringValue)
            } else {
                f.field(i).map_err(|e| gerr("Cannot read an attribute value", e))?
            };
            let v = match read {
                None => Value::Null,
                Some(FieldValue::IntegerValue(v)) => Value::Int(v as i64),
                Some(FieldValue::Integer64Value(v)) => Value::Int(v),
                Some(FieldValue::RealValue(v)) => {
                    if v.is_finite() {
                        Value::Real(v)
                    } else {
                        Value::Null
                    }
                }
                Some(FieldValue::StringValue(s)) => Value::Text(s),
                Some(FieldValue::DateValue(d)) => Value::Text(d.to_string()),
                Some(FieldValue::DateTimeValue(d)) => Value::Text(d.format("%Y-%m-%d %H:%M:%S").to_string()),
                Some(_) => f.field_as_string(i).ok().flatten().map(Value::Text).unwrap_or(Value::Null),
            };
            attrs.push(coerce(v, fields[k + shift].ty));
        }
        let (geom, z) = match f.geometry().filter(|_| has_geom_column) {
            Some(g) => {
                let geom = to_geo(g, &mut stats);
                // The heights are kept when there is one for every coordinate.
                let z = ogr_heights(g).filter(|z| geom.as_ref().is_some_and(|x| og_engine::geom::coord_count(x) == z.len()));
                (geom, z.map(std::sync::Arc::from))
            }
            None => (None, None),
        };
        features.push(Feature { z, attrs, geom });
        count += 1;
    }
    if stats.z > 0 {
        notes.info(format!("{} features with heights (Z)", og_engine::model::fmt_count(stats.z as u64)));
    }
    if stats.m > 0 {
        notes.warn(format!("{} features have measures (M). They are dropped.", stats.m));
    }
    if stats.curves > 0 {
        notes.info(format!("{} curved features were turned into straight segments", stats.curves));
    }
    if stats.failed > 0 {
        notes.warn(format!("{} features have a geometry type that is not supported and were read without geometry.", stats.failed));
    }
    progress(count as u64, total);
    drain_messages(notes);
    each(part(features, &fields))?;
    Ok(())
}

/// Adds a folder to where PROJ looks for its grids, after those it has.
fn add_proj_search_path(dir: &Path) {
    let mut paths: Vec<CString> = Vec::new();
    unsafe {
        let list = gdal_sys::OSRGetPROJSearchPaths();
        if !list.is_null() {
            let mut k = 0;
            while !(*list.add(k)).is_null() {
                paths.push(std::ffi::CStr::from_ptr(*list.add(k)).to_owned());
                k += 1;
            }
            gdal_sys::CSLDestroy(list);
        }
    }
    let Ok(own) = CString::new(dir.to_string_lossy().as_bytes()) else { return };
    if paths.contains(&own) {
        return;
    }
    paths.push(own);
    let mut ptrs: Vec<*const std::ffi::c_char> = paths.iter().map(|p| p.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    unsafe { gdal_sys::OSRSetPROJSearchPaths(ptrs.as_ptr()) };
}

fn srs_from_epsg(code: u32) -> Result<SpatialRef> {
    let mut s = SpatialRef::from_epsg(code).map_err(|e| GbError(format!("Unknown coordinate system EPSG:{} ({})", code, e)))?;
    s.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    Ok(s)
}

impl Backend for GdalBackend {
    fn describe(&self) -> String {
        format!("GDAL {}", gdal::version::VersionInfo::release_name())
    }

    fn read(&self, path: &Path, opts: &ReadOpts, notes: &mut Notes) -> Result<Table> {
        self.read_with(path, opts, notes, &|_, _| true)
    }

    fn read_with(&self, path: &Path, opts: &ReadOpts, notes: &mut Notes, progress: &dyn Fn(u64, Option<u64>) -> bool) -> Result<Table> {
        if services::service(path).is_some() {
            return services::read(path, opts, notes, progress);
        }
        if wcs::is_wcs(path) {
            let _h = services::HeadersFor::set(&opts.headers);
            clear_messages();
            let t = raster::read(path, opts, notes);
            drain_messages(notes);
            return t;
        }
        clear_messages();
        // Rasters in a zip file, or in the zip files in it, read side by side.
        let rasters = xyz::zip_rasters(path, opts.zip_member.as_deref(), &ZIP_DATA);
        if !rasters.is_empty() {
            let t = xyz::read_rasters(&rasters, opts, notes);
            drain_messages(notes);
            return t;
        }
        let member = zip_member(path, opts.zip_member.as_deref(), notes)?;
        let path = member.as_deref().unwrap_or(path);
        let ext = ext_of(path);
        if ext == "xyz" {
            let name = path.to_string_lossy().rsplit(['/', '\\']).next().unwrap_or("").to_string();
            let t = xyz::read_rasters(&[xyz::Entry { shown: name, gdal: path.to_string_lossy().into_owned() }], opts, notes);
            drain_messages(notes);
            return t;
        }
        if is_raster(&ext) {
            let t = raster::read(path, opts, notes);
            drain_messages(notes);
            return t;
        }
        if ext == "dxf" {
            // The encoding, when one is chosen: older DXF are in the code page of the
            // computer that wrote them, which the header may not say, or say wrongly.
            let chosen = opts.encoding.as_deref().filter(|e| !e.trim().is_empty()).map(gdal_encoding);
            if let Some(e) = &chosen {
                let _ = gdal::config::set_thread_local_config_option("DXF_ENCODING", e);
            }
            let t = dxf::read(path, opts, notes, progress);
            if chosen.is_some() {
                let _ = gdal::config::clear_thread_local_config_option("DXF_ENCODING");
            }
            drain_messages(notes);
            // 3D faces, meshes and solids as a 3D model, as acadrust reads them.
            if opts.layer.is_none() && og_engine::dwg::may_have_bodies(path) {
                if let (Ok(t), Ok((bodies, report))) = (&t, og_engine::dwg::bodies(path)) {
                    return Ok(with_bodies(t.clone(), bodies, report, notes));
                }
            }
            return t;
        }
        // GTFS without a layer chosen: its stops, and a note of the others.
        if opts.layer.is_none() && is_gtfs(path) {
            notes.info(
                "GTFS: the stops; choose another layer in the input: routes, trips (each trip as a line), shapes_geom (the lines the vehicles follow), stop_times, calendar, calendar_dates or agency",
            );
            return self.read_with(path, &ReadOpts { layer: Some("stops".into()), ..opts.clone() }, notes, progress);
        }
        // GTFS is always in WGS 84, but GDAL does not say so.
        if opts.crs.is_none() && is_gtfs(path) {
            return self.read_with(path, &ReadOpts { crs: Some(4326), ..opts.clone() }, notes, progress);
        }
        // A GPX file without a layer chosen: its tracks, or else its routes or waypoints,
        // without the many columns of GPX that nothing is written in.
        if ext == "gpx" && opts.layer.is_none() {
            use gdal::vector::LayerAccess;
            let ds = open(path, false, &[])?;
            let mut chosen = None;
            for name in ["tracks", "routes", "waypoints"] {
                if let Ok(mut l) = ds.layer_by_name(name) {
                    if l.features().next().is_some() {
                        chosen = Some(name.to_string());
                        break;
                    }
                }
            }
            drop(ds);
            let Some(name) = chosen else {
                return Err(GbError(format!("{} has no tracks, routes or waypoints.", path.display())));
            };
            notes.info(format!("the {} of the GPX file; choose another layer, such as track_points, in the input", name));
            let mut t = self.read_with(path, &ReadOpts { layer: Some(name), ..opts.clone() }, notes, progress)?;
            let empty: Vec<usize> = (0..t.fields.len()).filter(|k| t.features.iter().all(|f| f.attrs[*k].is_null())).collect();
            for k in empty.into_iter().rev() {
                t.fields.remove(k);
                for f in t.features.iter_mut() {
                    f.attrs.remove(k);
                }
            }
            return Ok(t);
        }
        // An electronic nautical chart, S-57.
        if s57::as_chart(path) {
            let t = s57::read(self, path, opts, notes, progress);
            drain_messages(notes);
            return t;
        }
        // A DWG is made a DXF by acadrust, and read as one.
        if ext == "dwg" {
            let (dxf_path, _, bodies, report) = og_engine::dwg::to_dxf(path)?;
            notes.info("A DWG drawing, made DXF by acadrust and read as one");
            // acadrust writes the text in UTF-8, as DXF of AutoCAD 2007 and later is, but
            // keeps the code page of the drawing in the header, such as ANSI_1251, which
            // GDAL would read the names of layers and the texts by.
            let _ = gdal::config::set_thread_local_config_option("DXF_ENCODING", "UTF-8");
            let t = dxf::read(&dxf_path, opts, notes, progress);
            let _ = gdal::config::clear_thread_local_config_option("DXF_ENCODING");
            drain_messages(notes);
            let _ = std::fs::remove_file(&dxf_path);
            return t.map(|t| if opts.layer.is_none() { with_bodies(t, bodies, report, notes) } else { t });
        }
        let mut open_opts = opts.open_options.clone();
        // A folder of vector tiles is opened by the driver of the tiles.
        let tile_folder;
        let path = if path.is_dir() && path.join("metadata.json").is_file() {
            // GDAL opens one zoom level of a folder of tiles: the one asked for, or the
            // most detailed there is.
            let asked = open_opts.iter().find_map(|o| o.strip_prefix("ZOOM_LEVEL=").map(|z| z.to_string()));
            open_opts.retain(|o| !o.starts_with("ZOOM_LEVEL="));
            let levels: Vec<u32> =
                std::fs::read_dir(path).map(|d| d.flatten().filter_map(|e| e.file_name().to_string_lossy().parse().ok()).collect()).unwrap_or_default();
            let level = match asked {
                Some(z) => {
                    let z: u32 = z.parse().unwrap_or(0);
                    if !levels.contains(&z) {
                        let mut have = levels.clone();
                        have.sort();
                        return Err(GbError(format!(
                            "The folder of tiles has no zoom level {}. It has {}.",
                            z,
                            have.iter().map(|z| z.to_string()).collect::<Vec<_>>().join(", ")
                        )));
                    }
                    z
                }
                None => levels.iter().copied().max().unwrap_or(0),
            };
            tile_folder = path.join(level.to_string());
            tile_folder.as_path()
        } else {
            path
        };
        if let Some(enc) = opts.encoding.as_deref().filter(|e| !e.trim().is_empty()) {
            if ext == "shp" || ext == "dbf" {
                open_opts.push(format!("ENCODING={}", gdal_encoding(enc)));
            }
        }
        // Without this GDAL guesses, and guesses wrong for a sheet where every column is text.
        let _headers = if is_spreadsheet(&ext) { opts.header.map(Headers::set) } else { None };
        let ds = open(path, false, &open_opts)?;
        let count = ds.layer_count();
        if count == 0 {
            return Err(GbError(format!("{} contains no vector layers.", path.display())));
        }
        // A query instead of a layer, such as SQL against a database.
        if let Some(sql) = opts.sql.as_deref().filter(|q| !q.trim().is_empty()) {
            let mut rs = ds
                .execute_sql(sql, None, gdal::vector::sql::Dialect::DEFAULT)
                .map_err(|e| gerr("The query failed", e))?
                .ok_or_else(|| GbError("The query gave no rows to read.".into()))?;
            let t = read_layer(&mut *rs, opts, notes, progress);
            drain_messages(notes);
            return t;
        }
        // OpenStreetMap is read from start to end, and the features of every layer come in on
        // the way. Unless GDAL is told which layer is wanted, it keeps those of the others
        // until they are asked for, which fills the memory and then stops with "Too many
        // features have accumulated". Only the one layer is read, and the rest let go.
        if ds.driver().short_name() == "OSM" {
            let wanted = match opts.layer.as_deref().filter(|l| !l.trim().is_empty()) {
                Some(name) => name.to_string(),
                None => ds.layer(0).map(|l| l.name()).unwrap_or_default(),
            };
            if ds.layers().any(|l| l.name() == wanted) {
                let _ = ds.execute_sql(format!("SET interest_layers = {}", wanted), None, gdal::vector::sql::Dialect::DEFAULT);
                clear_messages();
            }
        }
        let mut layer = match opts.layer.as_deref().filter(|l| !l.trim().is_empty()) {
            Some(name) => ds.layer_by_name(name).map_err(|_| {
                let names: Vec<String> = ds.layers().map(|l| l.name()).collect();
                GbError(format!("There is no layer \"{}\" in the file. Available: {}.", name, names.join(", ")))
            })?,
            None => {
                let l = ds.layer(0).map_err(|e| gerr("Cannot read the first layer", e))?;
                if count > 1 {
                    notes.info(format!("layer {}, one of {} in the file", l.name(), count));
                }
                l
            }
        };
        read_layer(&mut layer, opts, notes, progress)
    }

    fn read_parts(
        &self,
        path: &Path,
        opts: &ReadOpts,
        size: usize,
        notes: &mut Notes,
        progress: &dyn Fn(u64, Option<u64>) -> bool,
        each: &mut dyn FnMut(Table) -> Result<bool>,
    ) -> Result<bool> {
        // Only a layer of a file on this computer, read as it is: what is put together or
        // looked through before it is read, such as a drawing, a chart, OpenStreetMap or a
        // service, is read whole.
        let ext = ext_of(path);
        let simple = matches!(ext.as_str(), "gpkg" | "shp" | "fgb" | "sqlite" | "geojson" | "geojsonl" | "geojsons" | "json" | "gml" | "tab" | "mif" | "gdb")
            && path.exists()
            && opts.sql.as_deref().is_none_or(|q| q.trim().is_empty())
            && opts.zip_member.is_none()
            && services::service(path).is_none();
        if !simple {
            return Ok(false);
        }
        clear_messages();
        let mut open_opts = opts.open_options.clone();
        if let Some(enc) = opts.encoding.as_deref().filter(|e| !e.trim().is_empty()) {
            if ext == "shp" {
                open_opts.push(format!("ENCODING={}", gdal_encoding(enc)));
            }
        }
        let ds = open(path, false, &open_opts)?;
        let count = ds.layer_count();
        if count == 0 {
            return Err(GbError(format!("{} contains no vector layers.", path.display())));
        }
        let mut layer = match opts.layer.as_deref().filter(|l| !l.trim().is_empty()) {
            Some(name) => ds.layer_by_name(name).map_err(|_| {
                let names: Vec<String> = ds.layers().map(|l| l.name()).collect();
                GbError(format!("There is no layer \"{}\" in the file. Available: {}.", name, names.join(", ")))
            })?,
            None => {
                let l = ds.layer(0).map_err(|e| gerr("Cannot read the first layer", e))?;
                if count > 1 {
                    notes.info(format!("layer {}, one of {} in the file", l.name(), count));
                }
                l
            }
        };
        read_layer_parts(&mut layer, opts, notes, progress, size.max(1), each)?;
        Ok(true)
    }

    fn run_sql(
        &self,
        path: &Path,
        statements: &[String],
        opts: &ReadOpts,
        notes: &mut Notes,
        going: &dyn Fn(u64, Option<u64>) -> bool,
    ) -> Result<Vec<std::result::Result<Option<Table>, String>>> {
        clear_messages();
        // One connection for all, opened for writing, since a statement can change things.
        let ds = open(path, true, &[])?;
        let mut out = Vec::with_capacity(statements.len());
        let total = statements.len() as u64;
        for (i, sql) in statements.iter().enumerate() {
            if !going(i as u64, Some(total)) {
                return Err(GbError(og_engine::model::STOPPED.into()));
            }
            clear_messages();
            let answer = match ds.execute_sql(sql, None, gdal::vector::sql::Dialect::DEFAULT) {
                Ok(Some(mut rs)) => {
                    let mut quiet = Notes::default();
                    read_layer(&mut *rs, opts, &mut quiet, &|_, _| true).map(Some).map_err(|e| e.0)
                }
                Ok(None) => {
                    // GDAL tells of a failed statement that returns no rows only in its messages.
                    match last_gdal_error() {
                        Some(e) => Err(e),
                        None => Ok(None),
                    }
                }
                Err(e) => Err(gerr("The database answered", e).0),
            };
            out.push(answer);
        }
        let _ = notes;
        clear_messages();
        Ok(out)
    }

    fn write(&self, table: &Table, path: &Path, opts: &WriteOpts, notes: &mut Notes) -> Result<Vec<PathBuf>> {
        clear_messages();
        let ext = ext_of(path);
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "layer".into());
        let files = match ext.as_str() {
            // Values on a grid with no picture, such as from Raster calculator: a GeoTIFF of
            // decimal numbers.
            "tif" | "tiff" if table.image.is_none() && table.grid.is_some() => write_grid(table.grid.as_deref().expect("checked"), path, opts.cog, notes)?,
            "png" | "jpg" | "jpeg" | "webp" | "tif" | "tiff" | "pdf" => {
                let Some(image) = table.image.as_ref() else {
                    return Err(GbError(format!("There is no image in the stream to write as .{}.", ext)));
                };
                write_image(image, table.crs, path, &ext, &opts.pdf, opts.cog, &opts.image, notes)?
            }
            "gpkg" => {
                let layer = opts.layer.clone().filter(|l| !l.trim().is_empty()).unwrap_or(stem);
                write_gpkg(table, path, &layer, &opts.sizes, opts.append, opts.key.as_ref(), opts.gpkg_version.as_deref(), notes)?;
                vec![path.to_path_buf()]
            }
            "shp" => write_shp(table, path, &stem, opts.encoding.as_deref().unwrap_or("utf-8"), &opts.sizes, opts.append, notes)?,
            "fgb" => {
                write_fgb(table, path, &opts.layer.clone().filter(|l| !l.trim().is_empty()).unwrap_or(stem), &opts.sizes, opts.append, notes)?;
                vec![path.to_path_buf()]
            }
            "geojson" | "json" => {
                write_geojson(table, path, &opts.layer.clone().filter(|l| !l.trim().is_empty()).unwrap_or(stem), &opts.sizes, opts.append, notes)?;
                vec![path.to_path_buf()]
            }
            "xlsx" | "ods" => {
                let wanted = opts.layer.clone().filter(|l| !l.trim().is_empty()).unwrap_or(stem);
                let sheet = sheet_name(&wanted);
                if sheet != wanted.trim() {
                    notes.warn(format!("A sheet cannot be called \"{}\". It was named \"{}\".", wanted.trim(), sheet));
                }
                if table.has_geometry() {
                    return Err(GbError("A spreadsheet cannot hold geometry.".into()));
                }
                if ext == "ods" {
                    sheets::write_ods(table, path, &sheet, &opts.sizes, &opts.sheet, opts.append, notes)?;
                } else {
                    sheets::write_xlsx(table, path, &sheet, &opts.sizes, &opts.sheet, opts.append, notes)?;
                }
                vec![path.to_path_buf()]
            }
            "kml" | "kmz" => {
                xml_formats::write_kml(table, path, &opts.layer.clone().filter(|l| !l.trim().is_empty()).unwrap_or(stem), &opts.sizes, ext == "kmz", notes)?
            }
            "gml" => xml_formats::write_gml(table, path, &opts.layer.clone().filter(|l| !l.trim().is_empty()).unwrap_or(stem), &opts.sizes, notes)?,
            "gpx" => xml_formats::write_gpx(table, path, notes)?,
            other => {
                return Err(GbError(format!(
                    "The output cannot write .{}. Use .gpkg, .shp, .fgb, .geojson, .kml, .kmz, .gml, .gpx, .xlsx, .ods, .csv or .txt.",
                    other
                )))
            }
        };
        drain_messages(notes);
        Ok(files)
    }

    fn http_get(&self, url: &str, headers: &[(String, String)], timeout_s: u64) -> Result<HttpAnswer> {
        http_get(url, headers, timeout_s)
    }

    fn open_stream(&self, url: &str, headers: &[(String, String)]) -> Result<Box<dyn og_engine::io::MessageStream>> {
        stream::open(url, headers)
    }

    fn fetch_bytes(&self, url: &str, headers: &[(String, String)]) -> Result<Vec<u8>> {
        let (status, bytes, _) = http_bytes("GET", url, headers, None, 120)?;
        if status >= 400 {
            return Err(GbError(format!("The server answered {} for {}.", status, url)));
        }
        Ok(bytes)
    }

    fn fetch_range(&self, url: &str, headers: &[(String, String)], start: u64, len: u64) -> Result<(Vec<u8>, Option<u64>)> {
        let mut h = headers.to_vec();
        h.push(("Range".into(), format!("bytes={}-{}", start, start + len.max(1) - 1)));
        let (status, bytes, answer) = http_bytes("GET", url, &h, None, 120)?;
        match status {
            // bytes 0-524287/12345678
            206 => {
                let total = answer
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-range"))
                    .and_then(|(_, v)| v.rsplit('/').next())
                    .and_then(|t| t.trim().parse::<u64>().ok());
                Ok((bytes, total))
            }
            // A server that does not give parts sends the whole.
            200 => {
                let total = bytes.len() as u64;
                let from = (start as usize).min(bytes.len());
                let to = ((start + len) as usize).min(bytes.len());
                Ok((bytes[from..to].to_vec(), Some(total)))
            }
            416 => Ok((Vec::new(), None)),
            _ => Err(GbError(format!("The server answered {} for {}.", status, url))),
        }
    }

    fn http_send_with_certificate(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<&str>,
        timeout_s: u64,
        certificate: (&str, &str),
    ) -> Result<HttpAnswer> {
        let (status, bytes, headers) = http_bytes_as(method, url, headers, body, timeout_s, Some(certificate))?;
        Ok(HttpAnswer { status, body: String::from_utf8_lossy(&bytes).into_owned(), headers })
    }

    fn http_send(&self, method: &str, url: &str, headers: &[(String, String)], body: Option<&str>, timeout_s: u64) -> Result<HttpAnswer> {
        http_send(method, url, headers, body, timeout_s)
    }

    fn write_layered_pdf(
        &self,
        layers: &[og_engine::io::PdfLayer],
        crs: u32,
        page: &og_engine::io::PdfPage,
        margin: f64,
        path: &Path,
        notes: &mut Notes,
    ) -> Result<Vec<PathBuf>> {
        clear_messages();
        let r = pdf::write_layered(layers, crs, page, margin, path, notes);
        drain_messages(notes);
        r
    }

    fn validate_xml(&self, xml: &Path, xsd: &Path) -> Result<Vec<(u64, u64, String)>> {
        xsd_check::validate(xml, xsd)
    }

    fn make_valid(&self, geoms: &[geo::Geometry<f64>]) -> Result<Vec<Option<geo::Geometry<f64>>>> {
        use gdal::vector::ToGdal;
        use rayon::prelude::*;
        // In runs on every core, each with geometries of its own for GEOS to mend.
        let out = geoms
            .par_chunks(256)
            .flat_map_iter(|part| {
                clear_messages();
                let mut stats = GeomStats { z: 0, m: 0, curves: 0, failed: 0 };
                let opts = gdal::cpl::CslStringList::new();
                let fixed: Vec<Option<geo::Geometry<f64>>> = part
                    .iter()
                    .map(|g| {
                        let og = g.to_gdal().ok()?;
                        let fixed = og.make_valid(&opts).ok()?;
                        to_geo(&fixed, &mut stats).map(|x| keep_family(x, g))
                    })
                    .collect();
                clear_messages();
                fixed
            })
            .collect();
        Ok(out)
    }

    fn contours(&self, grid: &og_engine::model::Grid, interval: f64, base: f64, areas: bool, name: &str) -> Result<Table> {
        clear_messages();
        let t = raster::contours(grid, interval, base, areas, name);
        clear_messages();
        let mut t = t?;
        let mut stats = GeomStats { z: 0, m: 0, curves: 0, failed: 0 };
        let _ = &mut stats;
        t.crs = grid.crs;
        Ok(t)
    }

    fn polygonize(&self, grid: &og_engine::model::Grid, name: &str, eight: bool) -> Result<Table> {
        clear_messages();
        let t = raster::polygonize(grid, name, eight);
        clear_messages();
        t
    }

    fn crs_projjson(&self, epsg: u32) -> Option<String> {
        let s = SpatialRef::from_epsg(epsg).ok()?;
        let mut out: *mut std::ffi::c_char = std::ptr::null_mut();
        // SAFETY: the spatial reference is live, and the text GDAL gives is copied and freed.
        unsafe {
            if gdal_sys::OSRExportToPROJJSON(s.to_c_hsrs(), &mut out, std::ptr::null()) != gdal_sys::OGRErr::OGRERR_NONE || out.is_null() {
                return None;
            }
            let text = std::ffi::CStr::from_ptr(out).to_string_lossy().into_owned();
            gdal_sys::VSIFree(out as *mut std::ffi::c_void);
            Some(text)
        }
    }

    fn crs_wkt(&self, epsg: u32) -> Option<String> {
        SpatialRef::from_epsg(epsg).ok()?.to_wkt().ok()
    }

    fn warp_grid(&self, grid: &og_engine::model::Grid, to: u32) -> Result<og_engine::model::Grid> {
        raster::warp_grid(grid, to)
    }

    fn read_onto(&self, source: &str, geotransform: [f64; 6], width: usize, height: usize, crs: u32, nearest: bool) -> Result<Vec<f32>> {
        clear_messages();
        let r = raster::read_onto(source, geotransform, width, height, crs, nearest);
        clear_messages();
        r
    }

    fn read_bands_onto(
        &self,
        source: &str,
        headers: &[(String, String)],
        geotransform: [f64; 6],
        width: usize,
        height: usize,
        crs: u32,
        nearest: bool,
    ) -> Result<Vec<Vec<f32>>> {
        let _h = services::HeadersFor::set(headers);
        clear_messages();
        let r = raster::read_bands_onto(source, geotransform, width, height, crs, nearest);
        clear_messages();
        r
    }

    fn warp_image(&self, image: &og_engine::model::RasterImage, from: u32, to: u32) -> Result<og_engine::model::RasterImage> {
        raster::warp_image(image, from, to)
    }

    fn transform(&self, from: u32, to: u32, xs: &mut [f64], ys: &mut [f64]) -> Result<()> {
        use rayon::prelude::*;
        if from == to || xs.is_empty() {
            return Ok(());
        }
        // In runs on every core, each with a transformation of its own: PROJ keeps its state
        // for each thread, and one transformation is not to be shared between them.
        let run = (xs.len() / rayon::current_num_threads()).clamp(50_000, 1_000_000);
        xs.par_chunks_mut(run).zip(ys.par_chunks_mut(run)).try_for_each(|(xs, ys)| -> Result<()> {
            let (s, t) = (srs_from_epsg(from)?, srs_from_epsg(to)?);
            let ct = CoordTransform::new(&s, &t).map_err(|e| gerr(format!("Cannot reproject from EPSG:{} to EPSG:{}", from, to), e))?;
            let mut zs: Vec<f64> = Vec::new();
            ct.transform_coords(xs, ys, &mut zs).map_err(|_| {
                GbError(format!("Some coordinates cannot be reprojected from EPSG:{} to EPSG:{}. Is the coordinate system of the stream right?", from, to))
            })
        })?;
        let bad = xs.iter().zip(ys.iter()).filter(|(x, y)| !x.is_finite() || !y.is_finite()).count();
        if bad > 0 {
            return Err(GbError(format!(
                "{} coordinates cannot be reprojected from EPSG:{} to EPSG:{}. Is the coordinate system of the stream right?",
                bad, from, to
            )));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn transform_heights(&self, crs: u32, from: &str, to: &str, xs: &[f64], ys: &[f64], zs: &mut [f64], fetch: bool) -> Result<()> {
        if from == to || zs.is_empty() {
            return Ok(());
        }
        let label = |v: &str| if v == "ellipsoid" { "heights above the ellipsoid".to_string() } else { format!("EPSG:{}", v) };
        // The places in two dimensions, also for a system with heights of its own, such as
        // EPSG:4979, which GeoJSON with heights is read in.
        let flat = || -> Result<SpatialRef> {
            let s = srs_from_epsg(crs)?;
            if unsafe { gdal_sys::OSRGetAxesCount(s.to_c_hsrs()) } == 3 && unsafe { gdal_sys::OSRIsCompound(s.to_c_hsrs()) } == 0 {
                unsafe { gdal_sys::OSRDemoteTo2D(s.to_c_hsrs(), std::ptr::null()) };
            }
            Ok(s)
        };
        let srs = |v: &str| -> Result<SpatialRef> {
            let mut s = if v == "ellipsoid" {
                let s = flat()?;
                // The same system with heights above its ellipsoid as the third axis.
                if unsafe { gdal_sys::OSRPromoteTo3D(s.to_c_hsrs(), std::ptr::null()) } != gdal_sys::OGRErr::OGRERR_NONE {
                    return Err(GbError(format!("EPSG:{} cannot be given heights above its ellipsoid.", crs)));
                }
                s
            } else {
                let code: u32 = v.parse().map_err(|_| GbError(format!("{} is not the EPSG code of a height system.", v)))?;
                let vertical = SpatialRef::from_epsg(code).map_err(|e| GbError(format!("EPSG:{} is not a height system PROJ knows ({}).", code, e)))?;
                let horizontal = flat()?;
                let compound = SpatialRef::new().map_err(|e| gerr("Cannot set up the change of heights", e))?;
                let name = CString::new("places and heights").expect("no nul");
                let ok = unsafe { gdal_sys::OSRSetCompoundCS(compound.to_c_hsrs(), name.as_ptr(), horizontal.to_c_hsrs(), vertical.to_c_hsrs()) };
                if ok != gdal_sys::OGRErr::OGRERR_NONE {
                    return Err(GbError(format!("EPSG:{} with the heights of EPSG:{} is not a system PROJ can make.", crs, code)));
                }
                compound
            };
            s.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
            Ok(s)
        };
        let (s, t) = (srs(from)?, srs(to)?);
        // Without the grid of the geoid PROJ would rather move the heights by nothing at all,
        // a "ballpark" change, than say so. That is not allowed here.
        let mut options = gdal::spatial_ref::CoordTransformOptions::new().map_err(|e| gerr("Cannot set up the change of heights", e))?;
        options.set_ballpark_allowed(false).map_err(|e| gerr("Cannot set up the change of heights", e))?;
        static NETWORK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _turn = NETWORK.lock().unwrap_or_else(|e| e.into_inner());
        let was = unsafe { gdal_sys::OSRGetPROJEnableNetwork() };
        unsafe { gdal_sys::OSRSetPROJEnableNetwork(fetch as std::ffi::c_int) };
        let missing = || {
            GbError(format!(
                "The heights cannot be changed from {} to {} here: the grid of the geoid it needs is not here{}. Grids for Sweden (RH 2000), Norway (NN2000) and the world (EGM96) come with Ographis.",
                label(from),
                label(to),
                if fetch { ", and could not be fetched from cdn.proj.org" } else { ". Allow fetching it from cdn.proj.org, or put it in the folder proj beside the program" }
            ))
        };
        let result = (|| {
            use rayon::prelude::*;
            let ct = CoordTransform::new_with_options(&s, &t, &options).map_err(|_| missing())?;
            let (mut x, mut y) = (xs.to_vec(), ys.to_vec());
            let before = zs.to_vec();
            // A point that cannot be changed, such as outside the grid, fails alone. The first
            // run is changed here, so that a grid that is fetched is fetched once; the rest in
            // runs on every core, each with a transformation of its own, as PROJ wants.
            let run = (zs.len() / rayon::current_num_threads()).clamp(50_000, 1_000_000).min(zs.len());
            let (x0, x1) = x.split_at_mut(run);
            let (y0, y1) = y.split_at_mut(run);
            let (z0, z1) = zs.split_at_mut(run);
            let _ = ct.transform_coords(x0, y0, z0);
            x1.par_chunks_mut(run).zip(y1.par_chunks_mut(run)).zip(z1.par_chunks_mut(run)).try_for_each(|((x, y), z)| -> Result<()> {
                let (s, t) = (srs(from)?, srs(to)?);
                let mut options = gdal::spatial_ref::CoordTransformOptions::new().map_err(|e| gerr("Cannot set up the change of heights", e))?;
                options.set_ballpark_allowed(false).map_err(|e| gerr("Cannot set up the change of heights", e))?;
                let ct = CoordTransform::new_with_options(&s, &t, &options).map_err(|_| missing())?;
                let _ = ct.transform_coords(x, y, z);
                Ok(())
            })?;
            for (z, b) in zs.iter_mut().zip(&before) {
                if !z.is_finite() || b.is_nan() {
                    *z = f64::NAN;
                }
            }
            if zs.iter().all(|z| z.is_nan()) && before.iter().any(|z| z.is_finite()) {
                return Err(missing());
            }
            Ok(())
        })();
        unsafe { gdal_sys::OSRSetPROJEnableNetwork(was) };
        result
    }

    fn crs_info(&self, epsg: u32) -> Option<CrsInfo> {
        let s = SpatialRef::from_epsg(epsg).ok()?;
        let area = s.area_of_use().map(|a| ([a.west_lon_degree, a.south_lat_degree, a.east_lon_degree, a.north_lat_degree], a.name));
        Some(CrsInfo { name: s.name().unwrap_or_else(|| format!("EPSG:{}", epsg)), geographic: s.is_geographic(), area })
    }

    fn fetch(&self, url: &str, keep: bool, notes: &mut Notes) -> Result<PathBuf> {
        fetch_file(url, &[], keep, notes)
    }

    fn versions(&self) -> Vec<(String, String)> {
        let (mut a, mut b, mut c) = (0, 0, 0);
        // SAFETY: GDAL writes three numbers.
        unsafe { gdal_sys::OSRGetPROJVersion(&mut a, &mut b, &mut c) };
        vec![
            ("GDAL".into(), gdal::version::VersionInfo::release_name()),
            ("PROJ".into(), format!("{}.{}.{}", a, b, c)),
            ("GEOS".into(), if gdal::version::VersionInfo::has_geos() { "through GDAL".into() } else { "not in this GDAL".into() }),
        ]
    }

    fn crs_list(&self) -> Vec<og_engine::io::CrsEntry> {
        crs_list().to_vec()
    }

    fn fetch_with(&self, url: &str, headers: &[(String, String)], keep: bool, notes: &mut Notes) -> Result<PathBuf> {
        fetch_file(url, headers, keep, notes)
    }

    fn write_postgis(&self, table: &Table, conn: &str, opts: &og_engine::io::DbWrite, notes: &mut Notes) -> Result<u64> {
        clear_messages();
        let r = db::write(table, conn, opts, notes);
        clear_messages();
        r
    }

    fn layers(&self, path: &Path) -> Result<Vec<LayerInfo>> {
        // DuckDB databases are read by Ographis itself, with DuckDB built in.
        if matches!(ext_of(path).as_str(), "duckdb" | "ddb") {
            return og_engine::duckdb_io::tables(path);
        }
        if services::service(path).is_some() {
            return services::layers(path, &[]);
        }
        if wcs::is_wcs(path) {
            clear_messages();
            let l = if wcs::coverage_named(path) { raster::layers(path) } else { wcs::layers(path) };
            clear_messages();
            return l;
        }
        clear_messages();
        // Rasters in a zip file: as the first of them.
        if let Some(first) = xyz::zip_rasters(path, None, &ZIP_DATA).first() {
            let l = xyz_layers(Path::new(&first.gdal));
            clear_messages();
            return l;
        }
        if ext_of(path) == "xyz" {
            let l = xyz_layers(path);
            clear_messages();
            return l;
        }
        if is_raster(&ext_of(path)) {
            let l = raster::layers(path);
            clear_messages();
            return l;
        }
        // The same reading of the first row as the reader's own default.
        let _headers = if is_spreadsheet(&ext_of(path)) { Some(Headers::set(true)) } else { None };
        // A folder of vector tiles: the layers of its most detailed zoom level.
        let deepest;
        let path = if path.is_dir() && path.join("metadata.json").is_file() {
            let levels: Vec<u32> =
                std::fs::read_dir(path).map(|d| d.flatten().filter_map(|e| e.file_name().to_string_lossy().parse().ok()).collect()).unwrap_or_default();
            deepest = path.join(levels.iter().max().copied().unwrap_or(0).to_string());
            deepest.as_path()
        } else {
            path
        };
        let ds = open(path, false, &[])?;
        let mut out = Vec::new();
        for layer in ds.layers() {
            let has_geom = layer.defn().geom_fields().count() > 0;
            let srs = if has_geom { layer.spatial_ref().filter(|s| !s.is_local() && !s.name().is_some_and(|n| n.starts_with("Undefined"))) } else { None };
            out.push(LayerInfo {
                name: layer.name(),
                count: layer.try_feature_count(),
                crs: srs.as_ref().and_then(epsg_of),
                crs_name: srs.as_ref().and_then(|s| s.name()),
                geometry: if has_geom { geometry_type_to_name(layer.defn().geometry_type()) } else { "no geometry".into() },
                fields: layer.defn().fields().map(|f| Field::new(f.name(), field_type(f.field_type()))).collect(),
            });
        }
        clear_messages();
        Ok(out)
    }
}

/// The layer of a raster, or of an XYZ file whose points are not on a regular grid: points
/// with their heights.
fn xyz_layers(path: &Path) -> Result<Vec<LayerInfo>> {
    raster::layers(path).or_else(|e| {
        if ext_of(path) != "xyz" {
            return Err(e);
        }
        Ok(vec![LayerInfo {
            name: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            count: None,
            crs: None,
            crs_name: None,
            geometry: "points with heights".into(),
            fields: vec![Field::new("z", FieldType::Real)],
        }])
    })
}

// ---------- Files from the web ----------

/// Where fetched files are kept: a folder per address in the temporary folder of the system.
pub fn download_dir(url: &str) -> PathBuf {
    // FNV-1a. The folder name only has to be the same for the same address.
    let hash = url.trim().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    std::env::temp_dir().join("ographis-downloads").join(format!("{:016x}", hash))
}

/// The file name to give a fetched file. The server may say it. Otherwise it is the last
/// part of the address, with an extension from the kind of content if it has none.
pub fn download_name(url: &str, disposition: Option<&str>, content_type: Option<&str>) -> String {
    let clean = |s: &str| -> String {
        let s: String = s.chars().map(|c| if c.is_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
        s.trim_matches(|c| c == '_' || c == '.').to_string()
    };
    let said = disposition.and_then(|d| d.split(';').find_map(|part| part.trim().strip_prefix("filename="))).map(|n| clean(n.trim_matches('"')));
    let address = url.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    let last = clean(address.rsplit('/').next().filter(|_| address.matches('/').count() > 2).unwrap_or(""));
    let mut name = said.filter(|n| !n.is_empty()).unwrap_or(last);
    if name.is_empty() {
        name = "download".to_string();
    }
    let known = [
        "gpkg", "shp", "zip", "csv", "txt", "tsv", "xlsx", "xls", "ods", "geojson", "json", "gml", "kml", "tab", "sqlite", "db", "dxf", "dwg", "gdb", "fgb",
        "parquet", "arrow", "feather", "duckdb", "tif", "tiff", "png", "jpg", "jpeg", "webp", "las", "laz", "nc",
    ];
    if !known.contains(&ext_of(Path::new(&name)).as_str()) {
        let kind = content_type.unwrap_or("").split(';').next().unwrap_or("").trim().to_lowercase();
        let ext = match kind.as_str() {
            "text/csv" => Some("csv"),
            // Plain JSON is .json: the program looks inside to tell GeoJSON from other JSON.
            "application/json" | "text/json" => Some("json"),
            "application/geo+json" | "application/vnd.geo+json" => Some("geojson"),
            "application/geopackage+sqlite3" | "application/x-sqlite3" => Some("gpkg"),
            "application/zip" | "application/x-zip-compressed" => Some("zip"),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => Some("xlsx"),
            "application/gml+xml" | "text/xml" | "application/xml" => Some("gml"),
            "application/vnd.google-earth.kml+xml" => Some("kml"),
            "text/plain" => Some("txt"),
            // Rasters, such as a GeoTIFF that a service makes when it is asked, without a name.
            "image/tiff" | "image/geotiff" | "application/geotiff" => Some("tif"),
            "image/png" => Some("png"),
            "image/jpeg" => Some("jpg"),
            "image/webp" => Some("webp"),
            "application/x-netcdf" | "application/netcdf" => Some("nc"),
            _ => None,
        };
        if let Some(ext) = ext {
            name = format!("{}.{}", name, ext);
        }
    }
    name
}

/// The ending of a file by what it begins with: TIFF, PNG, JPEG, ZIP, SQLite (as a GeoPackage)
/// and PDF, or none.
fn sniff_extension(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"II*\0") || head.starts_with(b"MM\0*") || head.starts_with(b"II+\0") || head.starts_with(b"MM\0+") {
        Some("tif")
    } else if head.starts_with(b"\x89PNG") {
        Some("png")
    } else if head.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if head.starts_with(b"PK\x03\x04") {
        Some("zip")
    } else if head.starts_with(b"SQLite format 3\0") {
        Some("gpkg")
    } else if head.starts_with(b"%PDF") {
        Some("pdf")
    } else {
        None
    }
}

fn size_text(bytes: u64) -> String {
    match bytes {
        b if b >= 1_048_576 => format!("{:.1} MB", b as f64 / 1_048_576.0),
        b if b >= 1024 => format!("{:.0} kB", b as f64 / 1024.0),
        b => format!("{} bytes", b),
    }
}

/// Sends a GET request and gives back the status and the body as text. Answers with an
/// error status are answers too: the caller decides what they mean.
pub(crate) fn http_get(url: &str, headers: &[(String, String)], timeout_s: u64) -> Result<HttpAnswer> {
    http_send("GET", url, headers, None, timeout_s)
}

fn http_send(method: &str, url: &str, headers: &[(String, String)], body: Option<&str>, timeout_s: u64) -> Result<HttpAnswer> {
    let (status, bytes, headers) = http_bytes(method, url, headers, body, timeout_s)?;
    Ok(HttpAnswer { status, body: String::from_utf8_lossy(&bytes).into_owned(), headers })
}

/// A web address as it may be sent: letters beyond ASCII, such as å, ä and ö, and spaces as
/// %-codes, in UTF-8, and in the query also the brackets and other signs that some servers
/// and libraries do not take as they are, such as range[type] of HERE. What is %-coded
/// already is left as it is.
pub fn escape_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len() + 16);
    let mut in_query = false;
    for c in url.chars() {
        if c == '?' {
            in_query = true;
        }
        if c == '#' {
            in_query = false;
        }
        let odd = c == ' ' || !c.is_ascii() || (in_query && "[]{}|\"<>\\^`".contains(c));
        if odd {
            let mut b = [0u8; 4];
            for byte in c.encode_utf8(&mut b).as_bytes() {
                out.push_str(&format!("%{:02X}", byte));
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// An answer: the status, the body as bytes and the headers.
type Answer = (u16, Vec<u8>, Vec<(String, String)>);

/// Sends a request and gives back the status, the body as bytes and the headers.
/// A client certificate and its key: from a .pem with both, or from a .pfx or .p12 with
/// its password.
fn client_certificate(path: &str, password: &str) -> Result<ureq::tls::ClientCert> {
    let bytes = std::fs::read(path).map_err(|e| GbError(format!("Cannot read the certificate {}: {}", path, e)))?;
    let lower = path.to_lowercase();
    if lower.ends_with(".pfx") || lower.ends_with(".p12") {
        let store = p12_keystore::KeyStore::from_pkcs12(&bytes, password, p12_keystore::Pkcs12ImportPolicy::Relaxed)
            .map_err(|e| GbError(format!("Cannot open the certificate {}: {}. Is the password right?", path, e)))?;
        let (_, chain) = store.private_key_chain().ok_or_else(|| GbError(format!("The certificate {} holds no key.", path)))?;
        let certs: Vec<ureq::tls::Certificate<'static>> = chain.certs().iter().map(|c| ureq::tls::Certificate::from_der(c.as_der()).to_owned()).collect();
        if certs.is_empty() {
            return Err(GbError(format!("The certificate {} holds a key but no certificate.", path)));
        }
        // The key as PEM, which tells its kind, PKCS#8, by its heading.
        let pem = {
            use base64::Engine;
            let text = base64::engine::general_purpose::STANDARD.encode(chain.key().as_der());
            let lines: Vec<&str> = text.as_bytes().chunks(64).map(|c| std::str::from_utf8(c).unwrap_or("")).collect();
            format!("-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n", lines.join("\n"))
        };
        let key = ureq::tls::PrivateKey::from_pem(pem.as_bytes()).map_err(|e| GbError(format!("The key in {} cannot be used: {}", path, e)))?;
        return Ok(ureq::tls::ClientCert::new_with_certs(&certs, key));
    }
    let mut certs = Vec::new();
    let mut key = None;
    for item in ureq::tls::parse_pem(&bytes) {
        match item.map_err(|e| GbError(format!("The certificate {} cannot be read: {}", path, e)))? {
            ureq::tls::PemItem::Certificate(c) => certs.push(c),
            ureq::tls::PemItem::PrivateKey(k) => key = Some(k),
            _ => {}
        }
    }
    match (certs.is_empty(), key) {
        (false, Some(k)) => Ok(ureq::tls::ClientCert::new_with_certs(&certs, k)),
        (true, _) => Err(GbError(format!("The file {} holds no certificate.", path))),
        (_, None) => Err(GbError(format!("The file {} holds the certificate but not its key. Put both in one .pem, or use a .pfx.", path))),
    }
}

/// The agent that sends requests: one for all, and one for each client certificate.
fn agent_for(certificate: Option<(&str, &str)>) -> Result<ureq::Agent> {
    static AGENTS: std::sync::Mutex<Option<HashMap<String, ureq::Agent>>> = std::sync::Mutex::new(None);
    let key = certificate.map_or(String::new(), |(p, w)| format!("{}\n{}", p, w));
    let mut g = AGENTS.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    if let Some(a) = map.get(&key) {
        return Ok(a.clone());
    }
    let mut tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier);
    if let Some((path, password)) = certificate {
        tls = tls.client_cert(Some(client_certificate(path, password)?));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls.build())
        .http_status_as_error(false)
        .user_agent(concat!("Ographis/", env!("CARGO_PKG_VERSION"), " (desktop application)"))
        .build()
        .into();
    map.insert(key, agent.clone());
    Ok(agent)
}

fn http_bytes(method: &str, url: &str, headers: &[(String, String)], body: Option<&str>, timeout_s: u64) -> Result<Answer> {
    http_bytes_as(method, url, headers, body, timeout_s, None)
}

fn http_bytes_as(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<&str>,
    timeout_s: u64,
    certificate: Option<(&str, &str)>,
) -> Result<Answer> {
    og_engine::web::check_offline(url)?;
    let agent = &agent_for(certificate)?;
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(GbError(format!("\"{}\" is not a web address. It should start with http:// or https://.", url)));
    }
    let url = &escape_url(url);
    let timeout = Some(std::time::Duration::from_secs(timeout_s));
    let sent = match method {
        "POST" | "PUT" | "PATCH" => {
            let mut request = match method {
                "PUT" => agent.put(url),
                "PATCH" => agent.patch(url),
                _ => agent.post(url),
            }
            .config()
            .timeout_global(timeout)
            .build();
            for (k, v) in headers {
                request = request.header(k.as_str(), v.as_str());
            }
            request.send(body.unwrap_or("").as_bytes())
        }
        "HEAD" => {
            let mut request = agent.head(url).config().timeout_global(timeout).build();
            for (k, v) in headers {
                request = request.header(k.as_str(), v.as_str());
            }
            request.call()
        }
        "DELETE" => {
            let mut request = agent.delete(url).config().timeout_global(timeout).build();
            for (k, v) in headers {
                request = request.header(k.as_str(), v.as_str());
            }
            request.call()
        }
        _ => {
            let mut request = agent.get(url).config().timeout_global(timeout).build();
            for (k, v) in headers {
                request = request.header(k.as_str(), v.as_str());
            }
            request.call()
        }
    };
    let mut response = sent.map_err(|e| match e {
        ureq::Error::Timeout(_) => GbError(format!("No answer from {} within {} seconds.", url, timeout_s)),
        other => GbError(format!("Cannot reach {}: {}", url, other)),
    })?;
    let status = response.status().as_u16();
    let headers: Vec<(String, String)> =
        response.headers().iter().filter_map(|(k, v)| v.to_str().ok().map(|v| (k.as_str().to_string(), v.to_string()))).collect();
    let bytes =
        response.body_mut().with_config().limit(50 * 1024 * 1024).read_to_vec().map_err(|e| GbError(format!("The answer from {} was cut off: {}", url, e)))?;
    Ok((status, bytes, headers))
}

/// How long a file on the web is waited for, in seconds, and how many times it is asked for.
const FETCH_WAIT: u64 = 300;
const FETCH_TRIES: u32 = 3;

fn fetch_file(url: &str, headers: &[(String, String)], keep: bool, notes: &mut Notes) -> Result<PathBuf> {
    let url = url.trim();
    let dir = download_dir(url);
    let kept = || std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).find(|p| p.is_file() && ext_of(p) != "part");
    if keep {
        if let Some(file) = kept() {
            notes.info("read from the copy that was fetched earlier");
            return Ok(file);
        }
    }
    og_engine::web::check_offline(url)?;
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let agent = AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
            .timeout_connect(Some(std::time::Duration::from_secs(20)))
            // A server that makes the file when it is asked, such as a coverage cut out of a
            // large one, may think for a few minutes before it answers.
            .timeout_recv_response(Some(std::time::Duration::from_secs(FETCH_WAIT)))
            .user_agent(concat!("Ographis/", env!("CARGO_PKG_VERSION"), " (desktop application)"))
            .build()
            .into()
    });
    // A server that is busy (429), fails for a moment (500, 502, 503, 504) or does not
    // answer in time is asked again, twice, after a while.
    let mut attempt = 0;
    let mut response = loop {
        attempt += 1;
        let mut request = agent.get(url);
        for (k, v) in headers {
            request = request.header(k.as_str(), v.as_str());
        }
        match request.call() {
            Ok(r) => break r,
            Err(e) => {
                let again = match &e {
                    ureq::Error::StatusCode(code) => matches!(code, 429 | 500 | 502 | 503 | 504),
                    ureq::Error::Timeout(_) | ureq::Error::Io(_) => true,
                    _ => false,
                };
                if again && attempt < FETCH_TRIES {
                    notes.info(format!("{} did not answer at first ({}), so it was asked again", url, e));
                    std::thread::sleep(std::time::Duration::from_secs(5 * attempt as u64));
                    continue;
                }
                return Err(match e {
                    ureq::Error::StatusCode(code) => GbError(format!("The server answered {} for {}.", code, url)),
                    other => GbError(format!("Cannot fetch {}: {}", url, other)),
                });
            }
        }
    };
    let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).map(|v| v.to_string());
    let name = download_name(url, header("content-disposition").as_deref(), header("content-type").as_deref());
    let io = |what: &str, e: std::io::Error| GbError(format!("{} {}: {}", what, dir.display(), e));
    // What was fetched before goes, so that the folder holds one file.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| io("Cannot create the folder", e))?;
    let part = dir.join("download.part");
    let mut file = std::fs::File::create(&part).map_err(|e| io("Cannot write in", e))?;
    let bytes = std::io::copy(&mut response.body_mut().with_config().limit(u64::MAX).reader(), &mut file)
        .map_err(|e| GbError(format!("The fetching of {} was cut off: {}", url, e)))?;
    drop(file);
    // A name without an ending, from a server that said nothing of what it sent: what the file
    // begins with tells, so that a GeoTIFF is not read as vector data.
    let name = if ext_of(Path::new(&name)).is_empty() {
        let mut head = [0u8; 16];
        let n = std::fs::File::open(&part).and_then(|mut f| std::io::Read::read(&mut f, &mut head)).unwrap_or(0);
        match sniff_extension(&head[..n]) {
            Some(ext) => format!("{}.{}", name, ext),
            None => name,
        }
    } else {
        name
    };
    let target = dir.join(&name);
    std::fs::rename(&part, &target).map_err(|e| io("Cannot write in", e))?;
    notes.info(format!("fetched {} ({})", name, size_text(bytes)));
    Ok(target)
}

// ---------- Writing ----------

fn promote(g: &geo::Geometry<f64>) -> geo::Geometry<f64> {
    match g {
        geo::Geometry::Point(p) => geo::Geometry::MultiPoint(geo::MultiPoint::new(vec![*p])),
        geo::Geometry::LineString(l) => geo::Geometry::MultiLineString(geo::MultiLineString::new(vec![l.clone()])),
        geo::Geometry::Polygon(p) => geo::Geometry::MultiPolygon(geo::MultiPolygon::new(vec![p.clone()])),
        other => other.clone(),
    }
}

/// The geometry type of the layer, and whether single geometries are to be promoted to multi.
fn layer_geometry(features: &[&Feature], shp: bool) -> (OGRwkbGeometryType::Type, bool) {
    let mut fams: Vec<Family> = Vec::new();
    let (mut any_multi, mut any_single) = (false, false);
    for g in features.iter().filter_map(|f| f.geom.as_ref()) {
        let fam = geom::family(g);
        if !fams.contains(&fam) {
            fams.push(fam);
        }
        if geom::is_multi(g) {
            any_multi = true
        } else {
            any_single = true
        }
    }
    if fams.is_empty() {
        return (OGRwkbGeometryType::wkbNone, false);
    }
    if fams.len() > 1 || fams[0] == Family::Other {
        return (OGRwkbGeometryType::wkbUnknown, false);
    }
    use OGRwkbGeometryType::*;
    match (fams[0], any_multi) {
        (Family::Point, false) => (wkbPoint, false),
        (Family::Point, true) => (wkbMultiPoint, any_single),
        // A Shapefile does not tell single from multi for lines and areas.
        (Family::Line, m) => {
            if shp || !m {
                (wkbLineString, false)
            } else {
                (wkbMultiLineString, any_single)
            }
        }
        (Family::Area, m) => {
            if shp || !m {
                (wkbPolygon, false)
            } else {
                (wkbMultiPolygon, any_single)
            }
        }
        (Family::Other, _) => (wkbUnknown, false),
    }
}

struct OutField {
    name: String,
    ty: OGRFieldType::Type,
    width: Option<i32>,
    precision: Option<i32>,
}

fn plan_fields(
    table: &Table,
    features: &[&Feature],
    names: Vec<String>,
    shp_bytes: Option<&dyn Fn(&str) -> usize>,
    sizes: &HashMap<String, FieldSize>,
    notes: &mut Notes,
) -> Vec<OutField> {
    let mut out = Vec::new();
    for (i, f) in table.fields.iter().enumerate() {
        // What the writer was told about this field, if anything.
        let size = sizes.get(&f.name).copied().unwrap_or_default();
        let asked = size.length.map(|l| l.clamp(1, 254) as i32);
        let mut precision = None;
        let (ty, width) = match f.ty {
            FieldType::Real => {
                precision = size.decimals.map(|d| d.min(15) as i32);
                // A dBASE number needs a width when it has a number of decimals.
                (OGRFieldType::OFTReal, asked.or(precision.filter(|_| shp_bytes.is_some()).map(|_| 24)))
            }
            FieldType::Int => {
                let big = features.iter().any(|x| matches!(x.attrs[i], Value::Int(v) if v > i32::MAX as i64 || v < i32::MIN as i64));
                (if big { OGRFieldType::OFTInteger64 } else { OGRFieldType::OFTInteger }, asked)
            }
            FieldType::Text if asked.is_some() => (OGRFieldType::OFTString, asked),
            FieldType::Text => {
                let width = shp_bytes.map(|bytes| {
                    let longest = features.iter().map(|x| if let Value::Text(s) = &x.attrs[i] { bytes(s) } else { 0 }).max().unwrap_or(0);
                    if longest > 254 {
                        notes.warn(format!("The attribute {} has text longer than 254 characters, which is the Shapefile limit. The text is cut.", f.name));
                    }
                    longest.clamp(1, 254) as i32
                });
                (OGRFieldType::OFTString, width)
            }
        };
        out.push(OutField { name: names[i].clone(), ty, width, precision });
    }
    out
}

pub(crate) fn write_features(
    layer: &gdal::vector::Layer,
    table: &Table,
    features: &[&Feature],
    fields: &[OutField],
    to_multi: bool,
    fids: Option<&[i64]>,
) -> Result<()> {
    let targets: Vec<usize> = (0..fields.len()).collect();
    write_features_to(layer, table, features, fields, &targets, to_multi, fids)
}

/// Writes the features into a layer, with attribute `i` of the table in field `targets[i]`
/// of the layer.
/// With `fids`, each feature gets its number as its primary key.
fn write_features_to(
    layer: &gdal::vector::Layer,
    table: &Table,
    features: &[&Feature],
    fields: &[OutField],
    targets: &[usize],
    to_multi: bool,
    fids: Option<&[i64]>,
) -> Result<()> {
    let w = |e| gerr("Cannot write a feature", e);
    for (n, f) in features.iter().enumerate() {
        let mut feat = gdal::vector::Feature::new(layer.defn()).map_err(w)?;
        if let Some(id) = fids.and_then(|ids| ids.get(n)) {
            // SAFETY: the feature is valid while `feat` lives.
            unsafe { gdal_sys::OGR_F_SetFID(feat.c_feature(), *id) };
        }
        for (k, of) in fields.iter().enumerate() {
            let (i, at) = (k, targets[k]);
            match coerce(f.attrs[i].clone(), table.fields[i].ty) {
                Value::Null => feat.set_field_null(at).map_err(w)?,
                Value::Int(v) => {
                    if of.ty == OGRFieldType::OFTInteger64 {
                        feat.set_field_integer64(at, v).map_err(w)?
                    } else {
                        feat.set_field_integer(at, v as i32).map_err(w)?
                    }
                }
                Value::Bool(b) => feat.set_field_integer(at, b as i32).map_err(w)?,
                Value::Real(v) => {
                    if v.is_finite() {
                        feat.set_field_double(at, v).map_err(w)?
                    } else {
                        feat.set_field_null(at).map_err(w)?
                    }
                }
                Value::Text(s) => feat.set_field_string(at, &s).map_err(w)?,
            }
        }
        if let Some(g) = &f.geom {
            let shape = if to_multi { promote(g) } else { g.clone() };
            // With heights the geometry goes through WKT with Z, which keeps them.
            let og = match f.heights() {
                Some(z) => OgrGeometry::from_wkt(&og_engine::geom::wkt_z(&shape, z)).map_err(|e| gerr("Cannot convert a geometry with heights", e))?,
                None => shape.to_gdal().map_err(|e| gerr("Cannot convert a geometry", e))?,
            };
            feat.set_geometry(og).map_err(w)?;
        }
        feat.create(layer).map_err(w)?;
    }
    Ok(())
}

/// Text for a PDF content stream: brackets and backslashes escaped, and letters beyond
/// ASCII, such as å, ä and ö, as octal codes in the Windows encoding of the standard fonts.
pub(crate) fn pdf_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            ' '..='~' => out.push(c),
            c if (c as u32) >= 0xa0 && (c as u32) <= 0xff => out.push_str(&format!("\\{:03o}", c as u32)),
            '€' => out.push_str("\\200"),
            '–' => out.push_str("\\226"),
            '—' => out.push_str("\\227"),
            _ => out.push('?'),
        }
    }
    out
}

/// Writes a picture with its coordinates: GeoTIFF holds them itself, PNG, JPEG and WebP get a
/// world file next to them (.pgw, .jgw, .wpw) and the coordinate system in an .aux.xml file.
/// JPEG has no transparency, so see-through parts are laid on white; WebP keeps them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_image(
    image: &og_engine::model::RasterImage,
    crs: Option<u32>,
    path: &Path,
    ext: &str,
    page: &og_engine::io::PdfPage,
    cog: bool,
    img: &og_engine::io::ImageOpts,
    notes: &mut Notes,
) -> Result<Vec<PathBuf>> {
    use gdal::raster::{Buffer, ColorInterpretation};
    let pdf = ext == "pdf";
    // GDAL puts at least one pixel in each point of a PDF page (72 to the inch). A picture
    // printed larger than that is made larger first, each pixel a square of pixels, so that
    // it fills the page.
    let grown;
    let (image, grow) = match pdf.then(|| page.layout(image.width, image.height).scale).filter(|s| *s > 1.0) {
        Some(scale) => {
            let k = scale.ceil() as usize;
            let (w, h) = (image.width * k, image.height * k);
            let mut rgba = vec![0u8; w * h * 4];
            for y in 0..h {
                let src = &image.rgba[(y / k) * image.width * 4..][..image.width * 4];
                let row = &mut rgba[y * w * 4..][..w * 4];
                for x in 0..w {
                    row[x * 4..x * 4 + 4].copy_from_slice(&src[(x / k) * 4..(x / k) * 4 + 4]);
                }
            }
            let mut gt = image.geotransform;
            gt[1] /= k as f64;
            gt[2] /= k as f64;
            gt[4] /= k as f64;
            gt[5] /= k as f64;
            grown = og_engine::model::RasterImage { vector: None, width: w, height: h, rgba, geotransform: gt };
            (&grown, k)
        }
        None => (image, 1),
    };
    let (w, h) = (image.width, image.height);
    // JPEG and PDF have the picture laid on white.
    let jpeg = matches!(ext, "jpg" | "jpeg") || pdf;
    let tiff = matches!(ext, "tif" | "tiff");
    let webp = ext == "webp";
    let bands = if jpeg { 3 } else { 4 };
    let mem = DriverManager::get_driver_by_name("MEM").map_err(|e| gerr("GDAL has no in-memory driver", e))?;
    let mut ds = mem.create_with_band_type::<u8, _>("", w, h, bands).map_err(|e| gerr("Cannot make the picture", e))?;
    // A picture without a coordinate system, such as a 3D view, is not placed on the map.
    if crs.is_some() {
        ds.set_geo_transform(&image.geotransform).map_err(|e| gerr("Cannot place the picture", e))?;
    }
    if let Some(c) = crs {
        let srs = SpatialRef::from_epsg(c).map_err(|e| gerr(format!("EPSG:{} is not known", c), e))?;
        ds.set_spatial_ref(&srs).map_err(|e| gerr("Cannot give the picture its coordinate system", e))?;
    }
    let interp = |b: usize| match b {
        0 => ColorInterpretation::RedBand,
        1 => ColorInterpretation::GreenBand,
        2 => ColorInterpretation::BlueBand,
        _ => ColorInterpretation::AlphaBand,
    };
    for b in 0..bands {
        let data: Vec<u8> = image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| {
                if jpeg {
                    // Laid on white by its opacity.
                    let a = px[3] as u32;
                    ((px[b] as u32 * a + 255 * (255 - a) + 127) / 255) as u8
                } else {
                    px[b]
                }
            })
            .collect();
        let mut band = ds.rasterband(b + 1).map_err(|e| gerr("Cannot write the picture", e))?;
        band.set_color_interpretation(interp(b)).map_err(|e| gerr("Cannot write the picture", e))?;
        let mut buf = Buffer::new((w, h), data);
        band.write((0, 0), (w, h), &mut buf).map_err(|e| gerr("Cannot write the picture", e))?;
    }
    let pdf_options: Vec<String> = if pdf {
        let l = page.layout(w, h);
        // The resolution of the picture as it was drawn, before it was made larger.
        let ppi_drawn = 72.0 / (l.scale * grow as f64);
        let mut o = vec![
            format!("DPI={:.4}", 72.0 / l.scale),
            format!("LEFT_MARGIN={:.0}", l.left),
            format!("RIGHT_MARGIN={:.0}", l.right),
            format!("TOP_MARGIN={:.0}", l.top),
            format!("BOTTOM_MARGIN={:.0}", l.bottom),
            if page.compress == "jpeg" { "COMPRESS=JPEG".to_string() } else { "COMPRESS=DEFLATE".to_string() },
            format!("JPEG_QUALITY={}", page.quality.clamp(1, 100)),
            "GEO_ENCODING=ISO32000".to_string(),
            "CREATOR=Ographis".to_string(),
        ];
        // How sharp the picture comes out on paper.
        let ppi = ppi_drawn;
        let (wmm, hmm) = (w as f64 * l.scale / 72.0 * 25.4, h as f64 * l.scale / 72.0 * 25.4);
        if page.size != "fit" {
            if ppi < 150.0 {
                notes.warn(format!(
                    "The picture is printed {:.0} × {:.0} mm, at {:.0} pixels to the inch, which looks coarse on paper. Make it {} pixels wide in Draw map for 300.",
                    wmm,
                    hmm,
                    ppi,
                    (wmm / 25.4 * 300.0).round()
                ));
            } else {
                notes.info(format!("printed {:.0} × {:.0} mm, at {:.0} pixels to the inch", wmm, hmm, ppi));
            }
        }
        if let Some(title) = page.title.as_deref().filter(|t| !t.trim().is_empty()) {
            o.push(format!(
                "EXTRA_STREAM=BT /FHelveticaBold {:.1} Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET",
                l.title_size,
                l.title_at.0,
                l.title_at.1,
                pdf_text(title.trim())
            ));
            o.push(format!("TITLE={}", title.trim()));
        }
        o
    } else {
        Vec::new()
    };
    // The resolution for printing, kept in the file as TIFF tags, which the drivers of PNG
    // and JPEG write as theirs too.
    if let Some(dpi) = img.dpi.filter(|_| !pdf) {
        use gdal::Metadata;
        for (k, v) in [("TIFFTAG_XRESOLUTION", format!("{}", dpi)), ("TIFFTAG_YRESOLUTION", format!("{}", dpi)), ("TIFFTAG_RESOLUTIONUNIT", "2".to_string())] {
            ds.set_metadata_item(k, &v, "").map_err(|e| gerr("Cannot write the resolution", e))?;
        }
    }
    let tif_compress = img.compress.to_uppercase();
    let quality = format!("QUALITY={}", img.quality);
    let jpeg_quality = format!("JPEG_QUALITY={}", img.quality);
    let tif_pack = format!("COMPRESS={}", tif_compress);
    let (driver, options): (&str, Vec<&str>) = if pdf {
        ("PDF", pdf_options.iter().map(|s| s.as_str()).collect())
    } else if tiff && cog {
        ("COG", vec![tif_pack.as_str(), quality.as_str(), "OVERVIEWS=AUTO", "BLOCKSIZE=512"])
    } else if tiff && tif_compress == "JPEG" {
        // JPEG in a GeoTIFF packs red, green and blue; the alpha band is a mask of its own.
        ("GTiff", vec!["COMPRESS=JPEG", jpeg_quality.as_str(), "TILED=YES"])
    } else if tiff {
        ("GTiff", vec![tif_pack.as_str(), "PHOTOMETRIC=RGB", "ALPHA=YES", "TILED=YES"])
    } else if jpeg {
        ("JPEG", vec![quality.as_str()])
    } else if webp && img.quality >= 100 {
        // At 100 every pixel is kept, as in a PNG, but in a smaller file.
        ("WEBP", vec!["LOSSLESS=YES"])
    } else if webp {
        ("WEBP", vec![quality.as_str()])
    } else {
        ("PNG", vec!["ZLEVEL=6"])
    };
    let target = DriverManager::get_driver_by_name(driver).map_err(|e| gerr(format!("GDAL has no {} support", driver), e))?;
    // A file that is there is written over, with what belongs to it.
    // PNG, JPEG and WebP get a world file of their own, named as GIS programs look for it,
    // so that map.png and map.jpg in one folder do not share one.
    let world = path.with_extension(if jpeg {
        "jgw"
    } else if webp {
        "wpw"
    } else {
        "pgw"
    });
    let aux = PathBuf::from(format!("{}.aux.xml", path.display()));
    let mut stale = vec![path.to_path_buf(), aux.clone()];
    if !tiff && !pdf && crs.is_some() {
        stale.push(world.clone());
    }
    for old in stale {
        if old.exists() {
            std::fs::remove_file(&old).map_err(|e| GbError(format!("Cannot write over {}: {}. Is it open in another program?", old.display(), e)))?;
        }
    }
    let opts: gdal::raster::RasterCreationOptions = options.iter().map(|s| s.to_string()).collect();
    let out = ds.create_copy(&target, path, &opts).map_err(|e| gerr(format!("Cannot write {}", path.display()), e))?;
    out.close().map_err(|e| gerr("Cannot close the picture", e))?;
    drain_messages(notes);
    let mut files = vec![path.to_path_buf()];
    if !tiff && !pdf && crs.is_some() {
        // The world file says where the middle of the upper left pixel is.
        let g = &image.geotransform;
        let text = format!("{}\n{}\n{}\n{}\n{}\n{}\n", g[1], g[4], g[2], g[5], g[0] + g[1] / 2.0 + g[2] / 2.0, g[3] + g[4] / 2.0 + g[5] / 2.0);
        std::fs::write(&world, text).map_err(|e| GbError(format!("Cannot write {}: {}", world.display(), e)))?;
        files.push(world);
    }
    files.extend([aux].into_iter().filter(|f| f.exists()));
    Ok(files)
}

/// Values on a grid as a GeoTIFF of 32-bit decimal numbers, a band for each band, with
/// -9999 where there is no value.
pub(crate) fn write_grid(grid: &og_engine::model::Grid, path: &Path, cog: bool, notes: &mut Notes) -> Result<Vec<PathBuf>> {
    use gdal::raster::Buffer;
    const NODATA: f32 = -9999.0;
    let (w, h) = (grid.width, grid.height);
    let count = 1 + grid.bands.len();
    let mem = DriverManager::get_driver_by_name("MEM").map_err(|e| gerr("GDAL has no in-memory driver", e))?;
    let mut ds = mem.create_with_band_type::<f32, _>("", w, h, count).map_err(|e| gerr("Cannot make the raster", e))?;
    ds.set_geo_transform(&grid.geotransform).map_err(|e| gerr("Cannot place the raster", e))?;
    if let Some(c) = grid.crs {
        let srs = SpatialRef::from_epsg(c).map_err(|e| gerr(format!("EPSG:{} is not known", c), e))?;
        ds.set_spatial_ref(&srs).map_err(|e| gerr("Cannot give the raster its coordinate system", e))?;
    }
    for b in 0..count {
        let values = if b == 0 { &grid.values } else { &grid.bands[b - 1] };
        let data: Vec<f32> = values.iter().map(|v| if v.is_nan() { NODATA } else { *v }).collect();
        let mut band = ds.rasterband(b + 1).map_err(|e| gerr("Cannot write the raster", e))?;
        band.set_no_data_value(Some(NODATA as f64)).map_err(|e| gerr("Cannot write the raster", e))?;
        // The name of the band, such as ndvi or nir, as QGIS shows it.
        if let Some(name) = grid.meta.names.get(b) {
            let _ = gdal::Metadata::set_description(&mut band, name);
        }
        let mut buf = Buffer::new((w, h), data);
        band.write((0, 0), (w, h), &mut buf).map_err(|e| gerr("Cannot write the raster", e))?;
    }
    let aux = PathBuf::from(format!("{}.aux.xml", path.display()));
    for old in [path.to_path_buf(), aux.clone()] {
        if old.exists() {
            std::fs::remove_file(&old).map_err(|e| GbError(format!("Cannot write over {}: {}. Is it open in another program?", old.display(), e)))?;
        }
    }
    let (driver, options): (&str, &[&str]) = if cog {
        ("COG", &["COMPRESS=DEFLATE", "PREDICTOR=YES", "OVERVIEWS=AUTO", "BLOCKSIZE=512", "RESAMPLING=AVERAGE"])
    } else {
        ("GTiff", &["COMPRESS=DEFLATE", "PREDICTOR=3", "TILED=YES"])
    };
    let target = DriverManager::get_driver_by_name(driver).map_err(|e| gerr(format!("GDAL has no {} support", driver), e))?;
    let opts: gdal::raster::RasterCreationOptions = options.iter().map(|s| s.to_string()).collect();
    if let Some(t) = &grid.meta.time {
        let _ = gdal::Metadata::set_metadata_item(&mut ds, "TIFFTAG_DATETIME", t, "");
    }
    let out = ds.create_copy(&target, path, &opts).map_err(|e| gerr(format!("Cannot write {}", path.display()), e))?;
    out.close().map_err(|e| gerr("Cannot close the raster", e))?;
    drain_messages(notes);
    let mut files = vec![path.to_path_buf()];
    files.extend([aux].into_iter().filter(|f| f.exists()));
    Ok(files)
}

/// How a format wants the geometries of a layer.
#[derive(Clone, Copy, PartialEq)]
enum Shapes {
    /// One geometry type per layer, with single and multi told apart: GeoPackage.
    Typed,
    /// One geometry type per layer, single and multi alike: Shapefile.
    Shapefile,
    /// Any geometries side by side, written as they are: GeoJSON.
    Any,
}

#[allow(clippy::too_many_arguments)]
fn create_layer_and_write(
    ds: &mut Dataset,
    table: &Table,
    features: &[&Feature],
    name: &str,
    fields: &[OutField],
    shapes: Shapes,
    layer_options: &[&str],
    fids: Option<&[i64]>,
) -> Result<()> {
    let (ty, to_multi) = if table.crs.is_none() && !features.iter().any(|f| f.geom.is_some()) {
        (OGRwkbGeometryType::wkbNone, false)
    } else if shapes == Shapes::Any {
        (OGRwkbGeometryType::wkbUnknown, false)
    } else {
        layer_geometry(features, shapes == Shapes::Shapefile)
    };
    // A layer with heights is a layer with Z.
    let ty = if ty != OGRwkbGeometryType::wkbNone && features.iter().any(|f| f.heights().is_some()) { unsafe { gdal_sys::OGR_GT_SetZ(ty) } } else { ty };
    let srs = match table.crs {
        Some(c) if ty != OGRwkbGeometryType::wkbNone => Some(srs_from_epsg(c)?),
        _ => None,
    };
    let layer = ds
        .create_layer(LayerOptions { name, srs: srs.as_ref(), ty, options: if layer_options.is_empty() { None } else { Some(layer_options) } })
        .map_err(|e| gerr(format!("Cannot create the layer {}", name), e))?;
    for of in fields {
        let d = FieldDefn::new(&of.name, of.ty).map_err(|e| gerr("Cannot create a field", e))?;
        if let Some(w) = of.width {
            d.set_width(w);
        }
        if let Some(p) = of.precision {
            d.set_precision(p);
        }
        d.add_to_layer(&layer).map_err(|e| gerr(format!("Cannot create the field {}", of.name), e))?;
    }
    write_features(&layer, table, features, fields, to_multi, fids)
}

/// Adds the features to a layer that is there. Attributes are matched to the fields of the
/// layer by name, and those the layer lacks are added to it. A stream in another coordinate
/// system is refused, since the coordinates would land in the wrong place.
fn append_to_layer(layer: &gdal::vector::Layer, table: &Table, features: &[&Feature], fields: &[OutField], notes: &mut Notes) -> Result<()> {
    let name = layer.name();
    let srs = layer.spatial_ref().filter(|s| !s.is_local());
    if let (Some(srs), Some(crs)) = (srs.as_ref(), table.crs) {
        if let Some(there) = epsg_of(srs).filter(|c| *c != crs) {
            return Err(GbError(format!(
                "The layer {} is in EPSG:{} and the stream in EPSG:{}. Put Reproject before the output to add to it.",
                name, there, crs
            )));
        }
    }
    let mut added = Vec::new();
    let mut targets = Vec::new();
    for of in fields {
        let find = |l: &gdal::vector::Layer| l.defn().fields().position(|f| f.name().eq_ignore_ascii_case(&of.name));
        let at = match find(layer) {
            Some(i) => i,
            None => {
                let d = FieldDefn::new(&of.name, of.ty).map_err(|e| gerr("Cannot create a field", e))?;
                if let Some(w) = of.width {
                    d.set_width(w);
                }
                d.add_to_layer(layer).map_err(|e| gerr(format!("Cannot add the field {} to the layer {}", of.name, name), e))?;
                added.push(of.name.clone());
                find(layer).ok_or_else(|| GbError(format!("The field {} could not be added to the layer {}.", of.name, name)))?
            }
        };
        targets.push(at);
    }
    if !added.is_empty() {
        notes.info(format!("added {} to the layer", added.join(", ")));
    }
    let multi = layer.defn().geom_fields().next().is_some_and(|g| {
        let t = g.field_type();
        t == OGRwkbGeometryType::wkbMultiPoint || t == OGRwkbGeometryType::wkbMultiLineString || t == OGRwkbGeometryType::wkbMultiPolygon
    });
    write_features_to(layer, table, features, fields, &targets, multi, None)
}

/// How the primary key of a new table is written.
pub(crate) struct KeyPlan<'a> {
    /// The name of the key column, for the layer option FID.
    pub column: String,
    /// The table to write: without the attribute when its values are the key. Otherwise the
    /// table itself, not a copy, which would double the memory of a large layer.
    pub table: std::borrow::Cow<'a, Table>,
    /// The key of each feature, when an attribute of whole numbers is the key.
    pub fids: Option<Vec<i64>>,
    /// An attribute of other values that is the key: it stays, and is made unique.
    pub unique: Option<String>,
}

/// Plans the primary key: a new column of numbers, or an attribute whose values are all
/// different and none empty.
pub(crate) fn plan_key<'a>(table: &'a Table, key: Option<&og_engine::io::PrimaryKey>, default: &str) -> Result<KeyPlan<'a>> {
    use og_engine::io::PrimaryKey;
    match key {
        None => Ok(KeyPlan { column: default.to_string(), table: std::borrow::Cow::Borrowed(table), fids: None, unique: None }),
        Some(PrimaryKey::New(name)) => {
            let name = if name.trim().is_empty() { default } else { name.trim() };
            if let Some(bad) = table.fields.iter().find(|f| f.name.eq_ignore_ascii_case(name)) {
                return Err(GbError(format!(
                    "The attribute {} has the name of the new key column. Choose another name for the key, or the attribute as the key.",
                    bad.name
                )));
            }
            Ok(KeyPlan { column: name.to_string(), table: std::borrow::Cow::Borrowed(table), fids: None, unique: None })
        }
        Some(PrimaryKey::Attribute(name)) => {
            let at = table.field_index(name).ok_or_else(|| GbError(format!("There is no attribute {} to be the primary key.", name)))?;
            let mut seen = std::collections::HashSet::new();
            let mut whole = Vec::with_capacity(table.features.len());
            for (i, f) in table.features.iter().enumerate() {
                let v = &f.attrs[at];
                if v.is_null() || v.to_text().trim().is_empty() {
                    return Err(GbError(format!("Row {} has no {}, so it cannot be the primary key.", i + 1, name)));
                }
                if !seen.insert(v.to_text()) {
                    return Err(GbError(format!("{} is {} on more than one row, so it cannot be the primary key.", name, v.to_text())));
                }
                match v {
                    Value::Int(n) => whole.push(Some(*n)),
                    Value::Real(r) if r.fract() == 0.0 && r.abs() < 9e15 => whole.push(Some(*r as i64)),
                    _ => whole.push(None),
                }
            }
            if whole.iter().all(|w| w.is_some()) {
                // Whole numbers are the key itself, in a column of that name.
                let mut t = table.clone();
                t.fields.remove(at);
                for f in t.features.iter_mut() {
                    f.attrs.remove(at);
                }
                Ok(KeyPlan { column: name.clone(), table: std::borrow::Cow::Owned(t), fids: Some(whole.into_iter().flatten().collect()), unique: None })
            } else {
                Ok(KeyPlan { column: default.to_string(), table: std::borrow::Cow::Borrowed(table), fids: None, unique: Some(name.clone()) })
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn write_gpkg(
    table: &Table,
    path: &Path,
    layer: &str,
    sizes: &HashMap<String, FieldSize>,
    append: bool,
    key: Option<&og_engine::io::PrimaryKey>,
    version: Option<&str>,
    notes: &mut Notes,
) -> Result<()> {
    let plan = plan_key(table, key, "fid")?;
    let table = &plan.table;
    let features: Vec<&Feature> = table.features.iter().collect();
    let names = table.field_names();
    if let Some(bad) = names.iter().find(|n| n.eq_ignore_ascii_case(&plan.column) || n.eq_ignore_ascii_case("geom")) {
        return Err(GbError(format!("The attribute {} clashes with a column that GeoPackage creates itself. Rename it with Manage attributes.", bad)));
    }
    let fields = plan_fields(table, &features, names, None, sizes, notes);
    let mut ds = if path.exists() {
        // The file exists: replace only this layer and leave the other layers alone.
        open(path, true, &[])?
    } else {
        match version {
            // VERSION is an option of the driver when the file is made.
            Some(v) => {
                let mut list = gdal::cpl::CslStringList::new();
                list.set_name_value("VERSION", v).map_err(|e| gerr("Cannot set the version", e))?;
                DriverManager::get_driver_by_name("GPKG")
                    .and_then(|d| d.create_with_band_type_with_options::<u8, _>(path, 0, 0, 0, &list))
                    .map_err(|e| gerr(format!("Cannot create {}", path.display()), e))?
            }
            None => DriverManager::get_driver_by_name("GPKG")
                .and_then(|d| d.create_vector_only(path))
                .map_err(|e| gerr(format!("Cannot create {}", path.display()), e))?,
        }
    };
    let mut txn = ds.start_transaction().map_err(|e| gerr("Cannot start writing", e))?;
    let there = append && txn.layer_by_name(layer).is_ok();
    let fid_option = format!("FID={}", plan.column);
    let written = if there {
        if key.is_some_and(|k| !matches!(k, og_engine::io::PrimaryKey::New(n) if n == "fid")) {
            notes.info("the primary key is set when the layer is made, so the layer that was there keeps its own");
        }
        let l = txn.layer_by_name(layer).map_err(|e| gerr(format!("Cannot open the layer {}", layer), e))?;
        append_to_layer(&l, table, &features, &fields, notes)
    } else {
        create_layer_and_write(&mut txn, table, &features, layer, &fields, Shapes::Typed, &["OVERWRITE=YES", &fid_option], plan.fids.as_deref())
    };
    match written {
        Ok(()) => txn.commit().map_err(|e| gerr("Cannot finish writing", e))?,
        Err(e) => {
            let _ = txn.rollback();
            return Err(e);
        }
    }
    if let (Some(u), false) = (&plan.unique, there) {
        // GeoPackage has whole numbers as the key of a layer; other values are kept apart by
        // an index that allows each only once.
        let sql = format!(
            "CREATE UNIQUE INDEX \"{}_{}_key\" ON \"{}\" (\"{}\")",
            layer.replace('"', ""),
            u.replace('"', ""),
            layer.replace('"', "\"\""),
            u.replace('"', "\"\"")
        );
        ds.execute_sql(sql, None, gdal::vector::sql::Dialect::DEFAULT).map_err(|e| gerr(format!("Cannot make {} unique", u), e))?;
        notes.info(format!("{} is not whole numbers, so the key is {} and {} has an index that keeps its values apart", u, plan.column, u));
    }
    ds.flush_cache().map_err(|e| gerr("Cannot save the file", e))?;
    ds.close().map_err(|e| gerr("Cannot close the file", e))
}

/// Writes the table as a GeoJSON file, which holds one layer. A file that is there is
/// replaced. The geometries are written as they are, single and multi side by side, in the
/// coordinate system of the stream.
fn write_geojson(table: &Table, path: &Path, layer: &str, sizes: &HashMap<String, FieldSize>, append: bool, notes: &mut Notes) -> Result<()> {
    let driver = DriverManager::get_driver_by_name("GeoJSON").map_err(|e| gerr("GDAL has no GeoJSON support", e))?;
    let features: Vec<&Feature> = table.features.iter().collect();
    let fields = plan_fields(table, &features, table.field_names(), None, sizes, notes);
    if append && path.exists() {
        // GeoJSON is one text, so the file is read, the features are added after those
        // that are there, and it is written again. The order then stays as it was.
        let there = GdalBackend::new().read(path, &ReadOpts::default(), &mut Notes::default())?;
        if let (Some(a), Some(b)) = (there.crs, table.crs) {
            if a != b {
                return Err(GbError(format!(
                    "{} is in EPSG:{} and the stream in EPSG:{}. Put Reproject before the output to add to it.",
                    path.display(),
                    a,
                    b
                )));
            }
        }
        let added: Vec<String> = table.fields.iter().filter(|f| there.field_index(&f.name).is_none()).map(|f| f.name.clone()).collect();
        if !added.is_empty() && !there.is_empty() {
            notes.info(format!("added {} to the layer", added.join(", ")));
        }
        let both =
            og_engine::nodes::merge_tables(vec![std::sync::Arc::new(there), std::sync::Arc::new(table.clone())], None, "the file and the stream", notes)?;
        return write_geojson(&both, path, layer, sizes, false, notes);
    }
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| GbError(format!("Cannot overwrite {}: {}", path.display(), e)))?;
    }
    // Millimetres in metres, about a centimetre in degrees. More decimals only make the file larger.
    let geographic = table.crs.and_then(|c| SpatialRef::from_epsg(c).ok()).is_none_or(|s| s.is_geographic());
    let precision = format!("COORDINATE_PRECISION={}", if geographic { 7 } else { 3 });
    let mut ds = driver.create_vector_only(path).map_err(|e| gerr(format!("Cannot create {}", path.display()), e))?;
    create_layer_and_write(&mut ds, table, &features, layer, &fields, Shapes::Any, &[&precision], None)?;
    ds.flush_cache().map_err(|e| gerr("Cannot save the file", e))?;
    ds.close().map_err(|e| gerr("Cannot close the file", e))
}

/// Writes the table as FlatGeobuf, one geometry type and a spatial index. A file that is
/// there is replaced; FlatGeobuf cannot be added to, so with append the file is read and
/// written again with the new features after.
fn write_fgb(table: &Table, path: &Path, layer: &str, sizes: &HashMap<String, FieldSize>, append: bool, notes: &mut Notes) -> Result<()> {
    if append && path.exists() {
        let there = GdalBackend::new().read(path, &ReadOpts { crs: table.crs, ..Default::default() }, &mut Notes::default())?;
        let both =
            og_engine::nodes::merge_tables(vec![std::sync::Arc::new(there), std::sync::Arc::new(table.clone())], None, "the file and the stream", notes)?;
        return write_fgb(&both, path, layer, sizes, false, notes);
    }
    let driver = DriverManager::get_driver_by_name("FlatGeobuf").map_err(|e| gerr("GDAL has no FlatGeobuf support", e))?;
    let features: Vec<&Feature> = table.features.iter().collect();
    let fields = plan_fields(table, &features, table.field_names(), None, sizes, notes);
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| GbError(format!("Cannot overwrite {}: {}", path.display(), e)))?;
    }
    let mut ds = driver.create_vector_only(path).map_err(|e| gerr(format!("Cannot create {}", path.display()), e))?;
    create_layer_and_write(&mut ds, table, &features, layer, &fields, Shapes::Typed, &["SPATIAL_INDEX=YES"], None)?;
    ds.flush_cache().map_err(|e| gerr("Cannot save the file", e))?;
    ds.close().map_err(|e| gerr("Cannot close the file", e))
}

/// Field names in a Shapefile: at most ten bytes in the encoding of the file, and unique.
fn shp_names(table: &Table, bytes: &dyn Fn(&str) -> usize, notes: &mut Notes) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut renamed: Vec<String> = Vec::new();
    for f in &table.fields {
        let cut = |limit: usize| -> String {
            let mut s = String::new();
            for c in f.name.chars() {
                let mut next = s.clone();
                next.push(c);
                if bytes(&next) > limit {
                    break;
                }
                s = next;
            }
            s
        };
        let mut name = cut(10);
        let mut k = 1;
        while name.is_empty() || out.iter().any(|x| x.eq_ignore_ascii_case(&name)) {
            let suffix = format!("_{}", k);
            name = cut(10 - suffix.len()) + &suffix;
            k += 1;
        }
        if name != f.name {
            renamed.push(format!("{} → {}", f.name, name));
        }
        out.push(name);
    }
    if !renamed.is_empty() {
        notes.warn(format!("Field names in a Shapefile can have at most ten characters. Shortened: {}.", renamed.join(", ")));
    }
    out
}

fn write_shp(
    table: &Table,
    path: &Path,
    stem: &str,
    encoding: &str,
    sizes: &HashMap<String, FieldSize>,
    append: bool,
    notes: &mut Notes,
) -> Result<Vec<PathBuf>> {
    let enc = gdal_encoding(encoding);
    let single_byte = enc != "UTF-8";
    let bytes = move |s: &str| if single_byte { s.chars().count() } else { s.len() };
    let driver = DriverManager::get_driver_by_name("ESRI Shapefile").map_err(|e| gerr("GDAL has no Shapefile support", e))?;

    // Split by geometry family. Features without geometry go with the first group.
    let mut groups: Vec<(Family, Vec<&Feature>)> = Vec::new();
    let mut no_geom: Vec<&Feature> = Vec::new();
    for f in &table.features {
        match &f.geom {
            None => no_geom.push(f),
            Some(g) => {
                let fam = geom::family(g);
                if fam == Family::Other {
                    return Err(GbError("A Shapefile cannot hold geometry collections. Write to GeoPackage instead.".into()));
                }
                match groups.iter_mut().find(|x| x.0 == fam) {
                    Some(grp) => grp.1.push(f),
                    None => groups.push((fam, vec![f])),
                }
            }
        }
    }
    groups.sort_by_key(|g| g.0);
    if groups.is_empty() {
        groups.push((Family::Other, Vec::new()));
    }
    groups[0].1.extend(no_geom);
    let split = groups.len() > 1;
    if split {
        notes.warn(format!("A Shapefile holds one geometry type, so the stream was split into {} files.", groups.len()));
    }
    let names = shp_names(table, &bytes, notes);
    let enc_opt = format!("ENCODING={}", enc);
    let mut files = Vec::new();
    for (fam, features) in &groups {
        let suffix = match fam {
            _ if !split => "",
            Family::Point => "_point",
            Family::Line => "_line",
            _ => "_area",
        };
        let name = format!("{}{}", stem, suffix);
        let file = path.with_file_name(format!("{}.shp", name));
        let fields = plan_fields(table, features, names.clone(), Some(&bytes), sizes, notes);
        let there = if file.exists() { Some(file.clone()) } else { Some(file.with_extension("dbf")).filter(|d| d.exists()) };
        if let (true, Some(existing)) = (append, there) {
            let ds = open(&existing, true, &[format!("ENCODING={}", enc)])?;
            {
                let l = ds.layer(0).map_err(|e| gerr(format!("Cannot open {}", existing.display()), e))?;
                append_to_layer(&l, table, features, &fields, notes)?;
            }
            ds.close().map_err(|e| gerr("Cannot close the file", e))?;
            files.push(existing);
            continue;
        }
        if file.exists() || file.with_extension("dbf").exists() {
            // Removes .shp, .shx, .dbf, .prj and .cpg from an earlier run.
            driver.delete(&file).map_err(|e| gerr(format!("Cannot overwrite {}", file.display()), e))?;
        }
        let mut ds = driver.create_vector_only(&file).map_err(|e| gerr(format!("Cannot create {}", file.display()), e))?;
        create_layer_and_write(&mut ds, table, features, &name, &fields, Shapes::Shapefile, &[&enc_opt], None)?;
        ds.flush_cache().map_err(|e| gerr("Cannot save the file", e))?;
        ds.close().map_err(|e| gerr("Cannot close the file", e))?;
        // A table without geometry becomes just a .dbf.
        files.push(if file.exists() { file } else { file.with_extension("dbf") });
    }
    Ok(files)
}

/// The EPSG coordinate systems in the database of PROJ, read once.
pub fn crs_list() -> &'static [og_engine::io::CrsEntry] {
    static LIST: std::sync::OnceLock<Vec<og_engine::io::CrsEntry>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        use gdal_sys::OSRCRSType::*;
        let text = |p: *mut std::ffi::c_char| if p.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned() };
        let auth = std::ffi::CString::new("EPSG").expect("no nul");
        let mut n: std::ffi::c_int = 0;
        // SAFETY: the list is read as GDAL describes it, and freed by GDAL once it is copied.
        let list = unsafe { gdal_sys::OSRGetCRSInfoListFromDatabase(auth.as_ptr(), std::ptr::null(), &mut n) };
        if list.is_null() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(n.max(0) as usize);
        for i in 0..n.max(0) as usize {
            let info = unsafe { &**list.add(i) };
            let kind = match info.eType {
                OSR_CRS_TYPE_PROJECTED => "projected",
                OSR_CRS_TYPE_GEOGRAPHIC_2D => "geographic",
                OSR_CRS_TYPE_COMPOUND => "compound",
                _ => continue,
            };
            if info.bDeprecated != 0 {
                continue;
            }
            let Ok(code) = text(info.pszCode).parse::<u32>() else { continue };
            out.push(og_engine::io::CrsEntry { code, name: text(info.pszName), kind, area: text(info.pszAreaName) });
        }
        unsafe { gdal_sys::OSRDestroyCRSInfoList(list) };
        out.sort_by_key(|c| c.code);
        // PROJ can list a code twice, from two sources; one is enough.
        out.dedup_by_key(|c| c.code);
        out
    })
}

#[cfg(test)]
mod url_tests {
    #[test]
    fn a_file_without_a_name_gets_its_ending_from_its_kind_or_its_first_bytes() {
        let u = "http://localhost:8080/otp/traveltime/surface?location=58.39,13.85";
        assert_eq!(super::download_name(u, None, Some("image/tiff")), "surface.tif");
        assert_eq!(super::download_name(u, None, Some("image/png")), "surface.png");
        assert_eq!(super::download_name(u, None, None), "surface");
        assert_eq!(super::sniff_extension(b"II*\0\x08\0\0\0"), Some("tif"));
        assert_eq!(super::sniff_extension(b"MM\0*"), Some("tif"));
        assert_eq!(super::sniff_extension(b"PK\x03\x04...."), Some("zip"));
        assert_eq!(super::sniff_extension(b"{\"type\":"), None);
    }

    #[test]
    fn client_certificates_are_read_from_pem_and_pfx() {
        // Made for the tests with openssl: a self-signed certificate and its key, as one .pem
        // and as a .pfx with the password "secret".
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/certificates");
        let at = |f: &str| dir.join(f).to_string_lossy().into_owned();
        assert!(super::client_certificate(&at("client.pem"), "").is_ok());
        assert!(super::client_certificate(&at("client.pfx"), "secret").is_ok());
        let wrong = super::client_certificate(&at("client.pfx"), "nope").err().unwrap().0;
        assert!(wrong.contains("Is the password right?"), "{}", wrong);
        let half = super::client_certificate(&at("only_certificate.pem"), "").err().unwrap().0;
        assert!(half.contains("not its key"), "{}", half);
        assert!(super::agent_for(Some((&at("client.pfx"), "secret"))).is_ok());
    }

    #[test]
    fn letters_spaces_and_brackets_of_an_address_are_escaped() {
        assert_eq!(
            super::escape_url("https://x.se/v8/isolines?q=Borås torg&range[type]=time&a=%C3%A5"),
            "https://x.se/v8/isolines?q=Bor%C3%A5s%20torg&range%5Btype%5D=time&a=%C3%A5"
        );
        assert_eq!(super::escape_url("https://x.se/a/b?c=1#frag[1]"), "https://x.se/a/b?c=1#frag[1]");
    }
}

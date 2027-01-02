//! The parameter form for the selected node. The fields are built from the description of the node type.

use crate::graph::{self, GNode};
use crate::sources::{guess_pattern, Layers};
use crate::theme::{self, Palette};
use eframe::egui::{self, RichText, TextEdit, Ui};
use og_engine::expr;
use og_engine::model::{parse_crs, KNOWN_CRS};
use og_engine::nodes::{is_url, source_ext, writer_file, ParamKind, ParamSpec, Sources, WRITER_FORMATS};
use serde_json::Value as Json;
use std::path::{Path, PathBuf};

mod layers;
mod lists;
mod tables;
use layers::*;
pub(crate) use layers::{colour_button, colour_code, parse_colour_code};
use lists::*;
use tables::*;

pub struct ParamCtx<'a> {
    pub pal: Palette,
    /// The attributes that came in on a given input port in the latest run.
    pub fields: &'a dyn Fn(&str) -> Vec<String>,
    /// The same attributes with the name of the type of each.
    pub field_types: &'a dyn Fn(&str) -> Vec<(String, &'static str)>,
    /// The folder that relative paths start from.
    pub base_dir: &'a Path,
    /// Whether chosen files are stored relative to that folder. False until the workspace
    /// has been saved, since the folder is then only where the program happened to start.
    pub relative: bool,
    /// For a reader: the files its path stands for, when that can be told.
    pub sources: Option<&'a Result<Sources, String>>,
    /// For a reader of one file: the layers in that file.
    pub layers: Option<&'a Layers>,
    /// The values of an attribute on an input port in the latest run, without repeats and in
    /// the order they come: (port, attribute) → values. At most a hundred.
    pub values: &'a dyn Fn(&str, &str) -> Vec<String>,
    /// The variables of the model, put in place of $(name) before an expression is checked.
    pub variables: &'a [og_engine::Variable],
    /// The connections into an input port of the node: (where from, as "node:port", and the
    /// name to show), in the order they were made.
    pub connections: &'a dyn Fn(&str) -> Vec<(String, String)>,
    /// What an expression gives for the first feature on an input port in the latest run,
    /// as text to show, or None when nothing has run.
    pub preview: &'a dyn Fn(&str, &str) -> Option<String>,
    /// The names of the database connections in the settings.
    pub db_connections: &'a [String],
    pub api_connections: &'a [String],
    /// Every coordinate system PROJ knows, to search among.
    pub crs_list: &'a [og_engine::io::CrsEntry],
    /// The attributes of what an output port gave in the latest run, by "node:port", each
    /// with whether it is a number.
    pub stream_fields: &'a dyn Fn(&str) -> Vec<(String, bool)>,
    /// What the raster of an output port in the latest run holds, by "node:port": None for a
    /// stream of features, or one that has not run.
    pub stream_raster: &'a dyn Fn(&str) -> Option<og_engine::rasterlook::RasterInfo>,
    /// Whether expressions get suggestions while they are written.
    pub suggest: bool,
    /// Whether the help of every setting is shown under it, not only when the pointer is on it.
    pub hints_always: bool,
    /// When the latest run that is shown ended, as a time to show.
    pub ran_at: Option<String>,
    /// The classes of the points on an input port in the latest run, with how many of each.
    pub classes: &'a dyn Fn(&str) -> Vec<(i64, u64)>,
}

/// What a form changed.
#[derive(Default, Clone, Copy)]
pub struct Edited {
    /// Something that the workspace file holds.
    pub any: bool,
    /// Something that changes what a run gives.
    pub run: bool,
    /// The PostGIS button of an input was clicked: the window for the database is to open.
    pub postgis: bool,
    /// The settings are to open, to add or change a database connection.
    pub open_settings: bool,
    /// The rectangle of a download is to be chosen on the map.
    pub pick_area: bool,
    /// The server, database, user and password written in the node are to become a
    /// connection in the settings, which the node then names.
    pub save_connection: bool,
    /// The model inside a tool is to be opened on the canvas.
    pub open_tool: bool,
    /// A tool is to be unpacked into the nodes it is made of.
    pub unpack_tool: bool,
}

/// What the error of a node points at, so that a button under it can lead there.
#[derive(Debug, Clone, PartialEq)]
pub enum Fix {
    /// A database connection (api false) or an API connection in the settings, by its name.
    Connection { api: bool, name: String },
    /// A setting of the node, by its key, with the label it has in the form.
    Setting { key: &'static str, label: &'static str },
}

/// What an error of a node is most likely about: the connection it names, a file whose path
/// is wrong, or a setting the error speaks of, an empty one first. None when it tells nothing.
pub fn fix_for(node: &GNode, error: &str) -> Option<Fix> {
    let ty = node.ty()?;
    let low = error.to_lowercase();
    let value = |k: &str| node.params.get(k).map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string)).unwrap_or_default().trim().to_string();
    let shown = |s: &ParamSpec| relevant(node, s, None, false, Path::new(""));
    // A connection: a failure to reach it or to be let in.
    for spec in ty.params.iter().filter(|s| shown(s)) {
        let api = match spec.kind {
            ParamKind::Connection => false,
            ParamKind::ApiConnection => true,
            _ => continue,
        };
        let name = value(spec.key);
        let words: &[&str] = if api {
            &["401", "403", "unauthor", "forbidden", "token", "api key", "the key", "connection", "credential", "password", "sign in", "log in"]
        } else {
            &["password", "authenticat", "connect", "database", "server", "role ", "login", "refused", "timed out", "host"]
        };
        if !name.is_empty() && (low.contains(&name.to_lowercase()) || words.iter().any(|w| low.contains(w))) {
            return Some(Fix::Connection { api, name });
        }
        if name.is_empty() && low.contains("connection") {
            return Some(Fix::Setting { key: spec.key, label: spec.label });
        }
    }
    // A file or a folder that cannot be found, read or written.
    let file_words = [
        "cannot read",
        "cannot open",
        "cannot write",
        "cannot create",
        "no such file",
        "not found",
        "does not exist",
        "is not a file",
        "no file",
        "permission",
        "access is denied",
        "write the path",
        "choose a file",
        "say where",
    ];
    for spec in ty.params.iter().filter(|s| shown(s) && matches!(s.kind, ParamKind::FileOpen | ParamKind::FileSave | ParamKind::Source)) {
        let v = value(spec.key);
        let named = !v.is_empty() && (error.contains(&v) || Path::new(&v).file_name().is_some_and(|f| error.contains(&*f.to_string_lossy())));
        if named || (file_words.iter().any(|w| low.contains(w)) && (v.is_empty() || !low.contains("http"))) {
            return Some(Fix::Setting { key: spec.key, label: spec.label });
        }
    }
    // A setting the error speaks of by its label, such as "Choose the attribute with the
    // population": an empty one first.
    let named: Vec<&ParamSpec> = ty
        .params
        .iter()
        .filter(|s| shown(s) && s.label.chars().count() > 3 && !matches!(s.kind, ParamKind::Files | ParamKind::Model) && low.contains(&s.label.to_lowercase()))
        .collect();
    named.iter().find(|s| value(s.key).is_empty()).or(named.first()).map(|s| Fix::Setting { key: s.key, label: s.label })
}

fn focus_id() -> egui::Id {
    egui::Id::new("focus-setting")
}

/// Marks a setting of a node in its form for a moment, and scrolls the form to it.
pub fn focus_setting(ctx: &egui::Context, node_id: &str, key: &str) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(focus_id(), (node_id.to_string(), key.to_string(), now, false)));
}

/// The file extensions of formats that keep their data in sheets.
pub fn is_spreadsheet(ext: &str) -> bool {
    matches!(ext, "xlsx" | "xlsm" | "ods" | "xls")
}

/// The files a reader of a folder stands for. `None` for a reader of one file.
fn folder_of<'a>(cx: &'a ParamCtx) -> Option<&'a Sources> {
    cx.sources.and_then(|s| s.as_ref().ok()).filter(|s| s.is_many())
}

/// The kind of file a reader or writer handles, as a lower case extension. For a folder
/// it is taken from the filter.
fn format_of(node: &GNode, folder: Option<&Sources>) -> String {
    let path = node.params.get("path").and_then(|v| v.as_str()).unwrap_or("");
    if node.kind == "Writer" {
        // A writer that has been told a format writes that, whatever the name says.
        return ext_of(&writer_file(path, node.params.get("format").and_then(|v| v.as_str())));
    }
    match folder.and_then(|s| s.folder.as_ref()) {
        Some((_, patterns)) => patterns.iter().map(|p| ext_of(p)).find(|e| !e.is_empty() && !e.contains('*')).unwrap_or_default(),
        None => source_ext(path),
    }
}

fn get(node: &GNode, spec: &ParamSpec) -> String {
    match node.params.get(spec.key) {
        Some(Json::String(s)) => s.clone(),
        Some(Json::Number(n)) => n.to_string(),
        Some(Json::Bool(b)) => b.to_string(),
        Some(Json::Array(a)) => a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", "),
        _ => spec.default.to_string(),
    }
}

fn set(node: &mut GNode, spec: &ParamSpec, value: String) {
    if value.is_empty() || value == spec.default {
        node.params.remove(spec.key);
    } else {
        node.params.insert(spec.key.to_string(), Json::String(value));
    }
}

fn ext_of(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Should the field be shown, given what the node points to? Readers and writers have
/// fields that only apply to some formats, and a reader has some that only apply to folders.
fn relevant(node: &GNode, spec: &ParamSpec, folder: Option<&Sources>, has_layers: bool, base: &Path) -> bool {
    let (reader, writer) = (node.kind == "Reader", node.kind == "Writer");
    if !reader && !writer {
        // The start position only matters when the characters are taken from a position,
        // and the text for other values when that is what they get.
        let param = |k: &str| node.params.get(k).and_then(|v| v.as_str()).map(str::to_string);
        // A value ticked among several, stored as a list or as text.
        let list_has = |k: &str, v: &str| match node.params.get(k) {
            Some(serde_json::Value::Array(a)) => a.iter().any(|x| x.as_str() == Some(v)),
            Some(serde_json::Value::String(s)) => s.split([',', '\n']).any(|x| x.trim() == v),
            _ => false,
        };
        return match (node.kind.as_str(), spec.key) {
            ("SubstringExtractor", "start") => param("part").as_deref() == Some("middle"),
            ("PointInterpolator", "neighbours") => matches!(param("method").as_deref(), Some("idw" | "kriging" | "spline")),
            ("PointInterpolator", "power") => param("method").as_deref() == Some("idw"),
            ("PointInterpolator", "smoothing") => param("method").as_deref() == Some("spline"),
            ("PointInterpolator", "variogram") => param("method").as_deref() == Some("kriging"),
            ("Bufferer", "side" | "corners") => param("dimension").as_deref() != Some("3d"),
            ("CoordinateExtractor", "letters" | "letter_first" | "primes" | "comma" | "pad") => matches!(param("write_as").as_deref(), Some("dms" | "dm")),
            ("Tester", "test") => param("mode").as_deref() != Some("cases"),
            ("Tester", "cases") => param("mode").as_deref() == Some("cases"),
            ("FeatureMerger", "similarity" | "sure" | "leave_out" | "similarity_name") => param("key_match").as_deref() == Some("similar"),
            ("AttributeValidator", "codes") => param("coded").is_some_and(|c| !c.trim().is_empty()),
            ("ValueMapper", "default") => param("otherwise").as_deref() == Some("text"),
            ("TerrainAnalyzer", "radius") => param("measure").as_deref() == Some("tpi"),
            ("CustomTool", "each_by") => param("loop").as_deref() == Some("each"),
            ("JsonBuilder", "gather_by") => param("gather").as_deref() == Some("group"),
            ("JsonBuilder", "list_name") => param("gather").is_some_and(|g| g != "each"),
            ("StringConcatenator", "fixed") => node.params.get("attributes").is_some_and(|v| match v {
                serde_json::Value::Array(a) => a.iter().any(|x| x.as_str().is_some_and(|t| t.trim().starts_with('\''))),
                serde_json::Value::String(t) => t.contains('\''),
                _ => false,
            }),
            ("LineLengthInAreas", "layout") => node.params.get("group_by").is_some_and(|v| match v {
                serde_json::Value::Array(a) => !a.is_empty(),
                serde_json::Value::String(t) => !t.trim().is_empty(),
                _ => false,
            }),
            ("CustomTool", "times") => param("loop").as_deref() == Some("repeat"),
            ("PointCloudFilter", "height_of") => param("zmin").is_some_and(|v| !v.is_empty()) || param("zmax").is_some_and(|v| !v.is_empty()),
            // The settings of the connection that models before 0.63 kept in the node are shown
            // only while such a model has them and names no connection.
            ("PostgisReader" | "PostgisWriter", "host" | "port" | "database" | "user" | "password") => {
                param("connection").is_none_or(|c| c.is_empty())
                    && ["host", "database", "user", "password"].iter().any(|k| param(k).is_some_and(|v| !v.is_empty()))
            }
            ("SceneRenderer", "sun_azimuth" | "sun_altitude") => !matches!(param("sun").as_deref(), Some("date" | "study" | "day")),
            ("SceneRenderer", "study_dates" | "study_from" | "study_to") => param("sun").as_deref() == Some("study"),
            ("SceneRenderer", "study_every" | "study_folder" | "gif") => matches!(param("sun").as_deref(), Some("study" | "day")),
            ("Extruder", "colour_ramp" | "colour_scale") => param("colour_by").is_some_and(|v| !v.trim().is_empty()),
            ("SceneRenderer", "wind_from") => param("wind").is_some_and(|v| v.trim().parse::<f64>().is_ok_and(|f| f > 0.0)),
            ("SceneRenderer", "background_colour") => param("background").as_deref() == Some("colour"),
            ("Clipper", "attributes" | "prefix") => param("each").as_deref() == Some("each"),
            ("TerrainRenderer", "background_colour") => param("background").as_deref() == Some("colour"),
            ("SceneRenderer", "fog_height") => param("fog").is_some_and(|v| v.trim().parse::<f64>().is_ok_and(|f| f > 0.0)),
            ("SceneRenderer", "names_height") => param("names_by").is_some_and(|v| !v.trim().is_empty()),
            ("SceneRenderer", "elevation" | "projection" | "fov") => param("camera").is_none_or(|c| c.is_empty()),
            ("MapRenderer", "width") => !matches!(param("size_as").as_deref(), Some("print" | "scale")),
            ("MapRenderer", "map_scale" | "paper") => param("size_as").as_deref() == Some("scale"),
            (
                "MapRenderer",
                "title_place" | "title_fill" | "title_line" | "title_font" | "title_size" | "title_colour" | "title_bold" | "subtitle_size" | "subtitle_colour",
            ) => ["title", "subtitle"].iter().any(|k| param(k).is_some_and(|v| !v.trim().is_empty())),
            ("MapRenderer", "title_border") => param("title_line").is_some_and(|v| !v.trim().is_empty()),
            ("MapRenderer", "logo_corner" | "logo_size") => param("logo").is_some_and(|v| !v.trim().is_empty()),
            ("MapRenderer", "globe_lat" | "globe_lon" | "globe_grid" | "globe_sea" | "globe_shade") => param("projection").as_deref() == Some("globe"),
            ("MapRenderer", "inset_corner" | "inset_size") => param("inset").is_some_and(|v| !v.trim().is_empty()),
            ("MapRenderer", "focus_fade" | "focus_colour") => ["focus", "atlas_by"].iter().any(|k| param(k).is_some_and(|v| !v.trim().is_empty())),
            ("MapRenderer", "notes_size" | "notes_fill" | "notes_line") => param("notes").is_some_and(|v| !v.trim().is_empty()),
            ("MapRenderer", "legend_columns" | "legend_fill" | "legend_line" | "legend_size") => param("legend").is_some_and(|v| v != "none"),
            ("MapRenderer", "scale_style" | "scale_parts" | "scale_unit" | "scale_number") => param("scale_bar").is_some_and(|v| !v.is_empty() && v != "none"),
            ("MapRenderer", "north_style") => param("north_arrow").is_some_and(|v| !v.is_empty() && v != "none"),
            ("MapRenderer", "index_list") => param("index_grid").is_some_and(|v| v.trim().parse::<usize>().is_ok_and(|n| n > 0)),
            ("MapRenderer", "index_list_of" | "index_list_title") => matches!(param("index_list").as_deref(), Some("beside" | "under")),
            ("MapRenderer", "focus_effect" | "focus_rest" | "focus_line" | "focus_line_width") => param("focus").is_some_and(|v| !v.trim().is_empty()),
            ("MapRenderer", "multiples_columns" | "multiples_order") => param("multiples_by").is_some_and(|v| !v.trim().is_empty()),
            ("MapRenderer", "grid_every") => !matches!(param("grid").as_deref(), None | Some("none") | Some("") | Some("sheets")),
            ("MapRenderer", "grid_frame") => param("grid").as_deref() == Some("degrees"),
            ("MapRenderer", "grid_degrees_as") => param("grid").as_deref() == Some("degrees"),
            ("MapRenderer", "profile_corner" | "profile_title" | "profile_places" | "profile_rocks" | "profile_size") => {
                param("profile_from").is_some_and(|v| !v.trim().is_empty())
            }
            (
                "MapRenderer",
                "overview_size"
                | "overview_zoom"
                | "overview_fill"
                | "overview_line"
                | "overview_frame"
                | "overview_mark"
                | "overview_focus"
                | "overview_focus_fill",
            ) => !matches!(param("overview").as_deref(), None | Some("none") | Some("")),
            ("MapRenderer", "print_mm") => param("size_as").as_deref() == Some("print"),
            ("MapRenderer", "print_dpi") => matches!(param("size_as").as_deref(), Some("print" | "scale")),
            ("MapRenderer", "background_colour") => param("background").as_deref() == Some("colour"),
            ("MapRenderer", "basemap") => param("background").as_deref() == Some("map"),
            ("MapRenderer", "basemap_own") => param("background").as_deref() == Some("map") && param("basemap").as_deref() == Some("own"),
            ("MapRenderer", "background_picture" | "background_crs") => param("background").as_deref() == Some("picture"),
            ("MapRenderer", "background_fade") => matches!(param("background").as_deref(), Some("map" | "picture")),
            ("SceneRenderer", "water_level" | "waves") => param("water").is_some_and(|w| w != "none"),
            ("DioramaMaker", k) if k.starts_with("colour_") => param("theme").as_deref() == Some("own"),
            // The primary key is for a new table, and rows updated by a key make the table the
            // first time too, when it is not there: so it shows in every mode.
            ("PostgisWriter", "key_name") => param("key").as_deref() != Some("attribute"),
            ("PostgisWriter", "key_attribute") => param("key").as_deref() == Some("attribute"),
            ("PostgisWriter", "commit_rows") => param("mode").as_deref() != Some("update") && param("commit").as_deref() == Some("every"),
            ("PostgisWriter", "update_key" | "delete_missing") => param("mode").as_deref() == Some("update"),
            // An update is one transaction.
            ("PostgisWriter", "commit") => param("mode").as_deref() != Some("update"),
            ("LayeredPdfWriter", "pdf_width" | "pdf_height") => param("pdf_size").as_deref() == Some("custom"),
            ("QgisProjectWriter" | "WebMapWriter", "basemap_own") => param("basemap").as_deref() == Some("own"),
            ("SceneRenderer", "focus") => param("blur").is_some_and(|b| b.trim().parse::<f64>().is_ok_and(|v| v > 0.0)),
            // Ready rules of the road take the place of the conditions and speeds of one's own.
            ("ShortestRoute" | "ServiceAreas" | "NetworkAllocation" | "LocationChooser", "mode" | "avoid") => param("rules").is_some_and(|r| r != "own"),
            ("ShortestRoute" | "ServiceAreas" | "NetworkAllocation" | "LocationChooser", "speed" | "speed_against" | "along" | "against") => {
                param("rules").is_none_or(|r| r == "own")
            }
            // A cost of one's own, in place of the length or the time.
            ("ShortestRoute" | "ServiceAreas" | "NetworkAllocation" | "LocationChooser", "own_cost" | "own_cost_against") => {
                param("cost").as_deref() == Some("own")
            }
            ("HttpCaller", "folder") => param("answer_as").as_deref() == Some("file"),
            ("SpatialJoiner", "distance") => param("relation").as_deref() == Some("near"),
            ("SpatialJoiner", "numbers") => param("mode").as_deref() == Some("summary"),
            ("SpatialJoiner", "count") => matches!(param("mode").as_deref(), Some("summary" | "count")),
            // Counted only takes no attributes.
            ("SpatialJoiner", "attributes" | "prefix") => param("mode").as_deref() != Some("count"),
            ("BoundingBoxReplacer", "group_by" | "count") => param("for").as_deref() == Some("together"),
            ("AreaCalculator", "name" | "unit") => param("what").as_deref() != Some("length"),
            ("AreaCalculator", "length_name" | "length_unit") => matches!(param("what").as_deref(), Some("length" | "both")),
            ("RasterSampler", "name" | "method") => param("areas").as_deref() != Some("stats"),
            ("RasterSampler", "stats" | "classes" | "prefix") => param("areas").as_deref() == Some("stats"),
            ("LineSplitter", "areas") => param("at").as_deref() == Some("corners"),
            ("LineSplitter", "tolerance") => !matches!(param("at").as_deref(), Some("corners" | "length" | "parts")),
            ("LineSplitter", "length") => param("at").as_deref() == Some("length"),
            ("LineSplitter", "pieces") => param("at").as_deref() == Some("parts"),
            // All the values are taken when no path is given.
            ("JsonExtractor", "lists" | "prefix" | "keep") => node.params.get("paths").and_then(|v| v.as_array()).is_none_or(|a| a.is_empty()),
            ("ConvexHuller" | "ConcaveHuller", "group_by" | "count") => param("for").as_deref() != Some("each"),
            ("HttpCaller", "response" | "status" | "paging" | "parallel" | "body" | "content_type" | "per_second" | "as_features")
                if param("answer_as").as_deref() == Some("file") =>
            {
                false
            }
            ("HttpCaller", "next_path") => param("paging").as_deref() == Some("next"),
            ("HttpCaller", "cursor_path") => param("paging").as_deref() == Some("cursor"),
            ("HttpCaller", "page_param") => matches!(param("paging").as_deref(), Some("offset" | "page" | "cursor")),
            ("HttpCaller", "size_param" | "page_size") => matches!(param("paging").as_deref(), Some("offset" | "page" | "cursor")),
            ("HttpCaller", "start") => matches!(param("paging").as_deref(), Some("offset" | "page")),
            ("HttpCaller", "items_path") => matches!(param("paging").as_deref(), Some("offset" | "page")) || param("as_features").as_deref() == Some("yes"),
            ("HttpCaller", "max_pages") => matches!(param("paging").as_deref(), Some("next" | "offset" | "page" | "cursor")),
            ("SceneRenderer", "date") => matches!(param("sun").as_deref(), Some("date" | "day")),
            ("SceneRenderer", "time") => param("sun").as_deref() == Some("date"),
            ("SceneRenderer", "clock") => matches!(param("sun").as_deref(), Some("date" | "study" | "day")),
            ("Rotator", "x" | "y") => param("around").as_deref() == Some("point"),
            ("ZipWriter", "names") => param("outputs").as_deref() == Some("named"),
            // Each product of Fetch geodata has the settings of its kind.
            ("GeodataFetcher", "cell_size" | "year") => {
                matches!(param("product").as_deref().unwrap_or("lm_heights"), "lm_heights" | "lm_photo" | "lm_nmk50" | "lm_nmk250")
            }
            ("GeodataFetcher", "layers") => param("product").is_some_and(|p| p == "lm_addresses" || p == "lm_divisions" || p.starts_with("lm_topo")),
            ("GeodataFetcher", "las_classes" | "las_every" | "las_spacing" | "max_points") => param("product").as_deref() == Some("lm_laser_forest"),
            ("HttpCaller", "body" | "content_type") => param("method").is_some_and(|m| matches!(m.as_str(), "POST" | "PUT" | "PATCH")),
            ("Classifier", "ranges" | "otherwise") => param("method").as_deref() == Some("ranges"),
            ("Classifier", "label_name" | "decimals") => param("method").as_deref() != Some("ranges"),
            // A count has nothing to put together, and the second colour needs bars to colour.
            ("ChartDrawer", key) => {
                let kind = param("kind").unwrap_or_else(|| "bars".into());
                let k = kind.as_str();
                let facet = param("facet").is_some_and(|v| !v.trim().is_empty());
                let bars = k == "bars";
                match key {
                    "x" => matches!(k, "lines" | "scatter"),
                    "series" => matches!(k, "lines" | "scatter" | "stacked" | "grouped" | "pyramid"),
                    "parts_colours" => {
                        matches!(k, "lines" | "scatter" | "stacked" | "grouped" | "pyramid") && param("series").is_some_and(|v| !v.trim().is_empty())
                    }
                    "own_colours" => {
                        matches!(k, "lines" | "scatter" | "stacked" | "grouped" | "pyramid")
                            && param("series").is_some_and(|v| !v.trim().is_empty())
                            && param("parts_colours").as_deref() == Some("own")
                    }
                    "from_zero" | "markers" => k == "lines",
                    "free_scales" => facet,
                    "bins" => k == "histogram",
                    "trend" => k == "scatter",
                    "percent" => k == "stacked",
                    "x_title" => matches!(k, "histogram" | "scatter"),
                    "category" => matches!(k, "bars" | "box" | "stacked" | "grouped" | "pyramid"),
                    "combine" => param("value").is_some_and(|v| !v.trim().is_empty()) && matches!(k, "bars" | "lines" | "stacked" | "grouped" | "pyramid"),
                    "sort" => matches!(k, "bars" | "box" | "stacked" | "grouped"),
                    "unit" | "decimals" | "format" => true,
                    "limit" | "mean" | "orientation" | "label_angle" | "labels" | "highlight" => bars && !facet,
                    "accent" => {
                        bars && !facet
                            && node.params.get("highlight").is_some_and(|v| match v {
                                serde_json::Value::Array(a) => !a.is_empty(),
                                serde_json::Value::String(s) => !s.trim().is_empty(),
                                _ => false,
                            })
                    }
                    "html" => bars && !facet,
                    _ => true,
                }
            }
            ("Classifier", "breaks") => param("method").as_deref() == Some("manual"),
            ("Classifier", "classes") => !matches!(param("method").as_deref(), Some("manual" | "ranges")),
            ("RunningStatistics", "window") => list_has("what", "moving"),
            ("StatisticsCalculator", "weight") => list_has("more", "weighted_mean"),
            ("ChangeOverTime", "base") => list_has("what", "index") || list_has("what", "growth"),
            ("RateCalculator", "age" | "standard_age" | "standard_population") => param("area").is_some_and(|v| !v.trim().is_empty()),
            _ => true,
        };
    }
    let path = node.params.get("path").and_then(|v| v.as_str()).unwrap_or("");
    let web = reader && is_url(path);
    // A tileset of 3D Tiles has settings of its own, and few of the others apply.
    let web_as = node.params.get("web_as").and_then(|v| v.as_str());
    if reader && !path.is_empty() && og_engine::nodes::is_tileset(path, web_as) {
        let detail = node.params.get("tiles_detail").and_then(|v| v.as_str());
        return match spec.key {
            "path" | "tiles_detail" | "tiles_most" | "tiles_crs" | "tiles_dz" | "within" => true,
            "tiles_error" => detail == Some("error"),
            "web_as" | "connection" => web,
            "min_x" | "min_y" | "max_x" | "max_y" | "within_crs" => node.params.get("within").and_then(|v| v.as_str()) == Some("rectangle"),
            _ => false,
        };
    }
    // Vector tiles from the web, by an address with {z}/{x}/{y}.
    if reader && !path.is_empty() && og_engine::nodes::vector_tiles::is_template(path, web_as) {
        return match spec.key {
            "path" | "vt_zoom" | "vt_pieces" | "tiles_most" | "layer" | "layer_attr" | "web_as" | "connection" => true,
            "within" => true,
            "min_x" | "min_y" | "max_x" | "max_y" | "within_crs" => node.params.get("within").and_then(|v| v.as_str()) == Some("rectangle"),
            _ => false,
        };
    }
    // A coverage service, read as a raster within a rectangle.
    if web && og_engine::nodes::service_name(path, web_as).is_some_and(|n| n.starts_with("WCS:")) {
        let as_grid = node.params.get("raster_as").and_then(|v| v.as_str()) == Some("grid");
        return match spec.key {
            "path" | "web_as" | "connection" | "layer" | "raster_as" | "within" | "crs" | "limit" => true,
            "cell_size" => as_grid,
            "min_x" | "min_y" | "max_x" | "max_y" | "within_crs" => node.params.get("within").and_then(|v| v.as_str()) == Some("rectangle"),
            _ => false,
        };
    }
    if spec.key.starts_with("tiles_") {
        return false;
    }
    let ext = format_of(node, folder);
    let text = matches!(ext.as_str(), "csv" | "txt" | "tsv");
    // A raster, or rasters in a zip file chosen by File in the zip.
    let zipped = node.params.get("zip_file").and_then(|v| v.as_str()).unwrap_or("");
    let raster = og_engine::io::is_raster(&ext) || (ext == "zip" && og_engine::io::is_raster(&og_engine::nodes::source_ext(zipped)));
    // A Google sheet has sheets, as a workbook does.
    let google = og_engine::gsheets::is_sheet(path) || node.params.get("format").and_then(|v| v.as_str()) == Some("gsheet");
    let sheets = is_spreadsheet(&ext) || google;
    let layered = has_layers || sheets || matches!(ext.as_str(), "gpkg" | "gdb" | "sqlite" | "db" | "duckdb" | "ddb");
    let filled = |key: &str| node.params.get(key).and_then(|v| v.as_str()).is_some_and(|v| !v.trim().is_empty());
    // A picture has neither attributes nor anything to add to.
    let image = writer && og_engine::nodes::is_image_format(&ext);
    let walk = node.params.get("format").and_then(|v| v.as_str()) == Some("walk");
    let ar = node.params.get("format").and_then(|v| v.as_str()) == Some("ar");
    let full = base.join(path);
    let tiles_file = matches!(ext.as_str(), "mbtiles" | "pmtiles") || (reader && og_engine::nodes::vector_tiles::is_tile_folder(&full));
    match spec.key {
        "vt_zoom" | "vt_pieces" => reader && tiles_file,
        "duckdb_sql" => reader && matches!(ext.as_str(), "duckdb" | "ddb" | "parquet" | "geoparquet"),
        // Also for a folder of zip files, with a filter such as *.zip.
        "zip_file" => reader && (ext == "zip" || path.to_lowercase().ends_with(".zip") || og_engine::nodes::source_ext(path) == "zip"),
        "mode" if writer => true,
        "mode" | "fields" => {
            !image
                && !matches!(ext.as_str(), "obj" | "glb" | "gml")
                && !matches!(node.params.get("format").and_then(|v| v.as_str()), Some("3dtiles" | "walk" | "ar"))
        }
        "pdf_size" | "pdf_orientation" | "pdf_margin" | "pdf_title" | "pdf_compress" | "pdf_as" => writer && ext == "pdf",
        "pdf_width" | "pdf_height" => writer && ext == "pdf" && node.params.get("pdf_size").and_then(|v| v.as_str()) == Some("custom"),
        "pdf_dpi" => writer && ext == "pdf" && node.params.get("pdf_size").and_then(|v| v.as_str()) == Some("fit"),
        "pdf_quality" => writer && ext == "pdf" && node.params.get("pdf_compress").and_then(|v| v.as_str()) == Some("jpeg"),
        "pm_min" | "pm_max" => writer && ext == "pmtiles",
        "gpkg_version" => writer && ext == "gpkg",
        "geojson_crs" => writer && (ext == "geojson" || (ext == "json" && node.params.get("format").and_then(|v| v.as_str()) != Some("json"))),
        "json_shape" | "json_geometry" => writer && node.params.get("format").and_then(|v| v.as_str()) == Some("json"),
        "bcf_model" => writer && matches!(ext.as_str(), "bcf" | "bcfzip"),
        "fps" => writer && matches!(ext.as_str(), "gif" | "mp4"),
        "xml_root" | "xml_row" | "xml_geometry" | "xml_namespaces" => {
            writer && ext == "xml" && node.params.get("format").and_then(|v| v.as_str()) != Some("landxml")
        }
        "schema_files" => writer && matches!(ext.as_str(), "geojson" | "json"),
        "connection" if writer => node.params.get("format").and_then(|v| v.as_str()) == Some("gsheet") || og_engine::gsheets::is_sheet(path),
        "json_list_name" => {
            writer
                && node.params.get("format").and_then(|v| v.as_str()) == Some("json")
                && node.params.get("json_shape").and_then(|v| v.as_str()).is_none_or(|s| s == "list")
        }
        "img_dpi" => writer && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "tif" | "tiff"),
        "img_quality" => {
            writer
                && (matches!(ext.as_str(), "jpg" | "jpeg" | "webp")
                    || (matches!(ext.as_str(), "tif" | "tiff") && node.params.get("tif_compress").and_then(|v| v.as_str()) == Some("jpeg")))
        }
        "tif_compress" => writer && matches!(ext.as_str(), "tif" | "tiff"),
        "t3_most" | "t3_dz" | "t3_lod" => writer && node.params.get("format").and_then(|v| v.as_str()) == Some("3dtiles"),
        "citygml_lod" => writer && ext == "gml",
        "gltf_origin" => writer && (matches!(ext.as_str(), "glb" | "obj" | "usda" | "usdz" | "ply" | "spz") || walk),
        "walk_eye" | "walk_speed" | "walk_start" | "walk_utc" => writer && walk,
        "ar_size" | "ar_most" | "ar_address" | "ar_title" | "ar_scale" | "ar_from" | "ar_marker" => writer && ar,
        "print_scale" => writer && matches!(ext.as_str(), "stl" | "3mf" | "step" | "stp"),
        "usd_layers" | "usd_variants" => writer && matches!(ext.as_str(), "usda" | "usdz"),
        "cad_template" | "cad_keep" | "cad_layer" | "cad_colour" | "cad_linetype" | "cad_block" | "cad_rotation" | "cad_text" | "cad_text_height"
        | "cad_version" => writer && matches!(ext.as_str(), "dxf" | "dwg"),
        "gltf_name" | "gltf_group" | "gltf_material" => writer && (ext == "glb" || walk),
        "gltf_georef" | "gltf_sun" => writer && ext == "glb",
        "gltf_compress" => writer && (ext == "glb" || walk || node.params.get("format").and_then(|v| v.as_str()) == Some("3dtiles")),
        "gltf_when" => writer && ((ext == "glb" && matches!(node.params.get("gltf_sun").and_then(|v| v.as_str()), Some("sun" | "both"))) || walk),
        "key" => writer && ext == "gpkg",
        "key_name" => writer && ext == "gpkg" && node.params.get("key").and_then(|v| v.as_str()) != Some("attribute"),
        "key_attribute" => writer && ext == "gpkg" && node.params.get("key").and_then(|v| v.as_str()) == Some("attribute"),
        "pdf_title_align" => writer && ext == "pdf" && filled("pdf_title"),
        "pdf_proof" => writer && ext == "pdf" && filled("pdf_icc"),
        "pdf_bleed" | "pdf_marks" | "pdf_colours" | "pdf_icc" | "pdf_sheets" | "pdf_folds" => writer && ext == "pdf",
        "x" | "y" | "wkt" | "delimiter" | "decimal_comma" => text,
        "decimals" | "skip_lines" | "quote" | "date_format" => reader && text,
        "geometry" => text || sheets,
        "font" | "bold_header" | "freeze" | "colors" => writer && sheets,
        "raster_as" => reader && raster,
        // A rectangle is for features, not for the cells of a raster.
        // For a raster, a rectangle is read as a part of the picture or the grid.
        "within" => {
            reader
                && !sheets
                && !matches!(ext.as_str(), "obj" | "gltf" | "glb" | "ifc" | "rvt")
                && (!raster || matches!(node.params.get("raster_as").and_then(|v| v.as_str()), Some("image" | "grid")))
        }
        "min_x" | "min_y" | "max_x" | "max_y" | "within_crs" => reader && node.params.get("within").and_then(|v| v.as_str()) == Some("rectangle"),
        "osm_tags" => reader && matches!(ext.as_str(), "pbf" | "osm"),
        "parts" => reader && og_engine::nodes::reads_in_parts(&ext),
        "las_classes" | "las_spacing" => reader && matches!(ext.as_str(), "las" | "laz"),
        "las_every" => reader && matches!(ext.as_str(), "las" | "laz" | "e57"),
        "obj_unit" | "obj_up" => reader && matches!(ext.as_str(), "obj" | "gltf" | "glb" | "stl" | "3mf" | "step" | "stp"),
        "obj_east" | "obj_north" | "obj_height" | "obj_rotation" => {
            reader && matches!(ext.as_str(), "obj" | "gltf" | "glb" | "ifc" | "rvt" | "ply" | "spz" | "stl" | "3mf" | "step" | "stp")
        }
        "splat_scale" => reader && matches!(ext.as_str(), "ply" | "spz"),
        "splat_up" => matches!(ext.as_str(), "ply" | "spz"),
        "ifc_openings" | "ifc_spaces" | "ifc_properties" | "ifc_check" => reader && matches!(ext.as_str(), "ifc" | "rvt"),
        "ifc_check_stop" => {
            reader && matches!(ext.as_str(), "ifc" | "rvt") && node.params.get("ifc_check").and_then(|v| v.as_str()).is_some_and(|c| c != "off")
        }
        "dxf_blocks" | "dxf_closed" => reader && matches!(ext.as_str(), "dxf" | "dwg"),
        "city_lod" => {
            reader && matches!(ext.as_str(), "gml" | "xml" | "json" | "jsonl") && og_engine::citymodel::is_city_path(&base.join(path).to_string_lossy())
        }
        // A file on the web may say what it is only when it has been fetched.
        "json_records" | "json_nested" => reader && (matches!(ext.as_str(), "json" | "ndjson" | "jsonl" | "xml") || web),
        "xml_prefixes" => reader && (ext == "xml" || web),
        "cell_size" => reader && raster && node.params.get("raster_as").and_then(|v| v.as_str()) == Some("grid"),
        "step" => reader && og_engine::io::is_cube(&ext) && matches!(node.params.get("raster_as").and_then(|v| v.as_str()), Some("grid" | "image")),
        "layer" => layered || (writer && ext == "pmtiles") || (reader && (og_engine::io::is_cube(&ext) || ext == "xml")),
        "layer_attr" => layered,
        "header" => sheets,
        "encoding" => text || ext == "shp",
        // An address on the web need not end in a file name that says what the file is.
        "crs" => (!ext.is_empty() || web) && !sheets,
        "web_as" | "connection" => web,
        "keep_download" => web && og_engine::nodes::service_name(path, node.params.get("web_as").and_then(|v| v.as_str())).is_none(),
        // The filter belongs to a folder. A path with * in it is a filter already.
        "pattern" | "recursive" => folder.is_some() && !path.contains('*') && !path.contains('?'),
        "filename_part" => filled("filename_attr"),
        _ => true,
    }
}

/// The label of a field. What applies to a format is said by the field being shown at all,
/// a workbook has sheets where other files have layers, and a Google sheet an address where
/// others have a file.
fn label_of(spec: &ParamSpec, sheets: bool, google: bool) -> String {
    let label = [" (CSV, Excel)", " (CSV)", " (Excel)"].iter().find_map(|suffix| spec.label.strip_suffix(suffix)).unwrap_or(spec.label);
    if google && spec.key == "path" {
        return "Address of the sheet".into();
    }
    match (sheets, spec.key) {
        (true, "layer") => label.replace("Layers", "Sheets").replace("Layer", "Sheet"),
        (true, "layer_attr") => label.replace("Layer", "Sheet").replace("layer", "sheet"),
        _ => label.to_string(),
    }
}

/// The value of a list parameter: stored as a JSON list, or as text with commas.
pub fn list_of(node: &GNode, key: &str) -> Vec<String> {
    match node.params.get(key) {
        Some(Json::Array(a)) => a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect(),
        Some(Json::String(s)) => split_list(s),
        _ => Vec::new(),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Which layers of the file to read, as ticks in a list. Returns true if the choice changed.
fn layer_ticks(ui: &mut Ui, node: &mut GNode, key: &str, layers: &[og_engine::io::LayerInfo], what: &str, pal: &Palette) -> bool {
    let before = list_of(node, key);
    let all = before.iter().any(|l| l == "*");
    let mut chosen: Vec<String> = before.iter().filter(|l| layers.iter().any(|x| &x.name == *l)).cloned().collect();
    let mut every = all;
    ui.checkbox(&mut every, format!("All {} {}", layers.len(), what));
    // A long list can be searched. What is ticked stays ticked when it is not shown.
    let search_id = ui.id().with(("layer-search", key));
    let mut search: String = ui.data(|d| d.get_temp(search_id)).unwrap_or_default();
    if layers.len() > 10 {
        ui.add(TextEdit::singleline(&mut search).desired_width(f32::INFINITY).hint_text(format!("Search the {}", what)));
        ui.data_mut(|d| d.insert_temp(search_id, search.clone()));
    }
    let wanted = search.trim().to_lowercase();
    ui.add_enabled_ui(!every, |ui| {
        egui::ScrollArea::vertical().id_salt(("layers", key)).max_height(190.0).auto_shrink([false, true]).show(ui, |ui| {
            for l in layers.iter().filter(|l| wanted.is_empty() || l.name.to_lowercase().contains(&wanted)) {
                let mut on = every || chosen.contains(&l.name);
                let count = l.count.map_or(String::new(), |c| format!("{} · ", c));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if ui.checkbox(&mut on, &l.name).changed() && !every {
                        if on {
                            chosen.push(l.name.clone());
                        } else {
                            chosen.retain(|c| c != &l.name);
                        }
                    }
                    ui.add(
                        egui::Label::new(RichText::new(format!("{}{}", count, l.geometry.to_lowercase())).font(theme::mono(10.5)).color(pal.muted)).truncate(),
                    );
                });
            }
        });
    });
    // The layers are read in the order they have in the file.
    let after: Vec<String> = if every { vec!["*".to_string()] } else { layers.iter().map(|l| l.name.clone()).filter(|n| chosen.contains(n)).collect() };
    if after == before || (after.is_empty() && before.is_empty()) {
        return false;
    }
    if after.is_empty() {
        node.params.remove(key);
    } else {
        node.params.insert(key.to_string(), Json::Array(after.into_iter().map(Json::String).collect()));
    }
    true
}

/// Under the path of a reader of a folder: how many files match, and which.
fn folder_summary(ui: &mut Ui, sources: &Sources, pal: &Palette) {
    let Some((dir, patterns)) = &sources.folder else { return };
    let n = sources.files.len();
    if n == 0 {
        ui.label(RichText::new(format!("No files match {} in this folder.", patterns.join("; "))).small().color(pal.warn));
        return;
    }
    let heading = format!("{} {} read as one stream", n, if n == 1 { "file is" } else { "files are" });
    egui::CollapsingHeader::new(RichText::new(heading).small().color(pal.ink)).id_salt("matched_files").show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        for f in sources.files.iter().take(200) {
            // Files in subfolders are shown with the way to them.
            let shown = f.strip_prefix(dir).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_else(|_| file_name(f));
            ui.add(egui::Label::new(RichText::new(shown).font(theme::mono(11.0)).color(pal.muted)).truncate());
        }
        if n > 200 {
            ui.label(RichText::new(format!("… and {} more", n - 200)).small().color(pal.muted));
        }
    });
}

/// Writes a field name so that it can be used in an expression.
fn quoted_field(name: &str) -> String {
    let plain = name.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    let keyword = ["and", "or", "not", "is", "in", "like", "ilike", "null", "true", "false"].contains(&name.to_lowercase().as_str());
    if plain && !keyword {
        name.to_string()
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

/// The path as it is stored in a node: relative to the workspace folder when the file is
/// inside it, so that the folder can be moved, and absolute otherwise.
pub fn relative_to(base: &Path, path: &Path) -> String {
    let (base, full) = (base.canonicalize().unwrap_or_else(|_| base.to_path_buf()), path.canonicalize().unwrap_or_else(|_| path.to_path_buf()));
    match full.strip_prefix(&base) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

fn chips(ui: &mut Ui, pal: &Palette, names: &[String], is_on: impl Fn(&str) -> bool) -> Option<String> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for n in names {
            let on = is_on(n);
            let text = RichText::new(n).font(theme::mono(11.5)).color(pal.ink);
            let button = egui::Button::new(text)
                .small()
                .corner_radius(10)
                .fill(if on { pal.accent_soft } else { pal.surface })
                .stroke(egui::Stroke::new(1.0, if on { pal.accent } else { pal.line }));
            if ui.add(button).clicked() {
                clicked = Some(n.clone());
            }
        }
    });
    clicked
}

/// Commas inside single quotes do not split, so that a fixed text such as ', ' in
/// Concatenate attributes stays one entry.
fn split_list(s: &str) -> Vec<String> {
    og_engine::nodes::split_quoted(s)
}

/// Changes the path of a reader or a writer, and what hangs on it. Returns true if
/// anything changed.
pub fn set_path(node: &mut GNode, value: &str) -> bool {
    let before = node.params.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if value == before {
        return false;
    }
    if value.is_empty() {
        node.params.remove("path");
    } else {
        node.params.insert("path".to_string(), Json::String(value.to_string()));
    }
    if node.kind == "Reader" {
        // The layers that were chosen belong to the file that was there before.
        node.params.remove("layer");
    }
    if node.kind == "Writer" {
        follow_extension(node);
    }
    true
}

/// A writer that has been told a format follows the file name when the name is given
/// the extension of another format, so that the two never disagree.
fn follow_extension(node: &mut GNode) {
    let ext = ext_of(node.params.get("path").and_then(|v| v.as_str()).unwrap_or(""));
    let chosen = node.params.get("format").and_then(|v| v.as_str()).is_some_and(|f| !f.is_empty());
    if chosen && WRITER_FORMATS.iter().any(|f| !f.0.is_empty() && f.0 == ext) {
        node.params.insert("format".to_string(), Json::String(ext));
    }
}

/// Draws the form. Returns what changed.
pub fn node_form(ui: &mut Ui, node: &mut GNode, cx: &ParamCtx) -> Edited {
    let Some(ty) = node.ty() else {
        ui.colored_label(cx.pal.err, format!("The node type {} does not exist in this version.", node.kind));
        return Edited::default();
    };
    let mut changed = false;
    let mut noted = false;
    let mut postgis = false;
    let mut open_settings = false;
    let mut pick_area = false;
    let mut save_connection = false;
    let (mut open_tool, mut unpack_tool) = (false, false);
    ui.label(RichText::new("Name").small().color(cx.pal.muted));
    noted |= ui.add(TextEdit::singleline(&mut node.name).desired_width(f32::INFINITY)).changed();
    if node.name.trim().is_empty() {
        node.name = graph::title_of(&node.kind).to_string();
    }
    ui.add_space(2.0);
    ui.label(RichText::new("Comment").small().color(cx.pal.muted));
    let comment = TextEdit::multiline(&mut node.comment)
        .desired_width(f32::INFINITY)
        .desired_rows(2)
        .hint_text("Shown in a box next to the node. What it is for, or what to remember");
    noted |= ui.add(comment).changed();

    let folder = folder_of(cx);
    let layers: &[og_engine::io::LayerInfo] = cx.layers.and_then(|l| l.as_ref().ok()).map_or(&[], |l| l.as_slice());
    // The ticks are for one file. A folder holds many, with layers that may differ.
    // A drawing is one layer, entities, to GDAL: its CAD layers are in the attribute layer.
    let layers = if folder.is_some() || matches!(format_of(node, folder).as_str(), "dxf" | "dwg") { &[] } else { layers };
    // Where the paths are taken from only matters with a stream on Paths, which the latest run
    // tells, or once it has been set.
    let paths_in =
        || !(cx.fields)("Paths").is_empty() || node.params.get("path_attribute").and_then(|v| v.as_str()).is_some_and(|v| !v.is_empty() && v != "_file");
    let specs: Vec<&ParamSpec> = ty
        .params
        .iter()
        .filter(|s| relevant(node, s, folder, !layers.is_empty(), cx.base_dir))
        .filter(|s| !(node.kind == "Reader" && s.key == "path_attribute") || paths_in())
        .collect();
    // A Google sheet is written to by its address, not a file.
    let google = node.kind == "Writer"
        && (node.params.get("path").and_then(|v| v.as_str()).is_some_and(og_engine::gsheets::is_sheet)
            || node.params.get("format").and_then(|v| v.as_str()) == Some("gsheet"));
    let sheets =
        is_spreadsheet(&format_of(node, folder)) || google || node.params.get("path").and_then(|v| v.as_str()).is_some_and(og_engine::gsheets::is_sheet);
    let what = if node.kind == "PostgisReader" {
        "tables"
    } else if sheets {
        "sheets"
    } else {
        "layers"
    };
    // A tool with many settings shows them in sections that fold, each open when any of its
    // settings is set. Others put what is seldom changed last, under More.
    let sections = sections_of(&node.kind);
    let section_of = |key: &str| sections.map_or(0, |s| s.iter().position(|(_, keys)| keys.contains(&key)).unwrap_or(s.len()));
    let (main, more): (Vec<&ParamSpec>, Vec<&ParamSpec>) = specs.into_iter().partition(|s| sections.is_some() || !is_more(&node.kind, s.key));
    let more_id = egui::Id::new(("more-settings", node.id.clone()));
    let more_set = more.iter().filter(|s| is_set(node, s)).count();
    let mut more_open = ui.data(|d| d.get_temp::<bool>(more_id)).unwrap_or(more_set > 0);
    let more_keys: Vec<&str> = more.iter().map(|s| s.key).collect();
    // A setting that an error led to: marked for a few seconds, under More too.
    let now = ui.input(|i| i.time);
    let focus: Option<(String, String, f64, bool)> = ui.data(|d| d.get_temp(focus_id())).filter(|f: &(String, String, f64, bool)| f.0 == node.id);
    let focus = match focus {
        Some(f) if now - f.2 > 3.0 => {
            ui.data_mut(|d| d.remove::<(String, String, f64, bool)>(focus_id()));
            None
        }
        other => other,
    };
    if let Some(f) = &focus {
        if more_keys.contains(&f.1.as_str()) && !more_open {
            more_open = true;
            ui.data_mut(|d| d.insert_temp(more_id, true));
        }
    }
    // A map can be kept as a template, and take its look from one.
    if node.kind == "MapRenderer" {
        changed |= template_buttons(ui, node, cx.base_dir);
    }
    let mut specs: Vec<&ParamSpec> = main.into_iter().chain(more).collect();
    // In the order of the sections, and as they were within each.
    specs.sort_by_key(|s| section_of(s.key));
    let count = sections.map_or(0, |s| s.len() + 1);
    let set_in: Vec<usize> = (0..count).map(|i| specs.iter().filter(|s| section_of(s.key) == i && is_set(node, s)).count()).collect();
    let mut open_now = vec![false; count];
    let mut last_section = usize::MAX;
    let mut header_drawn = false;
    for spec in specs {
        if let Some(secs) = sections {
            let i = section_of(spec.key);
            if i != last_section {
                last_section = i;
                let name = secs.get(i).map_or("Other", |s| s.0);
                let id = egui::Id::new(("settings-section", node.id.clone(), name));
                let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(i == 0 || set_in[i] > 0);
                // A setting that an error led to opens its section.
                if focus.as_ref().is_some_and(|f| section_of(&f.1) == i) && !open {
                    open = true;
                    ui.data_mut(|d| d.insert_temp(id, true));
                }
                ui.add_space(if i == 0 { 2.0 } else { 6.0 });
                let arrow = if open { "▾" } else { "▸" };
                let set = if set_in[i] > 0 && !open { format!(" · {} set", set_in[i]) } else { String::new() };
                let clicked = ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let a = ui.add(egui::Button::new(RichText::new(arrow).font(theme::mono(12.0)).color(cx.pal.muted)).frame(false));
                        let b = ui.add(egui::Button::new(RichText::new(format!("{}{}", name, set)).strong()).frame(false));
                        a.clicked() || b.clicked()
                    })
                    .inner;
                if clicked {
                    open = !open;
                    ui.data_mut(|d| d.insert_temp(id, open));
                }
                open_now[i] = open;
            }
            if !open_now[i] {
                continue;
            }
        }
        if more_keys.contains(&spec.key) {
            if !header_drawn {
                header_drawn = true;
                ui.add_space(6.0);
                let arrow = if more_open { "▾" } else { "▸" };
                let count = if more_set > 0 { format!(" · {} set", more_set) } else { String::new() };
                let what = more_keys.iter().filter_map(|k| ty.params.iter().find(|p| p.key == *k)).map(|p| p.label).collect::<Vec<_>>().join(", ");
                let clicked = ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        // The arrow in the monospace font, which has it.
                        let a = ui.add(egui::Button::new(RichText::new(arrow).font(theme::mono(12.0)).color(cx.pal.muted)).frame(false));
                        let b = ui.add(egui::Button::new(RichText::new(format!("More{}", count)).strong()).frame(false)).on_hover_text(&what);
                        a.clicked() || b.clicked()
                    })
                    .inner;
                if clicked {
                    more_open = !more_open;
                    ui.data_mut(|d| d.insert_temp(more_id, more_open));
                }
            }
            if !more_open {
                continue;
            }
        }
        ui.add_space(2.0);
        let top = ui.cursor().min;
        // A tick box carries its own label.
        let label = match (node.kind.as_str(), spec.key) {
            // What the parts of a chart are called depends on the kind of chart.
            ("ChartDrawer", "series") => match node.params.get("kind").and_then(|k| k.as_str()).unwrap_or("bars") {
                "stacked" | "grouped" => "Parts of each bar, such as the year".to_string(),
                "pyramid" => "The two sides, such as the sex".to_string(),
                "scatter" => "A colour for each".to_string(),
                _ => label_of(spec, sheets, google),
            },
            _ => label_of(spec, sheets, google),
        };
        let name = (!matches!(spec.kind, ParamKind::OptionalName(_))).then(|| ui.label(RichText::new(label).small().color(cx.pal.muted)));
        let mut value = get(node, spec);
        let before = value.clone();
        let mut hint = spec.hint.to_string();
        match spec.kind {
            ParamKind::Files => {
                changed |= file_rows(ui, node, spec, cx.base_dir, cx.relative);
                value = before.clone();
            }
            ParamKind::Model => {
                let inner = og_engine::nodes::inner_model(&node.params);
                let count = |k: &str| inner.as_ref().map_or(0, |m| m.nodes.iter().filter(|n| n.kind == k).count());
                let all = inner.as_ref().map_or(0, |m| m.nodes.len());
                let (ins, outs) = (count("ToolInput"), count("ToolOutput"));
                let said = format!("{} nodes inside, {} coming in and {} going out", all - ins - outs, ins, outs);
                ui.label(RichText::new(said).small());
                ui.horizontal(|ui| {
                    open_tool |= ui
                        .button("Open")
                        .on_hover_text("Shows the model inside on the canvas, to change it. A double-click on the node, or Enter, does the same")
                        .clicked();
                    unpack_tool |= ui.button("Unpack").on_hover_text("Puts the nodes back in the model, in a box with the name of the tool").clicked();
                });
                hint.clear();
            }
            ParamKind::Secret => {
                // A variable such as $(password) is shown, since it says nothing secret.
                let plain = value.trim().starts_with("$(");
                ui.add(TextEdit::singleline(&mut value).password(!plain).desired_width(f32::INFINITY));
                if !plain && !value.trim().is_empty() {
                    ui.label(RichText::new("⚠ Written in the model, for anyone it is given to").small().color(cx.pal.warn));
                }
                if matches!(node.kind.as_str(), "PostgisReader" | "PostgisWriter") {
                    save_connection |= ui
                        .button("Save as a connection")
                        .on_hover_text(
                            "Moves the server, database, user and password to a connection in the settings, which this node then names. The password leaves the model",
                        )
                        .clicked();
                }
            }
            ParamKind::OptionalName(suggested) => {
                let mut on = !value.trim().is_empty();
                if ui.checkbox(&mut on, label_of(spec, sheets, google)).changed() {
                    value = if on {
                        if sheets {
                            suggested.replace("layer", "sheet")
                        } else {
                            suggested.to_string()
                        }
                    } else {
                        String::new()
                    };
                }
                if on {
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        ui.label(RichText::new("named").small().color(cx.pal.muted));
                        ui.add(TextEdit::singleline(&mut value).desired_width(ui.available_width()));
                    });
                    // An empty name would switch it off. The tick box is for that.
                    if value.trim().is_empty() {
                        value = before.clone();
                    }
                } else {
                    hint.clear();
                }
            }
            ParamKind::Connection => {
                let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    open_settings |= ui.button("Settings…").on_hover_text("Add or change database connections").clicked();
                    let shown = if value.is_empty() { "Choose a connection".to_string() } else { value.clone() };
                    egui::ComboBox::from_id_salt(("connection", spec.key)).selected_text(shown).width(ui.available_width()).show_ui(ui, |ui| {
                        for name in cx.db_connections {
                            ui.selectable_value(&mut value, name.clone(), name);
                        }
                    });
                });
                if !value.is_empty() && !cx.db_connections.iter().any(|c| c.trim() == value.trim()) {
                    hint = format!("There is no connection called {} on this computer. Add it under Settings, or choose another.", value);
                } else if value.is_empty() && cx.db_connections.is_empty() {
                    hint = "There are no connections yet. Click Settings… to add one.".to_string();
                }
            }
            ParamKind::ApiConnection => {
                let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    open_settings |= ui.button("Settings…").on_hover_text("Add or change API connections").clicked();
                    let shown = if value.is_empty() { "None".to_string() } else { value.clone() };
                    egui::ComboBox::from_id_salt(("api", spec.key)).selected_text(shown).width(ui.available_width()).show_ui(ui, |ui| {
                        ui.selectable_value(&mut value, String::new(), "None");
                        for name in cx.api_connections {
                            ui.selectable_value(&mut value, name.clone(), name);
                        }
                    });
                });
                if !value.is_empty() && !cx.api_connections.iter().any(|c| c.trim() == value.trim()) {
                    hint = format!("There is no API connection called {} on this computer. Add it under Settings, or choose another.", value);
                }
            }
            // A colour, such as the colour of walls or a background: a swatch to pick it
            // from beside its code.
            ParamKind::Text if spec.key.ends_with("colour") || spec.key.ends_with("_color") => {
                ui.horizontal(|ui| {
                    let shown = if value.trim().is_empty() { spec.default } else { value.as_str() };
                    let mut c = parse_colour_code(shown).unwrap_or([128, 128, 128, 255]);
                    if colour_button(ui, &mut c) {
                        value = colour_code(c);
                    }
                    ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY).hint_text(spec.default));
                });
            }
            ParamKind::Text
                if spec.key == "bbox" && matches!(node.kind.as_str(), "OsmDownloader" | "OvertureDownloader" | "PostgisReader" | "GeodataFetcher") =>
            {
                ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY));
                pick_area |= ui
                    .button("Choose on the map")
                    .on_hover_text("Click two corners on the map under the canvas, and Enter. Nothing needs to be connected to Extent")
                    .clicked();
            }
            ParamKind::Text if spec.key == "table" && node.kind == "PostgisWriter" => {
                ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY));
                db_names(ui, &value, &(cx.fields)("Input"), &cx.pal);
            }
            ParamKind::Text if spec.key == "print_dpi" && node.kind == "MapRenderer" => {
                ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY));
                if let Some(line) = print_pixels(node.params.get("print_mm").and_then(|v| v.as_str()).unwrap_or("180"), &value) {
                    hint = line;
                }
            }
            ParamKind::Text if spec.key == "classes" && node.kind == "PointCloudFilter" => {
                ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY));
                class_ticks(ui, &mut value, &(cx.classes)("Points"), cx.ran_at.as_deref(), &cx.pal);
            }
            // The colours of the parts of a chart: a button for each, which opens the colour
            // picker, one more to add a colour, and the codes as text.
            ParamKind::Text if node.kind == "ChartDrawer" && spec.key == "own_colours" => {
                let mut codes: Vec<String> =
                    value.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|c| !c.is_empty()).map(str::to_string).collect();
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for code in codes.iter_mut() {
                        let mut c = og_engine::mapdraw::parse_color(code).ok().flatten().unwrap_or([0xcc, 0xcc, 0xcc, 255]);
                        if layers::colour_button(ui, &mut c) {
                            *code = layers::colour_code([c[0], c[1], c[2], 255]);
                            changed = true;
                        }
                    }
                    if ui.small_button("+").on_hover_text("Add a colour, for the next part").clicked() {
                        let used: Vec<[u8; 3]> =
                            codes.iter().filter_map(|c| og_engine::mapdraw::parse_color(c).ok().flatten()).map(|c| [c[0], c[1], c[2]]).collect();
                        let next = og_engine::chart::COLOURS.iter().map(|c| c.2).find(|c| !used.contains(c)).unwrap_or([0x89, 0x87, 0x81]);
                        codes.push(layers::colour_code([next[0], next[1], next[2], 255]));
                        changed = true;
                    }
                });
                if changed {
                    value = codes.join(", ");
                }
                ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY).hint_text("#9ecae1, #4292c6, #08519c"));
            }
            // A colour as text gets a button beside it that opens the colour picker.
            ParamKind::Text if is_colour(spec) => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    // Empty, the picker starts from the colour the tool would take, as its hint says.
                    let fallback = colour_in_hint(spec.hint);
                    let mut c = og_engine::mapdraw::parse_color(&value).ok().flatten().or(fallback.map(|(c, _)| c)).unwrap_or([0xcc, 0xcc, 0xcc, 255]);
                    if layers::colour_button(ui, &mut c) {
                        value = layers::colour_code(c);
                    }
                    let mut field = TextEdit::singleline(&mut value).desired_width(f32::INFINITY);
                    if let Some((_, code)) = fallback {
                        field = field.hint_text(code);
                    }
                    ui.add(field);
                });
            }
            // Notes are written one to a line.
            ParamKind::Text if spec.key == "notes" => {
                ui.add(TextEdit::multiline(&mut value).desired_width(f32::INFINITY).desired_rows(3).hint_text("323000 6402000 New bridge 2027"));
            }
            ParamKind::Text => {
                ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY));
            }
            ParamKind::Exact => {
                ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY).font(theme::mono(12.5)));
                // Spaces count here and cannot be seen in the field, so they are shown.
                if value.contains(' ') {
                    ui.label(RichText::new(format!("Spaces shown as dots: {}", value.replace(' ', "·"))).font(theme::mono(11.0)).color(cx.pal.muted));
                }
            }
            ParamKind::Picks(list) => {
                // A tick for each choice, kept as a list of the values ticked.
                let mut chosen = list_of(node, spec.key);
                if chosen.is_empty() && !spec.default.is_empty() && !node.params.contains_key(spec.key) {
                    chosen = split_list(spec.default);
                }
                let mut changed_here = false;
                for (v, label) in list {
                    let mut on = chosen.iter().any(|c| c == v);
                    if ui.checkbox(&mut on, *label).changed() {
                        changed_here = true;
                        if on {
                            chosen.push(v.to_string());
                        } else {
                            chosen.retain(|c| c != v);
                        }
                    }
                }
                if changed_here {
                    // In the order of the list.
                    let ordered: Vec<Json> = list.iter().filter(|(v, _)| chosen.iter().any(|c| c == v)).map(|(v, _)| Json::String(v.to_string())).collect();
                    node.params.insert(spec.key.to_string(), Json::Array(ordered));
                    changed = true;
                }
                value = before.clone();
            }
            ParamKind::Layers => {
                if layers.is_empty() {
                    ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY).font(theme::mono(12.5)));
                    if let Some(Err(e)) = cx.layers {
                        ui.label(RichText::new(e).small().color(cx.pal.err));
                    }
                } else {
                    changed |= layer_ticks(ui, node, spec.key, layers, what, &cx.pal);
                    value = before.clone();
                    hint = match (list_of(node, spec.key).is_empty(), node.kind == "PostgisReader") {
                        (true, true) => "Tick the tables to read.".to_string(),
                        (true, false) => format!("Nothing ticked reads the first one, {}.", layers[0].name),
                        _ => String::new(),
                    };
                }
            }
            ParamKind::Attribute(port) => {
                ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY).font(theme::mono(12.5)));
                let fields = (cx.fields)(port);
                if let Some(name) = chips(ui, &cx.pal, &fields, |n| n == value.trim()) {
                    value = name;
                }
                if fields.is_empty() {
                    hint = "Connect a stream and run, and the attribute can be picked here.".to_string();
                }
            }
            ParamKind::Source => {
                // The path gets the whole width. With the buttons beside it there is no
                // room to see where it leads.
                ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY));
                let stored = |p: &Path| if cx.relative { relative_to(cx.base_dir, p) } else { p.to_string_lossy().into_owned() };
                ui.horizontal(|ui| {
                    if ui.button("File…").clicked() {
                        let dialog = rfd::FileDialog::new()
                            .set_directory(cx.base_dir)
                            .add_filter(
                                "Spatial data and tables",
                                &[
                                    "gpkg",
                                    "shp",
                                    "geojson",
                                    "json",
                                    "fgb",
                                    "parquet",
                                    "arrow",
                                    "feather",
                                    "duckdb",
                                    "sqlite",
                                    "db",
                                    "dxf",
                                    "dwg",
                                    "gpx",
                                    "gml",
                                    "kml",
                                    "kmz",
                                    "000",
                                    "bag",
                                    "h5",
                                    "xlsx",
                                    "ods",
                                    "csv",
                                    "txt",
                                    "png",
                                    "jpg",
                                    "webp",
                                    "tif",
                                    "asc",
                                    "hgt",
                                    "dt0",
                                    "dt1",
                                    "dt2",
                                    "xml",
                                    "pbf",
                                    "zip",
                                    "nc",
                                    "zgroup",
                                    "zmetadata",
                                ],
                            )
                            .add_filter(
                                "3D models, IFC, Revit and 3D Tiles",
                                &["obj", "gltf", "glb", "ifc", "rvt", "json", "b3dm", "stl", "3mf", "step", "stp"],
                            )
                            .add_filter("Point clouds and splats", &["las", "laz", "e57", "ply", "spz"])
                            .add_filter("All files", &["*"]);
                        if let Some(p) = dialog.pick_file() {
                            value = stored(&p);
                        }
                    }
                    if ui.button("Folder…").on_hover_text("Read all the files in a folder that match a filter, as one stream").clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_directory(cx.base_dir).pick_folder() {
                            value = stored(&p);
                            // The filter starts as the kind of file there is most of in the folder.
                            match guess_pattern(&p).filter(|g| g != og_engine::nodes::DEFAULT_PATTERN) {
                                Some(g) => node.params.insert("pattern".to_string(), Json::String(g)),
                                None => node.params.remove("pattern"),
                            };
                        }
                    }
                    if ui.button("PostGIS…").on_hover_text("Read tables from a PostgreSQL database with PostGIS").clicked() {
                        postgis = true;
                    }
                });
                match cx.sources {
                    Some(Ok(sources)) => folder_summary(ui, sources, &cx.pal),
                    Some(Err(e)) if !before.trim().is_empty() => {
                        ui.label(RichText::new(e).small().color(cx.pal.err));
                    }
                    _ => {}
                }
            }
            // The colours and the background of a chart: the named ones, or any colour from the
            // button beside them, kept as its code.
            ParamKind::Choice(list) if list == og_engine::nodes::CHART_COLOURS || list == og_engine::nodes::CHART_BACKGROUNDS => {
                let shown = list.iter().find(|c| c.0 == value).map_or_else(|| format!("Own colour {}", value), |c| c.1.to_string());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let [r, g, b] = if list == og_engine::nodes::CHART_COLOURS {
                        og_engine::chart::colour(&value)
                    } else {
                        og_engine::chart::background(&value).unwrap_or([255, 255, 255])
                    };
                    let mut c = [r, g, b, 255];
                    if layers::colour_button(ui, &mut c) {
                        value = layers::colour_code([c[0], c[1], c[2], 255]);
                    }
                    egui::ComboBox::from_id_salt(("choice", spec.key)).selected_text(shown).width(ui.available_width()).show_ui(ui, |ui| {
                        for (v, l) in list {
                            ui.selectable_value(&mut value, v.to_string(), *l);
                        }
                    });
                });
            }
            ParamKind::Choice(list) => {
                let shown = list.iter().find(|c| c.0 == value).map_or(value.as_str(), |c| c.1).to_string();
                // The formats of an output come in groups, each under a heading.
                let groups = if list == og_engine::nodes::OUTPUT_FORMATS { og_engine::nodes::OUTPUT_GROUPS } else { &[] };
                egui::ComboBox::from_id_salt(("choice", spec.key)).selected_text(shown).width(ui.available_width()).height(460.0).show_ui(ui, |ui| {
                    for (v, l) in list {
                        if let Some((_, heading)) = groups.iter().find(|g| g.0 == *v) {
                            ui.add_space(4.0);
                            ui.label(RichText::new(*heading).small().strong().color(cx.pal.muted));
                        }
                        ui.selectable_value(&mut value, v.to_string(), *l);
                    }
                });
            }
            ParamKind::Crs => {
                let code = parse_crs(&value).ok();
                let known = code.and_then(|c| KNOWN_CRS.iter().find(|k| k.0 == c));
                let in_proj = code.and_then(|c| cx.crs_list.iter().find(|e| e.code == c));
                // What an empty choice means depends on the tool.
                let as_is = match node.kind.as_str() {
                    "PostgisWriter" => "As the stream is",
                    "LayeredPdfWriter" | "QgisProjectWriter" => "As the first layer",
                    "PostgisReader" => "As stated in the table",
                    _ => "As stated in the file",
                };
                let shown = match (known, in_proj, value.is_empty()) {
                    (Some(k), _, _) => format!("{} · EPSG:{}", k.1, k.0),
                    (None, Some(e), _) => format!("{} · EPSG:{}", e.name, e.code),
                    (None, None, true) => as_is.to_string(),
                    (None, None, false) => "Other EPSG code".to_string(),
                };
                let search_id = egui::Id::new(("crs-search", spec.key, node.id.clone()));
                let mut searching = ui.data(|d| d.get_temp::<bool>(search_id)).unwrap_or(false);
                egui::ComboBox::from_id_salt(("crs", spec.key)).selected_text(shown).width(ui.available_width()).show_ui(ui, |ui| {
                    // The search first, so that it is seen without scrolling.
                    if !cx.crs_list.is_empty() && ui.selectable_label(searching, format!("Search all {}…", cx.crs_list.len())).clicked() {
                        searching = true;
                    }
                    if spec.default.is_empty() {
                        ui.selectable_value(&mut value, String::new(), as_is);
                    }
                    for k in KNOWN_CRS {
                        ui.selectable_value(&mut value, format!("EPSG:{}", k.0), format!("{} · EPSG:{}", k.1, k.0));
                    }
                    if ui.selectable_label(known.is_none() && in_proj.is_none() && !value.is_empty(), "Write an EPSG code…").clicked() {
                        value = "EPSG:".to_string();
                        searching = false;
                    }
                });
                if known.is_none() && in_proj.is_none() && !value.is_empty() {
                    ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY).font(theme::mono(12.5)));
                    if parse_crs(&value).is_err() {
                        hint = "Write the code as EPSG:3021.".to_string();
                    }
                }
                if searching {
                    // A search among every coordinate system of PROJ: by name, code or area.
                    let text_id = search_id.with("text");
                    let mut find = ui.data(|d| d.get_temp::<String>(text_id)).unwrap_or_default();
                    let field = ui.add(
                        TextEdit::singleline(&mut find).desired_width(f32::INFINITY).hint_text("Search: name, code or area, such as RT90, 3021 or Norway"),
                    );
                    if field.gained_focus() || find.is_empty() {
                        field.request_focus();
                    }
                    let words: Vec<String> = find.to_lowercase().split_whitespace().map(str::to_string).collect();
                    let hits: Vec<&og_engine::io::CrsEntry> = if words.is_empty() {
                        Vec::new()
                    } else {
                        cx.crs_list
                            .iter()
                            .filter(|e| {
                                let all = format!("{} epsg:{} {} {}", e.name, e.code, e.area, e.kind).to_lowercase();
                                words.iter().all(|w| all.contains(w.as_str()))
                            })
                            .take(40)
                            .collect()
                    };
                    egui::ScrollArea::vertical().id_salt(search_id.with("list")).max_height(180.0).show(ui, |ui| {
                        for e in &hits {
                            let kind = match e.kind {
                                "geographic" => " · degrees",
                                "compound" => " · with heights",
                                _ => "",
                            };
                            let label = format!("EPSG:{} · {}{}", e.code, e.name, kind);
                            if ui.selectable_label(false, label).on_hover_text(&e.area).clicked() {
                                value = format!("EPSG:{}", e.code);
                                searching = false;
                                find.clear();
                            }
                        }
                        if !words.is_empty() && hits.is_empty() {
                            ui.label(RichText::new("Nothing found.").color(cx.pal.muted));
                        }
                    });
                    if ui.small_button("Close the search").clicked() {
                        searching = false;
                    }
                    ui.data_mut(|d| d.insert_temp(text_id, find));
                }
                ui.data_mut(|d| d.insert_temp(search_id, searching));
            }
            ParamKind::Attributes(port) => {
                ui.add(TextEdit::singleline(&mut value).desired_width(f32::INFINITY).font(theme::mono(12.5)));
                let fields = (cx.fields)(port);
                let on = split_list(&value);
                if let Some(name) = chips(ui, &cx.pal, &fields, |n| on.iter().any(|o| o == n)) {
                    let mut list = on.clone();
                    match list.iter().position(|x| *x == name) {
                        Some(i) => {
                            list.remove(i);
                        }
                        None => list.push(name),
                    }
                    value = list.join(", ");
                }
                if fields.is_empty() {
                    hint = "Connect a stream and run, and the attributes can be picked here.".to_string();
                }
            }
            ParamKind::Code(port) => {
                ui.add(TextEdit::multiline(&mut value).desired_width(f32::INFINITY).desired_rows(5).font(theme::mono(12.5)).code_editor());
                let fields = (cx.fields)(port);
                if let Some(name) = chips(ui, &cx.pal, &fields, |_| false) {
                    value.push_str(&format!("{{{}}}", quoted_field(&name)));
                }
                if !fields.is_empty() && !value.trim().is_empty() {
                    if let Err(e) = og_engine::nodes::SqlTemplate::parse(&value, &fields) {
                        ui.colored_label(cx.pal.err, RichText::new(e.0).small());
                    }
                }
            }
            ParamKind::Expression(port) => {
                let fields = (cx.fields)(port);
                let id = ui.make_persistent_id(("expression", node.id.as_str(), spec.key));
                crate::suggest::expression_field(ui, &cx.pal, &mut value, &fields, cx.suggest, id, &quoted_field, &|a| (cx.values)(port, a));
                if let Some(name) = chips(ui, &cx.pal, &fields, |_| false) {
                    if !value.is_empty() && !value.ends_with(' ') && !value.ends_with('(') {
                        value.push(' ');
                    }
                    value.push_str(&quoted_field(&name));
                }
                if !fields.is_empty() && !value.trim().is_empty() {
                    let checked = og_engine::run::expand_variables(&value, cx.variables).and_then(|v| expr::compile(&v, &fields).map(|_| ()));
                    // An address written without quotes is taken as it is by HTTP request.
                    let plain_address = node.kind == "HttpCaller" && (value.trim().starts_with("http://") || value.trim().starts_with("https://"));
                    match (checked, plain_address) {
                        (Err(e), false) => {
                            ui.colored_label(cx.pal.err, RichText::new(e.0).small());
                        }
                        (Ok(()), _) => {
                            if let Some(shown) = (cx.preview)(port, &value) {
                                ui.label(RichText::new(shown).small().color(cx.pal.muted));
                            }
                        }
                        _ => {}
                    }
                }
                // The functions and variables, each with a line of help. A click puts it in.
                egui::CollapsingHeader::new(RichText::new("Functions and variables").small()).id_salt((spec.key, "functions")).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let put = |ui: &mut Ui, name: String, help: &str, value: &mut String| {
                        let r = ui.add(egui::Label::new(RichText::new(help).small()).sense(egui::Sense::click()));
                        if r.on_hover_text("Click to put it in the expression").clicked() {
                            if !value.is_empty() && !value.ends_with(' ') && !value.ends_with('(') {
                                value.push(' ');
                            }
                            value.push_str(&name);
                        }
                    };
                    egui::ScrollArea::vertical().max_height(220.0).id_salt((spec.key, "function list")).show(ui, |ui| {
                        for help in expr::variable_help() {
                            let name = help.split_whitespace().next().unwrap_or("").trim_end_matches(',').to_string();
                            put(ui, name, help, &mut value);
                        }
                        ui.add_space(4.0);
                        ui.label(RichText::new("CASE WHEN condition THEN value ELSE value END chooses a value; ^ raises to a power").small());
                        ui.add_space(4.0);
                        for (name, help) in expr::function_names().into_iter().zip(expr::function_help()) {
                            put(ui, format!("{}(", name), help, &mut value);
                        }
                    });
                });
            }
            // A Google sheet: its address is pasted, there is no file to browse for.
            ParamKind::FileOpen | ParamKind::FileSave if google && spec.key == "path" => {
                ui.add(TextEdit::singleline(&mut value).hint_text("https://docs.google.com/spreadsheets/d/…").desired_width(f32::INFINITY));
            }
            ParamKind::FileOpen | ParamKind::FileSave => {
                let save = matches!(spec.kind, ParamKind::FileSave);
                // The button is laid out first, from the right, and the text field gets the
                // rest. Otherwise the row becomes wider than the panel and the panel grows.
                let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let browse = ui.button("Browse…").clicked();
                    ui.add(TextEdit::singleline(&mut value).desired_width(ui.available_width()));
                    if browse {
                        let mut dialog = rfd::FileDialog::new().set_directory(cx.base_dir);
                        dialog = if node.kind == "ModelRunner" {
                            dialog.add_filter("Ographis model", &["ographis", "json"])
                        } else {
                            dialog.add_filter(
                                "Spatial data and tables",
                                &["gpkg", "shp", "geojson", "json", "xlsx", "ods", "csv", "txt", "png", "jpg", "webp", "tif", "pdf"],
                            )
                        }
                        .add_filter("All files", &["*"]);
                        if !value.is_empty() {
                            if let Some(name) = Path::new(&value).file_name() {
                                dialog = dialog.set_file_name(name.to_string_lossy());
                            }
                        }
                        let picked: Option<PathBuf> = if save { dialog.save_file() } else { dialog.pick_file() };
                        if let Some(p) = picked {
                            value = if cx.relative { relative_to(cx.base_dir, &p) } else { p.to_string_lossy().into_owned() };
                        }
                    }
                });
            }
            ParamKind::Renames(port) => {
                changed |= renames(ui, node, spec, &(cx.fields)(port), &cx.pal);
                value = before.clone();
            }
            ParamKind::SortKeys(port) => {
                changed |= sort_rows(ui, node, spec, &(cx.fields)(port), &cx.pal);
                value = before.clone();
            }
            ParamKind::Ranges(_) => {
                changed |= range_rows(ui, node, spec, &cx.pal);
                value = before.clone();
            }
            ParamKind::Checks(port) => {
                changed |= check_rows(ui, node, spec, &(cx.fields)(port), &cx.pal);
                value = before.clone();
            }
            ParamKind::Schema(port) => {
                changed |= schema(ui, node, spec, &(cx.field_types)(port), &cx.pal);
                value = before.clone();
            }
            ParamKind::AttributeTable(port) => {
                changed |= attribute_table(ui, node, spec, &(cx.field_types)(port), &cx.pal);
                value = before.clone();
            }
            ParamKind::NewAttributes(port) => {
                changed |= new_attribute_rows(ui, node, spec, &(cx.fields)(port), &cx.pal);
                value = before.clone();
            }
            ParamKind::Cases(port) => {
                changed |= case_rows(ui, node, spec, &(cx.fields)(port), &cx.pal);
                value = before.clone();
            }
            ParamKind::MapLayers(port) => {
                changed |= map_layer_rows(ui, node, spec, &(cx.connections)(port), &cx.pal, cx.stream_fields, cx.stream_raster, (cx.base_dir, cx.relative));
                value = before.clone();
            }
            ParamKind::Values(port, attr_key) => {
                let attr = node.params.get(attr_key).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let found = if attr.is_empty() { Vec::new() } else { (cx.values)(port, &attr) };
                changed |= value_rows(ui, node, spec, &attr, &found, &cx.pal);
                value = before.clone();
            }
            ParamKind::Mapping(port, attr_key) => {
                let attr = node.params.get(attr_key).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let found = if attr.is_empty() { Vec::new() } else { (cx.values)(port, &attr) };
                changed |= mapping_rows(ui, node, spec, &attr, &found, &cx.pal);
                value = before.clone();
            }
            ParamKind::JsonPaths(port, attr_key) => {
                let attr = node.params.get(attr_key).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let found = if attr.is_empty() { Vec::new() } else { (cx.values)(port, &attr) };
                changed |= json_path_rows(ui, node, spec, &found, &cx.pal);
                value = before.clone();
            }
        }
        // The help of a setting is shown when the pointer rests on it, so that the form does not
        // move under the pointer. A message about what is there now, such as a connection that
        // is missing, is always shown.
        // The help shows once: over the name and the field together, or, when a message is
        // shown in its place, over the name.
        if !hint.is_empty() && (cx.hints_always || hint != spec.hint) {
            ui.label(RichText::new(hint).small().color(cx.pal.muted));
            if let Some(name) = name.filter(|_| !spec.hint.is_empty() && !cx.hints_always) {
                name.on_hover_text(spec.hint);
            }
        } else if !hint.is_empty() {
            let field = egui::Rect::from_min_max(top, egui::pos2(ui.max_rect().right(), ui.cursor().min.y));
            ui.interact(field, egui::Id::new(("help", node.id.clone(), spec.key)), egui::Sense::hover()).on_hover_text(hint);
        }
        if let Some(f) = focus.as_ref().filter(|f| f.1 == spec.key) {
            let field = egui::Rect::from_min_max(top, egui::pos2(ui.max_rect().right(), ui.cursor().min.y)).expand(3.0);
            if !f.3 {
                ui.scroll_to_rect(field, Some(egui::Align::Center));
                ui.data_mut(|d| d.insert_temp(focus_id(), (f.0.clone(), f.1.clone(), f.2, true)));
            }
            let fade = (1.0 - ((now - f.2) / 3.0) as f32).clamp(0.0, 1.0);
            ui.painter().rect_stroke(field, 4.0, egui::Stroke::new(2.0, cx.pal.accent.gamma_multiply(fade)), egui::StrokeKind::Outside);
            ui.ctx().request_repaint();
        }
        if value != before {
            // A newly chosen file gives the node the name of the file, unless the user has already named it.
            if matches!(spec.kind, ParamKind::FileOpen | ParamKind::FileSave | ParamKind::Source) && graph::has_default_name(node) {
                if let Some(stem) = Path::new(&value).file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty() && !s.contains('*')) {
                    node.name = stem;
                }
            }
            // The layers that were chosen belong to the file that was there before.
            if matches!(spec.kind, ParamKind::Source) {
                node.params.remove("layer");
            }
            set(node, spec, value);
            if node.kind == "Writer" && spec.key == "path" {
                follow_extension(node);
            }
            // A newly chosen format gives the file name its extension, so that the name
            // always says what the file is.
            if node.kind == "Writer" && spec.key == "format" {
                let format = node.params.get("format").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let path = node.params.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if !format.is_empty() && format != "postgis" && !path.is_empty() {
                    node.params.insert("path".to_string(), Json::String(writer_file(&path, Some(&format))));
                }
            }
            changed = true;
        }
    }
    Edited { any: changed || noted, run: changed, postgis, open_settings, pick_area, save_connection, open_tool, unpack_tool }
}

/// Settings that are seldom changed, shown under More at the end of the form.
/// Buttons to keep the look of a map as a template, a .ogmap file, and to give a map the look
/// of one. Gives whether the map changed.
fn template_buttons(ui: &mut Ui, node: &mut GNode, base: &Path) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        if ui
            .small_button("Save as a template…")
            .on_hover_text("Keeps the look of this map, all but its layers, title, notes and what it is about, in a .ogmap file for other maps")
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new().set_directory(base).add_filter("Map template", &["ogmap"]).set_file_name("map.ogmap").save_file() {
                let template = og_engine::nodes::map_template(&node.params);
                let text = serde_json::to_string_pretty(&Json::Object(template)).unwrap_or_default();
                let _ = std::fs::write(path.with_extension("ogmap"), text);
            }
        }
        if ui.small_button("Use a template…").on_hover_text("Takes the look of a .ogmap file into this map, in place of its own").clicked() {
            if let Some(path) = rfd::FileDialog::new().set_directory(base).add_filter("Map template", &["ogmap"]).pick_file() {
                if let Some(Json::Object(t)) = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Json>(&t).ok()) {
                    for (k, v) in og_engine::nodes::map_template(&t) {
                        node.params.insert(k, v);
                    }
                    changed = true;
                }
            }
        }
    });
    changed
}

/// The first colour code in a hint, such as #4cc3e6 in "Such as #4cc3e6. Empty: as Toy", with
/// the code itself.
fn colour_in_hint(hint: &str) -> Option<([u8; 4], &str)> {
    let at = hint.find('#')?;
    let code = &hint[at..];
    let end = code[1..].find(|c: char| !c.is_ascii_hexdigit()).map_or(code.len(), |e| e + 1);
    let code = &code[..end];
    og_engine::mapdraw::parse_color(code).ok().flatten().map(|c| (c, code))
}

/// Whether a setting written as text holds a colour, such as #e8eef2: by its name, or by a
/// default that is one.
fn is_colour(spec: &ParamSpec) -> bool {
    let k = spec.key;
    k.ends_with("colour")
        || k.ends_with("color")
        || k.starts_with("colour_")
        || matches!(
            k,
            "overview_fill"
                | "overview_line"
                | "overview_frame"
                | "overview_mark"
                | "overview_focus_fill"
                | "title_fill"
                | "title_line"
                | "legend_fill"
                | "legend_line"
                | "notes_fill"
                | "notes_line"
        )
        || (spec.default.starts_with('#') && og_engine::mapdraw::parse_color(spec.default).is_ok_and(|c| c.is_some()))
}

/// The sections the settings of a tool are shown in, each with its settings, for tools with
/// many. Settings in none of them go last, under Other.
fn sections_of(kind: &str) -> Option<&'static [(&'static str, &'static [&'static str])]> {
    match kind {
        "MapRenderer" => Some(&[
            ("Layers and coordinate system", &["layers", "crs"]),
            ("Size and paper", &["size_as", "width", "print_mm", "print_dpi", "map_scale", "paper", "margin"]),
            (
                "Background and style",
                &["background", "background_colour", "basemap", "basemap_own", "background_picture", "background_crs", "background_fade", "map_style"],
            ),
            (
                "Title, logo and source",
                &[
                    "title",
                    "subtitle",
                    "title_place",
                    "title_fill",
                    "title_line",
                    "title_border",
                    "title_font",
                    "title_size",
                    "title_colour",
                    "title_bold",
                    "subtitle_size",
                    "subtitle_colour",
                    "logo",
                    "logo_corner",
                    "logo_size",
                    "source",
                    "footer",
                ],
            ),
            ("Template, font and notes", &["template", "map_font", "notes", "notes_size", "notes_fill", "notes_line"]),
            (
                "Legend, scale bar and north arrow",
                &[
                    "legend",
                    "legend_title",
                    "legend_columns",
                    "legend_size",
                    "legend_fill",
                    "legend_line",
                    "scale_bar",
                    "scale_style",
                    "scale_parts",
                    "scale_unit",
                    "scale_number",
                    "north_arrow",
                    "north_style",
                ],
            ),
            (
                "Grid and coordinates",
                &["grid", "grid_every", "grid_degrees_as", "grid_frame", "index_grid", "index_list", "index_list_of", "index_list_title", "map_frame"],
            ),
            ("Drawn as a globe", &["projection", "globe_lat", "globe_lon", "globe_grid", "globe_sea", "globe_shade"]),
            ("Globe and height profile", &["globe", "profile_from", "profile_corner", "profile_title", "profile_places", "profile_rocks", "profile_size"]),
            (
                "Overview map and inset",
                &[
                    "overview",
                    "overview_size",
                    "overview_zoom",
                    "overview_fill",
                    "overview_line",
                    "overview_frame",
                    "overview_mark",
                    "overview_focus",
                    "overview_focus_fill",
                    "inset",
                    "inset_corner",
                    "inset_size",
                ],
            ),
            ("What the map is about", &["focus", "focus_rest", "focus_fade", "focus_colour", "focus_effect", "focus_line", "focus_line_width"]),
            ("Several maps or pages", &["multiples_by", "multiples_columns", "multiples_order", "atlas_by"]),
            ("Lines and labels", &["knockout", "simplify", "check_contrast", "print_check", "vision"]),
        ]),
        // From what is always needed to the touches of weather, season and light, each kind
        // of setting together.
        "SceneRenderer" => Some(&[
            ("Picture and camera", &["width", "height", "quality", "camera", "view_azimuth", "elevation", "projection", "fov", "zoom", "distance", "title"]),
            ("Background and look", &["background", "background_colour", "floor", "look", "mood", "outlines", "terrain_colours", "roof_by"]),
            (
                "Sun, sky and time",
                &["sun", "sun_azimuth", "sun_altitude", "date", "time", "clock", "softness", "sun_strength", "sky_strength", "clouds", "haze"],
            ),
            ("A series of pictures", &["study_dates", "study_from", "study_to", "study_every", "study_folder", "gif"]),
            ("Materials and light", &["glass_names", "glow_names", "reflections", "bounces"]),
            ("Trees", &["tree_height", "tree_height_by", "tree_kind", "tree_kind_by", "season"]),
            ("Water", &["water", "water_level", "waves"]),
            ("Rain, wind and fog", &["rain", "wet", "wind", "wind_from", "fog", "fog_height", "lightning"]),
            ("Light in the air", &["sun_rays", "cloud_shadows", "rainbow"]),
            ("Winter and cold", &["snow_fall", "snow_cover", "frost", "ice", "icicles", "smoke"]),
            (
                "Evening and night",
                &["night", "lit_windows", "windows", "advent", "light_strength", "light_colour", "light_height", "lamp_cones", "trails", "fireworks"],
            ),
            ("Lens", &["blur", "focus", "tilt_shift"]),
            ("Names", &["names_by", "names_height"]),
        ]),
        _ => None,
    }
}

fn is_more(kind: &str, key: &str) -> bool {
    match kind {
        "PostgisWriter" => {
            matches!(key, "commit" | "commit_rows" | "geom_column" | "key" | "key_name" | "key_attribute" | "sql_before" | "sql_after" | "analyze")
        }
        "PostgisReader" => matches!(key, "crs" | "limit"),
        "Writer" => matches!(
            key,
            "key"
                | "key_name"
                | "key_attribute"
                | "gpkg_version"
                | "geojson_crs"
                | "img_quality"
                | "tif_compress"
                | "pdf_compress"
                | "pdf_quality"
                | "pdf_as"
                | "t3_most"
                | "t3_dz"
        ),
        "SceneRenderer" => matches!(key, "tree_height" | "tree_height_by" | "tree_kind" | "tree_kind_by"),
        _ => false,
    }
}

/// A setting given a value of its own, other than the default.
fn is_set(node: &GNode, spec: &ParamSpec) -> bool {
    match node.params.get(spec.key) {
        None | Some(Json::Null) => false,
        Some(Json::String(v)) => !v.trim().is_empty() && v.trim() != spec.default,
        Some(Json::Array(a)) => !a.is_empty(),
        Some(_) => true,
    }
}

/// The pixels a map for print gets: the width on paper at the resolution, as Draw map
/// counts it, or why it cannot be drawn.
pub fn print_pixels(mm: &str, dpi: &str) -> Option<String> {
    let mm: f64 = og_engine::model::parse_number(if mm.trim().is_empty() { "180" } else { mm })?;
    let dpi: f64 = og_engine::model::parse_number(if dpi.trim().is_empty() { "300" } else { dpi })?;
    if mm <= 0.0 || dpi <= 0.0 {
        return None;
    }
    let w = (mm / 25.4 * dpi).round();
    let most = og_engine::mapdraw::MAX_SIDE as f64;
    Some(if w > most {
        format!(
            "{} pixels wide, more than the {} a map can be. Make it narrower or lower the resolution",
            og_engine::model::fmt_count(w as u64),
            og_engine::model::fmt_count(most as u64)
        )
    } else {
        format!(
            "{} mm at {} to the inch gives {} pixels in width; the height follows from the area drawn",
            og_engine::model::fmt_real(mm),
            og_engine::model::fmt_real(dpi),
            og_engine::model::fmt_count(w as u64)
        )
    })
}

/// The names the table and its columns get in the database, where they differ from those
/// given, and those that are too long for PostgreSQL, which cuts names at 63 bytes.
fn db_names(ui: &mut Ui, table: &str, fields: &[String], pal: &Palette) {
    let mut lines: Vec<(String, bool)> = Vec::new();
    let show = |given: &str, lines: &mut Vec<(String, bool)>| {
        let made = og_engine::io::db_name(given);
        if made.len() > 63 {
            lines.push((format!("{} is longer than the 63 characters PostgreSQL keeps of a name", made), true));
        } else if made != given.trim() {
            lines.push((format!("{} → {}", given.trim(), made), false));
        }
    };
    if !table.trim().is_empty() {
        show(table, &mut lines);
    }
    for f in fields {
        show(f, &mut lines);
    }
    if lines.is_empty() {
        return;
    }
    ui.label(RichText::new("Named in the database as").small().color(pal.muted));
    for (line, bad) in lines.iter().take(12) {
        ui.label(RichText::new(line).font(theme::mono(11.0)).color(if *bad { pal.warn } else { pal.muted }));
    }
    if lines.len() > 12 {
        ui.label(RichText::new(format!("and {} more", lines.len() - 12)).small().color(pal.muted));
    }
}

/// A tick for each class the points of the latest run have, with how many, that writes the
/// classes ticked into the field.
fn class_ticks(ui: &mut Ui, value: &mut String, found: &[(i64, u64)], ran: Option<&str>, pal: &Palette) {
    if found.is_empty() {
        ui.label(RichText::new("Run the model, and the classes in the data can be ticked here.").small().color(pal.muted));
        return;
    }
    let mut chosen: Vec<i64> = value.split([',', ';', ' ']).filter_map(|c| c.trim().parse().ok()).collect();
    let before = chosen.clone();
    for (c, n) in found {
        let mut on = chosen.contains(c);
        let label = format!("{} · {}", og_engine::nodes::class_port(*c), og_engine::model::fmt_count(*n));
        if ui.checkbox(&mut on, label).changed() {
            if on {
                chosen.push(*c);
            } else {
                chosen.retain(|x| x != c);
            }
        }
    }
    if let Some(at) = ran {
        // The classes are those of the run that is shown; new data needs a new run.
        ui.label(RichText::new(format!("From the run at {}", at)).small().color(pal.muted))
            .on_hover_text("Run again after the data has changed, and the classes found then are shown");
    }
    ui.horizontal(|ui| {
        if ui.add(egui::Button::new("Tick all").small()).clicked() {
            chosen = found.iter().map(|(c, _)| *c).collect();
        }
        if ui.add_enabled(!chosen.is_empty(), egui::Button::new("None").small()).clicked() {
            chosen.clear();
        }
    });
    if chosen != before {
        *value = chosen.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", ");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_own_colours_of_a_diorama_get_the_picker_from_their_default() {
        let t = og_engine::nodes::node_type("DioramaMaker").unwrap();
        let colours: Vec<&og_engine::nodes::ParamSpec> = t.params.iter().filter(|p| p.key.starts_with("colour_")).collect();
        assert_eq!(colours.len(), 9);
        for p in colours {
            assert!(super::is_colour(p), "{}", p.key);
            assert!(super::colour_in_hint(p.hint).is_some(), "{} has no colour in its hint", p.key);
        }
        assert_eq!(super::colour_in_hint("Such as #4cc3e6. Empty: as Toy").map(|(_, c)| c), Some("#4cc3e6"));
        assert_eq!(super::colour_in_hint("No colour here"), None);
    }

    #[test]
    fn an_error_leads_to_the_connection_or_the_setting() {
        let node = |kind: &str, params: serde_json::Value| {
            let mut n = GNode {
                id: "n".into(),
                kind: kind.into(),
                name: kind.into(),
                params: Default::default(),
                comment: String::new(),
                comment_box: None,
                width: None,
                disabled: false,
                off_wires: Vec::new(),
                bends: Vec::new(),
            };
            if let serde_json::Value::Object(o) = params {
                for (k, v) in o {
                    n.params.insert(k, v);
                }
            }
            n
        };
        let pg = node("PostgisReader", serde_json::json!({"connection": "Region"}));
        assert_eq!(fix_for(&pg, "password authentication failed for user \"gis\""), Some(Fix::Connection { api: false, name: "Region".into() }));
        let http = node("HttpCaller", serde_json::json!({"url": "'https://x.se'", "connection": "Kolada"}));
        assert_eq!(fix_for(&http, "The server answered 401"), Some(Fix::Connection { api: true, name: "Kolada".into() }));
        let reader = node("Reader", serde_json::json!({"path": "nowhere.csv"}));
        assert!(matches!(fix_for(&reader, "Cannot open nowhere.csv: No such file"), Some(Fix::Setting { key: "path", .. })));
        let stats = node("Classifier", serde_json::json!({}));
        assert!(matches!(fix_for(&stats, "Choose the values to put in classes."), Some(Fix::Setting { key: "attribute", .. })));
        assert_eq!(fix_for(&stats, "Something else went wrong."), None);
    }

    #[test]
    fn colour_codes_as_in_qgis() {
        assert_eq!(super::parse_colour_code("#80d3ff"), Some([0x80, 0xd3, 0xff, 255]));
        assert_eq!(super::parse_colour_code("80D3FF80"), Some([0x80, 0xd3, 0xff, 0x80]));
        assert_eq!(super::parse_colour_code("#fff"), Some([255, 255, 255, 255]));
        assert_eq!(super::parse_colour_code("#80d3f"), None);
        assert_eq!(super::colour_code([0x80, 0xd3, 0xff, 255]), "#80d3ff");
    }

    use super::*;

    #[test]
    fn field_names_in_expressions() {
        assert_eq!(quoted_field("population"), "population");
        assert_eq!(quoted_field("län"), "län");
        assert_eq!(quoted_field("area m2"), "\"area m2\"");
        assert_eq!(quoted_field("2024"), "\"2024\"");
        assert_eq!(quoted_field("in"), "\"in\"");
    }

    #[test]
    fn format_specific_fields() {
        let ty = og_engine::node_type("Reader").unwrap();
        let spec = |key: &str| ty.params.iter().find(|s| s.key == key).unwrap();
        let mut n = GNode {
            id: "a".into(),
            kind: "Reader".into(),
            name: "Reader".into(),
            params: Default::default(),
            comment: String::new(),
            comment_box: None,
            width: None,
            disabled: false,
            off_wires: Vec::new(),
            bends: Vec::new(),
        };
        let shown = |n: &GNode, key: &str| relevant(n, spec(key), None, false, Path::new(""));
        assert!(!shown(&n, "x") && !shown(&n, "layer") && shown(&n, "path") && !shown(&n, "pattern") && !shown(&n, "header"));
        n.params.insert("path".into(), Json::String("data/towns.CSV".into()));
        assert!(shown(&n, "x") && shown(&n, "encoding") && shown(&n, "crs") && !shown(&n, "layer"));
        n.params.insert("path".into(), Json::String("areas.gpkg".into()));
        assert!(!shown(&n, "x") && shown(&n, "layer") && shown(&n, "layer_attr") && !shown(&n, "encoding"));
        assert!(!shown(&n, "zip_file") && !shown(&n, "vt_zoom"));
        // A zip file, also on the web, says which file in it; vector tiles their zoom level.
        n.params.insert("path".into(), Json::String("https://example.org/data.zip?x=1".into()));
        assert!(shown(&n, "zip_file") && !shown(&n, "vt_zoom"));
        n.params.insert("path".into(), Json::String("roads.pmtiles".into()));
        assert!(shown(&n, "vt_zoom") && shown(&n, "vt_pieces") && !shown(&n, "zip_file"));
        n.params.insert("path".into(), Json::String("https://tiles.example.org/{z}/{x}/{y}.pbf".into()));
        assert!(shown(&n, "vt_zoom") && shown(&n, "tiles_most") && shown(&n, "within") && !shown(&n, "crs") && !shown(&n, "x"));
        // A workbook has sheets and a first row, and no coordinate system.
        n.params.insert("path".into(), Json::String("book.XLSX".into()));
        assert!(shown(&n, "layer") && shown(&n, "header") && !shown(&n, "crs") && !shown(&n, "x"));
        // What the file name is written as is only asked for when it is written at all.
        assert!(shown(&n, "filename_attr") && !shown(&n, "filename_part"));
        n.params.insert("filename_attr".into(), Json::String("source".into()));
        assert!(shown(&n, "filename_part"));

        // A folder has a filter, and the filter says what kind of files they are.
        n.params.insert("path".into(), Json::String("data".into()));
        n.params.insert("pattern".into(), Json::String("*.csv".into()));
        let folder = Sources { files: Vec::new(), folder: Some((PathBuf::from("data"), vec!["*.csv".to_string()])), url: None };
        let shown = |n: &GNode, key: &str| relevant(n, spec(key), Some(&folder), false, Path::new(""));
        assert!(shown(&n, "pattern") && shown(&n, "recursive") && shown(&n, "x") && !shown(&n, "layer"));
        // A folder of zip files of heights, as Lantmäteriet gives grid 50+: the file in each
        // zip, and with *.xyz there, how the cells are read.
        n.params.insert("pattern".into(), Json::String("*.zip".into()));
        let zips = Sources { files: Vec::new(), folder: Some((PathBuf::from("data"), vec!["*.zip".to_string()])), url: None };
        let in_zips = |n: &GNode, key: &str| relevant(n, spec(key), Some(&zips), false, Path::new(""));
        assert!(in_zips(&n, "zip_file") && !in_zips(&n, "raster_as"));
        n.params.insert("zip_file".into(), Json::String("*.xyz".into()));
        assert!(in_zips(&n, "raster_as"));
        n.params.remove("zip_file");
        n.params.insert("pattern".into(), Json::String("*.csv".into()));
        // A path with a * in it is its own filter.
        n.params.insert("path".into(), Json::String("data/roads_*.shp".into()));
        let folder = Sources { files: Vec::new(), folder: Some((PathBuf::from("data"), vec!["roads_*.shp".to_string()])), url: None };
        assert!(!relevant(&n, spec("pattern"), Some(&folder), false, Path::new("")) && relevant(&n, spec("encoding"), Some(&folder), false, Path::new("")));

        // A writer to a workbook chooses a sheet and how the geometry is written.
        let ty = og_engine::node_type("Writer").unwrap();
        let spec = |key: &str| ty.params.iter().find(|s| s.key == key).unwrap();
        let mut w = GNode {
            id: "w".into(),
            kind: "Writer".into(),
            name: "Writer".into(),
            params: Default::default(),
            comment: String::new(),
            comment_box: None,
            width: None,
            disabled: false,
            off_wires: Vec::new(),
            bends: Vec::new(),
        };
        w.params.insert("path".into(), Json::String("out/result.xlsx".into()));
        assert!(
            relevant(&w, spec("layer"), None, false, Path::new(""))
                && relevant(&w, spec("geometry"), None, false, Path::new(""))
                && !relevant(&w, spec("encoding"), None, false, Path::new(""))
        );
    }
}

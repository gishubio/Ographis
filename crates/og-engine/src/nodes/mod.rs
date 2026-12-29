//! The node types: readers, tools and writers. Each type describes its ports and
//! parameters, so that a user interface can be built from the description, and has a
//! function that runs the node.

use crate::csv_io::{self, typed_column, CsvReadOpts, CsvWriteOpts, GeomMode};
use crate::expr::{self, Row};
use crate::geom::{self, AreaIndex, Center, Clipper, Family};
use crate::io::{Backend, FieldSize, Notes, RasterMode, ReadOpts, SheetStyle, WriteOpts};
use crate::model::{
    coerce, crs_label, err, fmt_count, infer_type, parse_crs, parse_number, Feature, Field, FieldType, GbError, Result, Table, Value, KNOWN_CRS,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub type Params = serde_json::Map<String, serde_json::Value>;
pub type Inputs = HashMap<&'static str, Arc<Table>>;
/// What a node gives, by output port. Most ports have fixed names; some tools name them
/// after their settings.
pub type Outputs = Vec<(std::borrow::Cow<'static, str>, Table)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Reader,
    Transformer,
    Writer,
}

#[derive(Debug, Clone, Copy)]
pub enum ParamKind {
    /// The streams that come in on a port that keeps them apart, each with how it is drawn:
    /// colours, sizes and order.
    MapLayers(&'static str),
    /// The name of an attribute to add, or nothing. In the program a tick box, which fills in
    /// the name given here when it is ticked.
    OptionalName(&'static str),
    /// Every attribute of a port with what to do with it: keep, rename or remove, in an order.
    AttributeTable(&'static str),
    /// New attributes, each with a name and an expression for its value, on a port.
    NewAttributes(&'static str),
    /// A list of values of an attribute, one per line, with a way to take them from the data:
    /// (the port, the key of the parameter that names the attribute).
    Values(&'static str, &'static str),
    Text,
    /// Text that is not shown as it is written, such as a password.
    Secret,
    /// The name of a database connection from the settings of the user.
    Connection,
    /// Rows of a path into JSON and the attribute it goes to: (the port, the key of the
    /// parameter that names the attribute with the JSON).
    JsonPaths(&'static str, &'static str),
    /// A choice from a list of (value, label).
    Choice(&'static [(&'static str, &'static str)]),
    /// Some of a list of (value, label), ticked: kept as a list of the values.
    Picks(&'static [(&'static str, &'static str)]),
    /// The name of an API connection from the settings of the user.
    ApiConnection,
    Crs,
    /// One or more attributes from the stream on the named input port.
    Attributes(&'static str),
    /// One attribute from the stream on the named input port.
    Attribute(&'static str),
    /// An expression evaluated against the stream on the named input port.
    Expression(&'static str),
    /// Code, such as SQL, over several lines, with {attributes} of the stream on the named
    /// input port put in.
    Code(&'static str),
    FileOpen,
    /// A file, a folder, or a file name pattern with * in it.
    Source,
    FileSave,
    /// One or more layers of the file in the parameter `path`: tables in a GeoPackage,
    /// sheets in an Excel workbook.
    Layers,
    /// Text where spaces count, such as a separator or a text to search for.
    Exact,
    /// Pairs of old and new name.
    Renames(&'static str),
    /// Attributes of the stream on the named port, each with an order: up or down.
    SortKeys(&'static str),
    /// Checks of attribute values, a row for each attribute, on the named port.
    Checks(&'static str),
    /// Rows of a name and a test over the stream on the named port, in order: the outputs of
    /// Test, or the rules of Check attributes with what to say when one does not hold.
    Cases(&'static str),
    /// Ranges of numbers, each with a value, for an attribute on the named port.
    Ranges(&'static str),
    /// Pairs of a value and what it becomes, with a way to take the values from the data:
    /// (the port, the key of the parameter that names the attribute).
    Mapping(&'static str, &'static str),
    /// The data type and size of chosen attributes from the stream on the named input port.
    Schema(&'static str),
    /// A model of its own, as the inside of a tool made of other tools.
    Model,
    /// Files and folders, one on each row: a list of paths, or one text separated by ;.
    Files,
}

#[derive(Debug, Clone, Copy)]
pub struct ParamSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: ParamKind,
    pub default: &'static str,
    pub hint: &'static str,
}

/// The port that the features a tool cannot handle go to, when it is set to send them there.
pub const REJECTED: &str = "Rejected";
/// The setting, kept with the settings of any tool, that sends them there.
pub const REJECTED_KEY: &str = "rejected";
/// The column of Rejected that tells why a feature could not be handled.
pub const REJECTED_WHY: &str = "rejected_why";

/// Runs a tool that sends what it cannot handle to Rejected. When it stops on an error, the
/// features that make it stop are found by halves of what came in, each half run on its own,
/// and it runs again without them. They go to Rejected with what the tool said about each.
/// A tool that works on all features together, such as one that sums them, then works on
/// those it can handle. When no feature alone makes it stop, the error stands.
pub fn run_rejecting(ty: &NodeType, p: &P, inputs: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let rejected = |whole: Option<&Table>, bad: Vec<(Feature, String)>| -> Table {
        let mut t = whole.map(|t| t.like()).unwrap_or_default();
        t.fields.push(Field::new(REJECTED_WHY, FieldType::Text));
        for (mut f, why) in bad {
            f.attrs.push(Value::Text(why));
            t.features.push(f);
        }
        t
    };
    // The port whose features are looked through: the first with features.
    let port = ty.inputs.iter().copied().find(|k| inputs.get(k).is_some_and(|t| !t.features.is_empty() && t.grid.is_none() && t.image.is_none()));
    let main = port.and_then(|k| inputs.get(k)).or_else(|| ty.inputs.first().and_then(|k| inputs.get(k))).cloned();
    let first = crate::crash::guarded(ctx.node_name, || (ty.run)(p, inputs, ctx));
    let error = match first {
        Ok(mut outs) => {
            outs.push((REJECTED.into(), rejected(main.as_deref(), Vec::new())));
            return Ok(outs);
        }
        Err(e) => e,
    };
    let (Some(port), Some(whole)) = (port, main) else { return Err(error) };
    let kept = (std::mem::take(&mut ctx.notes), ctx.files.len(), ctx.sources.len());
    let n = whole.features.len();
    let started = std::time::Instant::now();
    let mut bad: Vec<(usize, String)> = Vec::new();
    let mut todo = vec![(n / 2, n), (0, n / 2)];
    let mut runs = 0;
    let mut gave_up = false;
    let numbered = regex::Regex::new(r"^Feature \d+: ").ok();
    while let Some((lo, hi)) = todo.pop() {
        if lo >= hi {
            continue;
        }
        if runs >= 2_000 || started.elapsed().as_secs() > 120 || !ctx.gate.going() {
            gave_up = true;
            break;
        }
        runs += 1;
        (ctx.progress)("looked for the features it cannot handle", runs as u64, None);
        let mut part = whole.like();
        part.mesh = whole.mesh.clone();
        part.features = whole.features[lo..hi].to_vec();
        let mut some = inputs.clone();
        some.insert(port, Arc::new(part));
        let r = crate::crash::guarded(ctx.node_name, || (ty.run)(p, &some, ctx));
        ctx.notes = Notes::default();
        if let Err(e) = r {
            if hi - lo == 1 {
                // "Feature 1: …" counts within the part tried, so the number is left out.
                let why = numbered.as_ref().map_or(e.0.clone(), |r| r.replace(&e.0, "").into_owned());
                bad.push((lo, why));
            } else {
                let mid = (lo + hi) / 2;
                todo.push((mid, hi));
                todo.push((lo, mid));
            }
        }
    }
    ctx.notes = kept.0;
    ctx.files.truncate(kept.1);
    ctx.sources.truncate(kept.2);
    // Stopping on every feature is a fault of the setup, not of the features.
    if gave_up || bad.is_empty() || bad.len() == n {
        return Err(error);
    }
    let mut good = whole.like();
    good.mesh = whole.mesh.clone();
    good.features = whole.features.iter().enumerate().filter(|(k, _)| !bad.iter().any(|b| b.0 == *k)).map(|(_, f)| f.clone()).collect();
    let mut rest = inputs.clone();
    rest.insert(port, Arc::new(good));
    let mut outs = crate::crash::guarded(ctx.node_name, || (ty.run)(p, &rest, ctx)).map_err(|_| error)?;
    ctx.notes.warn(format!(
        "{} of {} features could not be handled and went to {}, with why in {}. The first: {}",
        fmt_count(bad.len() as u64),
        fmt_count(n as u64),
        REJECTED,
        REJECTED_WHY,
        bad[0].1
    ));
    let bad: Vec<(Feature, String)> = bad.into_iter().map(|(k, why)| (whole.features[k].clone(), why)).collect();
    outs.push((REJECTED.into(), rejected(Some(&whole), bad)));
    Ok(outs)
}

#[derive(Clone, Copy)]
pub struct NodeType {
    /// The name of the type in workspace files. It is never changed, so that old files
    /// can still be read.
    pub name: &'static str,
    /// The name that is shown: what the tool does, as a verb.
    pub title: &'static str,
    /// A type that still runs in old workspaces but is no longer offered in lists.
    pub hidden: bool,
    pub group: Group,
    /// Subheading for tools in a list: "Attributes" or "Geometry". Empty for readers and writers.
    pub category: &'static str,
    pub desc: &'static str,
    pub inputs: &'static [&'static str],
    pub outputs: &'static [&'static str],
    /// For a tool whose outputs follow its settings: the names of the output ports. The
    /// fixed `outputs` are then only an example.
    pub ports: Option<fn(&P) -> Vec<String>>,
    pub params: &'static [ParamSpec],
    pub run: fn(&P, &Inputs, &mut NodeCtx) -> Result<Outputs>,
    /// One short line about how the node is set up, to show under its name.
    pub summary: fn(&P) -> String,
}

impl NodeType {
    /// The input ports of a node of this type with the given parameters: those of a tool made
    /// of other tools follow the model inside it.
    pub fn inputs_for(&self, params: &Params) -> Vec<&'static str> {
        if self.name == "CustomTool" {
            custom096::input_ports(params)
        } else {
            self.inputs.to_vec()
        }
    }

    /// The output ports of a node of this type with the given parameters, and Rejected when
    /// it is asked to send what it cannot handle there.
    pub fn outputs_for(&self, params: &Params) -> Vec<String> {
        let mut out: Vec<String> = match self.ports {
            Some(f) => f(&P::new(params, self.params)),
            None => self.outputs.iter().map(|p| p.to_string()).collect(),
        };
        if self.rejects(params) && !out.iter().any(|p| p == REJECTED) {
            out.push(REJECTED.to_string());
        }
        out
    }

    /// Whether a node of this type can send the features it cannot handle to Rejected: a tool
    /// that features come into.
    pub fn can_reject(&self) -> bool {
        self.group == Group::Transformer && !self.inputs.is_empty()
    }

    /// Whether the node is set to send the features it cannot handle to Rejected.
    pub fn rejects(&self, params: &Params) -> bool {
        self.can_reject() && params.get(REJECTED_KEY).is_some_and(|v| v.as_bool() == Some(true) || v.as_str() == Some("true"))
    }
}

/// What a node gets to know about its surroundings.
pub struct NodeCtx<'a> {
    pub backend: Option<&'a dyn Backend>,
    /// The folder that relative paths start from, normally where the workspace file is.
    pub base_dir: &'a Path,
    pub node_name: &'a str,
    pub notes: Notes,
    /// The files a writer has written.
    pub files: Vec<PathBuf>,
    /// The files a reader has read.
    pub sources: Vec<PathBuf>,
    /// The local time when the run started. All nodes in a run see the same time.
    pub now: chrono::NaiveDateTime,
    /// Tells the run how far a long step has come: what is done ("read"), how many so
    /// far, and how many in all when that is known. The run writes it in the log.
    pub progress: &'a dyn Fn(&str, u64, Option<u64>),
    /// Writes a line of its own in the log at once, as it is.
    pub say: &'a dyn Fn(crate::run::Level, &str),
    /// Whether the user has stopped or paused the run. Long steps look at it now and then.
    pub gate: Gate<'a>,
    /// Each connection into a port that keeps its streams apart, such as the layers of
    /// Draw map, in the order of the connections.
    pub parts: Vec<Part>,
    /// The input ports that nothing is connected to.
    pub open_ports: Vec<&'static str>,
    /// The files the outputs have written so far in the run, with the names of the outputs.
    /// Make zip file runs last and packs them.
    pub written: Vec<(String, PathBuf)>,
    /// The variables of the model, for a tool that runs a model of its own inside.
    pub variables: &'a [crate::run::Variable],
    /// When a large file goes through the model in chunks: which chunk this is, from 0. A
    /// writer adds every chunk after the first to what the first wrote. 0 when the whole
    /// stream comes at once.
    pub chunk: usize,
    /// The features that came in before this chunk, so that the number of a feature, $id,
    /// goes on from where the chunk before ended.
    pub rows_before: usize,
}

/// The flags by which a run is stopped and paused from outside, such as from the window.
#[derive(Clone, Copy)]
pub struct Gate<'a> {
    pub stop: &'a std::sync::atomic::AtomicBool,
    pub pause: &'a std::sync::atomic::AtomicBool,
}

impl Gate<'_> {
    /// Whether the run may go on. While it is paused this waits, until it is resumed or
    /// stopped.
    pub fn going(&self) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        while self.pause.load(Relaxed) && !self.stop.load(Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        !self.stop.load(Relaxed)
    }

    /// `work` for each of `n` rows, spread over the cores, with the results in the order of
    /// the rows. Stops with STOPPED when the run is stopped, and with the first error.
    pub fn each<T: Send>(&self, n: usize, work: impl Fn(usize) -> crate::model::Result<T> + Sync + Send) -> crate::model::Result<Vec<T>> {
        use rayon::prelude::*;
        // Some eight runs of rows for each core: few enough that light work is not lost in
        // handing it out, many enough that a few groups still go to as many cores.
        let run = (n / (rayon::current_num_threads() * 8)).max(1);
        (0..n)
            .into_par_iter()
            .with_min_len(run)
            .map(|i| {
                if i % run.min(256) == 0 && !self.going() {
                    return err(crate::model::STOPPED);
                }
                work(i)
            })
            .collect()
    }
}

/// One stream into a port that keeps its streams apart.
#[derive(Debug, Clone)]
pub struct Part {
    pub port: &'static str,
    /// Where it comes from, as "node:port". The key of the stream in the settings.
    pub from: String,
    /// The name of the node it comes from, and the port when the node has several.
    pub label: String,
    /// A title for it in a report or on a slide: the name of the node when it has one,
    /// otherwise its comment when that is a short line, otherwise the name of the tool.
    pub heading: String,
    pub table: Arc<Table>,
}

/// Whether the streams into a port are kept apart, each as a part, rather than put together
/// as one stream.
pub fn keeps_apart(kind: &str, port: &str) -> bool {
    matches!(
        (kind, port),
        ("MapRenderer", "Layers")
            | ("RasterMosaicker", "Rasters")
            | ("RasterCalculator", "Rasters")
            | ("LayeredPdfWriter", "Layers")
            | ("QgisProjectWriter", "Layers")
            | ("SldWriter", "Layers")
            | ("WebMapWriter", "Layers")
            | ("ReportWriter", "Sections")
            | ("SlideWriter", "Pictures")
            | ("Viewer", "Input")
            | ("SceneRenderer", "Models")
    )
}

impl<'a> NodeCtx<'a> {
    /// Whether the run has been stopped. A step that sees it ends with the error `STOPPED`.
    /// While the run is paused this waits.
    pub fn stopped(&self) -> bool {
        !self.gate.going()
    }

    pub fn resolve(&self, path: &str) -> PathBuf {
        let p = Path::new(path);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.base_dir.join(p)
        }
    }
    fn backend(&self, what: &str) -> Result<&'a dyn Backend> {
        self.backend.ok_or_else(|| GbError(format!("{} needs the GDAL support, which is not loaded.", what)))
    }
    /// Is the coordinate system in degrees? `None` if that cannot be determined.
    pub fn geographic(&self, crs: Option<u32>) -> Option<bool> {
        is_geographic(self.backend, crs)
    }
}

pub fn is_geographic(backend: Option<&dyn Backend>, crs: Option<u32>) -> Option<bool> {
    let code = crs?;
    if let Some(c) = KNOWN_CRS.iter().find(|c| c.0 == code) {
        return Some(c.2);
    }
    backend.and_then(|b| b.crs_info(code)).map(|i| i.geographic)
}

/// Reprojects a table to another coordinate system.
pub fn reproject(table: &Table, to: u32, backend: Option<&dyn Backend>) -> Result<Table> {
    let from = match table.crs {
        Some(c) => c,
        None if !table.has_geometry() => return Ok(Table { crs: None, ..table.clone() }),
        None => return err("The stream has no coordinate system and cannot be reprojected."),
    };
    if from == to {
        return Ok(table.clone());
    }
    let b = backend.ok_or_else(|| GbError("Reprojecting between coordinate systems needs the GDAL support, which is not loaded.".into()))?;
    if let Some(c) = &table.points {
        return Ok(crate::cloud::reproject(c, from, to, Some(b))?.into_table(Some(to)));
    }
    // A grid or a picture is warped into the new system, cell by cell, and the stream is its
    // new outline.
    if let Some(image) = &table.image {
        let grid = match &table.grid {
            Some(g) => Some(b.warp_grid(g, to)?),
            None => None,
        };
        return Ok(b.warp_image(image, from, to)?.into_table_with(Some(to), grid));
    }
    if let Some(grid) = &table.grid {
        return Ok(b.warp_grid(grid, to)?.into_table());
    }
    let mut out = table.clone();
    out.crs = Some(to);
    geom::transform_all(out.features.iter_mut().filter_map(|f| f.geom.as_mut()), |xs, ys| b.transform(from, to, xs, ys))?;
    // A model goes along: its corners are reprojected, and its heights stay.
    if let Some(m) = &table.mesh {
        let mut m = (**m).clone();
        let (mut xs, mut ys): (Vec<f64>, Vec<f64>) = m.positions.iter().map(|p| (p[0], p[1])).unzip();
        b.transform(from, to, &mut xs, &mut ys)?;
        for (p, (x, y)) in m.positions.iter_mut().zip(xs.into_iter().zip(ys)) {
            p[0] = x;
            p[1] = y;
        }
        out.mesh = Some(Arc::new(m));
    }
    Ok(out)
}

/// The most cells a grid put together from several has.
pub const GRID_CELLS: usize = 40_000_000;

/// Merges several tables into one. The schemas are united, and tables in another
/// coordinate system are reprojected to the first one. `what` names the tables in the
/// warning about that: "incoming streams" or "files".
pub fn merge_tables(tables: Vec<Arc<Table>>, backend: Option<&dyn Backend>, what: &str, notes: &mut Notes) -> Result<Arc<Table>> {
    match tables.len() {
        0 => return Ok(Arc::new(Table::default())),
        1 => return Ok(tables.into_iter().next().unwrap()),
        _ => {}
    }
    // Pictures in one coordinate system, such as the tiles of an orthophoto, become one.
    if tables.iter().all(|t| t.image.is_some()) && tables.iter().all(|t| t.crs == tables[0].crs) {
        let images: Vec<&crate::model::RasterImage> = tables.iter().filter_map(|t| t.image.as_deref()).collect();
        let img = raster::mosaic_images(&images, 60_000_000).ok_or_else(|| GbError("There is no picture to put together.".into()))?;
        notes.info(format!("{} pictures put together into {} × {} pixels", images.len(), img.width, img.height));
        // The values of the cells are put together too, when every picture has them.
        let grid = if tables.iter().all(|t| t.grid.is_some()) {
            let grids: Vec<&crate::model::Grid> = tables.iter().filter_map(|t| t.grid.as_deref()).collect();
            crate::model::Grid::mosaic(&grids, GRID_CELLS)
        } else {
            None
        };
        return Ok(Arc::new(img.into_table_with(tables[0].crs, grid)));
    }
    // Point clouds, such as the tiles of a laser scanning, are put together into one, in the
    // coordinate system of the first.
    if tables.iter().all(|t| t.points.is_some()) {
        let crs = tables[0].crs;
        let mut all = crate::cloud::Cloud::default();
        for (k, t) in tables.iter().enumerate() {
            let c = t.points.as_deref().expect("a cloud");
            let moved;
            let c = match (t.crs, crs) {
                (Some(from), Some(to)) if from != to => {
                    moved = crate::cloud::reproject(c, from, to, backend)?;
                    &moved
                }
                _ => c,
            };
            if k == 0 {
                all = c.clone();
            } else {
                all.append(c);
            }
        }
        notes.info(format!("{} point clouds put together, {} points", tables.len(), crate::model::fmt_count(all.len() as u64)));
        return Ok(Arc::new(all.into_table(crs)));
    }
    // Grids, such as the tiles of a terrain model, are put together into one grid.
    if tables.iter().all(|t| t.grid.is_some()) {
        let grids: Vec<&crate::model::Grid> = tables.iter().filter_map(|t| t.grid.as_deref()).collect();
        let crs = grids[0].crs;
        let same: Vec<&crate::model::Grid> = grids.iter().copied().filter(|g| g.crs == crs).collect();
        if same.len() < grids.len() {
            notes.warn(format!(
                "{} grids are in another coordinate system than the first, and were left out. Grids are not reprojected.",
                grids.len() - same.len()
            ));
        }
        let sizes: Vec<f64> = same.iter().map(|g| g.cell_size().0).collect();
        if sizes.iter().any(|s| (s - sizes[0]).abs() > 1e-9 * sizes[0].abs().max(1.0)) {
            notes.warn("The grids have different cell sizes. They were put together with the coarsest.".to_string());
        }
        let grid = crate::model::Grid::mosaic(&same, GRID_CELLS).ok_or_else(|| GbError("There is no grid to put together.".into()))?;
        notes.info(format!("{} grids put together into {} × {} cells", same.len(), grid.width, grid.height));
        return Ok(Arc::new(grid.into_table()));
    }
    let crs = tables.iter().find(|t| t.crs.is_some() && !t.is_empty()).or_else(|| tables.iter().find(|t| t.crs.is_some())).and_then(|t| t.crs);
    let mut out = Table {
        mesh: None,
        points: None,
        series: None,
        fields: Vec::new(),
        crs,
        features: Vec::new(),
        raster: !tables.is_empty() && tables.iter().all(|t| t.raster),
        image: None,
        grid: None,
    };
    for t in &tables {
        for f in &t.fields {
            match out.field_index(&f.name) {
                Some(i) => out.fields[i].ty = out.fields[i].ty.widen(f.ty),
                None => out.fields.push(f.clone()),
            }
        }
    }
    // Models, such as several OBJ files, become one when every stream has one.
    let all_models = tables.iter().all(|t| t.mesh.is_some());
    let mut models: Vec<Arc<crate::mesh::Mesh>> = Vec::new();
    for t in tables {
        let t: Arc<Table> = match (t.crs, crs) {
            (Some(a), Some(b)) if a != b => {
                notes.warn(format!("The {} have different coordinate systems. {} was reprojected to {}.", what, crs_label(Some(a)), crs_label(Some(b))));
                Arc::new(reproject(&t, b, backend)?)
            }
            _ => t,
        };
        let map: Vec<Option<usize>> = out.fields.iter().map(|f| t.field_index(&f.name)).collect();
        for f in &t.features {
            let attrs = map.iter().zip(&out.fields).map(|(src, field)| src.map_or(Value::Null, |i| coerce(f.attrs[i].clone(), field.ty))).collect();
            out.features.push(Feature { z: f.z.clone(), attrs, geom: f.geom.clone() });
        }
        if let Some(m) = &t.mesh {
            models.push(m.clone());
        }
    }
    if all_models && !models.is_empty() {
        let refs: Vec<&crate::mesh::Mesh> = models.iter().map(|m| m.as_ref()).collect();
        out.mesh = Some(Arc::new(crate::mesh::Mesh::merge(&refs)));
    }
    Ok(Arc::new(out))
}

/// What a writer is told about one attribute: the type to write it as, and its size.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FieldRule {
    /// `None` keeps the type the attribute has.
    pub ty: Option<FieldType>,
    /// The largest number of characters in a text.
    pub length: Option<u32>,
    /// The number of decimals in a decimal number.
    pub decimals: Option<u32>,
}

/// Rewrites attributes as a writer has been told to: another type, a largest length for
/// text, a number of decimals. Returns the new table and the sizes to give the file.
pub fn apply_field_rules(table: &Table, rules: &[(String, FieldRule)], notes: &mut Notes) -> (Table, HashMap<String, FieldSize>) {
    let mut out = table.clone();
    let mut sizes = HashMap::new();
    for (name, rule) in rules {
        let Some(i) = out.field_index(name) else {
            notes.warn(format!("The attribute {} has settings in the output but is not in the stream.", name));
            continue;
        };
        let ty = rule.ty.unwrap_or(out.fields[i].ty);
        let (mut not_numbers, mut cut) = (0usize, 0usize);
        for f in &mut out.features {
            let v = std::mem::replace(&mut f.attrs[i], Value::Null);
            f.attrs[i] = match (ty, v) {
                (_, Value::Null) => Value::Null,
                (FieldType::Text, v) => {
                    let text = v.to_text();
                    match rule.length {
                        Some(n) if text.chars().count() > n as usize => {
                            cut += 1;
                            Value::Text(text.chars().take(n as usize).collect())
                        }
                        _ => Value::Text(text),
                    }
                }
                (FieldType::Int, v) => match v.as_f64().or_else(|| parse_number(&v.to_text())) {
                    Some(x) => Value::Int(x.round() as i64),
                    None => {
                        not_numbers += 1;
                        Value::Null
                    }
                },
                (FieldType::Real, v) => match v.as_f64().or_else(|| parse_number(&v.to_text())) {
                    Some(x) => match rule.decimals {
                        Some(d) => {
                            let k = 10f64.powi(d.min(15) as i32);
                            Value::Real((x * k).round() / k)
                        }
                        None => Value::Real(x),
                    },
                    None => {
                        not_numbers += 1;
                        Value::Null
                    }
                },
            };
        }
        out.fields[i].ty = ty;
        if not_numbers > 0 {
            notes.warn(format!("{} values in {} are not numbers and were left empty.", not_numbers, name));
        }
        if cut > 0 {
            notes.warn(format!("{} values in {} are longer than {} characters and were cut.", cut, name, rule.length.unwrap_or(0)));
        }
        let size = FieldSize { length: rule.length, decimals: if ty == FieldType::Real { rule.decimals } else { None } };
        if size != FieldSize::default() {
            sizes.insert(name.clone(), size);
        }
    }
    (out, sizes)
}

/// Parameters with the defaults filled in, and helpers for reading them.
pub struct P<'a> {
    pub values: &'a Params,
    specs: &'static [ParamSpec],
}

impl<'a> P<'a> {
    pub fn new(values: &'a Params, specs: &'static [ParamSpec]) -> P<'a> {
        P { values, specs }
    }
    /// The value as text. Empty text and a missing value give the default, and `None` if that is empty too.
    pub fn get(&self, key: &str) -> Option<String> {
        let own = match self.values.get(key) {
            Some(serde_json::Value::String(s)) => Some(s.trim().to_string()),
            Some(serde_json::Value::Number(n)) => Some(n.to_string()),
            Some(serde_json::Value::Bool(b)) => Some(b.to_string()),
            _ => None,
        };
        own.filter(|s| !s.is_empty()).or_else(|| self.specs.iter().find(|s| s.key == key).map(|s| s.default.to_string()).filter(|s| !s.is_empty()))
    }
    /// The value exactly as it was written, spaces included. For separators and search texts.
    pub fn exact(&self, key: &str) -> String {
        match self.values.get(key) {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(serde_json::Value::Number(n)) => n.to_string(),
            _ => self.specs.iter().find(|s| s.key == key).map(|s| s.default.to_string()).unwrap_or_default(),
        }
    }
    pub fn need(&self, key: &str, what: &str) -> Result<String> {
        self.get(key).ok_or_else(|| GbError(what.to_string()))
    }
    pub fn flag(&self, key: &str) -> bool {
        matches!(self.get(key).as_deref(), Some("true") | Some("1") | Some("yes") | Some("ja"))
    }
    /// A list where an entry may be a fixed text in single quotes, which can hold commas:
    /// `'0', kod, ' - ', namn`. The quotes are kept, for the tool to tell the entries apart.
    pub fn list_quoted(&self, key: &str) -> Vec<String> {
        match self.values.get(key) {
            Some(serde_json::Value::Array(_)) => self.list(key),
            _ => self.get(key).map(|s| split_quoted(&s)).unwrap_or_default(),
        }
    }
    /// A list: either a JSON list or comma-separated text.
    pub fn list(&self, key: &str) -> Vec<String> {
        match self.values.get(key) {
            Some(serde_json::Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect(),
            _ => self.get(key).map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default(),
        }
    }
    /// Paths of files and folders: a JSON list, or one text separated by ; as in older models.
    pub fn paths(&self, key: &str) -> Vec<String> {
        match self.values.get(key) {
            Some(serde_json::Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect(),
            _ => self.get(key).map(|s| s.split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default(),
        }
    }
    /// A list of values that may hold commas: a JSON list, or one value per line.
    pub fn list_exact(&self, key: &str) -> Vec<String> {
        match self.values.get(key) {
            Some(serde_json::Value::Array(a)) => a
                .iter()
                .filter_map(|v| match v {
                    serde_json::Value::String(s) => Some(s.trim().to_string()),
                    serde_json::Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .filter(|s| !s.is_empty())
                .collect(),
            Some(serde_json::Value::String(s)) => s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(),
            _ => Vec::new(),
        }
    }
    /// Renames: either a JSON object or lines of the form old=new.
    pub fn pairs(&self, key: &str) -> Vec<(String, String)> {
        match self.values.get(key) {
            Some(serde_json::Value::Object(o)) => o.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.trim().to_string(), s.trim().to_string()))).collect(),
            Some(serde_json::Value::String(s)) => s
                .lines()
                .filter_map(|l| l.split_once('=').map(|(a, b)| (a.trim().to_string(), b.trim().to_string())))
                .filter(|(a, b)| !a.is_empty() && !b.is_empty())
                .collect(),
            _ => Vec::new(),
        }
    }
    /// Pairs of a value and what it becomes: a JSON list of [from, to], or lines of the
    /// form from=to. In the order they are stored, empty values allowed on the right.
    pub fn mapping(&self, key: &str) -> Vec<(String, String)> {
        let text = |v: &serde_json::Value| match v {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => String::new(),
        };
        match self.values.get(key) {
            Some(serde_json::Value::Array(rows)) => rows
                .iter()
                .filter_map(|r| r.as_array().filter(|a| a.len() == 2).map(|a| (text(&a[0]), text(&a[1]))))
                .filter(|(a, _)| !a.trim().is_empty())
                .collect(),
            Some(serde_json::Value::Object(o)) => o.iter().map(|(k, v)| (k.clone(), text(v))).collect(),
            Some(serde_json::Value::String(s)) => {
                s.lines().filter_map(|l| l.split_once('=').map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))).filter(|(a, _)| !a.is_empty()).collect()
            }
            _ => Vec::new(),
        }
    }
    /// The settings for single attributes: a JSON object from attribute name to
    /// `{"type": …, "length": …, "decimals": …}`. In the order they are stored.
    pub fn schema(&self, key: &str) -> Vec<(String, FieldRule)> {
        let number = |v: Option<&serde_json::Value>| match v {
            Some(serde_json::Value::Number(n)) => n.as_u64().map(|n| n as u32),
            Some(serde_json::Value::String(s)) => s.trim().parse::<u32>().ok(),
            _ => None,
        };
        match self.values.get(key) {
            Some(serde_json::Value::Object(o)) => o
                .iter()
                .filter_map(|(name, v)| {
                    let v = v.as_object()?;
                    let ty = match v.get("type").and_then(|t| t.as_str()).unwrap_or("") {
                        "text" => Some(FieldType::Text),
                        "integer" => Some(FieldType::Int),
                        "decimal" => Some(FieldType::Real),
                        _ => None,
                    };
                    Some((name.clone(), FieldRule { ty, length: number(v.get("length")), decimals: number(v.get("decimals")) }))
                })
                .filter(|(_, r)| *r != FieldRule::default())
                .collect(),
            _ => Vec::new(),
        }
    }
    pub fn crs(&self, key: &str) -> Result<Option<u32>> {
        self.get(key).map(|s| parse_crs(&s)).transpose()
    }
}

fn input<'a>(inp: &'a Inputs, port: &str) -> &'a Table {
    inp.get(port).map(|t| t.as_ref()).expect("the run always fills in every input port")
}

pub(crate) fn ext_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn is_text_format(ext: &str) -> bool {
    matches!(ext, "csv" | "txt" | "tsv")
}

pub fn is_spreadsheet(ext: &str) -> bool {
    matches!(ext, "xlsx" | "ods")
}

/// The formats an output writes as a picture: the image of the stream, not its features.
pub fn is_image_format(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif" | "mp4" | "tif" | "tiff" | "pdf" | "svg")
}

/// A choice of yes or no, stored as true or false.
pub const YES_NO: &[(&str, &str)] = &[("false", "No"), ("true", "Yes")];
const ENCODINGS: &[(&str, &str)] = &[
    ("", "Detect"),
    ("utf-8", "UTF-8"),
    ("windows-1252", "Windows-1252: Western Europe, as Swedish files from Windows"),
    ("iso-8859-15", "ISO-8859-15: Western Europe, with €"),
    ("windows-1250", "Windows-1250: Central Europe"),
    ("windows-1251", "Windows-1251: Cyrillic"),
    ("windows-1257", "Windows-1257: the Baltic"),
];

pub use attr_filter::{cases_of, checks_of, pattern_regex, value_problems, Check};
pub use attr_table::{
    attribute_rules, attribute_types, manager_from_old, manager_is_old, natural_cmp, new_attributes, rules_json, sort_cmp, sort_keys, type_of_name, AttrAction,
    SORT_DIRECTIONS,
};
pub use attr_text::{change_case, replace_text, substring};
pub use attr_values::round_to;
pub use attr_values::{make_ranges, ranges_of, Range};
pub use chart::{alphabetical, BACKGROUNDS as CHART_BACKGROUNDS, COLOURS as CHART_COLOURS};
pub use database::{connection as postgis_connection, named_connection, sql_literal, SqlTemplate};
pub use geom_inspect::geometry_problem;
pub use input::reads_in_parts;
pub(crate) use input::{file_for_parts, read_in_parts};
pub use input::{
    is_gtfs_folder, is_plain_json, is_service, is_tileset, is_url, is_wcs, osm_tags, reader_sources, service_name, source_ext, wildcard_match, Sources,
    DEFAULT_PATTERN, READ_FORMATS, SERVICE_PREFIXES, WEB_SERVICES,
};
pub use json::{geojson, json_paths_of, name_of_path};
pub use map::{arrange_layers, map_chart_colour, map_layers, map_layers_json, map_template, MapLayer, LAYER_KEYS};
pub use output::{output_kind, view_name, writer_file, NameTemplate, OUTPUT_FORMATS, OUTPUT_GROUPS, SHEET_COLORS, SHEET_FONTS, WRITER_FORMATS};
pub use raster::mosaic_images;

mod animate;
mod attr_filter;
mod attr_table;
mod attr_text;
mod attr_values;
mod buildings096;
mod chart;
mod database;
mod diorama;
mod geom_inspect;
mod geom_make;
mod geom_overlay;
mod geom_shape;
mod geom_transform;
mod input;
mod json;
mod lighter096;
mod live;
mod map;
mod models091;
mod more_tools;
mod network;
mod network091;
mod osm;
mod output;
mod overture_dl;
mod pointcloud089;
pub use pointcloud089::class_port;
mod anim097;
mod audit;
mod cartogram;
mod changes;
mod custom096;
mod dashboard;
mod engines096;
mod figures;
mod flows;
mod generalize;
mod geodata;
mod gtfs;
mod h3_097;
mod ifc096;
pub mod junction;
mod lengths096;
mod lineref097;
mod locate096;
mod minecraft097;
mod movement096;
mod place096;
mod pointcloud090;
mod props;
mod raster;
mod raster089;
mod raster090;
mod raster096;
mod remote;
mod scene;
mod scene096;
mod solid;
mod splats096;
mod statistics;
mod stats096;
#[cfg(test)]
mod tests086;
#[cfg(test)]
mod tests087;
#[cfg(test)]
mod tests097;
#[cfg(test)]
mod tests0974;
#[cfg(test)]
mod tests0975;
#[cfg(test)]
mod tests0976;
mod tools088;
mod tools091;
mod tools094;
mod tools095;
mod tools097b;
mod xsd097;
pub use custom096::inner_model;
mod vector093;
pub mod vector_tiles;
#[cfg(test)]
pub(crate) use solid::add_block;
mod terrain;
mod terrain0975;
mod web;
pub use web::{constant_text, try_request, Tried};
mod workflow;

// Some modules have helpers that others use, such as same_crs in geom_overlay. Every
// module reaches them, and what is here, through `use super::*`.
use attr_filter::*;
use attr_values::*;
use geom_inspect::*;
use geom_overlay::*;
use geom_transform::*;
use input::*;
use output::*;

// ---------- The registry ----------

fn choice_label(list: &[(&str, &str)], v: &str) -> String {
    list.iter().find(|c| c.0 == v).map(|c| c.1).unwrap_or(v).to_string()
}

/// Every node type, from the modules by category. The order is that of the modules; the
/// palette sorts the tools by name.
pub static NODE_TYPES: std::sync::LazyLock<Vec<NodeType>> = std::sync::LazyLock::new(|| {
    [
        input::TYPES,
        output::TYPES,
        database::TYPES,
        attr_filter::TYPES,
        attr_values::TYPES,
        attr_text::TYPES,
        attr_table::TYPES,
        geom_overlay::TYPES,
        geom_shape::TYPES,
        geom_make::TYPES,
        geom_transform::TYPES,
        geom_inspect::TYPES,
        web::TYPES,
        json::TYPES,
        map::TYPES,
        chart::TYPES,
        scene::TYPES,
        solid::TYPES,
        diorama::TYPES,
        more_tools::TYPES,
        tools088::TYPES,
        tools091::TYPES,
        network091::TYPES,
        models091::TYPES,
        buildings096::TYPES,
        lighter096::TYPES,
        overture_dl::TYPES,
        raster089::TYPES,
        raster090::TYPES,
        remote::TYPES,
        vector093::TYPES,
        tools094::TYPES,
        tools097b::TYPES,
        tools095::TYPES,
        ifc096::TYPES,
        xsd097::TYPES,
        lineref097::TYPES,
        minecraft097::TYPES,
        anim097::TYPES,
        engines096::TYPES,
        splats096::TYPES,
        place096::TYPES,
        gtfs::TYPES,
        h3_097::TYPES,
        junction::TYPES,
        cartogram::TYPES,
        generalize::TYPES,
        geodata::TYPES,
        live::TYPES,
        animate::TYPES,
        stats096::TYPES,
        movement096::TYPES,
        locate096::TYPES,
        changes::TYPES,
        statistics::TYPES,
        dashboard::TYPES,
        flows::TYPES,
        lengths096::TYPES,
        raster096::TYPES,
        custom096::TYPES,
        pointcloud089::TYPES,
        pointcloud090::TYPES,
        osm::TYPES,
        terrain::TYPES,
        terrain0975::TYPES,
        raster::TYPES,
        network::TYPES,
        workflow::TYPES,
    ]
    .concat()
});

pub fn node_type(name: &str) -> Option<&'static NodeType> {
    NODE_TYPES.iter().find(|t| t.name == name)
}

/// Runs one tool on tables in memory, for the tests of the tools: its outputs and notes.
#[cfg(test)]
pub(crate) fn run_for_test(kind: &str, params: &[(&str, &str)], given: Vec<(&'static str, Table)>) -> Result<(Outputs, Notes)> {
    let values: Params = params.iter().map(|(k, v)| (k.to_string(), serde_json::Value::String(v.to_string()))).collect();
    run_for_test_with(kind, values, given)
}

/// As run_for_test, with the parameters as JSON, for those that are lists.
#[cfg(test)]
pub(crate) fn run_for_test_with(kind: &str, values: Params, given: Vec<(&'static str, Table)>) -> Result<(Outputs, Notes)> {
    let t = node_type(kind).expect("a tool of that name");
    let p = P::new(&values, t.params);
    let mut inp: Inputs = HashMap::new();
    for port in t.inputs_for(&values) {
        inp.insert(port, Arc::new(Table::default()));
    }
    // The streams also come as parts, as the run gives them to tools that keep them apart.
    let mut parts = Vec::new();
    for (port, table) in given {
        let table = Arc::new(table);
        parts.push(Part { port, from: format!("test:{}", port), label: port.to_string(), heading: port.to_string(), table: table.clone() });
        inp.insert(port, table);
    }
    let (stop, pause) = (std::sync::atomic::AtomicBool::new(false), std::sync::atomic::AtomicBool::new(false));
    let mut ctx = NodeCtx {
        backend: None,
        base_dir: Path::new("."),
        node_name: kind,
        notes: Notes::default(),
        files: Vec::new(),
        sources: Vec::new(),
        now: chrono::NaiveDateTime::default(),
        progress: &|_, _, _| {},
        say: &|_, _| {},
        gate: Gate { stop: &stop, pause: &pause },
        parts,
        open_ports: Vec::new(),
        written: Vec::new(),
        variables: &[],
        chunk: 0,
        rows_before: 0,
    };
    let out = (t.run)(&p, &inp, &mut ctx)?;
    Ok((out, ctx.notes))
}

/// Splits a list at its commas, except those inside an entry that begins with a single
/// quote, which goes on to the closing quote ('' is a quote inside it). The entries are
/// trimmed, but what is inside quotes is kept as it is. A quote elsewhere, as in O'Brien, is
/// an ordinary character.
pub fn split_quoted(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let start = i;
        if i < chars.len() && chars[i] == '\'' {
            i += 1;
            while i < chars.len() {
                if chars[i] == '\'' {
                    if chars.get(i + 1) == Some(&'\'') {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
        }
        while i < chars.len() && chars[i] != ',' {
            i += 1;
        }
        out.push(chars[start..i].iter().collect::<String>().trim().to_string());
        i += 1;
    }
    out.into_iter().filter(|x| !x.is_empty()).collect()
}

/// A fixed text written in single quotes, with '' for a quote inside it, or None if the
/// entry is not one.
pub fn quoted_text(entry: &str) -> Option<String> {
    let inner = entry.strip_prefix('\'')?.strip_suffix('\'')?;
    Some(inner.replace("''", "'"))
}

#[cfg(test)]
mod quoted_tests {
    use super::*;

    #[test]
    fn fixed_texts_in_quotes_keep_their_commas_and_spaces() {
        assert_eq!(split_quoted("'0', kod"), ["'0'", "kod"]);
        assert_eq!(split_quoted("namn, ', ', ort"), ["namn", "', '", "ort"]);
        assert_eq!(split_quoted("'it''s, here', b"), ["'it''s, here'", "b"]);
        assert_eq!(split_quoted("O'Brien, kod"), ["O'Brien", "kod"]);
        assert_eq!(split_quoted(" a ,, b "), ["a", "b"]);
        assert_eq!(quoted_text("'it''s'"), Some("it's".to_string()));
        assert_eq!(quoted_text("' '"), Some(" ".to_string()));
        assert_eq!(quoted_text("kod"), None);
    }
}

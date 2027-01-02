//! Rasters, such as GeoTIFF, read into features: a point or a square for each cell with the
//! values of the bands, or one area that is the outline of the raster.

use crate::epsg_of;
use gdal::raster::GdalDataType;
use gdal::Metadata;
use gdal::{Dataset, DatasetOptions, GdalOpenFlags};
use geo::{Coord, LineString, Point, Polygon};
use og_engine::io::{LayerInfo, Notes, RasterMode, ReadOpts};
use og_engine::{Feature, Field, FieldType, GbError, Result, Table, Value};
use std::ffi::CString;
use std::path::Path;

/// A raster with more cells than this is only read with a limit, or as its outline. Each
/// cell becomes a feature, and they are all held in memory.
pub const MAX_CELLS: usize = 5_000_000;

fn open(path: &Path) -> Result<Dataset> {
    if crate::wcs::is_wcs(path) {
        return crate::wcs::open(path);
    }
    let p = crate::gdal_path(path);
    og_engine::web::check_offline(&p.to_string_lossy())?;
    Dataset::open_ex(&p, DatasetOptions { open_flags: GdalOpenFlags::GDAL_OF_RASTER | GdalOpenFlags::GDAL_OF_READONLY, ..Default::default() })
        .map_err(|e| GbError(format!("Cannot open {} as a raster: {}", path.display(), e)))
}

/// Where a point in cell coordinates lies: column and row from the upper left corner.
fn place(gt: &[f64; 6], col: f64, row: f64) -> Coord<f64> {
    Coord { x: gt[0] + col * gt[1] + row * gt[2], y: gt[3] + col * gt[4] + row * gt[5] }
}

fn square(gt: &[f64; 6], col: f64, row: f64, w: f64, h: f64) -> Polygon<f64> {
    let ring = vec![place(gt, col, row), place(gt, col + w, row), place(gt, col + w, row + h), place(gt, col, row + h), place(gt, col, row)];
    Polygon::new(LineString::new(ring), vec![])
}

/// The names of the bands as attributes: the description of a band when it has one that no
/// other band has, otherwise band_1, band_2 and so on.
fn band_names(ds: &Dataset) -> Vec<String> {
    let n = ds.raster_count();
    let described: Vec<String> = (1..=n)
        .map(|i| crate::cube::band_label(ds, i).or_else(|| ds.rasterband(i).ok().and_then(|b| b.description().ok())).unwrap_or_default())
        .map(|d| d.trim().chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect::<String>())
        .collect();
    (0..n)
        .map(|i| {
            let d = &described[i];
            let fallback = format!("band_{}", i + 1);
            let clash = d.is_empty()
                || matches!(d.as_str(), "col" | "row")
                || described.iter().filter(|x| *x == d).count() > 1
                || (0..n).any(|k| k != i && format!("band_{}", k + 1) == *d);
            if clash {
                fallback
            } else {
                d.clone()
            }
        })
        .collect()
}

fn georeferencing(ds: &Dataset, path: &Path) -> Result<[f64; 6]> {
    match ds.geo_transform() {
        Ok(gt) if gt != [0.0, 1.0, 0.0, 0.0, 0.0, 1.0] => Ok(gt),
        // GDAL reads no world file for some formats, such as WebP: Ographis does.
        _ => og_engine::basemap::world_file(path).ok_or_else(|| GbError(format!("{} has no coordinates: the raster is not georeferenced.", path.display()))),
    }
}

fn crs_of(ds: &Dataset) -> Option<u32> {
    ds.spatial_ref().ok().filter(|s| !s.is_local()).as_ref().and_then(epsg_of)
}

fn type_name(t: GdalDataType) -> String {
    t.name().to_lowercase()
}

/// The part of a raster that a rectangle covers, as (first column, first row, columns,
/// rows), when only that part is to be read. A rectangle in another coordinate system is
/// reprojected first. Only part of a raster on the web (a Cloud Optimized GeoTIFF) is then
/// fetched, and from its overviews when it is read coarser.
fn window(
    size: (usize, usize),
    gt: &[f64; 6],
    within: Option<([f64; 4], Option<u32>)>,
    crs: Option<u32>,
    path: &Path,
) -> Result<Option<(usize, usize, usize, usize)>> {
    let Some((r, rect_crs)) = within else { return Ok(None) };
    if gt[2] != 0.0 || gt[4] != 0.0 {
        return Ok(None);
    }
    let mut xs = vec![r[0], r[2], r[2], r[0], (r[0] + r[2]) / 2.0, (r[0] + r[2]) / 2.0, r[0], r[2]];
    let mut ys = vec![r[1], r[1], r[3], r[3], r[1], r[3], (r[1] + r[3]) / 2.0, (r[1] + r[3]) / 2.0];
    if let (Some(from), Some(to)) = (rect_crs, crs) {
        if from != to {
            let (s, t) = (crate::srs_from_epsg(from)?, crate::srs_from_epsg(to)?);
            let ct = gdal::spatial_ref::CoordTransform::new(&s, &t).map_err(|e| GbError(format!("Cannot reproject the rectangle: {}", e)))?;
            ct.transform_coords(&mut xs, &mut ys, &mut []).map_err(|e| GbError(format!("Cannot reproject the rectangle: {}", e)))?;
        }
    }
    let cols: Vec<f64> = xs.iter().map(|x| (x - gt[0]) / gt[1]).collect();
    let rows: Vec<f64> = ys.iter().map(|y| (y - gt[3]) / gt[5]).collect();
    let lo = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min).floor().max(0.0);
    let hi = |v: &[f64], n: usize| v.iter().copied().fold(f64::NEG_INFINITY, f64::max).ceil().min(n as f64);
    let (c0, c1, r0, r1) = (lo(&cols), hi(&cols, size.0), lo(&rows), hi(&rows, size.1));
    if c1 <= c0 || r1 <= r0 {
        return Err(GbError(format!("The rectangle does not reach into {}.", path.display())));
    }
    Ok(Some((c0 as usize, r0 as usize, (c1 - c0) as usize, (r1 - r0) as usize)))
}

pub fn read(path: &Path, opts: &ReadOpts, notes: &mut Notes) -> Result<Table> {
    // A data cube: the variable asked for, through GDAL as a raster of its own.
    if crate::cube::is_cube(path) {
        let var = crate::cube::choose(path, opts.layer.as_deref(), notes)?;
        return read(&var, &ReadOpts { layer: None, ..opts.clone() }, notes);
    }
    // A coverage of a WCS: the one asked for, and only within a rectangle, since the
    // whole of it may be far more than is wanted, from a server that is shared.
    if crate::wcs::is_wcs(path) && (!crate::wcs::resolved(path) || opts.layer.is_some()) {
        let one = crate::wcs::coverage(path, opts.layer.as_deref(), notes)?;
        debug_assert!(crate::wcs::resolved(&one));
        return read(&one, &ReadOpts { layer: None, ..opts.clone() }, notes);
    }
    if crate::wcs::is_wcs(path) && opts.within.is_none() && opts.raster != RasterMode::Extent {
        return Err(GbError(
            "A coverage of a WCS is read within a rectangle: set Only within to a rectangle, or read the coverage as its outline first to see where it lies."
                .into(),
        ));
    }
    let ds = open(path)?;
    let gt = georeferencing(&ds, path)?;
    let (w, h) = ds.raster_size();
    let bands = ds.raster_count();
    if bands == 0 {
        return Err(GbError(format!("{} has no bands.", path.display())));
    }
    let crs = match crs_of(&ds) {
        Some(c) => Some(c),
        None => {
            if opts.crs.is_none() {
                return Err(GbError(format!("{} does not say which coordinate system it is in. Set the coordinate system in the input.", path.display())));
            }
            opts.crs
        }
    };
    let first = ds.rasterband(1).map_err(|e| GbError(format!("Cannot read the first band: {}", e)))?;

    if matches!(opts.raster, RasterMode::Image | RasterMode::Grid) {
        let part = window((w, h), &gt, opts.within, crs, path)?;
        if let Some((_, _, pw, ph)) = part {
            notes.info(format!("read within the rectangle: {} × {} of {} × {} cells", pw, ph, w, h));
        }
        let band = crate::cube::step_band(&ds, opts.step.as_deref())?;
        if bands > 1 {
            if let Some(label) = crate::cube::band_label(&ds, band) {
                notes.info(format!("the step {} of {}: {}; choose another as the time step", band, bands, label));
            }
        }
        let mut t = if opts.raster == RasterMode::Image {
            read_image(&ds, gt, crs, part, band, path, notes)
        } else {
            read_grid(&ds, gt, crs, opts.cell_size, part, band, path, notes)
        }?;
        // Rows from south to north, as in many cubes, are turned to run from the north.
        if gt[5] > 0.0 && gt[2] == 0.0 && gt[4] == 0.0 {
            flip_rows(&mut t);
        }
        return Ok(t);
    }
    if opts.raster == RasterMode::Extent {
        let fields = vec![
            Field::new("columns", FieldType::Int),
            Field::new("rows", FieldType::Int),
            Field::new("bands", FieldType::Int),
            Field::new("cell_width", FieldType::Real),
            Field::new("cell_height", FieldType::Real),
            Field::new("data_type", FieldType::Text),
            Field::new("nodata", FieldType::Real),
        ];
        let attrs = vec![
            Value::Int(w as i64),
            Value::Int(h as i64),
            Value::Int(bands as i64),
            Value::Real((gt[1] * gt[1] + gt[4] * gt[4]).sqrt()),
            Value::Real((gt[2] * gt[2] + gt[5] * gt[5]).sqrt()),
            Value::Text(type_name(first.band_type())),
            first.no_data_value().map(Value::Real).unwrap_or(Value::Null),
        ];
        let geom = square(&gt, 0.0, 0.0, w as f64, h as f64);
        return Ok(Table {
            mesh: None,
            points: None,
            series: None,
            fields,
            crs,
            features: vec![Feature { z: None, attrs, geom: Some(geo::Geometry::Polygon(geom)) }],
            raster: true,
            image: None,
            grid: None,
        });
    }

    // Only the cells within the rectangle, when one is set.
    let (c0, r0, pw, ph) = match window((w, h), &gt, opts.within, crs, path)? {
        Some(part) => {
            notes.info(format!("read within the rectangle: {} × {} of {} × {} cells", part.2, part.3, w, h));
            part
        }
        None => (0, 0, w, h),
    };
    let cells = pw * ph;
    if cells > MAX_CELLS && opts.limit.is_none_or(|l| l > MAX_CELLS) {
        return Err(GbError(format!(
            "{} has {} cells ({} × {}), and each would become a feature. Set the largest number of features in the input, read within a smaller rectangle, or read the raster as a grid or as its outline.",
            path.display(),
            cells,
            pw,
            ph
        )));
    }
    let names = band_names(&ds);
    let mut fields = vec![Field::new("col", FieldType::Int), Field::new("row", FieldType::Int)];
    let mut kinds = Vec::new();
    let mut nodata = Vec::new();
    let mut handles = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let band = ds.rasterband(i + 1).map_err(|e| GbError(format!("Cannot read band {}: {}", i + 1, e)))?;
        let integer = band.band_type().is_integer();
        fields.push(Field::new(name, if integer { FieldType::Int } else { FieldType::Real }));
        kinds.push(integer);
        nodata.push(band.no_data_value());
        handles.push(band);
    }
    let mut features = Vec::new();
    let mut skipped = 0usize;
    // A coverage of a WCS is asked for in one piece: row by row, GDAL would fetch whole
    // blocks of the coverage for each row.
    let whole: Option<Vec<Vec<f64>>> = if crate::wcs::is_wcs(path) {
        let mut all = Vec::with_capacity(handles.len());
        for band in &handles {
            let buf =
                band.read_as::<f64>((c0 as isize, r0 as isize), (pw, ph), (pw, ph), None).map_err(|e| GbError(format!("Cannot read the coverage: {}", e)))?;
            all.push(buf.into_shape_and_vec().1);
        }
        Some(all)
    } else {
        None
    };
    'rows: for row in r0..r0 + ph {
        // One row at a time, so that a limit stops the reading early.
        let mut values = Vec::with_capacity(handles.len());
        for (b, band) in handles.iter().enumerate() {
            if let Some(all) = &whole {
                let from = (row - r0) * pw;
                values.push(all[b][from..from + pw].to_vec());
                continue;
            }
            let buf =
                band.read_as::<f64>((c0 as isize, row as isize), (pw, 1), (pw, 1), None).map_err(|e| GbError(format!("Cannot read row {}: {}", row + 1, e)))?;
            values.push(buf.into_shape_and_vec().1);
        }
        for col in c0..c0 + pw {
            let at = col - c0;
            let empty = |b: usize| {
                let v = values[b][at];
                v.is_nan() || nodata[b].is_some_and(|n| v == n || (n.is_nan() && v.is_nan()))
            };
            // A cell without a value in any band is not part of the data.
            if (0..handles.len()).all(empty) {
                skipped += 1;
                continue;
            }
            if opts.limit.is_some_and(|l| features.len() >= l) {
                break 'rows;
            }
            let mut attrs = vec![Value::Int(col as i64), Value::Int(row as i64)];
            for b in 0..handles.len() {
                attrs.push(match (empty(b), kinds[b]) {
                    (true, _) => Value::Null,
                    (false, true) => Value::Int(values[b][at] as i64),
                    (false, false) => Value::Real(values[b][at]),
                });
            }
            let geom = match opts.raster {
                RasterMode::Cells => geo::Geometry::Polygon(square(&gt, col as f64, row as f64, 1.0, 1.0)),
                _ => geo::Geometry::Point(Point::from(place(&gt, col as f64 + 0.5, row as f64 + 0.5))),
            };
            features.push(Feature { z: None, attrs, geom: Some(geom) });
        }
    }
    if skipped > 0 {
        notes.info(format!("{} cells without a value were left out", skipped));
    }
    Ok(Table { mesh: None, points: None, series: None, fields, crs, features, raster: true, image: None, grid: None })
}

/// The values of a picture or a grid turned upside down, with their place, so that the first
/// row is the northernmost.
fn flip_rows(t: &mut Table) {
    fn flip<T: Clone>(v: &mut [T], w: usize, h: usize, per: usize) {
        for r in 0..h / 2 {
            let (a, b) = (r * w * per, (h - 1 - r) * w * per);
            for k in 0..w * per {
                v.swap(a + k, b + k);
            }
        }
    }
    let turn = |gt: &mut [f64; 6], h: usize| {
        gt[3] += gt[5] * h as f64;
        gt[5] = -gt[5];
    };
    if let Some(img) = t.image.as_mut() {
        let img = std::sync::Arc::make_mut(img);
        flip(&mut img.rgba, img.width, img.height, 4);
        turn(&mut img.geotransform, img.height);
    }
    if let Some(g) = t.grid.as_mut() {
        let g = std::sync::Arc::make_mut(g);
        flip(&mut g.values, g.width, g.height, 1);
        for b in g.bands.iter_mut() {
            flip(b, g.width, g.height, 1);
        }
        turn(&mut g.geotransform, g.height);
    }
}

/// The raster as one layer, for the list of layers and for `og info`. A cube has a layer
/// for each variable.
pub fn layers(path: &Path) -> Result<Vec<LayerInfo>> {
    if crate::cube::is_cube(path) {
        let mut out = Vec::new();
        for (name, gdal_name) in crate::cube::variables(path)? {
            let mut l = layers(Path::new(&gdal_name))?;
            for x in l.iter_mut() {
                x.name = name.clone();
            }
            out.extend(l);
        }
        return Ok(out);
    }
    let ds = open(path)?;
    let (w, h) = ds.raster_size();
    let srs = ds.spatial_ref().ok().filter(|s| !s.is_local());
    let mut fields = vec![Field::new("col", FieldType::Int), Field::new("row", FieldType::Int)];
    for (i, name) in band_names(&ds).into_iter().enumerate() {
        let integer = ds.rasterband(i + 1).map(|b| b.band_type().is_integer()).unwrap_or(false);
        fields.push(Field::new(name, if integer { FieldType::Int } else { FieldType::Real }));
    }
    Ok(vec![LayerInfo {
        name: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        count: Some((w * h) as u64),
        crs: srs.as_ref().and_then(epsg_of),
        crs_name: srs.as_ref().and_then(|s| s.name()),
        geometry: format!("raster, {} × {} cells, {} {}", w, h, ds.raster_count(), if ds.raster_count() == 1 { "band" } else { "bands" }),
        fields,
    }])
}

/// The most cells a grid is read with. A larger raster is read with coarser cells.
pub const MAX_GRID_CELLS: usize = 40_000_000;

/// The first band as values on a grid, at the cell size asked for, or coarser when the
/// raster has more cells than a grid can hold. GDAL averages the cells when it reads them
/// coarser. Cells without a value are NaN.
#[allow(clippy::too_many_arguments)]
fn read_grid(
    ds: &Dataset,
    gt: [f64; 6],
    crs: Option<u32>,
    cell_size: Option<f64>,
    part: Option<(usize, usize, usize, usize)>,
    which: usize,
    path: &Path,
    notes: &mut Notes,
) -> Result<Table> {
    let (full_w, full_h) = ds.raster_size();
    let (x0, y0, w, h) = part.unwrap_or((0, 0, full_w, full_h));
    let gt = [gt[0] + x0 as f64 * gt[1], gt[1], gt[2], gt[3] + y0 as f64 * gt[5], gt[4], gt[5]];
    let own = (gt[1] * gt[1] + gt[4] * gt[4]).sqrt();
    if gt[2] != 0.0 || gt[4] != 0.0 {
        return Err(GbError(format!("{} is turned against north, and a grid has to be straight. Warp it with GDAL first.", path.display())));
    }
    // How many cells of the file go into one cell of the grid, across and down.
    let mut factor = cell_size.map_or(1.0, |c| (c / own).max(1.0));
    if (w as f64 / factor) * (h as f64 / factor) > MAX_GRID_CELLS as f64 {
        factor = ((w * h) as f64 / MAX_GRID_CELLS as f64).sqrt().ceil().max(factor);
        notes.warn(format!(
            "{} has {} × {} cells, more than a grid holds, so it was read with cells of {}. Set the cell size in the input to choose.",
            path.display(),
            w,
            h,
            og_engine::model::fmt_real(own * factor)
        ));
    }
    let (gw, gh) = (((w as f64 / factor).round() as usize).max(1), ((h as f64 / factor).round() as usize).max(1));
    let band = ds.rasterband(which).map_err(|e| GbError(format!("Cannot read band {}: {}", which, e)))?;
    let nodata = band.no_data_value();
    // A coverage of a WCS is asked for at the cells of the grid, and the server makes them;
    // averaged here, GDAL would ask for every cell of the coverage within the rectangle,
    // far more than a server gives in one answer.
    let resample = if gw < w && !crate::wcs::is_wcs(path) { Some(gdal::raster::ResampleAlg::Average) } else { None };
    let mut values = read_rows(&band, (x0, y0, w, h), (gw, gh), resample, crate::wcs::is_wcs(path))
        .map_err(|e| GbError(format!("Cannot read {}: {}", path.display(), e)))?;
    if let Some(n) = nodata {
        let n = n as f32;
        for v in values.iter_mut() {
            if *v == n {
                *v = f32::NAN;
            }
        }
    }
    let sx = gt[1] * w as f64 / gw as f64;
    let sy = gt[5] * h as f64 / gh as f64;
    // The other bands go along, with the names of all, as the depth and its uncertainty of
    // a BAG, or the colours of a satellite picture, which Spectral index can then use.
    let count = ds.raster_count();
    let mut bands = Vec::new();
    let mut meta = og_engine::model::GridMeta::default();
    if which == 1 && (2..=16).contains(&count) {
        for i in 2..=count {
            let b = ds.rasterband(i).map_err(|e| GbError(format!("Cannot read band {}: {}", i, e)))?;
            let nd = b.no_data_value();
            let mut v = read_rows(&b, (x0, y0, w, h), (gw, gh), resample, crate::wcs::is_wcs(path))
                .map_err(|e| GbError(format!("Cannot read {}: {}", path.display(), e)))?;
            if let Some(n) = nd {
                v.iter_mut().filter(|x| **x == n as f32).for_each(|x| *x = f32::NAN);
            }
            bands.push(v);
        }
        let names = band_names(ds);
        if names.iter().any(|n| !n.starts_with("band_")) {
            meta.names = names;
        }
    }
    let grid = og_engine::model::Grid { bands, meta, width: gw, height: gh, values, geotransform: [gt[0], sx, 0.0, gt[3], 0.0, sy], crs };
    if let Some((lo, hi)) = grid.range() {
        notes.info(format!("a grid of {} × {} cells of {}, values from {} to {}", gw, gh, og_engine::model::fmt_real(sx.abs()), lo, hi));
    }
    Ok(grid.into_table())
}

/// The cells of a band within a window, at the size of the grid. A coverage of a WCS is
/// asked for in strips of rows, as GDAL's own tools do, since GDAL fails to ask for a large
/// coverage in one piece. Why a coverage is not averaged is said where `read_grid` reads it.
fn read_rows(
    band: &gdal::raster::RasterBand,
    (x0, y0, w, h): (usize, usize, usize, usize),
    (gw, gh): (usize, usize),
    resample: Option<gdal::raster::ResampleAlg>,
    wcs: bool,
) -> std::result::Result<Vec<f32>, gdal::errors::GdalError> {
    let strip = if wcs { 256 } else { gh };
    let mut out = Vec::with_capacity(gw * gh);
    let mut row = 0;
    while row < gh {
        let rows = strip.min(gh - row);
        // The rows of the source these rows of the grid come from.
        let from = y0 + (row as f64 * h as f64 / gh as f64).round() as usize;
        let to = y0 + ((row + rows) as f64 * h as f64 / gh as f64).round() as usize;
        let buf = band.read_as::<f32>((x0 as isize, from as isize), (w, (to - from).max(1)), (gw, rows), resample)?;
        out.extend(buf.into_shape_and_vec().1);
        row += rows;
    }
    Ok(out)
}

/// The largest picture that is read, in pixels.
pub const MAX_PIXELS: usize = 60_000_000;

/// A raster as a picture. Three or four bands of bytes are its colours. Anything else is
/// shown in grey from the first band, from its lowest value to its highest. Cells without a
/// value are see-through.
#[allow(clippy::too_many_arguments)]
fn read_image(
    ds: &Dataset,
    gt: [f64; 6],
    crs: Option<u32>,
    part: Option<(usize, usize, usize, usize)>,
    which: usize,
    _path: &Path,
    notes: &mut Notes,
) -> Result<Table> {
    let (x0, y0, full_w, full_h) = part.unwrap_or((0, 0, ds.raster_size().0, ds.raster_size().1));
    let gt = [gt[0] + x0 as f64 * gt[1], gt[1], gt[2], gt[3] + y0 as f64 * gt[5], gt[4], gt[5]];
    // A large raster is read smaller, as GDAL makes it from its overviews or by averaging,
    // so that it can be shown. The cells then cover more ground.
    let k = if full_w * full_h > MAX_PIXELS { ((full_w * full_h) as f64 / MAX_PIXELS as f64).sqrt().ceil() as usize } else { 1 };
    let (w, h) = (full_w.div_ceil(k).max(1), full_h.div_ceil(k).max(1));
    let gt = if k > 1 {
        notes.info(format!("{} × {} cells is more than can be shown, so it was read at {} × {}, each cell {} times as wide", full_w, full_h, w, h, k));
        let (sx, sy) = (full_w as f64 / w as f64, full_h as f64 / h as f64);
        [gt[0], gt[1] * sx, gt[2] * sy, gt[3], gt[4] * sx, gt[5] * sy]
    } else {
        gt
    };
    let bands = ds.raster_count();
    let read = |i: usize| -> Result<(Vec<f64>, Option<f64>, GdalDataType)> {
        let band = ds.rasterband(i).map_err(|e| GbError(format!("Cannot read band {}: {}", i, e)))?;
        let resample = if k > 1 { Some(gdal::raster::ResampleAlg::Average) } else { None };
        let buf = band
            .read_as::<f64>((x0 as isize, y0 as isize), (full_w, full_h), (w, h), resample)
            .map_err(|e| GbError(format!("Cannot read band {}: {}", i, e)))?;
        Ok((buf.into_shape_and_vec().1, band.no_data_value(), band.band_type()))
    };
    let mut rgba = vec![0u8; w * h * 4];
    let first = read(1)?;
    let colours = bands >= 3 && first.2 == GdalDataType::UInt8 && which == 1 && crate::cube::band_label(ds, 1).is_none();
    // A step of a cube other than the first is shown in grey, and its values go first.
    let first = if which != 1 && !colours { read(which)? } else { first };
    let to_f32 = |b: &(Vec<f64>, Option<f64>, GdalDataType)| -> Vec<f32> {
        b.0.iter().map(|v| if v.is_nan() || b.1.is_some_and(|n| *v == n) { f32::NAN } else { *v as f32 }).collect()
    };
    // The values of the bands, for a click on the map: all of them, as many as fit.
    let mut kept: Vec<Vec<f32>> = Vec::new();
    let keep_bands = if gt[2] == 0.0 && gt[4] == 0.0 { (MAX_GRID_CELLS / (w * h).max(1)).min(bands).min(32) } else { 0 };
    if colours {
        let (g, b) = (read(2)?, read(3)?);
        let a = if bands >= 4 { Some(read(4)?) } else { None };
        for k in 0..w * h {
            let empty = first.1.is_some_and(|n| first.0[k] == n) && g.1.is_some_and(|n| g.0[k] == n) && b.1.is_some_and(|n| b.0[k] == n);
            rgba[k * 4] = first.0[k] as u8;
            rgba[k * 4 + 1] = g.0[k] as u8;
            rgba[k * 4 + 2] = b.0[k] as u8;
            rgba[k * 4 + 3] = if empty { 0 } else { a.as_ref().map_or(255, |a| a.0[k] as u8) };
        }
        // A picture of colours with more bands than red, green, blue and alpha keeps them all.
        if bands > 4 && keep_bands > 0 {
            for i in 1..=keep_bands {
                kept.push(to_f32(&read(i)?));
            }
        }
    } else {
        let (values, nodata, _) = &first;
        let empty = |v: f64| v.is_nan() || nodata.is_some_and(|n| v == n);
        let (lo, hi) = values.iter().filter(|v| !empty(**v)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
        let span = if hi > lo { hi - lo } else { 1.0 };
        for (k, v) in values.iter().enumerate() {
            if empty(*v) {
                continue;
            }
            let grey = (((v - lo) / span) * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[k * 4..k * 4 + 4].copy_from_slice(&[grey, grey, grey, 255]);
        }
        if lo.is_finite() {
            let others = if bands > 1 { format!("; a click on the map gives the values of all {} bands", keep_bands.max(1)) } else { String::new() };
            notes.info(format!("band {} shown in grey from {} to {}{}", which, og_engine::model::fmt_real(lo), og_engine::model::fmt_real(hi), others));
        }
        if keep_bands > 0 {
            kept.push(to_f32(&first));
            for i in 2..=keep_bands {
                kept.push(to_f32(&read(i)?));
            }
        }
    }
    let image = og_engine::model::RasterImage { vector: None, width: w, height: h, rgba, geotransform: gt };
    // The values of the bands go along, so that a click on the map tells the values of a
    // cell. A picture of red, green and blue carries its colours, which tell them already.
    let grid = if kept.is_empty() {
        None
    } else {
        let values = kept.remove(0);
        Some(og_engine::model::Grid { width: w, height: h, values, geotransform: gt, crs, bands: kept, meta: Default::default() })
    };
    Ok(image.into_table_with(crs, grid))
}

/// A raster in memory with its place and coordinate system, to warp.
fn mem_dataset<T: gdal::raster::GdalType + Copy>(width: usize, height: usize, bands: &[Vec<T>], gt: [f64; 6], epsg: u32) -> Result<Dataset> {
    let mem = gdal::DriverManager::get_driver_by_name("MEM").map_err(|e| GbError(format!("GDAL has no in-memory driver: {}", e)))?;
    let mut ds = mem.create_with_band_type::<T, _>("", width, height, bands.len()).map_err(|e| GbError(format!("Cannot make a raster in memory: {}", e)))?;
    ds.set_geo_transform(&gt).map_err(|e| GbError(format!("Cannot place the raster: {}", e)))?;
    let mut srs = gdal::spatial_ref::SpatialRef::from_epsg(epsg).map_err(|e| GbError(format!("EPSG:{} is not known: {}", epsg, e)))?;
    // East is x, also in systems such as SWEREF 99 12 00 whose official order is north first.
    srs.set_axis_mapping_strategy(gdal::spatial_ref::AxisMappingStrategy::TraditionalGisOrder);
    ds.set_spatial_ref(&srs).map_err(|e| GbError(format!("Cannot give the raster its coordinate system: {}", e)))?;
    for (i, data) in bands.iter().enumerate() {
        let mut band = ds.rasterband(i + 1).map_err(|e| GbError(format!("Cannot write band {}: {}", i + 1, e)))?;
        let mut buf = gdal::raster::Buffer::new((width, height), data.clone());
        band.write((0, 0), (width, height), &mut buf).map_err(|e| GbError(format!("Cannot write band {}: {}", i + 1, e)))?;
    }
    Ok(ds)
}

/// Where a raster lands in another coordinate system, as GDAL suggests: the place of its
/// upper left corner and its cells, and its size. The cells keep about their size.
fn suggested(src: &Dataset, to: u32) -> Result<([f64; 6], usize, usize)> {
    let opt = CString::new(format!("DST_SRS=EPSG:{}", to)).unwrap();
    let mut opts = [opt.as_ptr() as *mut std::ffi::c_char, std::ptr::null_mut()];
    // SAFETY: the dataset is open, the options are a list ended by null that lives through
    // the call, and the transformer is destroyed after use.
    unsafe {
        let t = gdal_sys::GDALCreateGenImgProjTransformer2(src.c_dataset(), std::ptr::null_mut(), opts.as_mut_ptr());
        if t.is_null() {
            return Err(GbError(format!("Cannot reproject the raster to EPSG:{}", to)));
        }
        let mut gt = [0.0f64; 6];
        let (mut w, mut h) = (0i32, 0i32);
        let rv = gdal_sys::GDALSuggestedWarpOutput(src.c_dataset(), Some(gdal_sys::GDALGenImgProjTransform), t, gt.as_mut_ptr(), &mut w, &mut h);
        gdal_sys::GDALDestroyGenImgProjTransformer(t);
        if rv != gdal_sys::CPLErr::CE_None || w <= 0 || h <= 0 {
            return Err(GbError(format!("Cannot work out where the raster lands in EPSG:{}", to)));
        }
        Ok((gt, w as usize, h as usize))
    }
}

/// A grid of values in another coordinate system, with the values between cells taken
/// from the four nearest, or for classes, such as land cover, the value of the nearest cell:
/// a class between two others is no class. Cells outside the grid get no value.
pub fn warp_grid(g: &og_engine::model::Grid, to: u32) -> Result<og_engine::model::Grid> {
    let from = g.crs.ok_or_else(|| GbError("The grid has no coordinate system and cannot be reprojected.".into()))?;
    if from == to {
        return Ok(g.clone());
    }
    let src = mem_dataset::<f32>(g.width, g.height, std::slice::from_ref(&g.values), g.geotransform, from)?;
    src.rasterband(1).and_then(|mut b| b.set_no_data_value(Some(f64::NAN))).map_err(|e| GbError(format!("Cannot mark the cells without a value: {}", e)))?;
    let (gt, w, h) = suggested(&src, to)?;
    if w * h > crate::raster::MAX_GRID_CELLS * 2 {
        return Err(GbError(format!("The grid would have {} × {} cells in EPSG:{}, which is too many.", w, h, to)));
    }
    let dst = mem_dataset::<f32>(w, h, &[vec![f32::NAN; w * h]], gt, to)?;
    dst.rasterband(1).and_then(|mut b| b.set_no_data_value(Some(f64::NAN))).map_err(|e| GbError(format!("Cannot mark the cells without a value: {}", e)))?;
    let alg = if og_engine::rasterlook::grid_info(g).classes.is_some() {
        gdal_sys::GDALResampleAlg::GRA_NearestNeighbour
    } else {
        gdal_sys::GDALResampleAlg::GRA_Bilinear
    };
    // Cells beyond the edge of the Earth in the new system, such as the corners of a world map
    // in Equal Earth, are found by going back and forth; without it they get values from
    // elsewhere on the Earth.
    let _check = ThreadConfig::set("CHECK_WITH_INVERT_PROJ", "YES");
    // SAFETY: both datasets are open for the call, and the null arguments mean their own
    // coordinate systems and no options.
    let rv = unsafe {
        gdal_sys::GDALReprojectImage(
            src.c_dataset(),
            std::ptr::null(),
            dst.c_dataset(),
            std::ptr::null(),
            alg,
            0.0,
            0.125,
            None,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if rv != gdal_sys::CPLErr::CE_None {
        return Err(GbError(format!("Cannot reproject the grid: {}", crate::last_gdal_error().unwrap_or_default())));
    }
    let values = dst
        .rasterband(1)
        .and_then(|b| b.read_as::<f32>((0, 0), (w, h), (w, h), None))
        .map_err(|e| GbError(format!("Cannot read the reprojected grid: {}", e)))?;
    Ok(og_engine::model::Grid {
        bands: Vec::new(),
        meta: Default::default(),
        width: w,
        height: h,
        values: values.into_shape_and_vec().1,
        geotransform: gt,
        crs: Some(to),
    })
}

/// The first band of a raster, a file or a web address, drawn onto a grid in another place and
/// coordinate system, reading only what is needed. Cells without a value are NaN.
pub fn read_onto(source: &str, gt: [f64; 6], w: usize, h: usize, crs: u32, nearest: bool) -> Result<Vec<f32>> {
    let name = if source.starts_with("http://") || source.starts_with("https://") {
        format!("/vsicurl/{}", source)
    } else if let Some(rest) = source.strip_prefix("s3://") {
        format!("/vsis3/{}", rest)
    } else {
        source.to_string()
    };
    og_engine::web::check_offline(&name)?;
    let src = Dataset::open_ex(&name, DatasetOptions { open_flags: GdalOpenFlags::GDAL_OF_RASTER | GdalOpenFlags::GDAL_OF_READONLY, ..Default::default() })
        .map_err(|e| GbError(format!("Cannot open {}: {}", source, e)))?;
    let dst = mem_dataset::<f32>(w, h, &[vec![f32::NAN; w * h]], gt, crs)?;
    dst.rasterband(1).and_then(|mut b| b.set_no_data_value(Some(f64::NAN))).map_err(|e| GbError(format!("Cannot mark the cells without a value: {}", e)))?;
    let alg = if nearest { gdal_sys::GDALResampleAlg::GRA_NearestNeighbour } else { gdal_sys::GDALResampleAlg::GRA_Bilinear };
    // Cells beyond the edge of the Earth in the new system, such as the corners of a world map
    // in Equal Earth, are found by going back and forth; without it they get values from
    // elsewhere on the Earth.
    let _check = ThreadConfig::set("CHECK_WITH_INVERT_PROJ", "YES");
    // SAFETY: both datasets are open for the call, and the null arguments mean their own
    // coordinate systems and no options.
    let rv = unsafe {
        gdal_sys::GDALReprojectImage(
            src.c_dataset(),
            std::ptr::null(),
            dst.c_dataset(),
            std::ptr::null(),
            alg,
            0.0,
            0.125,
            None,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if rv != gdal_sys::CPLErr::CE_None {
        return Err(GbError(format!("Cannot read {} onto the grid: {}", source, crate::last_gdal_error().unwrap_or_default())));
    }
    let values = dst.rasterband(1).and_then(|b| b.read_as::<f32>((0, 0), (w, h), (w, h), None)).map_err(|e| GbError(format!("Cannot read the grid: {}", e)))?;
    Ok(values.into_shape_and_vec().1)
}

/// As read_onto, every band of the source, each as values with NaN where there is none.
/// A setting of GDAL for this thread, as long as it is kept.
struct ThreadConfig(&'static str);

impl ThreadConfig {
    fn set(key: &'static str, value: &str) -> ThreadConfig {
        let _ = gdal::config::set_thread_local_config_option(key, value);
        ThreadConfig(key)
    }
}

impl Drop for ThreadConfig {
    fn drop(&mut self) {
        let _ = gdal::config::clear_thread_local_config_option(self.0);
    }
}

/// The coarsest overview of a raster whose cells are still no larger than `cell`, in the
/// units of its own coordinate system, when that is the one asked for. None: the raster
/// itself.
fn overview_for(src: &Dataset, cell: f64, crs: u32) -> Option<usize> {
    let own = src.spatial_ref().ok().and_then(|r| r.auth_code().ok())?;
    if own as u32 != crs || cell.is_nan() || cell <= 0.0 {
        return None;
    }
    let size = src.geo_transform().ok()?[1].abs();
    let band = src.rasterband(1).ok()?;
    let width = band.x_size() as f64;
    let mut best = None;
    for level in 0..band.overview_count().ok()?.max(0) as usize {
        let ov = band.overview(level).ok()?;
        let ov_cell = size * width / ov.x_size().max(1) as f64;
        if ov_cell <= cell * 1.01 {
            best = Some(level);
        }
    }
    best
}

pub fn read_bands_onto(source: &str, gt: [f64; 6], w: usize, h: usize, crs: u32, nearest: bool) -> Result<Vec<Vec<f32>>> {
    let remote = source.starts_with("http://") || source.starts_with("https://");
    let name = if remote { format!("/vsicurl/{}", source) } else { source.to_string() };
    // A file on the web is opened without first asking for a list of its folder, which a
    // server of files by address does not have, and which costs a request each time.
    let _listing = remote.then(|| ThreadConfig::set("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR"));
    og_engine::web::check_offline(&name.to_string())?;
    let open = |level: Option<usize>| {
        let option = level.map(|l| format!("OVERVIEW_LEVEL={}", l));
        let options: Vec<&str> = option.iter().map(|o| o.as_str()).collect();
        Dataset::open_ex(
            &name,
            DatasetOptions {
                open_flags: GdalOpenFlags::GDAL_OF_RASTER | GdalOpenFlags::GDAL_OF_READONLY,
                open_options: if options.is_empty() { None } else { Some(&options) },
                ..Default::default()
            },
        )
        .map_err(|e| {
            GbError(format!("Cannot open {}: {}", source.split('?').next().unwrap_or(source), crate::last_gdal_error().unwrap_or_else(|| e.to_string())))
        })
    };
    let src = open(None)?;
    // Read from the overview of the file that is as fine as the grid asks and no finer:
    // a photo of 25 cm read onto cells of 2 m then takes a sixty-fourth of the data, which
    // over the network is the difference between minutes and seconds.
    let src = match overview_for(&src, gt[1].abs(), crs) {
        Some(level) => open(Some(level)).unwrap_or(src),
        None => src,
    };
    let n = src.raster_count().max(1);
    // A picture of one band with a table of colours, as scanned maps often are: the numbers
    // of the colours are moved as they are, and turned into red, green and blue after.
    let palette: Option<Vec<[f32; 3]>> = if n == 1 {
        src.rasterband(1).ok().and_then(|b| {
            b.color_table().map(|t| (0..t.entry_count()).map(|i| t.entry_as_rgb(i).map_or([0.0; 3], |c| [c.r as f32, c.g as f32, c.b as f32])).collect())
        })
    } else {
        None
    };
    let nearest = nearest || palette.is_some();
    let empty: Vec<Vec<f32>> = (0..n).map(|_| vec![f32::NAN; w * h]).collect();
    let dst = mem_dataset::<f32>(w, h, &empty, gt, crs)?;
    for b in 1..=n {
        dst.rasterband(b)
            .and_then(|mut band| band.set_no_data_value(Some(f64::NAN)))
            .map_err(|e| GbError(format!("Cannot mark the cells without a value: {}", e)))?;
    }
    let alg = if nearest { gdal_sys::GDALResampleAlg::GRA_NearestNeighbour } else { gdal_sys::GDALResampleAlg::GRA_Bilinear };
    // Cells beyond the edge of the Earth in the new system, such as the corners of a world map
    // in Equal Earth, are found by going back and forth; without it they get values from
    // elsewhere on the Earth.
    let _check = ThreadConfig::set("CHECK_WITH_INVERT_PROJ", "YES");
    // SAFETY: both datasets are open for the call, and the null arguments mean their own
    // coordinate systems and no options.
    let rv = unsafe {
        gdal_sys::GDALReprojectImage(
            src.c_dataset(),
            std::ptr::null(),
            dst.c_dataset(),
            std::ptr::null(),
            alg,
            0.0,
            0.125,
            None,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if rv != gdal_sys::CPLErr::CE_None {
        return Err(GbError(format!(
            "Cannot read {} onto the grid: {}",
            source.split('?').next().unwrap_or(source),
            crate::last_gdal_error().unwrap_or_default()
        )));
    }
    let bands: Vec<Vec<f32>> = (1..=n)
        .map(|b| {
            dst.rasterband(b)
                .and_then(|band| band.read_as::<f32>((0, 0), (w, h), (w, h), None))
                .map(|v| v.into_shape_and_vec().1)
                .map_err(|e| GbError(format!("Cannot read the grid: {}", e)))
        })
        .collect::<Result<_>>()?;
    match palette {
        Some(colours) => Ok((0..3)
            .map(|c| bands[0].iter().map(|i| if i.is_nan() { f32::NAN } else { colours.get(*i as usize).map_or(f32::NAN, |rgb| rgb[c]) }).collect())
            .collect()),
        None => Ok(bands),
    }
}

/// A picture in another coordinate system. What lies outside the picture is see-through.
pub fn warp_image(img: &og_engine::model::RasterImage, from: u32, to: u32) -> Result<og_engine::model::RasterImage> {
    if from == to {
        return Ok(img.clone());
    }
    let (w0, h0) = (img.width, img.height);
    let bands: Vec<Vec<u8>> = (0..4).map(|b| img.rgba.iter().skip(b).step_by(4).copied().collect()).collect();
    let src = mem_dataset::<u8>(w0, h0, &bands, img.geotransform, from)?;
    {
        let mut alpha = src.rasterband(4).map_err(|e| GbError(e.to_string()))?;
        alpha.set_color_interpretation(gdal::raster::ColorInterpretation::AlphaBand).map_err(|e| GbError(e.to_string()))?;
    }
    let (gt, w, h) = suggested(&src, to)?;
    if w * h > crate::raster::MAX_PIXELS * 2 {
        return Err(GbError(format!("The picture would be {} × {} pixels in EPSG:{}, which is too large.", w, h, to)));
    }
    let dst = mem_dataset::<u8>(w, h, &[vec![0u8; w * h], vec![0u8; w * h], vec![0u8; w * h], vec![0u8; w * h]], gt, to)?;
    {
        let mut alpha = dst.rasterband(4).map_err(|e| GbError(e.to_string()))?;
        alpha.set_color_interpretation(gdal::raster::ColorInterpretation::AlphaBand).map_err(|e| GbError(e.to_string()))?;
    }
    gdal::raster::reproject(&src, &dst).map_err(|e| GbError(format!("Cannot reproject the picture: {}", e)))?;
    let mut rgba = vec![0u8; w * h * 4];
    for b in 0..4 {
        let band = dst
            .rasterband(b + 1)
            .and_then(|x| x.read_as::<u8>((0, 0), (w, h), (w, h), None))
            .map_err(|e| GbError(format!("Cannot read the picture: {}", e)))?;
        for (k, v) in band.into_shape_and_vec().1.into_iter().enumerate() {
            rgba[k * 4 + b] = v;
        }
    }
    Ok(og_engine::model::RasterImage { vector: None, width: w, height: h, rgba, geotransform: gt })
}

/// Contour lines of a grid, or the areas between them, through GDAL. They are made in a
/// GeoPackage in memory and read from there.
pub fn contours(g: &og_engine::model::Grid, interval: f64, base: f64, areas: bool, name: &str) -> Result<Table> {
    use rayon::prelude::*;
    // Lines: the heights shared out among the cores, each group made from a grid of its own,
    // as GDAL is not to share one between threads. The heights go round, so that each group
    // has some of the high and some of the low. Not more groups than the memory of the copies
    // allows, about 1 GB, and at least one height in each.
    let groups = rayon::current_num_threads().min((1usize << 30) / (g.values.len() * 4).max(1)).max(1);
    let levels: Vec<f64> = match g.range() {
        Some((lo, hi)) if !areas => {
            let first = ((lo as f64 - base) / interval).ceil() as i64;
            let last = ((hi as f64 - base) / interval).floor() as i64;
            (first..=last).map(|k| base + k as f64 * interval).collect()
        }
        _ => Vec::new(),
    };
    let groups = groups.min(levels.len());
    if areas || groups < 2 {
        return contours_at(g, interval, base, None, areas, name, 0);
    }
    let shares: Vec<Vec<f64>> = (0..groups).map(|k| levels.iter().skip(k).step_by(groups).copied().collect()).collect();
    let parts: Vec<Table> = shares.par_iter().enumerate().map(|(k, ls)| contours_at(g, interval, base, Some(ls), false, name, k)).collect::<Result<_>>()?;
    let mut parts = parts.into_iter();
    let mut t = parts.next().unwrap_or_default();
    for p in parts {
        t.features.extend(p.features);
    }
    // In order of height, as one run gives them.
    if let Some(i) = t.field_index(name) {
        t.features.sort_by(|a, b| a.attrs[i].as_f64().unwrap_or(0.0).total_cmp(&b.attrs[i].as_f64().unwrap_or(0.0)));
    }
    Ok(t)
}

/// The contours of a grid through GDAL: at every `interval` from `base`, or at the heights
/// given.
#[allow(clippy::too_many_arguments)]
fn contours_at(g: &og_engine::model::Grid, interval: f64, base: f64, at: Option<&[f64]>, areas: bool, name: &str, part: usize) -> Result<Table> {
    use gdal::vector::LayerAccess;
    let epsg = g.crs.unwrap_or(0);
    let src = if epsg > 0 {
        mem_dataset::<f32>(g.width, g.height, std::slice::from_ref(&g.values), g.geotransform, epsg)?
    } else {
        let mem = gdal::DriverManager::get_driver_by_name("MEM").map_err(|e| GbError(e.to_string()))?;
        let mut ds = mem.create_with_band_type::<f32, _>("", g.width, g.height, 1).map_err(|e| GbError(e.to_string()))?;
        ds.set_geo_transform(&g.geotransform).map_err(|e| GbError(e.to_string()))?;
        let mut band = ds.rasterband(1).map_err(|e| GbError(e.to_string()))?;
        let mut buf = gdal::raster::Buffer::new((g.width, g.height), g.values.clone());
        band.write((0, 0), (g.width, g.height), &mut buf).map_err(|e| GbError(e.to_string()))?;
        ds
    };
    let band = src.rasterband(1).map_err(|e| GbError(e.to_string()))?;
    let path = format!("/vsimem/ographis-contours-{}-{:p}-{}.gpkg", std::process::id(), g as *const _, part);
    let gpkg = gdal::DriverManager::get_driver_by_name("GPKG").map_err(|e| GbError(format!("GDAL has no GeoPackage support: {}", e)))?;
    let mut ds = gpkg.create_vector_only(&path).map_err(|e| GbError(format!("Cannot make the contour lines: {}", e)))?;
    let srs = if epsg > 0 { gdal::spatial_ref::SpatialRef::from_epsg(epsg).ok() } else { None };
    let ty = if areas { gdal::vector::OGRwkbGeometryType::wkbMultiPolygon } else { gdal::vector::OGRwkbGeometryType::wkbLineString };
    let mut layer = ds
        .create_layer(gdal::vector::LayerOptions { name: "contours", srs: srs.as_ref(), ty, options: None })
        .map_err(|e| GbError(format!("Cannot make the contour lines: {}", e)))?;
    let (lo, hi) = (format!("{}_min", name), format!("{}_max", name));
    let fields: Vec<&str> = if areas { vec![lo.as_str(), hi.as_str()] } else { vec![name] };
    for f in &fields {
        layer.create_defn_fields(&[(f, gdal::vector::OGRFieldType::OFTReal)]).map_err(|e| GbError(e.to_string()))?;
    }
    let mut opts = match at {
        Some(levels) => vec![format!("FIXED_LEVELS={}", levels.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(","))],
        None => vec![format!("LEVEL_INTERVAL={}", interval), format!("LEVEL_BASE={}", base)],
    };
    if areas {
        opts.push("POLYGONIZE=YES".into());
        opts.push("ELEV_FIELD_MIN=0".into());
        opts.push("ELEV_FIELD_MAX=1".into());
    } else {
        opts.push("ELEV_FIELD=0".into());
    }
    if let Some(n) = band.no_data_value() {
        opts.push(format!("NODATA={}", n));
    }
    let c_opts: Vec<CString> = opts.iter().map(|o| CString::new(o.as_str()).unwrap()).collect();
    let mut ptrs: Vec<*mut std::ffi::c_char> = c_opts.iter().map(|c| c.as_ptr() as *mut std::ffi::c_char).collect();
    ptrs.push(std::ptr::null_mut());
    // SAFETY: the band and the layer are open and live through the call, and the options are
    // a list ended by null.
    let rv = unsafe { gdal_sys::GDALContourGenerateEx(band.c_rasterband(), layer.c_layer(), ptrs.as_mut_ptr(), None, std::ptr::null_mut()) };
    if rv != gdal_sys::CPLErr::CE_None {
        return Err(GbError("GDAL could not make the contour lines.".into()));
    }
    let mut notes = og_engine::io::Notes::default();
    let mut t = crate::read_layer(&mut layer, &og_engine::io::ReadOpts::default(), &mut notes, &|_, _| true);
    drop(ds);
    let _ = gdal::vsi::unlink_mem_file(&path);
    if let Ok(t) = &mut t {
        // GDAL adds a running number as ID. It says nothing here.
        if let Some(i) = t.field_index("ID").or_else(|| t.field_index("fid")) {
            t.fields.remove(i);
            for f in t.features.iter_mut() {
                f.attrs.remove(i);
            }
        }
        // Each area spans one interval: GDAL gives the lowest the base as its lower limit
        // and the highest the base far above, however far the values are from it, so that
        // values from 6 to 8 would be an area from 0 to 8.
        if let (true, None, Some(mi), Some(ma)) = (areas, at, t.field_index(&lo), t.field_index(&hi)) {
            for f in t.features.iter_mut() {
                if let (Some(a), Some(b)) = (f.attrs[mi].as_f64(), f.attrs[ma].as_f64()) {
                    if b - a > interval * 1.0001 {
                        let level = |v: f64| base + ((v - base) / interval).round() * interval;
                        // The limit that lies on a level is the true one; the other is one
                        // interval from it.
                        let (a, b) = if (a - level(a)).abs() < 1e-9 && a != base { (a, a + interval) } else { (b - interval, b) };
                        f.attrs[mi] = og_engine::Value::Real(a);
                        f.attrs[ma] = og_engine::Value::Real(b);
                    }
                }
            }
        }
    }
    t
}

/// A raster in memory, with or without a coordinate system.
fn mem_any<T: gdal::raster::GdalType + Copy>(width: usize, height: usize, data: &[T], gt: [f64; 6], epsg: Option<u32>) -> Result<Dataset> {
    if let Some(e) = epsg.filter(|e| *e > 0) {
        return mem_dataset::<T>(width, height, &[data.to_vec()], gt, e);
    }
    let mem = gdal::DriverManager::get_driver_by_name("MEM").map_err(|e| GbError(e.to_string()))?;
    let mut ds = mem.create_with_band_type::<T, _>("", width, height, 1).map_err(|e| GbError(e.to_string()))?;
    ds.set_geo_transform(&gt).map_err(|e| GbError(e.to_string()))?;
    let mut band = ds.rasterband(1).map_err(|e| GbError(e.to_string()))?;
    let mut buf = gdal::raster::Buffer::new((width, height), data.to_vec());
    band.write((0, 0), (width, height), &mut buf).map_err(|e| GbError(e.to_string()))?;
    Ok(ds)
}

/// Areas of the cells with the same value that touch, through GDALFPolygonize, with the
/// value in the attribute `name`. Empty cells are left out.
pub fn polygonize(g: &og_engine::model::Grid, name: &str, eight: bool) -> Result<Table> {
    use gdal::vector::LayerAccess;
    let values = mem_any::<f32>(g.width, g.height, &g.values, g.geotransform, g.crs)?;
    let mask: Vec<u8> = g.values.iter().map(|v| (!v.is_nan()) as u8).collect();
    let mask = mem_any::<u8>(g.width, g.height, &mask, g.geotransform, g.crs)?;
    let band = values.rasterband(1).map_err(|e| GbError(e.to_string()))?;
    let mask_band = mask.rasterband(1).map_err(|e| GbError(e.to_string()))?;
    let path = format!("/vsimem/ographis-areas-{}-{:p}.gpkg", std::process::id(), g as *const _);
    let gpkg = gdal::DriverManager::get_driver_by_name("GPKG").map_err(|e| GbError(format!("GDAL has no GeoPackage support: {}", e)))?;
    let mut ds = gpkg.create_vector_only(&path).map_err(|e| GbError(format!("Cannot make the areas: {}", e)))?;
    let srs = g.crs.and_then(|e| gdal::spatial_ref::SpatialRef::from_epsg(e).ok());
    let mut layer = ds
        .create_layer(gdal::vector::LayerOptions { name: "areas", srs: srs.as_ref(), ty: gdal::vector::OGRwkbGeometryType::wkbPolygon, options: None })
        .map_err(|e| GbError(format!("Cannot make the areas: {}", e)))?;
    layer.create_defn_fields(&[(name, gdal::vector::OGRFieldType::OFTReal)]).map_err(|e| GbError(e.to_string()))?;
    let opts: Vec<CString> = if eight { vec![CString::new("8CONNECTED=8").unwrap()] } else { Vec::new() };
    let mut ptrs: Vec<*mut std::ffi::c_char> = opts.iter().map(|c| c.as_ptr() as *mut std::ffi::c_char).collect();
    ptrs.push(std::ptr::null_mut());
    // SAFETY: the bands and the layer are open and live through the call, and the options
    // are a list ended by null.
    let rv =
        unsafe { gdal_sys::GDALFPolygonize(band.c_rasterband(), mask_band.c_rasterband(), layer.c_layer(), 0, ptrs.as_mut_ptr(), None, std::ptr::null_mut()) };
    if rv != gdal_sys::CPLErr::CE_None {
        return Err(GbError("GDAL could not make areas of the raster.".into()));
    }
    let mut notes = og_engine::io::Notes::default();
    let t = crate::read_layer(&mut layer, &og_engine::io::ReadOpts::default(), &mut notes, &|_, _| true);
    drop(ds);
    let _ = gdal::vsi::unlink_mem_file(&path);
    let mut t = t?;
    t.crs = g.crs;
    Ok(t)
}

#[cfg(test)]
mod tests {

    /// A grid of classes, such as land cover, keeps its classes when it is reprojected: the
    /// nearest cell, not a value between two classes that is no class at all.
    #[test]
    fn classes_are_reprojected_by_the_nearest_cell() {
        let (w, h) = (60, 40);
        let values: Vec<f32> = (0..w * h).map(|i| [10.0, 30.0, 80.0][(i % w) / 20]).collect();
        let g = og_engine::model::Grid {
            bands: Vec::new(),
            meta: Default::default(),
            width: w,
            height: h,
            values,
            geotransform: [13.0, 0.001, 0.0, 58.6, 0.0, -0.001],
            crs: Some(4326),
        };
        let out = super::warp_grid(&g, 3006).unwrap();
        let mut seen: Vec<f32> = out.values.iter().copied().filter(|v| v.is_finite()).collect();
        seen.sort_by(f32::total_cmp);
        seen.dedup();
        assert_eq!(seen, [10.0, 30.0, 80.0]);
        // Heights still go between the cells.
        let heights = og_engine::model::Grid { values: (0..w * h).map(|i| (i % w) as f32 * 1.37).collect(), ..g };
        let out = super::warp_grid(&heights, 3006).unwrap();
        assert!(out.values.iter().any(|v| v.is_finite() && (v / 1.37).fract().abs() > 0.05));
    }
    /// A world grid with longitudes from 0 to 360, as sea temperatures are given, on a world
    /// map in Equal Earth with the Pacific in the middle: the corners beyond the edge of the
    /// Earth stay empty, and the middle of the Pacific is where it should be.
    #[test]
    fn the_corners_beyond_the_earth_stay_empty() {
        let (w, h) = (360usize, 180usize);
        let values: Vec<f32> = (0..w * h).map(|i| (i % w) as f32).collect();
        let g = og_engine::model::Grid {
            bands: Vec::new(),
            meta: Default::default(),
            width: w,
            height: h,
            values,
            geotransform: [0.0, 1.0, 0.0, 90.0, 0.0, -1.0],
            crs: Some(4326),
        };
        let out = super::warp_grid(&g, 8859).unwrap();
        let at = |col: usize, row: usize| out.values[row * out.width + col];
        assert!(at(2, 2).is_nan() && at(out.width - 3, 2).is_nan() && at(2, out.height - 3).is_nan());
        // The middle of the map is 150° east: the cell there holds the value of its column.
        let mid = at(out.width / 2, out.height / 2);
        assert!((mid - 150.0).abs() < 1.5, "{}", mid);
    }

    use super::*;

    #[test]
    fn a_grid_of_large_cells_is_read_from_the_overview_of_the_file() {
        let dir = std::env::temp_dir().join(format!("og-overviews-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("fine.tif");
        let (w, h) = (400usize, 400usize);
        let values: Vec<f32> = (0..w * h).map(|i| (i % w) as f32).collect();
        let gt = [319_000.0, 1.0, 0.0, 6_400_400.0, 0.0, -1.0];
        let mem = mem_dataset(w, h, &[values], gt, 3006).unwrap();
        let driver = gdal::DriverManager::get_driver_by_name("GTiff").unwrap();
        let mut file = mem.create_copy(&driver, path.to_str().unwrap(), &gdal::raster::RasterCreationOptions::from_iter(["TILED=YES"])).unwrap();
        file.build_overviews("AVERAGE", &[2, 4], &[]).unwrap();
        drop(file);
        let ds = Dataset::open(&path).unwrap();
        // Cells of 1 m: the file itself; of 3 m: the overview of 2 m; of 8 m: that of 4 m.
        assert_eq!(overview_for(&ds, 1.0, 3006), None);
        assert_eq!(overview_for(&ds, 3.0, 3006), Some(0));
        assert_eq!(overview_for(&ds, 8.0, 3006), Some(1));
        assert_eq!(overview_for(&ds, 8.0, 4326), None, "another coordinate system: the file itself");
        // And read so, the values are still those of the place.
        let bands = read_bands_onto(path.to_str().unwrap(), [319_000.0, 8.0, 0.0, 6_400_400.0, 0.0, -8.0], 50, 50, 3006, false).unwrap();
        let x = bands[0][10];
        assert!((x - 84.0).abs() < 6.0, "{}", x);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

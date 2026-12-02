//! Heights as XYZ text files, and the files of zip files inside zip files.
//!
//! Lantmäteriet gives Markhöjdmodell Nedladdning, grid 50+ as XYZ files: one point per line,
//! east, north and height. The files lie in zip files, in folders of a zip file. A grid
//! whose points lie on a regular grid is read as a raster. One whose points do not, as the
//! HDB version which was moved from RT 90 point by point, is read as points with heights.

use crate::ext_of;
use gdal::{Dataset, DatasetOptions, GdalOpenFlags};
use og_engine::io::{is_raster, Notes, RasterMode, ReadOpts};
use og_engine::model::{Feature, Field, FieldType, GbError, Grid, Result, Table, Value};
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How many zip files deep the files are looked for.
const DEPTH: usize = 3;

/// One file in a zip file: the name it is shown by, such as `lan_14/t64.zip/nh_64_4.xyz`,
/// and the name GDAL opens it by.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub shown: String,
    pub gdal: String,
}

impl Entry {
    pub fn ext(&self) -> String {
        ext_of(Path::new(&self.shown))
    }

    /// The name without its folders.
    pub fn name(&self) -> &str {
        self.shown.rsplit('/').next().unwrap_or(&self.shown)
    }
}

/// The files and folders of a zip file, with those of the zip files in it.
pub(crate) fn zip_entries(path: &Path) -> Vec<Entry> {
    let root = format!("/vsizip/{}", path.to_string_lossy().replace('\\', "/"));
    let mut out = Vec::new();
    entries_in(&root, "", 0, &mut out);
    out
}

fn entries_in(root: &str, shown: &str, depth: usize, out: &mut Vec<Entry>) {
    for e in gdal::vsi::read_dir(root, true).unwrap_or_default() {
        let e = e.to_string_lossy().replace('\\', "/");
        let entry = Entry { shown: format!("{}{}", shown, e), gdal: format!("{}/{}", root, e) };
        let inner = (depth < DEPTH && entry.ext() == "zip").then(|| (format!("/vsizip/{{{}}}", entry.gdal), format!("{}/", entry.shown)));
        out.push(entry);
        if let Some((root, shown)) = inner {
            entries_in(&root, &shown, depth + 1, out);
        }
    }
}

/// The rasters in a zip file to read together, when that is what is asked: those that a
/// pattern in File in the zip matches, when it matches more than one, or all of them when
/// nothing is asked and the zip file holds rasters and no other data.
pub(crate) fn zip_rasters(path: &Path, asked: Option<&str>, data: &[&str]) -> Vec<Entry> {
    if ext_of(path) != "zip" || !path.is_file() {
        return Vec::new();
    }
    let entries = zip_entries(path);
    let rasters: Vec<Entry> = entries.iter().filter(|e| is_raster(&e.ext())).cloned().collect();
    match asked.map(|a| a.trim().replace('\\', "/")) {
        Some(want) if want.contains('*') || want.contains('?') => {
            let hits: Vec<Entry> = rasters
                .into_iter()
                .filter(|e| og_engine::nodes::wildcard_match(&want, &e.shown) || og_engine::nodes::wildcard_match(&want, e.name()))
                .collect();
            if hits.len() > 1 {
                hits
            } else {
                Vec::new()
            }
        }
        Some(_) => Vec::new(),
        None => {
            let other = entries.iter().any(|e| !is_raster(&e.ext()) && data.contains(&e.ext().as_str()));
            if other {
                Vec::new()
            } else {
                rasters
            }
        }
    }
}

fn open_raster(name: &str) -> std::result::Result<Dataset, String> {
    Dataset::open_ex(name, DatasetOptions { open_flags: GdalOpenFlags::GDAL_OF_RASTER | GdalOpenFlags::GDAL_OF_READONLY, ..Default::default() })
        .map_err(|e| e.to_string())
}

/// The rasters as one, side by side: a VRT in GDAL's memory that points at them.
pub(crate) fn mosaic(members: &[Entry]) -> std::result::Result<PathBuf, String> {
    let hash = members.iter().flat_map(|m| m.gdal.bytes().chain([0])).fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    let name = PathBuf::from(format!("/vsimem/ographis-mosaic-{:016x}.vrt", hash));
    if open_raster(&name.to_string_lossy()).is_ok() {
        return Ok(name);
    }
    let datasets = members.iter().map(|m| open_raster(&m.gdal).map_err(|e| format!("{}: {}", m.shown, e))).collect::<std::result::Result<Vec<_>, _>>()?;
    gdal::programs::raster::build_vrt(Some(&name), &datasets, None).map_err(|e| e.to_string())?;
    Ok(name)
}

/// The bytes of a file, by the name GDAL knows it by, in a zip file or not.
fn read_bytes(name: &str) -> Result<Vec<u8>> {
    let c = CString::new(name).map_err(|_| GbError("The path has a NUL in it.".into()))?;
    let mode = CString::new("rb").unwrap();
    // SAFETY: the handle is checked before use and closed once; the buffer is as long as
    // the count given to VSIFReadL.
    unsafe {
        let fp = gdal_sys::VSIFOpenL(c.as_ptr(), mode.as_ptr());
        if fp.is_null() {
            return Err(GbError(format!("Cannot open {}.", name)));
        }
        let mut out = Vec::new();
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = gdal_sys::VSIFReadL(buf.as_mut_ptr().cast(), 1, buf.len(), fp);
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
        }
        gdal_sys::VSIFCloseL(fp);
        Ok(out)
    }
}

/// The numbers of a line: separated by spaces, tabs or semicolons, with a decimal point or a
/// decimal comma, as Lantmäteriet writes 640025,5 6415089,5 101,25; or separated by commas
/// when there is nothing else between them.
fn numbers(line: &str) -> Option<[f64; 3]> {
    let spaced: Vec<&str> = line.split([' ', '\t', ';']).map(|s| s.trim_end_matches(',')).filter(|s| !s.is_empty()).collect();
    let parts: Vec<&str> = if spaced.len() >= 3 { spaced } else { line.split(',').map(str::trim).filter(|s| !s.is_empty()).collect() };
    let num = |s: &str| s.parse::<f64>().ok().or_else(|| s.replace(',', ".").parse::<f64>().ok()).filter(|v| v.is_finite());
    match parts.as_slice() {
        [x, y, z, ..] => Some([num(x)?, num(y)?, num(z)?]),
        _ => None,
    }
}

/// The points of an XYZ file, by the name GDAL knows it by, and how many lines were not
/// three numbers.
fn read_points(gdal: &str) -> Result<(Vec<[f64; 3]>, usize)> {
    let bytes = read_bytes(gdal)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut out = Vec::with_capacity(bytes.len() / 28);
    let mut skipped = 0usize;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match numbers(line) {
            Some(p) => out.push(p),
            None => skipped += 1,
        }
    }
    Ok((out, skipped))
}

/// The spacing of points that lie nearly on a grid: the most common distance from one point
/// to the next, rounded to whole metres when it is near them.
fn spacing(points: &[[f64; 3]]) -> Option<f64> {
    let mut d: Vec<f64> = points.windows(2).take(5000).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).filter(|d| *d > 0.0).collect();
    if d.is_empty() {
        return None;
    }
    d.sort_by(|a, b| a.total_cmp(b));
    let m = d[d.len() / 2];
    Some(if (m - m.round()).abs() < 0.05 * m { m.round().max(m.min(1.0)) } else { m })
}

/// Points with heights as a grid: each cell the mean of the points in it, and a cell without
/// a point, as the points of a grid that was moved point by point leave here and there, the
/// mean of its neighbours. The cells are the spacing of the points unless a size is given.
pub(crate) fn points_grid(files: &[(String, String)], crs: Option<u32>, cell_size: Option<f64>, notes: &mut Notes) -> Result<Table> {
    let Some(crs) = crs else {
        return Err(GbError(format!(
            "{} does not say which coordinate system it is in. Set the coordinate system in the input; Lantmäteriet's heights are in SWEREF 99 TM, EPSG:3006.",
            files.first().map(|f| f.0.as_str()).unwrap_or("The XYZ file")
        )));
    };
    let mut points: Vec<[f64; 3]> = Vec::new();
    for (_, gdal) in files {
        points.extend(read_points(gdal)?.0);
    }
    let Some(found) = spacing(&points) else {
        return Err(GbError(format!("{} holds too few points for a grid.", files.first().map(|f| f.0.as_str()).unwrap_or("The file"))));
    };
    let mut size = cell_size.filter(|c| *c > 0.0).unwrap_or(found);
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in &points {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    let shape = |s: f64| {
        let left = (x0 / s).floor() * s;
        let top = (y1 / s).ceil() * s;
        let top = if top <= y1 { top + s } else { top };
        (left, top, (((x1 - left) / s).floor() as usize + 1), (((top - y0) / s).ceil() as usize).max(1))
    };
    while {
        let (_, _, w, h) = shape(size);
        w * h > og_engine::nodes::GRID_CELLS
    } {
        size *= 1.25;
    }
    let (left, top, width, height) = shape(size);
    let mut sum = vec![0f64; width * height];
    let mut count = vec![0u32; width * height];
    for p in &points {
        let c = ((p[0] - left) / size).floor() as usize;
        let r = ((top - p[1]) / size).floor() as usize;
        if c < width && r < height {
            sum[r * width + c] += p[2];
            count[r * width + c] += 1;
        }
    }
    let mut values: Vec<f32> = sum.iter().zip(&count).map(|(s, n)| if *n > 0 { (*s / *n as f64) as f32 } else { f32::NAN }).collect();
    // Cells without a point among cells with: from their neighbours, twice over.
    let mut filled = 0usize;
    for _ in 0..2 {
        let before = values.clone();
        for r in 0..height {
            for c in 0..width {
                if !before[r * width + c].is_nan() {
                    continue;
                }
                let (mut s, mut n) = (0f32, 0);
                for (dr, dc) in [(-1i64, -1i64), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
                    let (rr, cc) = (r as i64 + dr, c as i64 + dc);
                    if rr >= 0 && cc >= 0 && (rr as usize) < height && (cc as usize) < width {
                        let v = before[rr as usize * width + cc as usize];
                        if !v.is_nan() {
                            s += v;
                            n += 1;
                        }
                    }
                }
                // Within the points, not out from their edge.
                if n >= 5 {
                    values[r * width + c] = s / n as f32;
                    filled += 1;
                }
            }
        }
    }
    notes.info(format!(
        "{} points with heights as a grid of {} × {} cells of {} m{}",
        og_engine::model::fmt_count(points.len() as u64),
        width,
        height,
        og_engine::model::fmt_real((size * 100.0).round() / 100.0),
        if filled > 0 { format!(", {} cells without a point from their neighbours", og_engine::model::fmt_count(filled as u64)) } else { String::new() }
    ));
    let grid = Grid { width, height, values, geotransform: [left, size, 0.0, top, 0.0, -size], crs: Some(crs), bands: Vec::new(), meta: Default::default() };
    Ok(grid.into_table())
}

/// The points of XYZ files, each with its height, in z and as a height of the point. With
/// more than one file, the file of each point too.
pub(crate) fn points(files: &[(String, String)], crs: Option<u32>, notes: &mut Notes) -> Result<Table> {
    let Some(crs) = crs else {
        return Err(GbError(format!(
            "{} does not say which coordinate system it is in. Set the coordinate system in the input; Lantmäteriet's heights are in SWEREF 99 TM, EPSG:3006.",
            files.first().map(|f| f.0.as_str()).unwrap_or("The XYZ file")
        )));
    };
    let many = files.len() > 1;
    let mut fields = vec![Field::new("z", FieldType::Real)];
    if many {
        fields.push(Field::new("file", FieldType::Text));
    }
    let mut features = Vec::new();
    let mut skipped = 0usize;
    for (shown, gdal) in files {
        let (pts, not) = read_points(gdal)?;
        skipped += not;
        let file: Value = Value::Text(shown.rsplit('/').next().unwrap_or(shown).to_string());
        for [x, y, z] in pts {
            let mut attrs = vec![Value::Real(z)];
            if many {
                attrs.push(file.clone());
            }
            features.push(Feature { attrs, geom: Some(geo::Geometry::Point(geo::Point::new(x, y))), z: Some(Arc::from([z])) });
        }
    }
    if features.is_empty() {
        return Err(GbError(format!("{} holds no lines of three numbers: east, north and height.", files.first().map(|f| f.0.as_str()).unwrap_or("The file"))));
    }
    if skipped > 0 {
        notes.info(format!("{} lines were not three numbers and were passed over, such as a heading", skipped));
    }
    Ok(Table { fields, crs: Some(crs), features, ..Default::default() })
}

/// Reads rasters, one or more, with XYZ files whose points are not on a regular grid read
/// as points.
pub(crate) fn read_rasters(members: &[Entry], opts: &ReadOpts, notes: &mut Notes) -> Result<Table> {
    let shown = members.iter().map(|m| m.shown.as_str()).collect::<Vec<_>>();
    let all_xyz = members.iter().all(|m| m.ext() == "xyz");
    let raster = if members.len() == 1 { open_raster(&members[0].gdal).map(|_| PathBuf::from(&members[0].gdal)) } else { mosaic(members) };
    match raster {
        Ok(p) => {
            if members.len() > 1 {
                notes.info(format!("{} rasters read side by side: {}", members.len(), list(&shown)));
            }
            crate::raster::read(&p, opts, notes)
        }
        Err(_) if all_xyz && opts.raster == RasterMode::Grid => {
            let files: Vec<(String, String)> = members.iter().map(|m| (m.shown.clone(), m.gdal.clone())).collect();
            points_grid(&files, opts.crs, opts.cell_size, notes)
        }
        Err(e) if all_xyz => {
            notes.info(format!(
                "the points of {} do not lie on a regular grid, so they are read as points with their heights, as in Markhöjdmodell grid 50+ HDB that was moved from RT 90 point by point. Read them with Cells as a grid of heights for a grid, also of many files at once. GDAL: {}",
                list(&shown),
                e.trim()
            ));
            let files: Vec<(String, String)> = members.iter().map(|m| (m.shown.clone(), m.gdal.clone())).collect();
            points(&files, opts.crs, notes)
        }
        Err(e) => Err(GbError(format!("Cannot read {} as rasters: {}", list(&shown), e))),
    }
}

/// Some names, and how many more.
fn list(names: &[&str]) -> String {
    if names.len() <= 4 {
        names.join(", ")
    } else {
        format!("{} and {} more", names[..3].join(", "), names.len() - 3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_numbers_is_read_whatever_separates_them() {
        assert_eq!(numbers("640025.0 6400725.0 101.25"), Some([640025.0, 6400725.0, 101.25]));
        assert_eq!(numbers("640025,6400725,101.25"), Some([640025.0, 6400725.0, 101.25]));
        assert_eq!(numbers("640025\t6400725;  101.25"), Some([640025.0, 6400725.0, 101.25]));
        // Decimal commas, as Lantmäteriet writes them.
        assert_eq!(numbers("640025,5 6415089,5 101,25"), Some([640025.5, 6415089.5, 101.25]));
        assert_eq!(numbers("640025,5\t6415089,5\t101,25"), Some([640025.5, 6415089.5, 101.25]));
        assert_eq!(numbers("640025, 6400725, 101.25"), Some([640025.0, 6400725.0, 101.25]));
        assert_eq!(numbers("x y z"), None);
        assert_eq!(numbers("1 2"), None);
    }
}

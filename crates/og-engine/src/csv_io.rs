//! CSV and txt, read and written without GDAL. Handles what Swedish and other European
//! files tend to contain: semicolons, decimal commas, Windows-1252 next to UTF-8, and codes
//! with a leading zero, which are kept as text.

use crate::geom;
use crate::io::Notes;
use crate::model::{err, fmt_real, infer_type, parse_number, Feature, Field, FieldType, GbError, Result, Table, Value};
use geo::{Geometry, Point};
use std::path::Path;
use wkt::{ToWkt, TryFromWkt};

#[derive(Debug, Default, Clone)]
pub struct CsvReadOpts {
    pub delimiter: Option<char>,
    pub encoding: Option<String>,
    pub x: Option<String>,
    pub y: Option<String>,
    pub wkt: Option<String>,
    pub crs: Option<u32>,
    /// Whether numbers have a decimal comma; None: unless the delimiter is a comma.
    pub decimal_comma: Option<bool>,
    /// Lines before the row of names, such as a title, that are passed over.
    pub skip_lines: usize,
    /// The character that quotes a cell; None: no quotes. Default `"`.
    pub quote: Option<char>,
    /// Dates in this format, such as DD/MM/YYYY, are read as YYYY-MM-DD.
    pub date_format: Option<String>,
}

impl CsvReadOpts {
    /// The quote character: `"` unless another or none is given.
    fn quote_char(&self) -> Option<char> {
        if self.quote == Some('\0') {
            None
        } else {
            Some(self.quote.unwrap_or('"'))
        }
    }
}

/// The quote character of a setting: empty for `"`, none or a single character.
pub fn parse_quote(s: Option<String>) -> Result<Option<char>> {
    match s.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(t) if t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("ingen") => Ok(Some('\0')),
        Some(t) if t.chars().count() == 1 => Ok(t.chars().next()),
        Some(t) => err(format!("The quote character is a single character, or none, not \"{}\".", t)),
    }
}

/// A date format as people write it, YYYY-MM-DD, DD/MM/YYYY or DD.MM.YY hh:mm, in the form
/// chrono reads; one with % in it is taken as it is.
pub fn date_pattern(format: &str) -> String {
    if format.contains('%') {
        return format.to_string();
    }
    let mut out = String::new();
    let mut rest = format;
    let tokens = [("YYYY", "%Y"), ("YY", "%y"), ("MM", "%m"), ("DD", "%d"), ("hh", "%H"), ("HH", "%H"), ("mm", "%M"), ("ss", "%S"), ("M", "%-m"), ("D", "%-d")];
    'outer: while !rest.is_empty() {
        for (t, c) in tokens {
            if let Some(r) = rest.strip_prefix(t) {
                out.push_str(c);
                rest = r;
                continue 'outer;
            }
        }
        let ch = rest.chars().next().unwrap_or(' ');
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

/// A text in the date format, as YYYY-MM-DD, or YYYY-MM-DD hh:mm:ss when it has a time.
fn as_iso_date(text: &str, pattern: &str) -> Option<String> {
    use chrono::{NaiveDate, NaiveDateTime};
    let t = text.trim();
    if pattern.contains("%H") || pattern.contains("%M") {
        NaiveDateTime::parse_from_str(t, pattern).ok().map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
    } else {
        // chrono does not take %-m and %-d when reading; %m and %d take one digit too.
        NaiveDate::parse_from_str(t, &pattern.replace("%-", "%")).ok().map(|d| d.format("%Y-%m-%d").to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GeomMode {
    Auto,
    Xy,
    Wkt,
    None,
}

#[derive(Debug, Clone)]
pub struct CsvWriteOpts {
    pub delimiter: char,
    pub decimal_comma: bool,
    /// "utf-8", "utf-8-bom" or "windows-1252".
    pub encoding: String,
    pub geometry: GeomMode,
    /// Decides the number of decimals in coordinates: 7 for degrees, 3 for metres.
    pub geographic: Option<bool>,
}

impl Default for CsvWriteOpts {
    fn default() -> Self {
        CsvWriteOpts { delimiter: ';', decimal_comma: false, encoding: "utf-8".into(), geometry: GeomMode::Auto, geographic: None }
    }
}

// Column names that are taken as coordinates. The Swedish ones are there on purpose.
const X_NAMES: &[&str] = &["x", "lon", "long", "lng", "longitude", "e", "east", "easting", "ost", "öst", "xkoord", "x_koord"];
const Y_NAMES: &[&str] = &["y", "lat", "latitude", "n", "north", "northing", "nord", "ykoord", "y_koord"];
const WKT_NAMES: &[&str] = &["wkt", "geom", "geometry", "geometri", "the_geom"];

/// Turns bytes into text. Without a given encoding UTF-8 is tried first, then Windows-1252.
pub fn decode(bytes: &[u8], encoding: Option<&str>, notes: &mut Notes) -> Result<String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if let Some(label) = encoding.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let enc = encoding_rs::Encoding::for_label(label.as_bytes())
            .ok_or_else(|| GbError(format!("Unknown character encoding: {}. Try utf-8 or windows-1252.", label)))?;
        let (text, _, bad) = enc.decode(bytes);
        if bad {
            notes.warn(format!("The file contains characters that are not valid {}.", enc.name()));
        }
        return Ok(text.into_owned());
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => Ok(s.to_string()),
        Err(_) => {
            notes.info("The file is not UTF-8 and was read as Windows-1252.");
            Ok(encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned())
        }
    }
}

/// As `decode`, but takes the bytes, so that a file in UTF-8, as most are, becomes its text
/// without a copy.
pub fn decode_owned(mut bytes: Vec<u8>, encoding: Option<&str>, notes: &mut Notes) -> Result<String> {
    if encoding.map(|s| s.trim()).is_none_or(|s| s.is_empty()) {
        if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            bytes.drain(..3);
        }
        return match String::from_utf8(bytes) {
            Ok(s) => Ok(s),
            Err(e) => decode(e.as_bytes(), None, notes),
        };
    }
    decode(&bytes, encoding, notes)
}

fn detect_delimiter(line: &str, quote: Option<char>) -> char {
    let mut best = (',', 0usize);
    for d in [';', ',', '\t', '|'] {
        let n = split_line_count(line, d, quote);
        if n > best.1 {
            best = (d, n);
        }
    }
    best.0
}

fn split_line_count(line: &str, d: char, quote: Option<char>) -> usize {
    let mut q = false;
    line.chars()
        .filter(|&c| {
            if Some(c) == quote {
                q = !q;
            }
            c == d && !q
        })
        .count()
}

fn parse_rows(text: &str, d: char) -> Vec<Vec<String>> {
    let rows = Rows::parse(text, d, Some('"'));
    (0..rows.len()).map(|r| rows.row(r).iter().map(|c| c.to_string()).collect()).collect()
}

/// The cells of a CSV text, row by row, in one list. A cell is a slice of the text where it
/// can be, and a text of its own only where quotes had to be taken out; a large file then
/// takes little more memory than the text itself.
struct Rows<'a> {
    cells: Vec<std::borrow::Cow<'a, str>>,
    /// Where each row starts in `cells`, and where the last ends.
    starts: Vec<usize>,
}

impl<'a> Rows<'a> {
    fn parse(text: &'a str, d: char, quote: Option<char>) -> Rows<'a> {
        use std::borrow::Cow;
        let mut cells: Vec<Cow<'a, str>> = Vec::new();
        let mut starts = vec![0usize];
        let bytes = text.as_bytes();
        // The cell at work: where it starts in the text, and its own text once a quote or a
        // carriage return has made it differ from the slice.
        let (mut start, mut own, mut quoted) = (0usize, None::<String>, false);
        let end_cell = |cells: &mut Vec<Cow<'a, str>>, own: &mut Option<String>, start: usize, end: usize| match own.take() {
            Some(o) => cells.push(Cow::Owned(o)),
            None => cells.push(Cow::Borrowed(&text[start..end])),
        };
        let mut it = text.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            if quoted {
                if Some(c) == quote {
                    if it.peek().map(|x| x.1) == Some(c) {
                        own.get_or_insert_with(String::new).push(c);
                        it.next();
                    } else {
                        quoted = false;
                    }
                } else if let Some(o) = own.as_mut() {
                    o.push(c);
                }
            } else if Some(c) == quote {
                // From here the cell is its own text, without the quotes.
                own.get_or_insert_with(|| text[start..i].to_string());
                quoted = true;
            } else if c == d {
                end_cell(&mut cells, &mut own, start, i);
                start = i + c.len_utf8();
            } else if c == '\n' {
                let end = if i > start && bytes[i - 1] == b'\r' && own.is_none() { i - 1 } else { i };
                end_cell(&mut cells, &mut own, start, end);
                start = i + 1;
                starts.push(cells.len());
            } else if c == '\r' {
                // A carriage return before a line break ends the slice; one elsewhere is left out.
                if it.peek().map(|x| x.1) != Some('\n') {
                    own.get_or_insert_with(|| text[start..i].to_string());
                }
            } else if let Some(o) = own.as_mut() {
                o.push(c);
            }
        }
        if own.is_some() || start < text.len() || cells.len() > *starts.last().unwrap_or(&0) {
            let end = if text.ends_with('\r') && own.is_none() { text.len() - 1 } else { text.len() };
            end_cell(&mut cells, &mut own, start, end.max(start));
            starts.push(cells.len());
        }
        let mut rows = Rows { cells, starts };
        rows.drop_empty();
        rows
    }

    fn len(&self) -> usize {
        self.starts.len() - 1
    }

    fn row(&self, r: usize) -> &[std::borrow::Cow<'a, str>] {
        &self.cells[self.starts[r]..self.starts[r + 1]]
    }

    /// Rows that are empty or hold only spaces are left out.
    fn drop_empty(&mut self) {
        let keep: Vec<bool> = (0..self.len()).map(|r| self.row(r).len() > 1 || self.row(r).first().is_some_and(|s| !s.trim().is_empty())).collect();
        if keep.iter().all(|k| *k) {
            return;
        }
        let mut cells = Vec::with_capacity(self.cells.len());
        let mut starts = vec![0];
        let old = std::mem::take(&mut self.cells);
        let mut old = old.into_iter();
        for (r, k) in keep.iter().enumerate() {
            let n = self.starts[r + 1] - self.starts[r];
            if *k {
                cells.extend(old.by_ref().take(n));
                starts.push(cells.len());
            } else {
                old.by_ref().take(n).for_each(drop);
            }
        }
        self.cells = cells;
        self.starts = starts;
    }
}

/// A column of texts as values: whole numbers or decimal numbers when every text in it
/// looks like one, the way a CSV column is read, and text otherwise. Empty texts are empty.
pub fn typed_column(texts: &[Option<String>]) -> Vec<Value> {
    let shapes: Vec<Option<bool>> = texts.iter().flatten().filter(|t| !t.is_empty()).map(|t| number_shape(t, false)).collect();
    let ty = if shapes.is_empty() || shapes.iter().any(|s| s.is_none()) {
        FieldType::Text
    } else if shapes.iter().all(|s| *s == Some(true)) {
        FieldType::Int
    } else {
        FieldType::Real
    };
    texts
        .iter()
        .map(|t| match t.as_deref() {
            None | Some("") => Value::Null,
            Some(v) => match ty {
                FieldType::Int => v.parse::<i64>().map(Value::Int).unwrap_or_else(|_| Value::Text(v.to_string())),
                FieldType::Real => parse_number(v).map(Value::Real).unwrap_or(Value::Null),
                FieldType::Text => Value::Text(v.to_string()),
            },
        })
        .collect()
}

/// Does the text look like a number? A leading zero (0114) makes it text, except in 0 and 0.5.
fn number_shape(s: &str, decimal_comma: bool) -> Option<bool> {
    let t = s.strip_prefix('-').unwrap_or(s);
    let (int_part, frac) = match t.find(|c| c == '.' || (decimal_comma && c == ',')) {
        Some(i) => (&t[..i], Some(&t[i + 1..])),
        None => (t, None),
    };
    if int_part.is_empty() || !int_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if int_part.len() > 1 && int_part.starts_with('0') {
        return None;
    }
    match frac {
        None => Some(true),
        Some(f) if !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()) => Some(false),
        _ => None,
    }
}

pub fn read_csv(path: &Path, opts: &CsvReadOpts, notes: &mut Notes) -> Result<Table> {
    read_csv_with(path, opts, notes, &|_, _| true)
}

/// Reads as `read_csv` does, and tells `progress` how many rows have become features.
pub fn read_csv_with(path: &Path, opts: &CsvReadOpts, notes: &mut Notes, progress: &dyn Fn(u64, Option<u64>) -> bool) -> Result<Table> {
    let bytes = std::fs::read(path).map_err(|e| GbError(format!("Cannot read {}: {}", path.display(), e)))?;
    let text = decode_owned(bytes, opts.encoding.as_deref(), notes)?;
    parse_csv_with(&text, opts, notes, progress)
}

pub fn parse_csv(text: &str, opts: &CsvReadOpts, notes: &mut Notes) -> Result<Table> {
    parse_csv_with(text, opts, notes, &|_, _| true)
}

fn parse_csv_with(text: &str, opts: &CsvReadOpts, notes: &mut Notes, progress: &dyn Fn(u64, Option<u64>) -> bool) -> Result<Table> {
    // Lines before the names, such as a title, passed over.
    let mut text = text;
    for _ in 0..opts.skip_lines {
        text = match text.find('\n') {
            Some(i) => &text[i + 1..],
            None => "",
        };
    }
    let quote = opts.quote_char();
    let first = text.lines().find(|l| !l.trim().is_empty()).ok_or_else(|| GbError("The file is empty.".into()))?;
    let d = opts.delimiter.unwrap_or_else(|| detect_delimiter(first, quote));
    let all = Rows::parse(text, d, quote);
    if all.len() == 0 {
        return err("The file is empty.");
    }
    // The rows below the header.
    let rows: Vec<&[std::borrow::Cow<str>]> = (1..all.len()).map(|r| all.row(r)).collect();
    let mut names: Vec<String> = Vec::new();
    for (i, h) in all.row(0).iter().enumerate() {
        let base = if h.trim().is_empty() { format!("column_{}", i + 1) } else { h.trim().to_string() };
        let mut name = base.clone();
        let mut k = 2;
        while names.contains(&name) {
            name = format!("{}_{}", base, k);
            k += 1;
        }
        names.push(name);
    }
    let ncol = names.len();
    let decimal_comma = opts.decimal_comma.unwrap_or(d != ',');
    if decimal_comma && d == ',' {
        return err("A decimal comma does not go with a comma as the delimiter: the numbers would be split. Choose the delimiter or Point.");
    }

    // Type per column: integer, decimal or text.
    let mut types = Vec::with_capacity(ncol);
    for c in 0..ncol {
        let (mut any, mut all_int, mut numeric) = (false, true, true);
        for r in &rows {
            let v = r.get(c).map(|s| s.trim()).unwrap_or("");
            if v.is_empty() {
                continue;
            }
            any = true;
            match number_shape(v, decimal_comma) {
                Some(is_int) => all_int &= is_int && v.parse::<i64>().is_ok(),
                None => {
                    numeric = false;
                    break;
                }
            }
        }
        types.push(if !any || !numeric {
            FieldType::Text
        } else if all_int {
            FieldType::Int
        } else {
            FieldType::Real
        });
    }

    // Text columns where every value is a date in the format given become dates.
    let pattern = opts.date_format.as_deref().map(str::trim).filter(|f| !f.is_empty()).map(date_pattern);
    let dates: Vec<bool> = (0..ncol)
        .map(|c| {
            let Some(p) = &pattern else { return false };
            let mut values = rows.iter().map(|r| r.get(c).map(|s| s.trim()).unwrap_or("")).filter(|v| !v.is_empty()).peekable();
            types[c] == FieldType::Text && values.peek().is_some() && values.all(|v| as_iso_date(v, p).is_some())
        })
        .collect();
    if let Some(f) = &opts.date_format {
        let named: Vec<&str> = (0..ncol).filter(|c| dates[*c]).map(|c| names[c].as_str()).collect();
        if named.is_empty() {
            notes.warn(format!("No column holds only dates in the format {}.", f.trim()));
        } else {
            notes.info(format!("dates in {} read as YYYY-MM-DD", named.join(", ")));
        }
    }

    let lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let find = |wanted: &Option<String>, candidates: &[&str]| -> Result<Option<usize>> {
        if let Some(w) = wanted.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            return match names.iter().position(|n| n == w).or_else(|| lower.iter().position(|n| *n == w.to_lowercase())) {
                Some(i) => Ok(Some(i)),
                None => err(format!("There is no column \"{}\". Columns: {}.", w, names.join(", "))),
            };
        }
        Ok(candidates.iter().find_map(|c| lower.iter().position(|n| n == c)))
    };
    let wkt_col = find(&opts.wkt, WKT_NAMES)?.filter(|_| opts.x.is_none() && opts.y.is_none() || opts.wkt.is_some());
    let (mut xi, mut yi) = if wkt_col.is_some() { (None, None) } else { (find(&opts.x, X_NAMES)?, find(&opts.y, Y_NAMES)?) };
    if xi.is_none() != yi.is_none() {
        notes.warn("Only one of the coordinate columns was found, so the file is read without geometry. Set x and y in the input.");
        xi = None;
        yi = None;
    }

    let mut features = Vec::with_capacity(rows.len());
    let (mut bad_geom, mut short_rows) = (0usize, 0usize);
    let total = Some(rows.len() as u64);
    for (k, r) in rows.iter().enumerate() {
        if k % 1_000 == 0 && !progress(k as u64, total) {
            return Err(GbError(crate::model::STOPPED.into()));
        }
        if r.len() != ncol {
            short_rows += 1;
        }
        let attrs: Vec<Value> = (0..ncol)
            .map(|c| {
                let v = r.get(c).map(|s| s.trim()).unwrap_or("");
                if v.is_empty() {
                    return Value::Null;
                }
                match types[c] {
                    FieldType::Int => v.parse::<i64>().map(Value::Int).unwrap_or(Value::Null),
                    FieldType::Real => parse_number(v).map(Value::Real).unwrap_or(Value::Null),
                    FieldType::Text => match (&dates[c], &pattern) {
                        (true, Some(p)) => Value::Text(as_iso_date(v, p).unwrap_or_else(|| v.to_string())),
                        _ => Value::Text(v.to_string()),
                    },
                }
            })
            .collect();
        let mut geom = None;
        if let Some(w) = wkt_col {
            let s = r.get(w).map(|s| s.trim()).unwrap_or("");
            if !s.is_empty() {
                match Geometry::<f64>::try_from_wkt_str(s) {
                    Ok(g) => geom = Some(geom::normalize(g)),
                    Err(_) => bad_geom += 1,
                }
            }
        } else if let (Some(x), Some(y)) = (xi, yi) {
            let get = |i: usize| r.get(i).and_then(|s| parse_number(s));
            match (get(x), get(y)) {
                (Some(px), Some(py)) => geom = Some(Geometry::Point(Point::new(px, py))),
                _ => bad_geom += 1,
            }
        }
        // The WKT column becomes the geometry and is not kept as an attribute. It would
        // otherwise stay behind with stale content when the geometry is clipped or reprojected.
        let mut attrs = attrs;
        if let Some(w) = wkt_col {
            attrs.remove(w);
        }
        features.push(Feature { z: None, attrs, geom });
    }
    progress(rows.len() as u64, total);
    if short_rows > 0 {
        notes.warn(format!("{} rows have a different number of columns than the header row.", short_rows));
    }
    if bad_geom > 0 {
        notes.warn(format!("{} rows have no valid coordinates and got no geometry.", bad_geom));
    }

    let has_geom_cols = wkt_col.is_some() || xi.is_some();
    let mut crs = if has_geom_cols { opts.crs } else { None };
    if has_geom_cols && crs.is_none() {
        crs = Some(guess_crs(&mut features, xi.map(|i| lower[i].as_str()), notes)?);
    }
    notes.info(match (wkt_col, xi, yi) {
        (Some(w), _, _) => format!("geometry from {}", names[w]),
        (_, Some(x), Some(y)) => format!("points from {}/{}", names[x], names[y]),
        _ => "no geometry".to_string(),
    });
    let fields = names.into_iter().zip(types).enumerate().filter(|(i, _)| Some(*i) != wkt_col).map(|(_, (n, t))| Field::new(n, t)).collect();
    Ok(Table { mesh: None, points: None, series: None, fields, crs, features, raster: false, image: None, grid: None })
}

/// Guesses the coordinate system from the values when the reader was given none. The guess is always logged.
fn guess_crs(features: &mut [Feature], x_name: Option<&str>, notes: &mut Notes) -> Result<u32> {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for f in features.iter() {
        if let Some(g) = &f.geom {
            use geo::BoundingRect;
            if let Some(r) = g.bounding_rect() {
                b = [b[0].min(r.min().x), b[1].min(r.min().y), b[2].max(r.max().x), b[3].max(r.max().y)];
            }
        }
    }
    if !b[0].is_finite() {
        return Ok(4326);
    }
    let northing = |lo: f64, hi: f64| lo >= 6_100_000.0 && hi <= 7_700_000.0;
    let easting = |lo: f64, hi: f64| lo >= 200_000.0 && hi <= 1_000_000.0;
    if b[0] >= -180.0 && b[2] <= 180.0 && b[1] >= -90.0 && b[3] <= 90.0 {
        notes.info("no coordinate system was given, the values are degrees and are read as WGS 84");
        return Ok(4326);
    }
    if easting(b[0], b[2]) && northing(b[1], b[3]) {
        notes.warn("No coordinate system was given. The values look like SWEREF 99 TM and are read as such. Set crs in the input if that is wrong.");
        return Ok(3006);
    }
    if northing(b[0], b[2]) && easting(b[1], b[3]) {
        for f in features.iter_mut() {
            if let Some(Geometry::Point(p)) = &mut f.geom {
                *p = Point::new(p.y(), p.x());
            }
        }
        notes.warn(format!(
            "The column {} holds northings, so x and y were swapped. The values are read as SWEREF 99 TM. Set crs in the input if that is wrong.",
            x_name.unwrap_or("x")
        ));
        return Ok(3006);
    }
    err("The coordinate system cannot be guessed from the values. Set crs in the input, for example EPSG:3006.")
}

fn quote(s: &str, d: char) -> String {
    if s.contains(d) || s.contains('"') || s.contains('\n') || s.contains('\r') || s.starts_with(' ') || s.ends_with(' ') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn free_name(table: &Table, wanted: &str, fallback: &str) -> String {
    if table.field_index(wanted).is_none() {
        wanted.to_string()
    } else {
        fallback.to_string()
    }
}

/// The table without geometry, with the geometry as ordinary columns instead: x and y
/// for points, WKT for anything else. For formats that have no geometry of their own.
pub fn geometry_as_columns(table: &Table, mode: GeomMode, geographic: Option<bool>) -> Table {
    let flat = Flat::new(table, mode, geographic);
    let features = table.features.iter().map(|f| Feature { z: None, attrs: flat.row(f), geom: None }).collect();
    Table { mesh: None, points: None, series: None, fields: flat.fields, crs: None, features, raster: false, image: None, grid: None }
}

/// The geometry as columns, worked out once for a table and then made row by row, so that
/// a large table is written without a copy of it.
struct Flat {
    fields: Vec<Field>,
    mode: GeomMode,
    decimals: i32,
}

impl Flat {
    fn new(table: &Table, mode: GeomMode, geographic: Option<bool>) -> Flat {
        let mode = match mode {
            GeomMode::Auto if !table.has_geometry() => GeomMode::None,
            GeomMode::Auto => {
                if table.features.iter().all(|f| matches!(f.geom, None | Some(Geometry::Point(_)))) {
                    GeomMode::Xy
                } else {
                    GeomMode::Wkt
                }
            }
            m => m,
        };
        let decimals = match geographic {
            Some(true) => 7,
            Some(false) => 3,
            None => 6,
        };
        let mut fields = table.fields.clone();
        match mode {
            GeomMode::Xy => {
                fields.push(Field::new(free_name(table, "x", "geom_x"), FieldType::Real));
                fields.push(Field::new(free_name(table, "y", "geom_y"), FieldType::Real));
            }
            GeomMode::Wkt => fields.push(Field::new(free_name(table, "wkt", "geom_wkt"), FieldType::Text)),
            _ => {}
        }
        Flat { fields, mode, decimals }
    }

    /// The values of a feature, with its geometry as columns.
    fn row(&self, f: &Feature) -> Vec<Value> {
        let k = 10f64.powi(self.decimals);
        let round = |v: f64| (v * k).round() / k;
        let mut attrs = f.attrs.clone();
        match self.mode {
            GeomMode::Xy => match &f.geom {
                Some(Geometry::Point(p)) => attrs.extend([Value::Real(round(p.x())), Value::Real(round(p.y()))]),
                _ => attrs.extend([Value::Null, Value::Null]),
            },
            GeomMode::Wkt => attrs.push(f.geom.as_ref().map_or(Value::Null, |g| Value::Text(geom::rounded(g, self.decimals).wkt_string()))),
            _ => {}
        }
        attrs
    }
}

pub fn csv_text(table: &Table, opts: &CsvWriteOpts) -> Result<String> {
    let mut out = String::new();
    csv_rows(table, opts, &mut |text| {
        out.push_str(text);
        Ok(())
    })?;
    Ok(out)
}

/// The header and the rows of a table as CSV, handed to `sink` a part at a time.
fn csv_rows(table: &Table, opts: &CsvWriteOpts, sink: &mut dyn FnMut(&str) -> Result<()>) -> Result<()> {
    let d = opts.delimiter;
    if opts.decimal_comma && d == ',' {
        return err("A decimal comma does not work with a comma as the delimiter. Choose semicolon.");
    }
    let flat = Flat::new(table, opts.geometry, opts.geographic);
    let real = |r: f64| if opts.decimal_comma { fmt_real(r).replace('.', ",") } else { fmt_real(r) };
    let sep = d.to_string();
    let mut out = flat.fields.iter().map(|f| quote(&f.name, d)).collect::<Vec<_>>().join(&sep);
    out.push('\n');
    for f in &table.features {
        let row: Vec<String> = flat
            .row(f)
            .iter()
            .map(|v| match v {
                Value::Real(r) => real(*r),
                other => quote(&other.to_text(), d),
            })
            .collect();
        out.push_str(&row.join(&sep));
        out.push('\n');
        if out.len() >= 1 << 20 {
            sink(&out)?;
            out.clear();
        }
    }
    sink(&out)
}

pub fn write_csv(table: &Table, path: &Path, opts: &CsvWriteOpts, notes: &mut Notes) -> Result<()> {
    use std::io::Write;
    let named = |e: std::io::Error| GbError(format!("Cannot write {}: {}", path.display(), e));
    let mut file = std::io::BufWriter::new(std::fs::File::create(path).map_err(named)?);
    let mut start = true;
    let mut warned = Notes::default();
    csv_rows(table, opts, &mut |text| {
        let bytes = encode(text.to_string(), &opts.encoding, start, &mut warned)?;
        start = false;
        file.write_all(&bytes).map_err(named)
    })?;
    file.flush().map_err(named)?;
    // The same warning from each part, once.
    warned.warnings.dedup();
    for w in warned.warnings {
        notes.warn(w);
    }
    Ok(())
}

/// Adds the rows of the table to the end of a file that is there, under the names in its
/// first row. Attributes the file has no column for are left out, with a warning, and
/// columns the stream lacks are left empty. A file that is not there is written whole.
pub fn append_csv(table: &Table, path: &Path, opts: &CsvWriteOpts, notes: &mut Notes) -> Result<()> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(_) => return write_csv(table, path, opts, notes),
    };
    let label = opts.encoding.trim().to_lowercase().replace("-bom", "");
    let text = decode(&bytes, Some(&label).filter(|l| !l.is_empty()).map(|l| l.as_str()), &mut Notes::default())?;
    let Some(first) = text.lines().find(|l| !l.trim().is_empty()) else { return write_csv(table, path, opts, notes) };
    let header: Vec<String> = parse_rows(first, opts.delimiter).into_iter().next().unwrap_or_default().into_iter().map(|h| h.trim().to_string()).collect();
    let flat = geometry_as_columns(table, opts.geometry, opts.geographic);
    let left_out: Vec<&str> = flat.fields.iter().map(|f| f.name.as_str()).filter(|n| !header.iter().any(|h| h == n)).collect();
    if !left_out.is_empty() {
        notes.warn(format!("The file has no column for {}, so they were left out. Write to a new file to get them.", left_out.join(", ")));
    }
    let idx: Vec<Option<usize>> = header.iter().map(|h| flat.field_index(h)).collect();
    if idx.iter().all(|i| i.is_none()) && !flat.fields.is_empty() {
        return err(format!(
            "None of the columns in {} has the name of an attribute in the stream. Is the delimiter right? The first row is: {}",
            path.display(),
            first
        ));
    }
    let lined = Table {
        mesh: None,
        points: None,
        series: None,
        fields: header.iter().zip(&idx).map(|(h, i)| Field::new(h.clone(), i.map_or(FieldType::Text, |i| flat.fields[i].ty))).collect(),
        crs: None,
        features: flat
            .features
            .iter()
            .map(|f| Feature { z: None, attrs: idx.iter().map(|i| i.map_or(Value::Null, |i| f.attrs[i].clone())).collect(), geom: None })
            .collect(),
        raster: false,
        image: None,
        grid: None,
    };
    let plain = CsvWriteOpts { geometry: GeomMode::None, ..opts.clone() };
    let rows = csv_text(&lined, &plain)?;
    let body = rows.split_once('\n').map_or("", |x| x.1).to_string();
    let mut out = encode(body, &opts.encoding, false, notes)?;
    if !bytes.ends_with(b"\n") && !bytes.is_empty() {
        out.insert(0, b'\n');
    }
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().append(true).open(path).map_err(|e| GbError(format!("Cannot add to {}: {}", path.display(), e)))?;
    file.write_all(&out).map_err(|e| GbError(format!("Cannot add to {}: {}", path.display(), e)))
}

/// Text as bytes in a character encoding. A byte order mark is only written at the start
/// of a file.
fn encode(text: String, encoding: &str, start: bool, notes: &mut Notes) -> Result<Vec<u8>> {
    Ok(match encoding.trim().to_lowercase().as_str() {
        "" | "utf-8" | "utf8" => text.into_bytes(),
        "utf-8-bom" | "utf8-bom" if start => [&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat(),
        "utf-8-bom" | "utf8-bom" => text.into_bytes(),
        label => {
            let enc = encoding_rs::Encoding::for_label(label.as_bytes())
                .ok_or_else(|| GbError(format!("Unknown character encoding: {}. Try utf-8, utf-8-bom or windows-1252.", label)))?;
            let (b, _, lossy) = enc.encode(&text);
            if lossy {
                notes.warn(format!("Some characters do not exist in {} and were written as character codes.", enc.name()));
            }
            b.into_owned()
        }
    })
}

/// The field type of a new attribute, worked out from the values.
pub fn type_of_column(table: &Table, idx: usize) -> FieldType {
    infer_type(table.features.iter().map(|f| &f.attrs[idx]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, opts: CsvReadOpts) -> (Table, Notes) {
        let mut n = Notes::default();
        let t = parse_csv(text, &opts, &mut n).unwrap();
        (t, n)
    }

    #[test]
    fn semicolons_and_decimal_commas() {
        let (t, _) = read(
            "code;name;population;share;lat;lon\n0114;\"Upplands Väsby; north\";48000;12,5;59,5184;17,9113\n1480;Göteborg;600000;;57,7089;11,9746\n",
            CsvReadOpts::default(),
        );
        let types: Vec<FieldType> = t.fields.iter().map(|f| f.ty).collect();
        assert_eq!(types, [FieldType::Text, FieldType::Text, FieldType::Int, FieldType::Real, FieldType::Real, FieldType::Real]);
        assert_eq!(t.features[0].attrs[0], Value::Text("0114".into()));
        assert_eq!(t.features[0].attrs[1], Value::Text("Upplands Väsby; north".into()));
        assert_eq!(t.features[0].attrs[3], Value::Real(12.5));
        assert_eq!(t.features[1].attrs[3], Value::Null);
        assert_eq!(t.crs, Some(4326));
        assert_eq!(t.features[1].geom, Some(Geometry::Point(Point::new(11.9746, 57.7089))));
    }

    #[test]
    fn comma_csv_keeps_dot_decimals() {
        let (t, _) = read("a,b,c\n1,2.5,x\n-3,0.25,\"y,z\"\n", CsvReadOpts::default());
        assert_eq!(t.fields[0].ty, FieldType::Int);
        assert_eq!(t.fields[1].ty, FieldType::Real);
        assert_eq!(t.features[1].attrs[2], Value::Text("y,z".into()));
        assert_eq!(t.crs, None);
    }

    #[test]
    fn sweref_guess_and_swapped_axes() {
        let (t, n) = read("name;e;n\nGöteborg;319758;6400326\n", CsvReadOpts::default());
        assert_eq!(t.crs, Some(3006));
        assert_eq!(n.warnings.len(), 1);
        // The old Swedish habit: x = north.
        let (t, n) = read("name;x;y\nGöteborg;6400326;319758\n", CsvReadOpts::default());
        assert_eq!(t.crs, Some(3006));
        assert_eq!(t.features[0].geom, Some(Geometry::Point(Point::new(319758., 6400326.))));
        assert!(n.warnings[0].contains("swapped"));
        // A given coordinate system is never second-guessed.
        let (t, n) = read("x;y\n150000;6400000\n", CsvReadOpts { crs: Some(3007), ..Default::default() });
        assert_eq!(t.crs, Some(3007));
        assert!(n.warnings.is_empty());
        // Values that look like nothing known give an error instead of a guess.
        let mut notes = Notes::default();
        assert!(parse_csv("x;y\n1500000;6400000\n", &CsvReadOpts::default(), &mut notes).is_err());
    }

    #[test]
    fn wkt_column_and_encoding() {
        let (t, _) = read("id;wkt\n1;\"LINESTRING (0 0, 10 0)\"\n2;POINT (5 5)\n", CsvReadOpts { crs: Some(3006), ..Default::default() });
        assert_eq!(t.field_names(), ["id"]);
        assert!(matches!(t.features[0].geom, Some(Geometry::LineString(_))));
        assert!(matches!(t.features[1].geom, Some(Geometry::Point(_))));
        let mut n = Notes::default();
        // "Åmål" in Windows-1252 is not valid UTF-8.
        assert_eq!(decode(&[0xC5, b'm', 0xE5, b'l'], None, &mut n).unwrap(), "Åmål");
        assert_eq!(n.info.len(), 1);
        assert_eq!(decode("Åmål".as_bytes(), None, &mut n).unwrap(), "Åmål");
        assert_eq!(decode(&[0xEF, 0xBB, 0xBF, b'a'], None, &mut n).unwrap(), "a");
    }

    #[test]
    fn round_trip() {
        let (t, _) = read("code;name;v;lat;lon\n0114;\"a;b\";1,5;59,5;17,9\n", CsvReadOpts::default());
        let text = csv_text(&t, &CsvWriteOpts { geographic: Some(true), ..Default::default() }).unwrap();
        assert_eq!(text, "code;name;v;lat;lon;x;y\n0114;\"a;b\";1.5;59.5;17.9;17.9;59.5\n");
        let text = csv_text(&t, &CsvWriteOpts { decimal_comma: true, geometry: GeomMode::Wkt, ..Default::default() }).unwrap();
        assert_eq!(text, "code;name;v;lat;lon;wkt\n0114;\"a;b\";1,5;59,5;17,9;POINT(17.9 59.5)\n");
        assert!(csv_text(&t, &CsvWriteOpts { delimiter: ',', decimal_comma: true, ..Default::default() }).is_err());
    }

    #[test]
    fn titles_decimals_quotes_and_dates_are_read_as_told() {
        // A title and a blank line before the names, as SCB writes them, and dates as people write them.
        let text = "Folkmängd efter kommun\n\nkommun;andel;datum\n'Ale;Alafors';1.5;31/12/2024\nBorås;2.25;1/1/2025\n";
        let opts = CsvReadOpts { skip_lines: 2, quote: Some('\''), decimal_comma: Some(false), date_format: Some("D/M/YYYY".into()), ..Default::default() };
        let mut notes = Notes::default();
        let t = parse_csv(text, &opts, &mut notes).unwrap();
        assert_eq!(t.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["kommun", "andel", "datum"]);
        assert_eq!(t.features[0].attrs[0], Value::Text("Ale;Alafors".into()));
        assert_eq!(t.features[1].attrs[1], Value::Real(2.25));
        assert_eq!(t.features[0].attrs[2], Value::Text("2024-12-31".into()));
        assert_eq!(t.features[1].attrs[2], Value::Text("2025-01-01".into()));
        // With a decimal comma asked for, 1.5 is not a number; with a comma as delimiter it cannot be.
        let t = parse_csv("a;b\n1,5;x\n", &CsvReadOpts { decimal_comma: Some(true), ..Default::default() }, &mut Notes::default()).unwrap();
        assert_eq!(t.features[0].attrs[0], Value::Real(1.5));
        assert!(parse_csv("a,b\n1,5\n", &CsvReadOpts { decimal_comma: Some(true), delimiter: Some(','), ..Default::default() }, &mut Notes::default()).is_err());
        assert_eq!(date_pattern("DD.MM.YY hh:mm"), "%d.%m.%y %H:%M");
    }
}

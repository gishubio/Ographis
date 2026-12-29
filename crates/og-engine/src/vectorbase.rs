//! Background maps from vector tiles, such as those of OpenFreeMap: a tile of Mapbox Vector
//! Tiles in the OpenMapTiles schema is drawn into a picture, with water, land cover, parks,
//! buildings, roads, railways, borders and the names of places, in light and calm colours that
//! leave room for the layers drawn on top.
//!
//! The service gives tiles down to a zoom level (14 for OpenFreeMap); a picture nearer than
//! that is drawn from the part of the nearest tile it covers, so that the map stays sharp.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use std::collections::HashMap;
use std::sync::Mutex;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, StrokeDash, Transform};

static REGULAR: &[u8] = include_bytes!("../fonts/Inter-Regular.otf");
static SEMIBOLD: &[u8] = include_bytes!("../fonts/Inter-SemiBold.otf");

/// The side of a picture of a tile, in pixels: twice that of a tile of OpenStreetMap, so that
/// it is sharp on screens with more pixels.
pub const SIZE: u32 = 512;

// ---------- Reading a tile ----------

/// A value of an attribute in a tile.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Number(f64),
    Bool(bool),
}

/// A feature of a layer: its kind (1 point, 2 line, 3 polygon), attributes and its parts,
/// in the units of the tile, 0 to the extent of its layer.
#[derive(Debug, Clone)]
pub struct Feature {
    pub kind: u32,
    pub attrs: Vec<(String, Value)>,
    pub parts: Vec<Vec<(f32, f32)>>,
}

impl Feature {
    pub fn text(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == key).and_then(|(_, v)| if let Value::Text(t) = v { Some(t.as_str()) } else { None })
    }
    pub fn number(&self, key: &str) -> Option<f64> {
        self.attrs.iter().find(|(k, _)| k == key).and_then(|(_, v)| match v {
            Value::Number(n) => Some(*n),
            Value::Bool(b) => Some(*b as u8 as f64),
            Value::Text(t) => t.parse().ok(),
        })
    }
}

#[derive(Debug, Clone)]
pub struct Layer {
    pub name: String,
    pub extent: f32,
    pub features: Vec<Feature>,
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn done(&self) -> bool {
        self.at >= self.b.len()
    }
    fn varint(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = *self.b.get(self.at)?;
            self.at += 1;
            v |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.varint()? as usize;
        let s = self.b.get(self.at..self.at + n)?;
        self.at += n;
        Some(s)
    }
    /// Skips a field of the wire type.
    fn skip(&mut self, wire: u64) -> Option<()> {
        match wire {
            0 => {
                self.varint()?;
            }
            1 => self.at += 8,
            2 => {
                self.bytes()?;
            }
            5 => self.at += 4,
            _ => return None,
        }
        Some(())
    }
    fn packed(&mut self) -> Option<Vec<u32>> {
        let mut r = Reader { b: self.bytes()?, at: 0 };
        let mut out = Vec::new();
        while !r.done() {
            out.push(r.varint()? as u32);
        }
        Some(out)
    }
}

fn value(b: &[u8]) -> Option<Value> {
    let mut r = Reader { b, at: 0 };
    let mut out = None;
    while !r.done() {
        let key = r.varint()?;
        out = Some(match (key >> 3, key & 7) {
            (1, 2) => Value::Text(String::from_utf8_lossy(r.bytes()?).into_owned()),
            (2, 5) => {
                let v = f32::from_le_bytes(r.b.get(r.at..r.at + 4)?.try_into().ok()?);
                r.at += 4;
                Value::Number(v as f64)
            }
            (3, 1) => {
                let v = f64::from_le_bytes(r.b.get(r.at..r.at + 8)?.try_into().ok()?);
                r.at += 8;
                Value::Number(v)
            }
            (4, 0) | (5, 0) => Value::Number(r.varint()? as i64 as f64),
            (6, 0) => {
                let v = r.varint()?;
                Value::Number(((v >> 1) as i64 ^ -((v & 1) as i64)) as f64)
            }
            (7, 0) => Value::Bool(r.varint()? != 0),
            (_, w) => {
                r.skip(w)?;
                continue;
            }
        });
    }
    out
}

/// The parts of a geometry from its commands.
fn geometry(cmds: &[u32]) -> Vec<Vec<(f32, f32)>> {
    let mut parts: Vec<Vec<(f32, f32)>> = Vec::new();
    let (mut x, mut y) = (0i64, 0i64);
    let mut i = 0;
    let zigzag = |v: u32| ((v >> 1) as i64) ^ -((v & 1) as i64);
    while i < cmds.len() {
        let (id, count) = (cmds[i] & 7, cmds[i] >> 3);
        i += 1;
        match id {
            1 | 2 => {
                for _ in 0..count {
                    let (Some(&dx), Some(&dy)) = (cmds.get(i), cmds.get(i + 1)) else { return parts };
                    i += 2;
                    x += zigzag(dx);
                    y += zigzag(dy);
                    if id == 1 {
                        parts.push(Vec::new());
                    }
                    if let Some(p) = parts.last_mut() {
                        p.push((x as f32, y as f32));
                    }
                }
            }
            7 => {
                if let Some(p) = parts.last_mut() {
                    if let Some(&first) = p.first() {
                        p.push(first);
                    }
                }
            }
            _ => return parts,
        }
    }
    parts
}

fn layer(b: &[u8]) -> Option<Layer> {
    let mut r = Reader { b, at: 0 };
    let (mut name, mut extent) = (String::new(), 4096.0f32);
    let mut keys: Vec<String> = Vec::new();
    let mut values: Vec<Value> = Vec::new();
    let mut raw: Vec<(u32, Vec<u32>, Vec<u32>)> = Vec::new();
    while !r.done() {
        let key = r.varint()?;
        match (key >> 3, key & 7) {
            (1, 2) => name = String::from_utf8_lossy(r.bytes()?).into_owned(),
            (2, 2) => {
                let mut f = Reader { b: r.bytes()?, at: 0 };
                let (mut kind, mut tags, mut geom) = (0u32, Vec::new(), Vec::new());
                while !f.done() {
                    let k = f.varint()?;
                    match (k >> 3, k & 7) {
                        (2, 2) => tags = f.packed()?,
                        (3, 0) => kind = f.varint()? as u32,
                        (4, 2) => geom = f.packed()?,
                        (_, w) => f.skip(w)?,
                    }
                }
                raw.push((kind, tags, geom));
            }
            (3, 2) => keys.push(String::from_utf8_lossy(r.bytes()?).into_owned()),
            (4, 2) => values.push(value(r.bytes()?).unwrap_or(Value::Text(String::new()))),
            (5, 0) => extent = r.varint()? as f32,
            (_, w) => r.skip(w)?,
        }
    }
    let features = raw
        .into_iter()
        .map(|(kind, tags, geom)| {
            let attrs = tags.chunks(2).filter_map(|kv| Some((keys.get(*kv.first()? as usize)?.clone(), values.get(*kv.get(1)? as usize)?.clone()))).collect();
            Feature { kind, attrs, parts: geometry(&geom) }
        })
        .collect();
    Some(Layer { name, extent, features })
}

/// The layers of a tile of Mapbox Vector Tiles, gzipped or not.
pub fn decode(bytes: &[u8]) -> Option<Vec<Layer>> {
    let unzipped;
    let b = if bytes.starts_with(&[0x1f, 0x8b]) {
        use std::io::Read;
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(bytes).read_to_end(&mut out).ok()?;
        unzipped = out;
        &unzipped[..]
    } else {
        bytes
    };
    let mut r = Reader { b, at: 0 };
    let mut out = Vec::new();
    while !r.done() {
        let key = r.varint()?;
        match (key >> 3, key & 7) {
            (3, 2) => out.extend(layer(r.bytes()?)),
            (_, w) => r.skip(w)?,
        }
    }
    Some(out)
}

// ---------- Which tile, and where the addresses come from ----------

/// The tile of the service that holds the picture of (z, x, y), when the service goes down to
/// `max_zoom`: the tile itself, or the one it lies in.
pub fn data_tile(z: u8, x: u32, y: u32, max_zoom: u8) -> (u8, u32, u32) {
    if z <= max_zoom {
        return (z, x, y);
    }
    let d = z - max_zoom;
    (max_zoom, x >> d, y >> d)
}

/// The addresses of the tiles of services, from their TileJSON: an address with {z}, {x}
/// and {y}, and the deepest zoom level. Kept while the program runs, as the address of
/// OpenFreeMap changes each week.
static TEMPLATES: Mutex<Option<HashMap<String, (String, u8)>>> = Mutex::new(None);

/// The address of the tiles and the deepest level, from a TileJSON.
pub fn from_tilejson(json: &str) -> Option<(String, u8)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let t = v.get("tiles")?.as_array()?.first()?.as_str()?.to_string();
    let max = v.get("maxzoom").and_then(|m| m.as_u64()).unwrap_or(14).min(22) as u8;
    Some((t, max))
}

/// Keeps what the TileJSON at `url` said.
pub fn remember(url: &str, template: String, max_zoom: u8) {
    if let Ok(mut m) = TEMPLATES.lock() {
        m.get_or_insert_with(HashMap::new).insert(url.to_string(), (template, max_zoom));
    }
}

/// The address of the tiles of a vector background map and its deepest level: the address
/// itself when it has {z}, {x} and {y}, else what its TileJSON said, if that has been read.
pub fn template(url: &str) -> Option<(String, u8)> {
    if url.contains("{z}") && url.contains("{x}") && url.contains("{y}") {
        return Some((url.to_string(), 14));
    }
    TEMPLATES.lock().ok()?.as_ref()?.get(url).cloned()
}

// ---------- Drawing ----------

fn rgb(hex: u32) -> Color {
    Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255)
}

fn rgba(hex: u32, a: f32) -> Color {
    let mut c = rgb(hex);
    c.set_alpha(a);
    c
}

const LAND: u32 = 0xf4f1ea;
const WATER: u32 = 0xb8d3e3;
const WATER_LINE: u32 = 0x9cc0d6;

struct Pen {
    pm: Pixmap,
    /// From the units of the tile to the pixels of the picture.
    scale: f32,
    off: (f32, f32),
}

impl Pen {
    fn path(&self, parts: &[Vec<(f32, f32)>], close: bool) -> Option<tiny_skia::Path> {
        let mut pb = PathBuilder::new();
        for p in parts {
            if p.len() < 2 {
                continue;
            }
            let (x, y) = p[0];
            pb.move_to(x * self.scale - self.off.0, y * self.scale - self.off.1);
            for &(x, y) in &p[1..] {
                pb.line_to(x * self.scale - self.off.0, y * self.scale - self.off.1);
            }
            if close {
                pb.close();
            }
        }
        pb.finish()
    }
    fn fill(&mut self, f: &Feature, color: Color) {
        if let Some(path) = self.path(&f.parts, true) {
            let mut paint = Paint::default();
            paint.set_color(color);
            paint.anti_alias = true;
            self.pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
    fn line(&mut self, f: &Feature, color: Color, width: f32, dash: Option<(f32, f32)>, round: bool) {
        let close = f.kind == 3;
        if let Some(path) = self.path(&f.parts, close) {
            let mut paint = Paint::default();
            paint.set_color(color);
            paint.anti_alias = true;
            let stroke = Stroke {
                width: width.max(0.3),
                line_cap: if round { LineCap::Round } else { LineCap::Butt },
                line_join: LineJoin::Round,
                dash: dash.and_then(|(a, b)| StrokeDash::new(vec![a, b], 0.0)),
                ..Default::default()
            };
            self.pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }
}

/// The width of a road of a class at a zoom level, in pixels of a picture of SIZE.
fn road_width(class: &str, z: f32) -> f32 {
    let base = match class {
        "motorway" => 1.8,
        "trunk" => 1.6,
        "primary" => 1.5,
        "secondary" => 1.3,
        "tertiary" => 1.1,
        "minor" => 0.8,
        "service" => 0.5,
        _ => 0.5,
    };
    // Twice as wide for each two zoom levels, from level 10, held in at both ends.
    let grow = 2f32.powf((z - 10.0) / 2.0).clamp(0.4, 16.0);
    base * grow * (SIZE as f32 / 256.0)
}

/// The colours of a road: its fill and its edge.
fn road_colors(class: &str) -> (u32, u32) {
    match class {
        "motorway" => (0xf3c48d, 0xd49a5c),
        "trunk" => (0xf7d8a3, 0xd6ad6e),
        "primary" => (0xfbe6b4, 0xd8bd84),
        "secondary" | "tertiary" => (0xffffff, 0xd3c9b8),
        _ => (0xffffff, 0xdcd5c8),
    }
}

/// The picture of the tile (z, x, y) at SIZE pixels, drawn from `bytes`, the tile of the
/// service that holds it (see `data_tile`). None if the bytes are not a vector tile.
pub fn draw(bytes: &[u8], z: u8, x: u32, y: u32, max_zoom: u8) -> Option<image::RgbaImage> {
    let layers = decode(bytes)?;
    let (dz, dx, dy) = data_tile(z, x, y, max_zoom);
    let d = (z - dz) as i32;
    let s = (1u32 << d) as f32;
    let mut pm = Pixmap::new(SIZE, SIZE)?;
    pm.fill(rgb(LAND));
    let extent = layers.first().map_or(4096.0, |l| l.extent);
    // From the units of the data tile to the picture: the part (x, y) of it, s times larger.
    let scale = SIZE as f32 * s / extent;
    let off = ((x - (dx << d)) as f32 * SIZE as f32, (y - (dy << d)) as f32 * SIZE as f32);
    let mut pen = Pen { pm, scale, off };
    let zf = z as f32;
    let px = SIZE as f32 / 256.0;
    let get = |name: &str| layers.iter().find(|l| l.name == name);

    if let Some(l) = get("landcover") {
        for f in &l.features {
            let c = match f.text("class").unwrap_or("") {
                "wood" | "forest" => rgba(0xcfe3bf, 0.8),
                "grass" => rgba(0xdfeccd, 0.7),
                "farmland" => rgba(0xefefdc, 0.6),
                "wetland" => rgba(0xd9e9e1, 0.8),
                "sand" => rgba(0xf3ebcf, 0.9),
                "ice" => rgba(0xf7fafc, 1.0),
                "rock" => rgba(0xe6e2dc, 0.9),
                _ => continue,
            };
            pen.fill(f, c);
        }
    }
    if let Some(l) = get("landuse") {
        for f in &l.features {
            let c = match f.text("class").unwrap_or("") {
                "residential" | "suburb" | "neighbourhood" if zf >= 9.0 => rgba(0xebe6df, 0.8),
                "industrial" | "commercial" | "retail" | "railway" => rgba(0xebe2de, 0.8),
                "cemetery" => rgba(0xd9e6d2, 0.9),
                "hospital" | "school" | "university" | "college" => rgba(0xf1e6e3, 0.9),
                "stadium" | "pitch" | "playground" => rgba(0xd9ebd0, 0.8),
                "quarry" => rgba(0xe4dfda, 0.9),
                _ => continue,
            };
            pen.fill(f, c);
        }
    }
    if let Some(l) = get("park") {
        for f in &l.features {
            let class = f.text("class").unwrap_or("");
            if zf < 11.0 && matches!(class, "national_park" | "nature_reserve" | "protected_area") {
                pen.fill(f, rgba(0xcfe3bf, 0.35));
                pen.line(f, rgba(0x9fc48d, 0.6), 0.8 * px, None, true);
            } else {
                pen.fill(f, rgba(0xd3e8c3, 0.85));
            }
        }
    }
    if let Some(l) = get("aeroway") {
        for f in &l.features {
            match f.kind {
                3 => pen.fill(f, rgba(0xe9e5ea, 1.0)),
                2 if zf >= 11.0 => {
                    let w = if f.text("class") == Some("runway") { 3.0 } else { 1.2 };
                    pen.line(f, rgb(0xdcd7df), w * 2f32.powf((zf - 11.0) / 1.5).min(10.0) * px, None, false);
                }
                _ => {}
            }
        }
    }
    if let Some(l) = get("water") {
        for f in &l.features {
            if f.text("brunnel") == Some("tunnel") {
                continue;
            }
            pen.fill(f, rgb(WATER));
        }
    }
    if let Some(l) = get("waterway") {
        for f in &l.features {
            if f.text("brunnel") == Some("tunnel") {
                continue;
            }
            let w = match f.text("class").unwrap_or("") {
                "river" => 1.4 * 2f32.powf((zf - 8.0) / 2.0).clamp(0.5, 8.0),
                "canal" if zf >= 11.0 => 1.2 * 2f32.powf((zf - 11.0) / 2.0).min(6.0),
                "stream" if zf >= 12.0 => 0.7 * 2f32.powf((zf - 12.0) / 2.0).min(4.0),
                "ditch" | "drain" if zf >= 14.0 => 0.5,
                _ => continue,
            };
            // In the colour of the water, so that a river in its own water leaves no line.
            pen.line(f, rgb(if zf < 10.0 { WATER_LINE } else { WATER }), w * px, None, true);
        }
    }
    if zf >= 13.0 {
        if let Some(l) = get("building") {
            let a = ((zf - 13.0) / 1.5).clamp(0.3, 1.0);
            for f in &l.features {
                pen.fill(f, rgba(0xe2dbd2, a));
                if zf >= 15.0 {
                    pen.line(f, rgba(0xd2c8bc, a), 0.5 * px, None, false);
                }
            }
        }
    }
    if let Some(l) = get("boundary") {
        for f in &l.features {
            if f.number("maritime") == Some(1.0) || f.number("disputed") == Some(1.0) {
                continue;
            }
            match f.number("admin_level").unwrap_or(10.0) as i32 {
                2 => pen.line(f, rgba(0xa394b0, 0.9), (1.0 + (zf - 4.0).max(0.0) * 0.15).min(2.4) * px, None, true),
                3 | 4 if zf >= 5.0 => pen.line(f, rgba(0xb9aec3, 0.8), 0.8 * px, Some((4.0 * px, 3.0 * px)), false),
                _ => {}
            }
        }
    }
    if let Some(l) = get("transportation") {
        let order = |c: &str| match c {
            "path" | "track" => 0,
            "service" => 1,
            "minor" => 2,
            "tertiary" => 3,
            "secondary" => 4,
            "primary" => 5,
            "trunk" => 6,
            "motorway" => 7,
            "rail" | "transit" => 8,
            _ => 1,
        };
        let shown = |c: &str| match c {
            "motorway" | "trunk" => zf >= 5.0,
            "primary" => zf >= 7.0,
            "secondary" => zf >= 9.0,
            "tertiary" => zf >= 10.0,
            "minor" => zf >= 12.0,
            "service" => zf >= 14.0,
            "path" | "track" => zf >= 14.0,
            "rail" => zf >= 9.0,
            "transit" => zf >= 13.0,
            _ => false,
        };
        let mut roads: Vec<&Feature> = l.features.iter().filter(|f| f.kind == 2 && shown(f.text("class").unwrap_or(""))).collect();
        roads.sort_by_key(|f| (f.text("brunnel") == Some("bridge"), order(f.text("class").unwrap_or(""))));
        let tunnel = |f: &Feature| f.text("brunnel") == Some("tunnel");
        // The edges first, then the roads on them, from the least to the most important.
        for f in &roads {
            let class = f.text("class").unwrap_or("");
            if matches!(class, "path" | "track" | "rail" | "transit") || zf < 9.0 || tunnel(f) {
                continue;
            }
            let w = road_width(class, zf);
            let edge = road_colors(class).1;
            let a = if tunnel(f) { 0.4 } else { 1.0 };
            pen.line(f, rgba(edge, a), w + 1.2 * px, None, true);
        }
        for f in &roads {
            let class = f.text("class").unwrap_or("");
            match class {
                "path" | "track" => pen.line(f, rgba(0xbfae96, 0.9), 0.8 * px, Some((3.0 * px, 2.0 * px)), false),
                "rail" | "transit" => {
                    let w = (0.8 + (zf - 10.0).max(0.0) * 0.25).min(2.4) * px;
                    pen.line(f, rgba(0xa9a3a0, if tunnel(f) { 0.4 } else { 0.9 }), w, None, false);
                    if zf >= 12.0 && !tunnel(f) {
                        pen.line(f, rgb(0xffffff), w * 0.5, Some((4.0 * px, 4.0 * px)), false);
                    }
                }
                // A road in a tunnel: thin and pale, broken, in the colour of its edge.
                _ if tunnel(f) => {
                    let w = road_width(class, zf) * 0.5;
                    pen.line(f, rgba(road_colors(class).1, 0.45), w.max(0.8 * px), Some((5.0 * px, 3.0 * px)), false);
                }
                _ => {
                    let w = road_width(class, zf);
                    // Far out, the big roads are drawn thin in their edge colour alone.
                    let (fill, a) = if zf < 9.0 { (road_colors(class).1, 0.75) } else { (road_colors(class).0, 1.0) };
                    pen.line(f, rgba(fill, a), w, None, true);
                }
            }
        }
    }

    let mut img = image::RgbaImage::from_raw(SIZE, SIZE, pen.pm.data().to_vec())?;
    // The names of places, where all of a name falls inside the tile, so that none is cut.
    if let Some(l) = get("place") {
        names(&mut img, l, &pen, zf);
    }
    // From the premultiplied colours of the drawing: the picture is opaque, so they are the same.
    Some(img)
}

/// Writes the names of cities, towns, villages and parts of towns, largest first, without
/// two over each other.
fn names(img: &mut image::RgbaImage, l: &Layer, pen: &Pen, z: f32) {
    let (Ok(regular), Ok(bold)) = (FontRef::try_from_slice(REGULAR), FontRef::try_from_slice(SEMIBOLD)) else { return };
    let px = SIZE as f32 / 256.0;
    let mut places: Vec<(&Feature, i32, f32, bool)> = l
        .features
        .iter()
        .filter(|f| f.kind == 1)
        .filter_map(|f| {
            let class = f.text("class")?;
            let rank = f.number("rank").unwrap_or(10.0) as i32;
            let (min_z, size, strong) = match class {
                "city" => (if rank <= 4 { 4.0 } else { 6.0 }, 13.0 + (z - 6.0).clamp(0.0, 4.0) * 0.6, true),
                "town" => (8.0, 11.5 + (z - 10.0).clamp(0.0, 3.0) * 0.4, true),
                "village" => (11.0, 10.5, false),
                "suburb" => (12.0, 10.0, false),
                "quarter" | "neighbourhood" => (14.0, 9.5, false),
                "hamlet" | "isolated_dwelling" => (14.0, 9.0, false),
                _ => return None,
            };
            if z < min_z {
                return None;
            }
            let order = match class {
                "city" => 0,
                "town" => 1,
                "suburb" => 2,
                "village" => 3,
                _ => 4,
            };
            Some((f, order * 100 + rank, size * px, strong))
        })
        .collect();
    places.sort_by_key(|p| p.1);
    let mut taken: Vec<[f32; 4]> = Vec::new();
    let margin = 3.0 * px;
    for (f, _, size, strong) in places {
        let Some(name) = f.text("name:latin").or_else(|| f.text("name")).filter(|n| !n.is_empty()) else { continue };
        let Some(&(gx, gy)) = f.parts.first().and_then(|p| p.first()) else { continue };
        let (ax, ay) = (gx * pen.scale - pen.off.0, gy * pen.scale - pen.off.1);
        let font: &FontRef = if strong { &bold } else { &regular };
        let sf = font.as_scaled(PxScale::from(size));
        let width: f32 = name.chars().map(|c| sf.h_advance(sf.glyph_id(c))).sum();
        let (w, h) = (width, sf.ascent() - sf.descent());
        let (x0, y0) = (ax - w / 2.0, ay - h / 2.0);
        let b = [x0 - margin, y0 - margin, x0 + w + margin, y0 + h + margin];
        if b[0] < 0.0 || b[1] < 0.0 || b[2] > SIZE as f32 || b[3] > SIZE as f32 {
            continue;
        }
        if taken.iter().any(|t| b[0] < t[2] && t[0] < b[2] && b[1] < t[3] && t[1] < b[3]) {
            continue;
        }
        taken.push(b);
        let ink = if strong { [0x3d, 0x3a, 0x36] } else { [0x5a, 0x55, 0x50] };
        text(img, font, size, name, x0, y0 + sf.ascent(), ink, 2.2 * px);
    }
}

/// Writes text with its baseline at (x, y), with a white halo around it.
#[allow(clippy::too_many_arguments)]
fn text(img: &mut image::RgbaImage, font: &FontRef, size: f32, s: &str, x: f32, y: f32, ink: [u8; 3], halo: f32) {
    let sf = font.as_scaled(PxScale::from(size));
    let (w, h) = (img.width() as i32, img.height() as i32);
    // The coverage of the letters, then the halo as its spread.
    let mut cover: HashMap<(i32, i32), f32> = HashMap::new();
    let mut pen_x = x;
    let mut last = None;
    for c in s.chars() {
        let id = sf.glyph_id(c);
        if let Some(prev) = last {
            pen_x += sf.kern(prev, id);
        }
        let glyph = id.with_scale_and_position(PxScale::from(size), ab_glyph::point(pen_x, y));
        if let Some(outline) = font.outline_glyph(glyph) {
            let bb = outline.px_bounds();
            outline.draw(|gx, gy, v| {
                let (px, py) = (bb.min.x as i32 + gx as i32, bb.min.y as i32 + gy as i32);
                let e = cover.entry((px, py)).or_insert(0.0);
                *e = (*e + v).min(1.0);
            });
        }
        pen_x += sf.h_advance(id);
        last = Some(id);
    }
    let r = halo.ceil() as i32;
    let mut glow: HashMap<(i32, i32), f32> = HashMap::new();
    for (&(px, py), &v) in &cover {
        if v < 0.05 {
            continue;
        }
        for dy in -r..=r {
            for dx in -r..=r {
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                let a = (halo + 0.5 - d).clamp(0.0, 1.0) * v.max(0.6);
                if a > 0.0 {
                    let e = glow.entry((px + dx, py + dy)).or_insert(0.0);
                    *e = e.max(a);
                }
            }
        }
    }
    let mut blend = |px: i32, py: i32, color: [u8; 3], a: f32| {
        if px < 0 || py < 0 || px >= w || py >= h || a <= 0.0 {
            return;
        }
        let p = img.get_pixel_mut(px as u32, py as u32);
        for i in 0..3 {
            p.0[i] = (p.0[i] as f32 * (1.0 - a) + color[i] as f32 * a).round() as u8;
        }
    };
    for (&(px, py), &a) in &glow {
        blend(px, py, [255, 255, 255], a * 0.85);
    }
    for (&(px, py), &a) in &cover {
        blend(px, py, ink, a);
    }
}

/// A vector tile in the OpenMapTiles schema, made up for tests: water over the left half, a
/// primary road across the middle, and the town Ankarby in the right half.
pub fn made_up_tile() -> Vec<u8> {
    fn varint(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push((v as u8) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }
    fn field(out: &mut Vec<u8>, n: u64, b: &[u8]) {
        varint(out, n << 3 | 2);
        varint(out, b.len() as u64);
        out.extend_from_slice(b);
    }
    fn packed(vals: &[u64]) -> Vec<u8> {
        let mut b = Vec::new();
        for v in vals {
            varint(&mut b, *v);
        }
        b
    }
    let zz = |v: i64| ((v << 1) ^ (v >> 63)) as u64;
    let text = |t: &str| {
        let mut v = Vec::new();
        field(&mut v, 1, t.as_bytes());
        v
    };
    // A layer with one feature: its kind, its tags into the keys and values, and its geometry.
    let layer = |name: &str, kind: u64, geom: Vec<u64>, keys: &[&str], values: &[&str]| {
        let mut f = Vec::new();
        let tags: Vec<u64> = (0..keys.len() as u64).flat_map(|i| [i, i]).collect();
        if !tags.is_empty() {
            field(&mut f, 2, &packed(&tags));
        }
        varint(&mut f, 3 << 3);
        varint(&mut f, kind);
        field(&mut f, 4, &packed(&geom));
        let mut l = Vec::new();
        field(&mut l, 1, name.as_bytes());
        field(&mut l, 2, &f);
        for k in keys {
            field(&mut l, 3, k.as_bytes());
        }
        for v in values {
            field(&mut l, 4, &text(v));
        }
        varint(&mut l, 5 << 3);
        varint(&mut l, 4096);
        varint(&mut l, 15 << 3);
        varint(&mut l, 2);
        l
    };
    let water = layer("water", 3, vec![9, zz(-64), zz(-64), 26, zz(2112), 0, 0, zz(4224), zz(-2112), 0, 15], &["class"], &["ocean"]);
    let road = layer("transportation", 2, vec![9, zz(-64), zz(2048), 10, zz(4224), 0], &["class"], &["primary"]);
    let town = layer("place", 1, vec![9, zz(3072), zz(1024)], &["class", "name"], &["town", "Ankarby"]);
    let mut out = Vec::new();
    for l in [water, road, town] {
        field(&mut out, 3, &l);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tile with one layer of water, a square, and a place, written by hand.
    fn tile() -> Vec<u8> {
        fn varint(out: &mut Vec<u8>, mut v: u64) {
            while v >= 0x80 {
                out.push((v as u8) | 0x80);
                v >>= 7;
            }
            out.push(v as u8);
        }
        fn field(out: &mut Vec<u8>, n: u64, b: &[u8]) {
            varint(out, n << 3 | 2);
            varint(out, b.len() as u64);
            out.extend_from_slice(b);
        }
        let zz = |v: i64| ((v << 1) ^ (v >> 63)) as u64;
        let packed = |vals: &[u64]| {
            let mut b = Vec::new();
            for v in vals {
                varint(&mut b, *v);
            }
            b
        };
        // A square from (1024, 1024) to (3072, 3072): move to, three lines, close.
        let geom = packed(&[9, zz(1024), zz(1024), 26, zz(2048), 0, 0, zz(2048), zz(-2048), 0, 15]);
        let mut feature = Vec::new();
        varint(&mut feature, 3 << 3);
        varint(&mut feature, 3);
        field(&mut feature, 4, &geom);
        let mut water = Vec::new();
        field(&mut water, 1, b"water");
        field(&mut water, 2, &feature);
        varint(&mut water, 5 << 3);
        varint(&mut water, 4096);
        varint(&mut water, 15 << 3);
        varint(&mut water, 2);
        let mut out = Vec::new();
        field(&mut out, 3, &water);
        out
    }

    #[test]
    fn a_vector_tile_is_read_and_drawn() {
        let layers = decode(&tile()).unwrap();
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].name, "water");
        assert_eq!(layers[0].features[0].kind, 3);
        assert_eq!(layers[0].features[0].parts[0], vec![(1024.0, 1024.0), (3072.0, 1024.0), (3072.0, 3072.0), (1024.0, 3072.0), (1024.0, 1024.0)]);
        let img = draw(&tile(), 10, 5, 7, 14).unwrap();
        assert_eq!(img.dimensions(), (SIZE, SIZE));
        // Water in the middle, land in the corner.
        let water = rgb(WATER).to_color_u8();
        assert_eq!(&img.get_pixel(SIZE / 2, SIZE / 2).0[..3], &[water.red(), water.green(), water.blue()]);
        let land = rgb(LAND).to_color_u8();
        assert_eq!(&img.get_pixel(4, 4).0[..3], &[land.red(), land.green(), land.blue()]);
        // Nearer than the service goes: the upper left quarter of the tile, twice as large,
        // so the corner of the square is in the middle.
        assert_eq!(data_tile(15, 10, 14, 14), (14, 5, 7));
        let near = draw(&tile(), 15, 10, 14, 14).unwrap();
        assert_eq!(&near.get_pixel(SIZE / 4, SIZE / 4).0[..3], &[land.red(), land.green(), land.blue()]);
        assert_eq!(&near.get_pixel(SIZE * 3 / 4, SIZE * 3 / 4).0[..3], &[water.red(), water.green(), water.blue()]);
        // Not a tile.
        assert!(draw(b"<html>", 1, 0, 0, 14).is_none() || decode(b"<html>").is_some_and(|l| l.is_empty()));
    }

    #[test]
    fn the_made_up_tile_has_water_a_road_and_a_town() {
        let layers = decode(&made_up_tile()).unwrap();
        let names: Vec<&str> = layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["water", "transportation", "place"]);
        assert_eq!(layers[2].features[0].text("name"), Some("Ankarby"));
        let img = draw(&made_up_tile(), 10, 548, 245, 10).unwrap();
        let water = rgb(WATER).to_color_u8();
        assert_eq!(&img.get_pixel(40, 100).0[..3], &[water.red(), water.green(), water.blue()]);
        // The name is written in dark letters about where the town is.
        let dark =
            (SIZE * 5 / 8..SIZE * 7 / 8).flat_map(|x| (SIZE / 8..SIZE * 3 / 8).map(move |y| (x, y))).filter(|&(x, y)| img.get_pixel(x, y).0[0] < 120).count();
        assert!(dark > 30, "{}", dark);
    }

    #[test]
    fn the_address_of_the_tiles_comes_from_the_tilejson() {
        let json = r#"{"tilejson":"3.0.0","tiles":["https://tiles.example.org/planet/20261220/{z}/{x}/{y}.pbf"],"maxzoom":14}"#;
        let (t, max) = from_tilejson(json).unwrap();
        assert_eq!((t.as_str(), max), ("https://tiles.example.org/planet/20261220/{z}/{x}/{y}.pbf", 14));
        assert!(template("https://tiles.example.org/planet").is_none());
        remember("https://tiles.example.org/planet", t, max);
        assert_eq!(template("https://tiles.example.org/planet").unwrap().1, 14);
        assert_eq!(template("https://h/{z}/{x}/{y}.pbf").unwrap().0, "https://h/{z}/{x}/{y}.pbf");
    }
}

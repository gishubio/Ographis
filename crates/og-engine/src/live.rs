//! Where vehicles and ships are, as their positions come: AIS from ships, as NMEA sentences
//! or as the JSON of aisstream.io; GTFS Realtime vehicle positions of public transport; and
//! the records of any web API in JSON that has a place in each. Each becomes a fix: who, when,
//! where, how fast and which way.

use crate::model::Value;
use std::collections::HashMap;

/// One position of one vehicle or ship.
#[derive(Debug, Clone, PartialEq)]
pub struct Fix {
    /// Who: the MMSI of a ship, the id of a vehicle or journey.
    pub id: String,
    /// When, in seconds since 1970 (UTC).
    pub time: f64,
    pub lon: f64,
    pub lat: f64,
    /// Metres a second.
    pub speed: Option<f64>,
    /// Which way it faces, in degrees from north, clockwise.
    pub heading: Option<f64>,
    /// Which way it moves over the ground, in degrees from north.
    pub course: Option<f64>,
    /// What else the source tells, such as the line of a bus.
    pub attrs: Vec<(String, Value)>,
}

// ---------- AIS ----------

/// What a ship tells of itself, apart from where it is: in AIS messages 5, 19 and 24.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ship {
    pub name: String,
    pub callsign: String,
    /// The type of ship by its AIS code, such as 60 to 69 for passenger ships.
    pub kind: u32,
    /// Metres from the antenna to the bow, the stern, port and starboard.
    pub dims: [u32; 4],
    pub destination: String,
}

impl Ship {
    pub fn length(&self) -> Option<f64> {
        let l = self.dims[0] + self.dims[1];
        (l > 0).then_some(l as f64)
    }
    pub fn width(&self) -> Option<f64> {
        let w = self.dims[2] + self.dims[3];
        (w > 0).then_some(w as f64)
    }
}

/// The kind of ship by its AIS type code, in words.
pub fn ship_kind(code: u32) -> &'static str {
    match code {
        30 => "fishing",
        31 | 32 | 52 => "tug",
        33 => "dredger",
        34 => "diving",
        35 => "military",
        36 => "sailing",
        37 => "pleasure",
        40..=49 => "high speed",
        50 => "pilot",
        51 => "rescue",
        53 => "port tender",
        55 => "law enforcement",
        58 => "medical",
        60..=69 => "passenger",
        70..=79 => "cargo",
        80..=89 => "tanker",
        0 => "",
        _ => "other",
    }
}

/// The bits of the payload of an AIS message, armoured as six bits a letter.
struct Bits(Vec<u8>);

impl Bits {
    fn of(payload: &str, fill: usize) -> Option<Bits> {
        let mut bits = Vec::with_capacity(payload.len() * 6);
        for c in payload.bytes() {
            if !(48..=119).contains(&c) || (88..96).contains(&c) {
                return None;
            }
            let mut v = c - 48;
            if v > 40 {
                v -= 8;
            }
            for k in (0..6).rev() {
                bits.push((v >> k) & 1);
            }
        }
        bits.truncate(bits.len().saturating_sub(fill));
        Some(Bits(bits))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn u(&self, from: usize, n: usize) -> u64 {
        let mut v = 0u64;
        for k in from..from + n {
            v = (v << 1) | self.0.get(k).copied().unwrap_or(0) as u64;
        }
        v
    }
    fn i(&self, from: usize, n: usize) -> i64 {
        let v = self.u(from, n) as i64;
        if n > 0 && v & (1 << (n - 1)) != 0 {
            v - (1 << n)
        } else {
            v
        }
    }
    fn text(&self, from: usize, chars: usize) -> String {
        let mut s = String::new();
        for k in 0..chars {
            if from + k * 6 + 6 > self.len() {
                break;
            }
            let v = self.u(from + k * 6, 6) as u8;
            s.push(if v < 32 { (v + 64) as char } else { v as char });
        }
        s.trim_end_matches(['@', ' ']).trim().to_string()
    }
}

/// What one AIS message says.
#[derive(Debug, Clone, PartialEq)]
pub enum Ais {
    Position {
        mmsi: u32,
        lon: f64,
        lat: f64,
        speed: Option<f64>,
        course: Option<f64>,
        heading: Option<f64>,
        status: Option<u32>,
        class: char,
    },
    Static {
        mmsi: u32,
        ship: Ship,
    },
    /// Part of what a ship of class B tells of itself: A has the name, B the rest.
    StaticPart {
        mmsi: u32,
        part_a: bool,
        ship: Ship,
    },
}

fn knots(v: u64) -> Option<f64> {
    (v != 1023).then_some(v as f64 / 10.0 * 0.514_444)
}

fn position(b: &Bits, lon_at: usize) -> Option<(f64, f64)> {
    let lon = b.i(lon_at, 28) as f64 / 600_000.0;
    let lat = b.i(lon_at + 28, 27) as f64 / 600_000.0;
    (lon.abs() <= 180.0 && lat.abs() <= 90.0 && !(lon == 0.0 && lat == 0.0)).then_some((lon, lat))
}

fn dims(b: &Bits, at: usize) -> [u32; 4] {
    [b.u(at, 9) as u32, b.u(at + 9, 9) as u32, b.u(at + 18, 6) as u32, b.u(at + 24, 6) as u32]
}

/// The message in the bits of one whole payload.
fn decode(b: &Bits) -> Option<Ais> {
    let kind = b.u(0, 6);
    let mmsi = b.u(8, 30) as u32;
    match kind {
        1..=3 if b.len() >= 168 => {
            let (lon, lat) = position(b, 61)?;
            let course = b.u(116, 12);
            let heading = b.u(128, 9);
            Some(Ais::Position {
                mmsi,
                lon,
                lat,
                speed: knots(b.u(50, 10)),
                course: (course < 3600).then_some(course as f64 / 10.0),
                heading: (heading < 360).then_some(heading as f64),
                status: Some(b.u(38, 4) as u32),
                class: 'A',
            })
        }
        18 | 19 if b.len() >= 168 => {
            let (lon, lat) = position(b, 57)?;
            let course = b.u(112, 12);
            let heading = b.u(124, 9);
            let fix = Ais::Position {
                mmsi,
                lon,
                lat,
                speed: knots(b.u(46, 10)),
                course: (course < 3600).then_some(course as f64 / 10.0),
                heading: (heading < 360).then_some(heading as f64),
                status: None,
                class: 'B',
            };
            Some(fix)
        }
        5 if b.len() >= 420 => Some(Ais::Static {
            mmsi,
            ship: Ship { callsign: b.text(70, 7), name: b.text(112, 20), kind: b.u(232, 8) as u32, dims: dims(b, 240), destination: b.text(302, 20) },
        }),
        24 if b.len() >= 160 => {
            if b.u(38, 2) == 0 {
                Some(Ais::StaticPart { mmsi, part_a: true, ship: Ship { name: b.text(40, 20), ..Default::default() } })
            } else {
                Some(Ais::StaticPart {
                    mmsi,
                    part_a: false,
                    ship: Ship { kind: b.u(40, 8) as u32, callsign: b.text(90, 7), dims: dims(b, 132), ..Default::default() },
                })
            }
        }
        _ => None,
    }
}

/// Reads AIS sentences, such as !AIVDM,1,1,,B,15M67FC000G?ufbE`FepT@3n00Sa,0*5C, one line
/// at a time: puts together those in several parts, checks their sums, and keeps what each
/// ship tells of itself, to go with its positions. A tag block before a sentence, as
/// \s:2573485,c:1733300000*0B\, gives the time it was received.
#[derive(Default)]
pub struct AisReader {
    parts: HashMap<String, (usize, Vec<Option<String>>, usize)>,
    pub ships: HashMap<u32, Ship>,
    /// Sentences whose sums did not add up, or that could not be read.
    pub broken: usize,
}

/// Whether the sum after * is that of the sentence.
fn sum_ok(line: &str) -> bool {
    let Some(star) = line.rfind('*') else { return true };
    let body = &line[1..star];
    let Ok(want) = u8::from_str_radix(line[star + 1..].trim().get(..2).unwrap_or(""), 16) else { return false };
    body.bytes().fold(0u8, |a, c| a ^ c) == want
}

impl AisReader {
    /// One line: the message it completes, and the time its tag block gives.
    pub fn line(&mut self, line: &str) -> Option<(Ais, Option<f64>)> {
        let mut line = line.trim();
        let mut time = None;
        if let Some(rest) = line.strip_prefix('\\') {
            let end = rest.find('\\')?;
            let tag = &rest[..end];
            for item in tag.split('*').next().unwrap_or("").split(',') {
                if let Some(c) = item.strip_prefix("c:") {
                    time = c.parse::<f64>().ok().map(|t| if t > 1e11 { t / 1000.0 } else { t });
                }
            }
            line = &rest[end + 1..];
        }
        let start = line.find(['!', '$'])?;
        let line = &line[start..];
        let f: Vec<&str> = line.split(',').collect();
        if f.len() < 7 || !f[0].ends_with("VDM") && !f[0].ends_with("VDO") {
            return None;
        }
        if !sum_ok(line) {
            self.broken += 1;
            return None;
        }
        let count: usize = f[1].parse().ok()?;
        let num: usize = f[2].parse().ok()?;
        let fill: usize = f[6].split('*').next().unwrap_or("0").parse().unwrap_or(0);
        let payload = f[5].to_string();
        let (whole, fill) = if count <= 1 {
            (payload, fill)
        } else {
            let key = format!("{}{}", f[3], f[4]);
            let e = self.parts.entry(key.clone()).or_insert_with(|| (count, vec![None; count], 0));
            if e.0 != count || num == 0 || num > count {
                self.parts.remove(&key);
                return None;
            }
            e.1[num - 1] = Some(payload);
            if num == count {
                e.2 = fill;
            }
            if e.1.iter().any(|p| p.is_none()) {
                return None;
            }
            let (_, ps, last_fill) = self.parts.remove(&key)?;
            (ps.into_iter().flatten().collect::<String>(), last_fill)
        };
        let Some(bits) = Bits::of(&whole, fill) else {
            self.broken += 1;
            return None;
        };
        let msg = decode(&bits)?;
        match &msg {
            Ais::Static { mmsi, ship } => {
                self.ships.insert(*mmsi, ship.clone());
            }
            Ais::StaticPart { mmsi, part_a, ship } => {
                let known = self.ships.entry(*mmsi).or_default();
                if *part_a {
                    known.name = ship.name.clone();
                } else {
                    known.kind = ship.kind;
                    known.callsign = ship.callsign.clone();
                    known.dims = ship.dims;
                }
            }
            _ => {}
        }
        Some((msg, time))
    }
}

/// A fix of a ship from a position, with what is known of the ship.
#[allow(clippy::too_many_arguments)]
pub fn ship_fix(
    mmsi: u32,
    lon: f64,
    lat: f64,
    speed: Option<f64>,
    course: Option<f64>,
    heading: Option<f64>,
    time: f64,
    class: char,
    status: Option<u32>,
) -> Fix {
    let mut attrs = vec![("mmsi".to_string(), Value::Int(mmsi as i64)), ("class".to_string(), Value::Text(class.to_string()))];
    if let Some(s) = status {
        attrs.push(("status".into(), Value::Text(nav_status(s).into())));
    }
    Fix { id: mmsi.to_string(), time, lon, lat, speed, heading, course, attrs }
}

/// What a ship says it is doing, by its AIS code.
pub fn nav_status(s: u32) -> &'static str {
    match s {
        0 => "under way using engine",
        1 => "at anchor",
        2 => "not under command",
        3 => "restricted manoeuvrability",
        4 => "constrained by draught",
        5 => "moored",
        6 => "aground",
        7 => "fishing",
        8 => "under way sailing",
        _ => "",
    }
}

/// The attributes of a ship, added to its fixes: name, kind, length and width.
pub fn ship_attrs(ship: Option<&Ship>) -> Vec<(String, Value)> {
    let text = |s: &str| if s.is_empty() { Value::Null } else { Value::Text(s.to_string()) };
    let num = |v: Option<f64>| v.map_or(Value::Null, Value::Real);
    match ship {
        Some(s) => vec![
            ("name".into(), text(&s.name)),
            ("callsign".into(), text(&s.callsign)),
            ("ship_type".into(), if s.kind == 0 { Value::Null } else { Value::Int(s.kind as i64) }),
            ("kind".into(), text(ship_kind(s.kind))),
            ("length".into(), num(s.length())),
            ("width".into(), num(s.width())),
            ("destination".into(), text(&s.destination)),
        ],
        None => ["name", "callsign", "ship_type", "kind", "length", "width", "destination"].iter().map(|n| (n.to_string(), Value::Null)).collect(),
    }
}

/// Writes an AIS message as a sentence of one part, as a receiver would: for examples and
/// tests. Only positions of class A (type 1) and what a ship tells of itself (type 5,
/// which takes two sentences).
pub fn encode_position(mmsi: u32, lon: f64, lat: f64, knots_: f64, course: f64, heading: Option<u32>) -> String {
    let mut bits: Vec<u8> = Vec::new();
    let mut put = |v: i64, n: usize| {
        for k in (0..n).rev() {
            bits.push(((v >> k) & 1) as u8);
        }
    };
    put(1, 6);
    put(0, 2);
    put(mmsi as i64, 30);
    put(0, 4);
    put(-128, 8);
    put((knots_ * 10.0).round() as i64, 10);
    put(1, 1);
    put((lon * 600_000.0).round() as i64, 28);
    put((lat * 600_000.0).round() as i64, 27);
    put((course * 10.0).round() as i64, 12);
    put(heading.map_or(511, |h| h as i64), 9);
    put(0, 6);
    put(0, 2);
    put(0, 3);
    put(0, 1);
    put(0, 19);
    sentences(&bits).remove(0)
}

/// What a ship tells of itself (type 5), as two sentences.
pub fn encode_static(mmsi: u32, name: &str, kind: u32, dims_: [u32; 4], seq: u32) -> Vec<String> {
    let mut bits: Vec<u8> = Vec::new();
    let put = |v: i64, n: usize, bits: &mut Vec<u8>| {
        for k in (0..n).rev() {
            bits.push(((v >> k) & 1) as u8);
        }
    };
    let text = |s: &str, chars: usize, bits: &mut Vec<u8>| {
        let up = s.to_uppercase();
        let mut cs: Vec<u8> = up.bytes().take(chars).collect();
        cs.resize(chars, b'@');
        for c in cs {
            let v = if c >= 64 { c - 64 } else { c };
            for k in (0..6).rev() {
                bits.push((v >> k) & 1);
            }
        }
    };
    put(5, 6, &mut bits);
    put(0, 2, &mut bits);
    put(mmsi as i64, 30, &mut bits);
    put(0, 2, &mut bits);
    put(0, 30, &mut bits);
    text("", 7, &mut bits);
    text(name, 20, &mut bits);
    put(kind as i64, 8, &mut bits);
    put(dims_[0] as i64, 9, &mut bits);
    put(dims_[1] as i64, 9, &mut bits);
    put(dims_[2] as i64, 6, &mut bits);
    put(dims_[3] as i64, 6, &mut bits);
    put(1, 4, &mut bits);
    put(0, 20, &mut bits);
    put(60, 8, &mut bits);
    text("GOTEBORG", 20, &mut bits);
    put(0, 1, &mut bits);
    put(0, 1, &mut bits);
    let mut out = sentences(&bits);
    // Two parts, with a number that ties them together.
    let n = out.len();
    for (k, s) in out.iter_mut().enumerate() {
        let body = s.trim_start_matches('!').split('*').next().unwrap_or("").to_string();
        let f: Vec<&str> = body.split(',').collect();
        let body = format!("{},{},{},{},{},{},{}", f[0], n, k + 1, seq % 10, f[4], f[5], f[6]);
        *s = format!("!{}*{:02X}", body, body.bytes().fold(0u8, |a, c| a ^ c));
    }
    out
}

fn sentences(bits: &[u8]) -> Vec<String> {
    let mut chars = String::new();
    let fill = (6 - bits.len() % 6) % 6;
    let mut padded = bits.to_vec();
    padded.resize(bits.len() + fill, 0);
    for c in padded.chunks(6) {
        let v = c.iter().fold(0u8, |a, b| (a << 1) | b);
        chars.push((if v < 40 { v + 48 } else { v + 56 }) as char);
    }
    let pieces: Vec<String> = chars.as_bytes().chunks(60).map(|c| String::from_utf8_lossy(c).into_owned()).collect();
    let n = pieces.len();
    pieces
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let body = format!("AIVDM,{},{},,A,{},{}", n, k + 1, p, if k + 1 == n { fill } else { 0 });
            format!("!{}*{:02X}", body, body.bytes().fold(0u8, |a, c| a ^ c))
        })
        .collect()
}

/// A message of aisstream.io, in JSON: a position, or what a ship tells of itself.
pub fn aisstream(v: &serde_json::Value, ships: &mut HashMap<u32, Ship>) -> Option<Fix> {
    let kind = v.get("MessageType")?.as_str()?;
    let meta = v.get("MetaData")?;
    let mmsi = meta.get("MMSI").and_then(|m| m.as_u64())? as u32;
    let msg = v.get("Message")?.get(kind)?;
    let num = |o: &serde_json::Value, k: &str| o.get(k).and_then(|x| x.as_f64());
    let text =
        |o: &serde_json::Value, k: &str| o.get(k).and_then(|x| x.as_str()).map(|s| s.trim_end_matches(['@', ' ']).trim().to_string()).unwrap_or_default();
    match kind {
        "ShipStaticData" | "StaticDataReport" => {
            let e = ships.entry(mmsi).or_default();
            let (part_a, part_b) = (msg.get("ReportA"), msg.get("ReportB"));
            if let Some(a) = part_a.filter(|a| a.get("Valid").and_then(|x| x.as_bool()) != Some(false)) {
                let n = text(a, "Name");
                if !n.is_empty() {
                    e.name = n;
                }
            }
            let src = part_b.filter(|b| b.get("Valid").and_then(|x| x.as_bool()) != Some(false)).unwrap_or(msg);
            let n = text(msg, "Name");
            if !n.is_empty() {
                e.name = n;
            }
            if let Some(t) = num(src, "Type").or_else(|| num(src, "ShipType")) {
                e.kind = t as u32;
            }
            let cs = text(src, "CallSign");
            if !cs.is_empty() {
                e.callsign = cs;
            }
            let d = text(msg, "Destination");
            if !d.is_empty() {
                e.destination = d;
            }
            if let Some(dm) = src.get("Dimension") {
                e.dims = [
                    num(dm, "A").unwrap_or(0.0) as u32,
                    num(dm, "B").unwrap_or(0.0) as u32,
                    num(dm, "C").unwrap_or(0.0) as u32,
                    num(dm, "D").unwrap_or(0.0) as u32,
                ];
            }
            None
        }
        _ => {
            let lat = num(msg, "Latitude").or_else(|| num(meta, "latitude"))?;
            let lon = num(msg, "Longitude").or_else(|| num(meta, "longitude"))?;
            if lat.abs() > 90.0 || lon.abs() > 180.0 {
                return None;
            }
            let time = meta.get("time_utc").and_then(|t| t.as_str()).and_then(parse_time).unwrap_or_else(now);
            let sog = num(msg, "Sog").filter(|s| *s < 102.3).map(|s| s * 0.514_444);
            let cog = num(msg, "Cog").filter(|c| *c < 360.0);
            let hdg = num(msg, "TrueHeading").filter(|h| *h < 360.0);
            let status = num(msg, "NavigationalStatus").map(|s| s as u32);
            let class = if kind.contains("ClassB") { 'B' } else { 'A' };
            if let Some(name) = meta.get("ShipName").and_then(|n| n.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                let e = ships.entry(mmsi).or_default();
                if e.name.is_empty() {
                    e.name = name.to_string();
                }
            }
            Some(ship_fix(mmsi, lon, lat, sog, cog, hdg, time, class, status))
        }
    }
}

// ---------- GTFS Realtime ----------

/// A reader of Protocol Buffers, as much as GTFS Realtime needs.
struct Pb<'a> {
    b: &'a [u8],
    at: usize,
}

enum Field<'a> {
    Varint(u64),
    Fixed64(u64),
    Bytes(&'a [u8]),
    Fixed32(u32),
}

impl<'a> Pb<'a> {
    fn varint(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let c = *self.b.get(self.at)?;
            self.at += 1;
            v |= ((c & 0x7F) as u64) << shift;
            if c & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    fn next(&mut self) -> Option<(u64, Field<'a>)> {
        if self.at >= self.b.len() {
            return None;
        }
        let key = self.varint()?;
        let f = match key & 7 {
            0 => Field::Varint(self.varint()?),
            1 => {
                let v = u64::from_le_bytes(self.b.get(self.at..self.at + 8)?.try_into().ok()?);
                self.at += 8;
                Field::Fixed64(v)
            }
            2 => {
                let n = self.varint()? as usize;
                let v = self.b.get(self.at..self.at + n)?;
                self.at += n;
                Field::Bytes(v)
            }
            5 => {
                let v = u32::from_le_bytes(self.b.get(self.at..self.at + 4)?.try_into().ok()?);
                self.at += 4;
                Field::Fixed32(v)
            }
            _ => return None,
        };
        Some((key >> 3, f))
    }
}

fn fields(b: &[u8]) -> Vec<(u64, Field<'_>)> {
    let mut p = Pb { b, at: 0 };
    let mut out = Vec::new();
    while let Some(f) = p.next() {
        out.push(f);
    }
    out
}

fn text_of(f: &Field) -> Option<String> {
    match f {
        Field::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
        _ => None,
    }
}

/// The vehicle positions of a GTFS Realtime feed: the vehicle, the trip and route it runs,
/// where it is and when it was there. Fails when the bytes are not such a feed.
pub fn gtfs_rt(bytes: &[u8]) -> Result<Vec<Fix>, String> {
    let top = fields(bytes);
    if top.is_empty() && !bytes.is_empty() {
        return Err("This is not a GTFS Realtime feed.".into());
    }
    let mut feed_time = None;
    let mut out = Vec::new();
    for (n, f) in &top {
        match (n, f) {
            (1, Field::Bytes(h)) => {
                for (k, g) in fields(h) {
                    if let (3, Field::Varint(t)) = (k, g) {
                        feed_time = Some(t as f64);
                    }
                }
            }
            (2, Field::Bytes(e)) => {
                let mut entity_id = String::new();
                for (k, g) in fields(e) {
                    match (k, g) {
                        (1, g) => entity_id = text_of(&g).unwrap_or_default(),
                        (4, Field::Bytes(v)) => {
                            if let Some(fix) = vehicle(v, &entity_id, feed_time) {
                                out.push(fix);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

fn vehicle(v: &[u8], entity: &str, feed_time: Option<f64>) -> Option<Fix> {
    let (mut lat, mut lon, mut bearing, mut speed) = (None, None, None, None);
    let mut time = None;
    let (mut trip, mut route, mut vehicle_id, mut label, mut stop) = (String::new(), String::new(), String::new(), String::new(), String::new());
    let mut direction = None;
    let mut status = None;
    let float = |g: &Field| match g {
        Field::Fixed32(x) => Some(f32::from_bits(*x) as f64),
        Field::Fixed64(x) => Some(f64::from_bits(*x)),
        _ => None,
    };
    for (k, g) in fields(v) {
        match (k, g) {
            (1, Field::Bytes(t)) => {
                for (k2, g2) in fields(t) {
                    match (k2, &g2) {
                        (1, g2) => trip = text_of(g2).unwrap_or_default(),
                        (5, g2) => route = text_of(g2).unwrap_or_default(),
                        (6, Field::Varint(d)) => direction = Some(*d as i64),
                        _ => {}
                    }
                }
            }
            (2, Field::Bytes(p)) => {
                for (k2, g2) in fields(p) {
                    match k2 {
                        1 => lat = float(&g2),
                        2 => lon = float(&g2),
                        3 => bearing = float(&g2),
                        5 => speed = float(&g2),
                        _ => {}
                    }
                }
            }
            (4, Field::Varint(s)) => status = Some(s),
            (5, Field::Varint(t)) => time = Some(t as f64),
            (7, g) => stop = text_of(&g).unwrap_or_default(),
            (8, Field::Bytes(d)) => {
                for (k2, g2) in fields(d) {
                    match k2 {
                        1 => vehicle_id = text_of(&g2).unwrap_or_default(),
                        2 => label = text_of(&g2).unwrap_or_default(),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let (lat, lon) = (lat?, lon?);
    if lat.abs() > 90.0 || lon.abs() > 180.0 || (lat == 0.0 && lon == 0.0) {
        return None;
    }
    let id = [&vehicle_id, &trip, &entity.to_string()].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_default();
    let text = |s: &str| if s.is_empty() { Value::Null } else { Value::Text(s.to_string()) };
    let attrs = vec![
        ("vehicle".to_string(), text(&vehicle_id)),
        ("label".into(), text(&label)),
        ("trip".into(), text(&trip)),
        ("route".into(), text(&route)),
        ("direction".into(), direction.map_or(Value::Null, Value::Int)),
        ("stop".into(), text(&stop)),
        (
            "status".into(),
            status.map_or(Value::Null, |s| {
                Value::Text(
                    match s {
                        0 => "incoming at",
                        1 => "stopped at",
                        _ => "in transit to",
                    }
                    .into(),
                )
            }),
        ),
    ];
    Some(Fix { id, time: time.or(feed_time).unwrap_or_else(now), lon, lat, speed, heading: bearing, course: bearing, attrs })
}

/// A GTFS Realtime feed of vehicle positions, written: for examples and tests.
pub fn encode_gtfs_rt(time: u64, vehicles: &[(&str, &str, f32, f32, f32)]) -> Vec<u8> {
    fn varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let c = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                out.push(c);
                break;
            }
            out.push(c | 0x80);
        }
    }
    fn bytes(field: u64, b: &[u8], out: &mut Vec<u8>) {
        varint(field << 3 | 2, out);
        varint(b.len() as u64, out);
        out.extend_from_slice(b);
    }
    fn float(field: u64, v: f32, out: &mut Vec<u8>) {
        varint(field << 3 | 5, out);
        out.extend_from_slice(&v.to_le_bytes());
    }
    let mut feed = Vec::new();
    let mut header = Vec::new();
    bytes(1, b"2.0", &mut header);
    varint(3 << 3, &mut header);
    varint(time, &mut header);
    bytes(1, &header, &mut feed);
    for (id, route, lat, lon, bearing) in vehicles {
        let mut pos = Vec::new();
        float(1, *lat, &mut pos);
        float(2, *lon, &mut pos);
        float(3, *bearing, &mut pos);
        let mut trip = Vec::new();
        bytes(5, route.as_bytes(), &mut trip);
        let mut desc = Vec::new();
        bytes(1, id.as_bytes(), &mut desc);
        let mut v = Vec::new();
        bytes(1, &trip, &mut v);
        bytes(2, &pos, &mut v);
        varint(5 << 3, &mut v);
        varint(time, &mut v);
        bytes(8, &desc, &mut v);
        let mut e = Vec::new();
        bytes(1, id.as_bytes(), &mut e);
        bytes(4, &v, &mut e);
        bytes(2, &e, &mut feed);
    }
    feed
}

// ---------- Time ----------

/// Seconds since 1970 now.
pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// A time as text or a number: seconds or milliseconds since 1970, or a date and time as
/// ISO 8601 writes it, with or without its offset; without one, it is taken as local time.
pub fn parse_time(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Ok(n) = s.parse::<f64>() {
        return Some(if n > 1e11 { n / 1000.0 } else { n });
    }
    // aisstream: 2024-12-04 10:15:03.318353 +0000 UTC
    let s2 = s.trim_end_matches(" UTC");
    for f in ["%Y-%m-%d %H:%M:%S%.f %z", "%Y-%m-%dT%H:%M:%S%.f%:z", "%Y-%m-%dT%H:%M:%S%.f%z", "%Y-%m-%d %H:%M:%S%.f%:z"] {
        if let Ok(t) = chrono::DateTime::parse_from_str(s2, f) {
            return Some(t.timestamp_millis() as f64 / 1000.0);
        }
    }
    if let Some(z) = s.strip_suffix('Z') {
        for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f"] {
            if let Ok(t) = chrono::NaiveDateTime::parse_from_str(z, f) {
                return Some(t.and_utc().timestamp_millis() as f64 / 1000.0);
            }
        }
    }
    for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(s, f) {
            use chrono::TimeZone;
            return chrono::Local.from_local_datetime(&t).earliest().map(|d| d.timestamp_millis() as f64 / 1000.0);
        }
    }
    None
}

/// A time as UTC in ISO 8601: 2026-12-04T09:15:03Z.
pub fn iso(t: f64) -> String {
    chrono::DateTime::from_timestamp_millis((t * 1000.0).round() as i64).map(|d| d.format("%Y-%m-%dT%H:%M:%SZ").to_string()).unwrap_or_default()
}

/// A time in local time, as a clock shows it: 2026-12-04 10:15:03.
pub fn local(t: f64) -> String {
    chrono::DateTime::from_timestamp_millis((t * 1000.0).round() as i64)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ais_sentences_are_read() {
        let mut r = AisReader::default();
        // A well-known sentence of the AIS specification's examples.
        let (m, _) = r.line("!AIVDM,1,1,,B,15M67FC000G?ufbE`FepT@3n00Sa,0*5C").unwrap();
        match m {
            Ais::Position { mmsi, lon, lat, .. } => {
                assert_eq!(mmsi, 366053209);
                assert!((lat - 37.802_118).abs() < 1e-4 && (lon + 122.341_618).abs() < 1e-4, "{} {}", lon, lat);
            }
            other => panic!("{:?}", other),
        }
        // What we write, we read: a ferry off Göteborg, with its name and size in two parts.
        let s = encode_position(265547250, 11.9101, 57.6952, 12.4, 254.3, Some(252));
        let (m, _) = r.line(&format!("\\s:Test,c:1733300000*00\\{}", s)).unwrap();
        let Ais::Position { mmsi, lon, lat, speed, course, heading, .. } = m else { panic!() };
        assert_eq!((mmsi, heading), (265547250, Some(252.0)));
        assert!((lon - 11.9101).abs() < 1e-5 && (lat - 57.6952).abs() < 1e-5);
        assert!((speed.unwrap() - 12.4 * 0.514_444).abs() < 1e-6 && course == Some(254.3));
        let two = encode_static(265547250, "Stena Danica", 60, [180, 22, 14, 14], 3);
        assert_eq!(two.len(), 2);
        assert!(r.line(&two[0]).is_none());
        r.line(&two[1]).unwrap();
        let ship = &r.ships[&265547250];
        assert_eq!((ship.name.as_str(), ship.kind, ship.length(), ship.width()), ("STENA DANICA", 60, Some(202.0), Some(28.0)));
        assert_eq!(ship_kind(ship.kind), "passenger");
        // A wrong sum is not read.
        assert!(r.line("!AIVDM,1,1,,B,15M67FC000G?ufbE`FepT@3n00Sa,0*5D").is_none());
        assert_eq!(r.broken, 1);
        let tagged = r.line(&format!("\\s:x,c:1733300000*00\\{}", s)).unwrap();
        assert_eq!(tagged.1, Some(1733300000.0));
    }

    #[test]
    fn gtfs_realtime_vehicle_positions_are_read() {
        let feed = encode_gtfs_rt(1733300000, &[("bus-1", "16", 57.70, 11.97, 90.0), ("tram-7", "6", 57.71, 11.95, 180.0)]);
        let fixes = gtfs_rt(&feed).unwrap();
        assert_eq!(fixes.len(), 2);
        assert_eq!(fixes[0].id, "bus-1");
        assert!((fixes[0].lat - 57.70).abs() < 1e-5 && fixes[0].heading == Some(90.0) && fixes[0].time == 1733300000.0);
        assert!(fixes[1].attrs.iter().any(|(k, v)| k == "route" && *v == Value::Text("6".into())));
    }

    #[test]
    fn aisstream_messages_are_read() {
        let mut ships = HashMap::new();
        let stat: serde_json::Value = serde_json::from_str(
            r#"{"MessageType":"ShipStaticData","MetaData":{"MMSI":265547250,"ShipName":"STENA DANICA"},
            "Message":{"ShipStaticData":{"Name":"STENA DANICA@@@","Type":60,"Destination":"FREDERIKSHAVN","Dimension":{"A":180,"B":22,"C":14,"D":14}}}}"#,
        )
        .unwrap();
        assert!(aisstream(&stat, &mut ships).is_none());
        let pos: serde_json::Value = serde_json::from_str(
            r#"{"MessageType":"PositionReport","MetaData":{"MMSI":265547250,"time_utc":"2024-12-04 10:15:03.318353 +0000 UTC"},
            "Message":{"PositionReport":{"Latitude":57.6952,"Longitude":11.9101,"Sog":12.4,"Cog":254.3,"TrueHeading":511,"NavigationalStatus":0}}}"#,
        )
        .unwrap();
        let f = aisstream(&pos, &mut ships).unwrap();
        assert_eq!(f.id, "265547250");
        assert_eq!(f.heading, None);
        assert_eq!(iso(f.time), "2024-12-04T10:15:03Z");
        assert_eq!(ships[&265547250].length(), Some(202.0));
        assert_eq!(ships[&265547250].destination, "FREDERIKSHAVN");
    }

    #[test]
    fn times_are_read_in_their_ways() {
        assert_eq!(parse_time("1733300000"), Some(1733300000.0));
        assert_eq!(parse_time("1733300000000"), Some(1733300000.0));
        assert_eq!(parse_time("2024-12-04T08:13:20Z"), Some(1733300000.0));
        assert_eq!(parse_time("2024-12-04T09:13:20+01:00"), Some(1733300000.0));
        assert_eq!(iso(1733300000.0), "2024-12-04T08:13:20Z");
        assert!(parse_time("2024-12-04 09:13").is_some());
    }
}

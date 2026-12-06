//! Collect positions: where vehicles and ships are, read again and again for a while, from a
//! web API in JSON, a GTFS Realtime feed of vehicle positions, AIS from aisstream.io, or AIS
//! as NMEA from a receiver or a file. Each position a point with who, when, how fast and
//! which way, to save, draw as tracks or animate.

use super::*;
use crate::live::{self, AisReader, Fix, Ship};
use crate::model::{err, fmt_count, Feature, Field, FieldType, GbError, Result, Table, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const SOURCES: &[(&str, &str)] = &[
    ("web", "A web API in JSON, read again and again"),
    ("gtfsrt", "GTFS Realtime vehicle positions"),
    ("aisstream", "AIS of ships from aisstream.io"),
    ("nmea", "AIS as NMEA, from a receiver (tcp://) or a file"),
];

const COLLECT_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "source", label: "Source", kind: ParamKind::Choice(SOURCES), default: "web", hint: "Where the positions come from" },
    ParamSpec {
        key: "url",
        label: "Address",
        kind: ParamKind::Text,
        default: "",
        hint: "The address of the API or feed, such as https://ext-api.vasttrafik.se/pr/v4/positions?… or the GTFS Realtime VehiclePositions.pb of Trafiklab. For NMEA tcp://host:port of a receiver, such as tcp://153.44.253.27:5631 of the Norwegian Coastal Administration, or a file of NMEA lines. For aisstream.io it may be left empty",
    },
    ParamSpec { key: "connection", label: "API connection", kind: ParamKind::ApiConnection, default: "", hint: "The key or login the source needs, kept in the settings, never in the model. aisstream.io: a connection with the key" },
    ParamSpec {
        key: "area",
        label: "Area",
        kind: ParamKind::Text,
        default: "",
        hint: "West, south, east, north in degrees (WGS 84), such as 11.5, 57.5, 12.2, 57.9 for Göteborg. Only positions within it are kept; aisstream.io sends only those. Empty: all",
    },
    ParamSpec { key: "every", label: "Read every", kind: ParamKind::Text, default: "15", hint: "Seconds between two readings of a web API or feed. Streams send as positions come" },
    ParamSpec {
        key: "minutes",
        label: "For",
        kind: ParamKind::Text,
        default: "5",
        hint: "Minutes to collect, then the positions go on in the model. 0: read once. A file is read whole",
    },
    ParamSpec { key: "most", label: "At most", kind: ParamKind::Text, default: "", hint: "Positions. Collecting stops when so many have come. Empty: no limit" },
    ParamSpec { key: "records", label: "Records at", kind: ParamKind::Text, default: "", hint: "Web API: the path in the JSON to the list of vehicles, such as data.vehicles. Empty: found" },
    ParamSpec { key: "id_field", label: "Who", kind: ParamKind::Text, default: "", hint: "Web API: the name in each record that tells the vehicles apart, such as id or detailsReference. Empty: found by its name" },
    ParamSpec { key: "lon_field", label: "Longitude", kind: ParamKind::Text, default: "", hint: "Web API: the name of the longitude, such as longitude, lon or lng. Empty: found" },
    ParamSpec { key: "lat_field", label: "Latitude", kind: ParamKind::Text, default: "", hint: "Web API: the name of the latitude. Empty: found" },
    ParamSpec {
        key: "time_field",
        label: "When",
        kind: ParamKind::Text,
        default: "",
        hint: "Web API: the name of when the position was taken, as ISO 8601 or seconds since 1970. Empty: found, or else when it was read",
    },
];

fn area_of(p: &P) -> Result<Option<[f64; 4]>> {
    let Some(a) = p.get("area").filter(|a| !a.trim().is_empty()) else { return Ok(None) };
    let v: Vec<f64> = a
        .split([',', ';', ' '])
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().parse::<f64>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| GbError(format!("The area {} should be four numbers: west, south, east, north.", a)))?;
    if v.len() != 4 || v[0] >= v[2] || v[1] >= v[3] {
        return err(format!("The area {} should be four numbers: west, south, east, north, with west less than east and south less than north.", a));
    }
    Ok(Some([v[0], v[1], v[2], v[3]]))
}

fn num(p: &P, key: &str, what: &str) -> Result<Option<f64>> {
    match p.get(key).filter(|s| !s.trim().is_empty()) {
        None => Ok(None),
        Some(s) => s.trim().replace(',', ".").parse::<f64>().map(Some).map_err(|_| GbError(format!("{} should be a number, not {}.", what, s))),
    }
}

/// The positions collected, kept once each: a reading of a web API often gives a vehicle at
/// the same time as the reading before.
#[derive(Default)]
struct Collected {
    fixes: Vec<Fix>,
    last: HashMap<String, (f64, f64, f64)>,
    area: Option<[f64; 4]>,
    most: Option<usize>,
}

impl Collected {
    fn add(&mut self, f: Fix) {
        if let Some(a) = self.area {
            if f.lon < a[0] || f.lon > a[2] || f.lat < a[1] || f.lat > a[3] {
                return;
            }
        }
        let key = (f.time, f.lon, f.lat);
        if self.last.get(&f.id) == Some(&key) {
            return;
        }
        self.last.insert(f.id.clone(), key);
        self.fixes.push(f);
    }
    fn full(&self) -> bool {
        self.most.is_some_and(|m| self.fixes.len() >= m)
    }
}

/// The positions as points, with what is known of ships joined on.
fn table_of(c: Collected, ships: &HashMap<u32, Ship>, ais: bool) -> Table {
    let mut t = Table { crs: Some(4326), ..Default::default() };
    for (n, ty) in [("id", FieldType::Text), ("time", FieldType::Text), ("speed", FieldType::Real), ("heading", FieldType::Real), ("course", FieldType::Real)] {
        t.fields.push(Field::new(n, ty));
    }
    // The other attributes, in the order they first come.
    let mut names: Vec<String> = Vec::new();
    for f in &c.fixes {
        for (k, _) in &f.attrs {
            if !names.contains(k) && !["id", "time", "speed", "heading", "course"].contains(&k.as_str()) {
                names.push(k.clone());
            }
        }
    }
    let ship_names: Vec<String> = if ais { live::ship_attrs(None).into_iter().map(|a| a.0).collect() } else { Vec::new() };
    let mut rows = Vec::with_capacity(c.fixes.len());
    for f in c.fixes {
        let opt = |v: Option<f64>| v.map_or(Value::Null, |x| Value::Real((x * 100.0).round() / 100.0));
        let mut attrs = vec![Value::Text(f.id.clone()), Value::Text(live::iso(f.time)), opt(f.speed), opt(f.heading), opt(f.course)];
        for n in &names {
            attrs.push(f.attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).unwrap_or(Value::Null));
        }
        if ais {
            let ship = f.id.parse::<u32>().ok().and_then(|m| ships.get(&m));
            attrs.extend(live::ship_attrs(ship).into_iter().map(|a| a.1));
        }
        rows.push(Feature { attrs, geom: Some(geo::Geometry::Point(geo::Point::new(f.lon, f.lat))), z: None });
    }
    for n in names.iter().chain(&ship_names) {
        let i = t.fields.len();
        let ty = crate::model::infer_type(rows.iter().map(|r| &r.attrs[i]));
        t.fields.push(Field::new(n.clone(), ty));
    }
    t.features = rows;
    t
}

/// The name in a record among those it may have, case and path aside: the last part of
/// Vehicle.position.Latitude is Latitude.
fn find_name(row: &[(String, Value)], given: Option<String>, names: &[&str]) -> Option<usize> {
    if let Some(g) = given.filter(|g| !g.trim().is_empty()) {
        return row.iter().position(|(k, _)| k == g.trim()).or_else(|| row.iter().position(|(k, _)| k.eq_ignore_ascii_case(g.trim())));
    }
    for n in names {
        if let Some(k) = row.iter().position(|(k, _)| k.rsplit('.').next().unwrap_or(k).eq_ignore_ascii_case(n)) {
            return Some(k);
        }
    }
    None
}

/// The vehicles of one answer of a web API in JSON.
fn web_fixes(p: &P, body: &str, read_at: f64) -> Result<Vec<Fix>> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| GbError(format!("The answer is not JSON: {}", e)))?;
    let (recs, _) = crate::json::find_records(&v, p.get("records").as_deref())?;
    let mut out = Vec::new();
    for r in recs {
        let row = crate::json::row_of(r, crate::json::Lists::Text, false);
        let lon = find_name(&row, p.get("lon_field"), &["longitude", "lon", "lng", "long", "x"]);
        let lat = find_name(&row, p.get("lat_field"), &["latitude", "lat", "y"]);
        let (Some(lon), Some(lat)) = (lon, lat) else {
            if p.get("lon_field").is_some() || p.get("lat_field").is_some() {
                return err("The longitude or latitude named is not in the records.");
            }
            return err("No longitude and latitude were found in the records: name them under Longitude and Latitude.");
        };
        let (Some(x), Some(y)) = (row[lon].1.as_f64(), row[lat].1.as_f64()) else { continue };
        let id =
            find_name(&row, p.get("id_field"), &["id", "vehicleid", "vehicle_id", "vehicleref", "detailsreference", "journeyid", "journeyref", "mmsi", "name"])
                .map(|k| row[k].1.to_text())
                .unwrap_or_default();
        let time = find_name(&row, p.get("time_field"), &["timestamp", "time", "recordedattime", "updated", "lastupdated", "updatedat", "datetime"])
            .and_then(|k| live::parse_time(&row[k].1.to_text()))
            .unwrap_or(read_at);
        let speed = find_name(&row, None, &["speed"]).and_then(|k| row[k].1.as_f64());
        let heading = find_name(&row, None, &["heading", "bearing"]).and_then(|k| row[k].1.as_f64());
        let skip = [lon, lat];
        let attrs = row.iter().enumerate().filter(|(k, _)| !skip.contains(k)).map(|(_, (n, v))| (n.clone(), v.clone())).collect();
        out.push(Fix { id, time, lon: x, lat: y, speed, heading, course: None, attrs });
    }
    Ok(out)
}

/// Waits until a time, looking at whether the run is stopped. False when it is.
fn wait_until(t: Instant, ctx: &NodeCtx) -> bool {
    while Instant::now() < t {
        if !ctx.gate.going() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100).min(t.saturating_duration_since(Instant::now())));
    }
    ctx.gate.going()
}

fn run_collect(p: &P, _inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let source = p.get("source").unwrap_or_else(|| "web".into());
    let every = num(p, "every", "Read every")?.unwrap_or(15.0).max(1.0);
    let minutes = num(p, "minutes", "For")?.unwrap_or(5.0).max(0.0);
    let mut c = Collected { area: area_of(p)?, most: num(p, "most", "At most")?.map(|m| m.max(1.0) as usize), ..Default::default() };
    let started = Instant::now();
    let until = started + Duration::from_secs_f64(minutes * 60.0);
    let mut ships: HashMap<u32, Ship> = HashMap::new();
    let mut rounds = 0u64;
    let progress = ctx.progress;
    // How far it has come, as it goes: each reading of a web API, and a stream every so often.
    let readings = if minutes == 0.0 { 1 } else { (minutes * 60.0 / every).floor() as u64 + 1 };
    let total_s = (minutes * 60.0).round().max(1.0) as u64;
    let who_of = |c: &Collected| c.last.len();
    let shown = |c: &Collected| {
        let s = started.elapsed().as_secs().min(total_s);
        progress(&format!("seconds listened · {} positions of {} ships", fmt_count(c.fixes.len() as u64), fmt_count(who_of(c) as u64)), s, Some(total_s));
    };
    let ais = matches!(source.as_str(), "aisstream" | "nmea");
    match source.as_str() {
        "web" | "gtfsrt" => {
            let url = p.need("url", "Write the address of the API or feed.")?;
            let b = ctx.backend("Reading from the web")?;
            let gate = ctx.gate;
            let stopped = move || !gate.going();
            let auth = p.get("connection").filter(|c| !c.trim().is_empty()).map(|n| crate::web::connection(&n)).transpose()?;
            let mut client = crate::web::Client::new(b, auth, &stopped);
            loop {
                let next = Instant::now() + Duration::from_secs_f64(every);
                let read_at = live::now();
                let (u, h) = client.prepared(&url)?;
                let fixes = if source == "gtfsrt" {
                    let bytes = b.fetch_bytes(&u, &h)?;
                    live::gtfs_rt(&bytes).map_err(GbError)?
                } else {
                    let a = client.send("GET", &url, &[], None)?;
                    if a.status >= 400 {
                        return err(format!("The API answered {}: {}", a.status, a.body.chars().take(300).collect::<String>()));
                    }
                    web_fixes(p, &a.body, read_at)?
                };
                rounds += 1;
                let came = fixes.len();
                let before = c.fixes.len();
                for f in fixes {
                    c.add(f);
                }
                progress(
                    &format!(
                        "readings · {} {} in this one, {} new positions, {} positions of {} vehicles in all",
                        fmt_count(came as u64),
                        if source == "gtfsrt" { "vehicles" } else { "records" },
                        fmt_count((c.fixes.len() - before) as u64),
                        fmt_count(c.fixes.len() as u64),
                        fmt_count(who_of(&c) as u64)
                    ),
                    rounds.min(readings),
                    Some(readings),
                );
                if minutes == 0.0 || c.full() || next > until {
                    break;
                }
                if !wait_until(next, ctx) {
                    return err("Stopped.");
                }
            }
        }
        "aisstream" | "nmea" => {
            let url = p.get("url").filter(|u| !u.trim().is_empty());
            let file = url.as_ref().filter(|u| !u.contains("://")).map(|u| ctx.resolve(u));
            let mut reader = AisReader::default();
            if let Some(file) = file {
                // A file of NMEA lines, as a receiver writes them: read whole.
                let text = std::fs::read(&file).map_err(|e| GbError(format!("Cannot read {}: {}", file.display(), e)))?;
                let text = String::from_utf8_lossy(&text);
                // Without times in the lines, each is taken a second after the one before,
                // from the time of the file.
                let mut clock = std::fs::metadata(&file)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(live::now(), |d| d.as_secs_f64());
                let mut timed = false;
                for line in text.lines() {
                    if let Some((m, t)) = reader.line(line) {
                        match t {
                            Some(t) => {
                                clock = t;
                                timed = true;
                            }
                            None if !timed => clock += 1.0,
                            None => {}
                        }
                        if let live::Ais::Position { mmsi, lon, lat, speed, course, heading, status, class } = m {
                            c.add(live::ship_fix(mmsi, lon, lat, speed, course, heading, clock, class, status));
                        }
                    }
                    if c.full() {
                        break;
                    }
                }
                ctx.sources.push(file);
                ships = std::mem::take(&mut reader.ships);
                if reader.broken > 0 {
                    ctx.notes
                        .warn(format!("{} sentences could not be read, or their sums did not add up, and were left out.", fmt_count(reader.broken as u64)));
                }
            } else {
                let b = ctx.backend("Listening to a stream")?;
                let (address, first) = if source == "aisstream" {
                    let key = match p.get("connection").filter(|c| !c.trim().is_empty()) {
                        Some(n) => crate::web::connection(&n)?.secret,
                        None => return err("aisstream.io needs a key: make an API connection with it, and choose it."),
                    };
                    let Some(a) = c.area else { return err("aisstream.io sends ships within an area: write it under Area, such as 11.5, 57.5, 12.2, 57.9.") };
                    let sub = serde_json::json!({
                        "APIKey": key,
                        "BoundingBoxes": [[[a[1], a[0]], [a[3], a[2]]]],
                        "FilterMessageTypes": ["PositionReport", "StandardClassBPositionReport", "ExtendedClassBPositionReport", "ShipStaticData", "StaticDataReport"],
                    });
                    (url.unwrap_or_else(|| "wss://stream.aisstream.io/v0/stream".into()), Some(sub.to_string()))
                } else {
                    (url.ok_or_else(|| GbError("Write the address of the receiver, such as tcp://153.44.253.27:5631, or a file of NMEA lines.".into()))?, None)
                };
                let mut tries = 0;
                'listen: while Instant::now() < until && !c.full() {
                    let mut stream = match b.open_stream(&address, &[]) {
                        Ok(s) => s,
                        // Not at all at first: the address is wrong or the source is away.
                        Err(e) if tries >= 3 || c.fixes.is_empty() => return Err(e),
                        Err(_) => {
                            tries += 1;
                            if !wait_until(Instant::now() + Duration::from_secs(2 * tries), ctx) {
                                return err("Stopped.");
                            }
                            continue;
                        }
                    };
                    if let Some(s) = &first {
                        stream.send(s)?;
                    }
                    loop {
                        if !ctx.gate.going() {
                            return err("Stopped.");
                        }
                        if Instant::now() >= until || c.full() || (minutes == 0.0 && !c.fixes.is_empty()) {
                            break 'listen;
                        }
                        match stream.next(Duration::from_millis(500)) {
                            Ok(Some(m)) => {
                                if source == "aisstream" {
                                    let v: serde_json::Value = match serde_json::from_slice(&m) {
                                        Ok(v) => v,
                                        Err(_) => continue,
                                    };
                                    if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
                                        return err(format!("aisstream.io: {}", e));
                                    }
                                    if let Some(f) = live::aisstream(&v, &mut ships) {
                                        c.add(f);
                                    }
                                } else if let Some((live::Ais::Position { mmsi, lon, lat, speed, course, heading, status, class }, t)) =
                                    reader.line(&String::from_utf8_lossy(&m))
                                {
                                    c.add(live::ship_fix(mmsi, lon, lat, speed, course, heading, t.unwrap_or_else(live::now), class, status));
                                }
                                rounds += 1;
                                if rounds.is_multiple_of(50) {
                                    shown(&c);
                                }
                            }
                            Ok(None) => shown(&c),
                            Err(e) => {
                                tries += 1;
                                if tries > 3 {
                                    return Err(e);
                                }
                                ctx.notes.warn(format!("The stream broke and was opened again: {}", e.0));
                                continue 'listen;
                            }
                        }
                    }
                }
                if source == "nmea" {
                    for (k, v) in reader.ships {
                        ships.insert(k, v);
                    }
                }
            }
        }
        other => return err(format!("Unknown source {}.", other)),
    }
    let n = c.fixes.len();
    let who = c.fixes.iter().map(|f| f.id.as_str()).collect::<std::collections::HashSet<_>>().len();
    let t = table_of(c, &ships, ais);
    if n == 0 {
        ctx.notes.warn("No positions came. Is the area right, and does the source send any now?");
    } else {
        if matches!(source.as_str(), "web" | "gtfsrt") {
            ctx.notes.info(format!("{} readings, {} seconds apart", rounds, every));
        }
        ctx.notes.info(format!(
            "{} positions of {} {} in {}",
            fmt_count(n as u64),
            fmt_count(who as u64),
            if ais { "ships" } else { "vehicles" },
            crate::model::fmt_duration(started.elapsed().as_secs_f64() * 1000.0)
        ));
    }
    Ok(vec![("Output".into(), t)])
}

fn summary_collect(p: &P) -> String {
    let src = SOURCES.iter().find(|s| Some(s.0.to_string()) == p.get("source")).map_or("", |s| s.1);
    let short = src.split([',', '(']).next().unwrap_or(src).trim().to_string();
    match p.get("minutes").as_deref() {
        Some("0") => format!("{}, once", short),
        Some(m) => format!("{}, {} min", short, m),
        None => short,
    }
}

pub(super) const TYPES: &[NodeType] = &[NodeType {
    name: "PositionCollector",
    title: "Collect positions",
    hidden: false,
    group: Group::Reader,
    category: "Web",
    desc: "Where vehicles and ships are, collected for a while: a web API in JSON read again and again, such as the vehicle positions of Västtrafik; the GTFS Realtime vehicle positions of public transport, such as those of Trafiklab; AIS of ships from aisstream.io; or AIS as NMEA from a receiver over TCP or from a file. Each position is a point in WGS 84 with who (id), when (time, in UTC), speed in metres a second, heading and course in degrees, and what else the source tells, such as the line, or the name, kind, length and width of a ship. A position is kept once, though a vehicle stands still between readings. Save them with Output, add to them with a scheduled run, draw them as tracks with Tracks and stops, or play them with Animate positions.",
    inputs: &[],
    outputs: &["Output"],
    ports: None,
    params: COLLECT_PARAMS,
    run: run_collect,
    summary: summary_collect,
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_of_a_web_api_are_found_in_its_records() {
        let params: Params = serde_json::from_str(r#"{"source": "web"}"#).unwrap();
        let p = P::new(&params, COLLECT_PARAMS);
        let body = r#"[{"detailsReference":"abc","line":{"name":"16","transportMode":"bus"},"latitude":57.7,"longitude":11.97,"direction":"Marklandsgatan"},
                      {"detailsReference":"def","line":{"name":"6","transportMode":"tram"},"latitude":57.71,"longitude":11.95}]"#;
        let fixes = web_fixes(&p, body, 1733300000.0).unwrap();
        assert_eq!(fixes.len(), 2);
        assert_eq!((fixes[0].id.as_str(), fixes[0].lon, fixes[0].time), ("abc", 11.97, 1733300000.0));
        assert!(fixes[1].attrs.iter().any(|(k, v)| k == "line.transportMode" && *v == Value::Text("tram".into())));
        // Positions within an area, each once.
        let mut c = Collected { area: Some([11.96, 57.6, 12.0, 57.8]), ..Default::default() };
        for f in fixes.iter().chain(&fixes) {
            c.add(f.clone());
        }
        assert_eq!(c.fixes.len(), 1);
        let t = table_of(c, &HashMap::new(), false);
        assert_eq!(t.crs, Some(4326));
        assert_eq!(t.fields.iter().map(|f| f.name.as_str()).take(6).collect::<Vec<_>>(), ["id", "time", "speed", "heading", "course", "detailsReference"]);
        assert_eq!(t.features[0].attrs[1], Value::Text("2024-12-04T08:13:20Z".into()));
    }
}

//! The timetables of public transport in GTFS, counted for a day: the departures from each
//! stop or station within hours of the day, the departures by the hour, the trips along each
//! stretch between two stations next to each other, and each route as a line with its trips.
//! The files are read as they come, so that the timetables of a whole country, with millions
//! of stop times, need little memory.

use super::*;
use crate::model::{err, fmt_count, Feature, Field, FieldType, GbError, Result, Table, Value};
use chrono::{Datelike, NaiveDate};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

const BY: &[(&str, &str)] = &[("station", "Stations: the platforms of a station together"), ("stop", "Each stop and platform by itself")];

const PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "path",
        label: "GTFS",
        kind: ParamKind::FileOpen,
        default: "",
        hint: "The timetables as a .zip, such as GTFS Sverige 2 from Trafiklab, or a folder with stops.txt, trips.txt and stop_times.txt",
    },
    ParamSpec {
        key: "date",
        label: "Day",
        kind: ParamKind::Text,
        default: "",
        hint: "Such as 2026-11-10. Trips of the day before that run past midnight count too. Empty: today",
    },
    ParamSpec { key: "from", label: "From", kind: ParamKind::Text, default: "07:00", hint: "The departures from this time of the day" },
    ParamSpec { key: "to", label: "To", kind: ParamKind::Text, default: "19:00", hint: "Up to this time, not with it. 24:00 for the whole day" },
    ParamSpec { key: "by", label: "Count at", kind: ParamKind::Choice(BY), default: "station", hint: "" },
    ParamSpec {
        key: "modes",
        label: "Modes",
        kind: ParamKind::Text,
        default: "",
        hint: "Only these, such as bus or rail, tram: tram, metro, rail, bus, coach, ferry, aerial, funicular, taxi or other. Empty: all",
    },
];

pub(super) const TYPES: &[NodeType] = &[NodeType {
    name: "GtfsDepartures",
    title: "Departures from GTFS",
    hidden: false,
    group: Group::Reader,
    category: "Network",
    desc: "Counts the timetables of public transport in GTFS for a day and hours of it. Stops gives each station, or each stop, with its departures, how many an hour, the minutes between them, the first and the last, and the routes and modes that call there. Hours gives the departures of each station hour by hour. Stretches gives each stretch between two stations next to each other as a line, with the trips along it both ways and how often in the busier way, for maps of where there is a bus every quarter of an hour. Routes gives each route as a line, along its shape, with its trips. Reads the files as they come, so the timetables of all of Sweden need little memory.",
    inputs: &[],
    outputs: &["Stops", "Hours", "Stretches", "Routes"],
    ports: None,
    params: PARAMS,
    run: run_gtfs,
    summary: |p| {
        let day = p.get("date").unwrap_or_else(|| "today".into());
        format!("{} · {}–{}", day, p.get("from").unwrap_or_else(|| "07:00".into()), p.get("to").unwrap_or_else(|| "19:00".into()))
    },
}];

// ---------- Reading ----------

/// The files of a feed, in a zip or a folder.
enum Feed {
    Zip(PathBuf, Vec<String>),
    Folder(PathBuf),
}

impl Feed {
    fn open(path: &Path) -> Result<Feed> {
        if path.is_dir() {
            return Ok(Feed::Folder(path.to_path_buf()));
        }
        let file = std::fs::File::open(path).map_err(|e| GbError(format!("Cannot open {}: {}", path.display(), e)))?;
        let zip = zip::ZipArchive::new(file).map_err(|e| GbError(format!("{} is not a zip of GTFS: {}", path.display(), e)))?;
        let names = zip.file_names().filter_map(|n| n.ok().map(|n| n.to_string())).collect();
        Ok(Feed::Zip(path.to_path_buf(), names))
    }

    /// The name of a file in the zip, which may hold the files in a folder of its own.
    fn entry(names: &[String], name: &str) -> Option<String> {
        names.iter().find(|n| n.as_str() == name || n.ends_with(&format!("/{}", name))).cloned()
    }

    fn has(&self, name: &str) -> bool {
        match self {
            Feed::Folder(dir) => dir.join(name).exists(),
            Feed::Zip(_, names) => Feed::entry(names, name).is_some(),
        }
    }

    /// Reads a file of the feed row by row with `f`, as it comes, unpacked on the way; None if
    /// the feed has no such file.
    fn with_csv<T>(&self, name: &str, f: impl FnOnce(&mut Csv<'_>) -> Result<T>) -> Result<Option<T>> {
        match self {
            Feed::Folder(dir) => {
                let p = dir.join(name);
                if !p.exists() {
                    return Ok(None);
                }
                let file = std::fs::File::open(&p).map_err(|e| GbError(format!("Cannot open {}: {}", p.display(), e)))?;
                let mut csv = Csv::new(Box::new(BufReader::with_capacity(1 << 16, file)), name)?;
                f(&mut csv).map(Some)
            }
            Feed::Zip(path, names) => {
                let Some(entry) = Feed::entry(names, name) else { return Ok(None) };
                let file = std::fs::File::open(path).map_err(|e| GbError(format!("Cannot open {}: {}", path.display(), e)))?;
                let mut zip = zip::ZipArchive::new(file).map_err(|e| GbError(e.to_string()))?;
                let inner = zip.by_name(&entry).map_err(|e| GbError(format!("Cannot read {} in the zip: {}", entry, e)))?;
                let mut csv = Csv::new(Box::new(BufReader::with_capacity(1 << 16, inner)), name)?;
                f(&mut csv).map(Some)
            }
        }
    }
}

/// The rows of a file of CSV, as GTFS writes it: a header, commas, and quotes around fields
/// that hold commas, quotes or line breaks.
struct Csv<'a> {
    reader: Box<dyn BufRead + 'a>,
    header: Vec<String>,
    line: String,
}

impl<'a> Csv<'a> {
    fn new(mut reader: Box<dyn BufRead + 'a>, file: &str) -> Result<Csv<'a>> {
        let mut header = Vec::new();
        let mut line = String::new();
        if !read_record(reader.as_mut(), &mut line, &mut header).map_err(|e| GbError(format!("Cannot read {}: {}", file, e)))? {
            return err(format!("{} of the GTFS is empty.", file));
        }
        if let Some(first) = header.first_mut() {
            *first = first.trim_start_matches('\u{feff}').to_string();
        }
        for h in header.iter_mut() {
            *h = h.trim().to_string();
        }
        Ok(Csv { reader, header, line })
    }
    fn column(&self, name: &str) -> Option<usize> {
        self.header.iter().position(|h| h == name)
    }
    fn need(&self, name: &str, file: &str) -> Result<usize> {
        self.column(name).ok_or_else(|| GbError(format!("{} of the GTFS has no column {}.", file, name)))
    }
    fn next(&mut self, row: &mut Vec<String>) -> Result<bool> {
        loop {
            let more = read_record(self.reader.as_mut(), &mut self.line, row).map_err(|e| GbError(format!("Cannot read the GTFS: {}", e)))?;
            if !more {
                return Ok(false);
            }
            // Empty lines are no rows.
            if !(row.len() == 1 && row[0].trim().is_empty()) {
                return Ok(true);
            }
        }
    }
}

/// One record of CSV into `row`; false at the end. A quoted field may go over lines.
fn read_record(reader: &mut dyn BufRead, line: &mut String, row: &mut Vec<String>) -> std::io::Result<bool> {
    row.clear();
    line.clear();
    if reader.read_line(line)? == 0 {
        return Ok(false);
    }
    let mut field = String::new();
    let mut quoted = false;
    loop {
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if quoted {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    // A line break written as CR LF is kept as LF.
                } else if c == '"' {
                    if chars.peek() == Some(&'"') {
                        field.push('"');
                        chars.next();
                    } else {
                        quoted = false;
                    }
                } else {
                    field.push(c);
                }
            } else {
                match c {
                    '"' => quoted = true,
                    ',' => row.push(std::mem::take(&mut field)),
                    '\r' | '\n' => {}
                    _ => field.push(c),
                }
            }
        }
        if !quoted {
            break;
        }
        // A line break within quotes, kept in the field: the field goes on in the next line.
        line.clear();
        if reader.read_line(line)? == 0 {
            break;
        }
    }
    row.push(field);
    Ok(true)
}

fn cell(row: &[String], i: Option<usize>) -> &str {
    i.and_then(|i| row.get(i)).map_or("", |s| s.trim())
}

/// Seconds after midnight of a time of GTFS, such as 25:10:00 for ten past one the night after.
fn seconds(t: &str) -> Option<i32> {
    let mut parts = t.trim().split(':');
    let h: i32 = parts.next()?.trim().parse().ok()?;
    let m: i32 = parts.next()?.trim().parse().ok()?;
    let s: i32 = parts.next().map_or(Some(0), |s| s.trim().parse().ok())?;
    Some(h * 3600 + m * 60 + s)
}

fn clock(s: i32) -> String {
    let s = s.max(0);
    format!("{:02}:{:02}", s / 3600, s / 60 % 60)
}

/// The mode of a route type, basic or extended.
fn mode_of(route_type: i32) -> &'static str {
    match route_type {
        0 | 5 | 900..=999 => "tram",
        1 | 400..=499 => "metro",
        2 | 100..=199 => "rail",
        3 | 11 | 700..=899 => "bus",
        200..=299 => "coach",
        4 | 1000..=1099 | 1200..=1299 => "ferry",
        6 | 1300..=1399 => "aerial",
        7 | 1400..=1499 => "funicular",
        1500..=1599 => "taxi",
        12 => "monorail",
        _ => "other",
    }
}

fn gtfs_date(d: NaiveDate) -> u32 {
    d.year() as u32 * 10000 + d.month() * 100 + d.day()
}

/// The services that run on each day asked for: by calendar.txt, the days of the week
/// between its start and end, and calendar_dates.txt, which adds and takes away days.
/// The services of each day, and the first and last day of the timetables.
type Services = (Vec<HashSet<String>>, Option<(u32, u32)>);

fn services_on(feed: &Feed, days: &[NaiveDate]) -> Result<Services> {
    let mut on: Vec<HashSet<String>> = vec![HashSet::new(); days.len()];
    let mut range: Option<(u32, u32)> = None;
    let mut widen = |a: u32, b: u32| range = Some(range.map_or((a, b), |(x, y)| (x.min(a), y.max(b))));
    let mut row = Vec::new();
    feed.with_csv("calendar.txt", |csv| {
        let id = csv.need("service_id", "calendar.txt")?;
        let names = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
        let week: Vec<Option<usize>> = names.iter().map(|n| csv.column(n)).collect();
        let (start, end) = (csv.column("start_date"), csv.column("end_date"));
        while csv.next(&mut row)? {
            let (a, b) = (cell(&row, start).parse::<u32>().unwrap_or(0), cell(&row, end).parse::<u32>().unwrap_or(99991231));
            widen(a, b);
            for (k, d) in days.iter().enumerate() {
                let g = gtfs_date(*d);
                let wd = d.weekday().num_days_from_monday() as usize;
                if g >= a && g <= b && cell(&row, week[wd]) == "1" {
                    on[k].insert(cell(&row, Some(id)).to_string());
                }
            }
        }
        Ok(())
    })?;
    feed.with_csv("calendar_dates.txt", |csv| {
        let (id, date, kind) =
            (csv.need("service_id", "calendar_dates.txt")?, csv.need("date", "calendar_dates.txt")?, csv.need("exception_type", "calendar_dates.txt")?);
        while csv.next(&mut row)? {
            let g = cell(&row, Some(date)).parse::<u32>().unwrap_or(0);
            widen(g, g);
            for (k, d) in days.iter().enumerate() {
                if g == gtfs_date(*d) {
                    let s = cell(&row, Some(id)).to_string();
                    if cell(&row, Some(kind)) == "2" {
                        on[k].remove(&s);
                    } else {
                        on[k].insert(s);
                    }
                }
            }
        }
        Ok(())
    })?;
    Ok((on, range))
}

// ---------- Counting ----------

struct Place {
    id: String,
    name: String,
    lat: f64,
    lon: f64,
}

struct Route {
    id: String,
    short: String,
    long: String,
    mode: &'static str,
    agency: String,
}

struct Trip {
    route: usize,
    shape: String,
    direction: String,
    /// The shifts of its times onto the day asked for: 0 for a trip of the day, -24 hours
    /// for one of the day before.
    shifts: Vec<i32>,
}

fn run_gtfs(p: &P, _inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let path = p.get("path").ok_or_else(|| GbError("Choose the GTFS: a .zip or a folder.".into()))?;
    let path = ctx.resolve(&path);
    let date = match p.get("date") {
        Some(d) => NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").map_err(|_| GbError(format!("The day \"{}\" is not a date such as 2026-11-10.", d)))?,
        None => chrono::Local::now().date_naive(),
    };
    let from = seconds(&p.get("from").unwrap_or_else(|| "07:00".into())).ok_or_else(|| GbError("From is not a time such as 07:00.".into()))?;
    let to = seconds(&p.get("to").unwrap_or_else(|| "19:00".into())).ok_or_else(|| GbError("To is not a time such as 19:00.".into()))?;
    if to <= from {
        return err("To must be later than From.");
    }
    let hours = (to - from) as f64 / 3600.0;
    let by_station = p.get("by").as_deref() != Some("stop");
    let modes: Vec<String> = p.list("modes").iter().map(|m| m.to_lowercase()).collect();
    for m in &modes {
        if !["tram", "metro", "rail", "bus", "coach", "ferry", "aerial", "funicular", "taxi", "monorail", "other"].contains(&m.as_str()) {
            return err(format!("{} is not a mode. The modes are tram, metro, rail, bus, coach, ferry, aerial, funicular, taxi, monorail and other.", m));
        }
    }
    let feed = Feed::open(&path)?;
    let mut row = Vec::new();

    // Stops, and the station each belongs to.
    let mut places: Vec<Place> = Vec::new();
    let mut parents: Vec<String> = Vec::new();
    let mut kinds: Vec<String> = Vec::new();
    feed.with_csv("stops.txt", |csv| {
        let (sid, sname, slat, slon) =
            (csv.need("stop_id", "stops.txt")?, csv.column("stop_name"), csv.need("stop_lat", "stops.txt")?, csv.need("stop_lon", "stops.txt")?);
        let (sparent, stype) = (csv.column("parent_station"), csv.column("location_type"));
        while csv.next(&mut row)? {
            places.push(Place {
                id: cell(&row, Some(sid)).to_string(),
                name: cell(&row, sname).to_string(),
                lat: cell(&row, Some(slat)).parse().unwrap_or(f64::NAN),
                lon: cell(&row, Some(slon)).parse().unwrap_or(f64::NAN),
            });
            parents.push(cell(&row, sparent).to_string());
            kinds.push(cell(&row, stype).to_string());
        }
        Ok(())
    })?
    .ok_or_else(|| GbError(format!("{} has no stops.txt: it is not GTFS.", path.display())))?;
    let place_of: HashMap<String, usize> = places.iter().enumerate().map(|(i, s)| (s.id.clone(), i)).collect();
    // Where each stop is counted: at its station, or at itself.
    let counted_at: Vec<usize> =
        (0..places.len()).map(|i| if by_station && !parents[i].is_empty() { place_of.get(&parents[i]).copied().unwrap_or(i) } else { i }).collect();

    // Routes.
    let mut agencies: HashMap<String, String> = HashMap::new();
    feed.with_csv("agency.txt", |csv| {
        let (aid, aname) = (csv.column("agency_id"), csv.column("agency_name"));
        while csv.next(&mut row)? {
            agencies.insert(cell(&row, aid).to_string(), cell(&row, aname).to_string());
        }
        Ok(())
    })?;
    let mut routes: Vec<Route> = Vec::new();
    feed.with_csv("routes.txt", |csv| {
        let (rid, rshort, rlong, rtype, ragency) = (
            csv.need("route_id", "routes.txt")?,
            csv.column("route_short_name"),
            csv.column("route_long_name"),
            csv.column("route_type"),
            csv.column("agency_id"),
        );
        while csv.next(&mut row)? {
            let agency = cell(&row, ragency);
            routes.push(Route {
                id: cell(&row, Some(rid)).to_string(),
                short: cell(&row, rshort).to_string(),
                long: cell(&row, rlong).to_string(),
                mode: mode_of(cell(&row, rtype).parse().unwrap_or(-1)),
                agency: agencies
                    .get(agency)
                    .cloned()
                    .or_else(|| (agencies.len() == 1).then(|| agencies.values().next().cloned().unwrap_or_default()))
                    .unwrap_or_default(),
            });
        }
        Ok(())
    })?
    .ok_or_else(|| GbError("The GTFS has no routes.txt.".into()))?;
    let route_of: HashMap<String, usize> = routes.iter().enumerate().map(|(i, r)| (r.id.clone(), i)).collect();

    // The trips that run on the day, and those of the day before that may run past midnight.
    let before = date.pred_opt().unwrap_or(date);
    let (on, range) = services_on(&feed, &[date, before])?;
    if on[0].is_empty() {
        let span = range.map_or(String::new(), |(a, b)| format!(" The timetables run from {} to {}.", fmt_gtfs_date(a), fmt_gtfs_date(b)));
        ctx.notes.warn(format!("No trips run on {}.{}", date, span));
    }
    let mut trips: Vec<Trip> = Vec::new();
    let mut trip_of: HashMap<String, u32> = HashMap::new();
    feed.with_csv("trips.txt", |csv| {
        let (tid, troute, tservice, tshape, tdir) = (
            csv.need("trip_id", "trips.txt")?,
            csv.need("route_id", "trips.txt")?,
            csv.need("service_id", "trips.txt")?,
            csv.column("shape_id"),
            csv.column("direction_id"),
        );
        while csv.next(&mut row)? {
            let service = cell(&row, Some(tservice));
            let mut shifts = Vec::new();
            if on[0].contains(service) {
                shifts.push(0);
            }
            if on[1].contains(service) {
                shifts.push(-86_400);
            }
            let Some(&route) = route_of.get(cell(&row, Some(troute))) else { continue };
            if shifts.is_empty() || (!modes.is_empty() && !modes.iter().any(|m| m == routes[route].mode)) {
                continue;
            }
            trip_of.insert(cell(&row, Some(tid)).to_string(), trips.len() as u32);
            trips.push(Trip { route, shape: cell(&row, tshape).to_string(), direction: cell(&row, tdir).to_string(), shifts });
        }
        Ok(())
    })?
    .ok_or_else(|| GbError("The GTFS has no trips.txt.".into()))?;
    if ctx.stopped() {
        return err("Stopped.");
    }
    if feed.has("frequencies.txt") {
        ctx.notes.warn("The GTFS has frequencies.txt: trips given as a frequency are counted once each, not as often as they run.".to_string());
    }

    // Stop times of those trips: (trip, sequence, stop, departure, pickup) in a compact form.
    let mut times: Vec<(u32, u32, u32, i32, bool)> = Vec::new();
    let mut lines = 0u64;
    let stopped = || ctx.stopped();
    feed.with_csv("stop_times.txt", |csv| {
        let (xtrip, xseq, xstop) =
            (csv.need("trip_id", "stop_times.txt")?, csv.need("stop_sequence", "stop_times.txt")?, csv.need("stop_id", "stop_times.txt")?);
        let (xdep, xarr, xpick) = (csv.column("departure_time"), csv.column("arrival_time"), csv.column("pickup_type"));
        let mut last_trip = (String::new(), None::<u32>);
        while csv.next(&mut row)? {
            lines += 1;
            if lines.is_multiple_of(500_000) && stopped() {
                return err("Stopped.");
            }
            let t = cell(&row, Some(xtrip));
            // Stop times come trip by trip, so the last trip found is most often the one.
            let trip = if t == last_trip.0 {
                last_trip.1
            } else {
                let found = trip_of.get(t).copied();
                last_trip = (t.to_string(), found);
                found
            };
            let Some(trip) = trip else { continue };
            let Some(&stop) = place_of.get(cell(&row, Some(xstop))) else { continue };
            let dep = seconds(cell(&row, xdep)).or_else(|| seconds(cell(&row, xarr))).unwrap_or(i32::MIN);
            times.push((trip, cell(&row, Some(xseq)).parse().unwrap_or(0), stop as u32, dep, cell(&row, xpick) != "1"));
        }
        Ok(())
    })?
    .ok_or_else(|| GbError("The GTFS has no stop_times.txt.".into()))?;
    times.sort_unstable_by_key(|t| (t.0, t.1));

    // Count, trip by trip.
    let n = places.len();
    let mut departures = vec![0u32; n];
    let mut first = vec![i32::MAX; n];
    let mut last = vec![i32::MIN; n];
    let mut lines_at: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    let mut by_hour: HashMap<(usize, i32), u32> = HashMap::new();
    // Each stretch once, with the trips each way: from the first of the pair, and to it.
    type Stretch = ([u32; 2], BTreeSet<usize>);
    let mut stretches: HashMap<(usize, usize), Stretch> = HashMap::new();
    let mut route_trips = vec![0u32; routes.len()];
    let mut used = vec![false; n];
    // For each route and direction, how many trips use each shape, and the longest trip.
    let mut shapes_used: HashMap<(usize, String), HashMap<String, u32>> = HashMap::new();
    let mut longest: HashMap<(usize, String), Vec<usize>> = HashMap::new();
    let mut start = 0;
    while start < times.len() {
        let trip = times[start].0;
        let mut end = start;
        while end < times.len() && times[end].0 == trip {
            end += 1;
        }
        let stops = &times[start..end];
        let tr = &trips[trip as usize];
        let route = tr.route;
        let key = (route, tr.direction.clone());
        if !tr.shape.is_empty() {
            *shapes_used.entry(key.clone()).or_default().entry(tr.shape.clone()).or_default() += 1;
        }
        let sequence: Vec<usize> = stops.iter().map(|s| counted_at[s.2 as usize]).collect();
        if longest.get(&key).is_none_or(|l| l.len() < sequence.len()) {
            longest.insert(key, sequence.clone());
        }
        for s in stops {
            used[counted_at[s.2 as usize]] = true;
        }
        // Times missing between two given are put between them.
        let mut deps: Vec<i32> = stops.iter().map(|s| s.3).collect();
        fill_times(&mut deps);
        for &shift in &tr.shifts {
            let leaves = deps.first().map(|d| d + shift);
            if leaves.is_some_and(|d| d >= from && d < to) {
                route_trips[route] += 1;
            }
            for k in 0..stops.len().saturating_sub(1) {
                if deps[k] == i32::MIN {
                    continue;
                }
                let d = deps[k] + shift;
                if d < from || d >= to {
                    continue;
                }
                let at = sequence[k];
                if stops[k].4 {
                    departures[at] += 1;
                    first[at] = first[at].min(d);
                    last[at] = last[at].max(d);
                    lines_at[at].insert(route);
                    *by_hour.entry((at, d / 3600)).or_default() += 1;
                }
                let next = sequence[k + 1];
                if next != at {
                    let pair = if at < next { (at, next) } else { (next, at) };
                    let e = stretches.entry(pair).or_default();
                    e.0[usize::from(at > next)] += 1;
                    e.1.insert(route);
                }
            }
        }
        start = end;
        if ctx.stopped() {
            return err("Stopped.");
        }
    }

    let name_list = |set: &BTreeSet<usize>| {
        let mut names: Vec<String> = set.iter().map(|r| if routes[*r].short.is_empty() { routes[*r].long.clone() } else { routes[*r].short.clone() }).collect();
        // Numbers in the order of numbers, 2 before 10, and names after them.
        let number = |t: &str| t.trim().parse::<f64>().unwrap_or(f64::INFINITY);
        names.sort_by(|a, b| number(a).total_cmp(&number(b)).then_with(|| crate::nodes::alphabetical(a).cmp(&crate::nodes::alphabetical(b))));
        names.dedup();
        names.join(", ")
    };
    let mode_list = |set: &BTreeSet<usize>| {
        let mut m: Vec<&str> = set.iter().map(|r| routes[*r].mode).collect();
        m.sort();
        m.dedup();
        m.join(", ")
    };
    let per_hour = |count: u32| Value::Real((count as f64 / hours * 10.0).round() / 10.0);
    let minutes_between = |count: u32| if count == 0 { Value::Null } else { Value::Real((hours * 60.0 / count as f64 * 10.0).round() / 10.0) };
    let point =
        |i: usize| (places[i].lon.is_finite() && places[i].lat.is_finite()).then(|| geo::Geometry::Point(geo::Point::new(places[i].lon, places[i].lat)));

    // Stops: each place where trips stop, counted at.
    let mut stops_out = Table {
        fields: vec![
            Field::new("stop_id", FieldType::Text),
            Field::new("name", FieldType::Text),
            Field::new("departures", FieldType::Int),
            Field::new("per_hour", FieldType::Real),
            Field::new("minutes_between", FieldType::Real),
            Field::new("first", FieldType::Text),
            Field::new("last", FieldType::Text),
            Field::new("routes", FieldType::Text),
            Field::new("modes", FieldType::Text),
        ],
        crs: Some(4326),
        ..Default::default()
    };
    for i in 0..n {
        if !used[i] || (by_station && counted_at[i] != i) || kinds[i] == "2" || kinds[i] == "3" || kinds[i] == "4" {
            continue;
        }
        let d = departures[i];
        stops_out.features.push(Feature::new(
            vec![
                Value::Text(places[i].id.clone()),
                Value::Text(places[i].name.clone()),
                Value::Int(d as i64),
                per_hour(d),
                minutes_between(d),
                if d > 0 { Value::Text(clock(first[i])) } else { Value::Null },
                if d > 0 { Value::Text(clock(last[i])) } else { Value::Null },
                Value::Text(name_list(&lines_at[i])),
                Value::Text(mode_list(&lines_at[i])),
            ],
            point(i),
        ));
    }

    // Hours: the departures of each place hour by hour.
    let mut hours_out = Table {
        fields: vec![
            Field::new("stop_id", FieldType::Text),
            Field::new("name", FieldType::Text),
            Field::new("hour", FieldType::Int),
            Field::new("departures", FieldType::Int),
        ],
        crs: Some(4326),
        ..Default::default()
    };
    let mut hour_rows: Vec<(&(usize, i32), &u32)> = by_hour.iter().collect();
    hour_rows.sort_by_key(|(k, _)| (crate::nodes::alphabetical(&places[k.0].name), places[k.0].id.clone(), k.1));
    for ((i, h), c) in hour_rows {
        hours_out.features.push(Feature::new(
            vec![Value::Text(places[*i].id.clone()), Value::Text(places[*i].name.clone()), Value::Int(*h as i64), Value::Int(*c as i64)],
            point(*i),
        ));
    }

    // Stretches: between two places next to each other, both ways together.
    let mut stretch_out = Table {
        fields: vec![
            Field::new("from_id", FieldType::Text),
            Field::new("from_name", FieldType::Text),
            Field::new("to_id", FieldType::Text),
            Field::new("to_name", FieldType::Text),
            Field::new("trips", FieldType::Int),
            Field::new("one_way", FieldType::Int),
            Field::new("per_hour", FieldType::Real),
            Field::new("minutes_between", FieldType::Real),
            Field::new("routes", FieldType::Text),
            Field::new("modes", FieldType::Text),
        ],
        crs: Some(4326),
        ..Default::default()
    };
    let mut pairs: Vec<(&(usize, usize), &Stretch)> = stretches.iter().collect();
    pairs.sort_by(|a, b| (b.1 .0[0] + b.1 .0[1]).cmp(&(a.1 .0[0] + a.1 .0[1])).then(a.0.cmp(b.0)));
    for ((a, b), (ways, set)) in pairs {
        // The trips both ways, and how often in the busier way: a bus every quarter of an
        // hour each way is four an hour, not eight.
        let (count, one_way) = (ways[0] + ways[1], ways[0].max(ways[1]));
        let geom = match (point(*a), point(*b)) {
            (Some(geo::Geometry::Point(pa)), Some(geo::Geometry::Point(pb))) => Some(geo::Geometry::LineString(geo::LineString::from(vec![pa.0, pb.0]))),
            _ => None,
        };
        stretch_out.features.push(Feature::new(
            vec![
                Value::Text(places[*a].id.clone()),
                Value::Text(places[*a].name.clone()),
                Value::Text(places[*b].id.clone()),
                Value::Text(places[*b].name.clone()),
                Value::Int(count as i64),
                Value::Int(one_way as i64),
                per_hour(one_way),
                minutes_between(one_way),
                Value::Text(name_list(set)),
                Value::Text(mode_list(set)),
            ],
            geom,
        ));
    }

    // Routes: along the shape most trips each way use, or else from stop to stop.
    let mut wanted: HashSet<String> = HashSet::new();
    let mut chosen: HashMap<(usize, String), String> = HashMap::new();
    for (key, counts) in &shapes_used {
        if let Some((shape, _)) = counts.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))) {
            wanted.insert(shape.clone());
            chosen.insert(key.clone(), shape.clone());
        }
    }
    let mut shape_points: HashMap<String, Vec<(u32, geo::Coord<f64>)>> = HashMap::new();
    if !wanted.is_empty() {
        feed.with_csv("shapes.txt", |csv| {
            let (hid, hlat, hlon, hseq) = (
                csv.need("shape_id", "shapes.txt")?,
                csv.need("shape_pt_lat", "shapes.txt")?,
                csv.need("shape_pt_lon", "shapes.txt")?,
                csv.column("shape_pt_sequence"),
            );
            let mut k = 0u32;
            while csv.next(&mut row)? {
                k += 1;
                let id = cell(&row, Some(hid));
                if !wanted.contains(id) {
                    continue;
                }
                let (Ok(lat), Ok(lon)) = (cell(&row, Some(hlat)).parse::<f64>(), cell(&row, Some(hlon)).parse::<f64>()) else { continue };
                let seq = cell(&row, hseq).parse().unwrap_or(k);
                shape_points.entry(id.to_string()).or_default().push((seq, geo::Coord { x: lon, y: lat }));
            }
            Ok(())
        })?;
    }
    for pts in shape_points.values_mut() {
        pts.sort_by_key(|p| p.0);
    }
    let mut routes_out = Table {
        fields: vec![
            Field::new("route_id", FieldType::Text),
            Field::new("short_name", FieldType::Text),
            Field::new("long_name", FieldType::Text),
            Field::new("mode", FieldType::Text),
            Field::new("agency", FieldType::Text),
            Field::new("trips", FieldType::Int),
            Field::new("per_hour", FieldType::Real),
        ],
        crs: Some(4326),
        ..Default::default()
    };
    let mut keys: Vec<&(usize, String)> = longest.keys().collect();
    keys.sort();
    let mut lines_of: Vec<Vec<geo::LineString<f64>>> = vec![Vec::new(); routes.len()];
    for key in keys {
        let line: Vec<geo::Coord<f64>> = match chosen.get(key).and_then(|s| shape_points.get(s)) {
            Some(pts) if pts.len() >= 2 => pts.iter().map(|p| p.1).collect(),
            _ => longest[key].iter().filter_map(|i| point(*i)).filter_map(|g| if let geo::Geometry::Point(p) = g { Some(p.0) } else { None }).collect(),
        };
        if line.len() >= 2 {
            lines_of[key.0].push(geo::LineString::new(line));
        }
    }
    for (i, r) in routes.iter().enumerate() {
        if lines_of[i].is_empty() && route_trips[i] == 0 {
            continue;
        }
        let geom = match lines_of[i].len() {
            0 => None,
            1 => Some(geo::Geometry::LineString(lines_of[i][0].clone())),
            _ => Some(geo::Geometry::MultiLineString(geo::MultiLineString::new(lines_of[i].clone()))),
        };
        routes_out.features.push(Feature::new(
            vec![
                Value::Text(r.id.clone()),
                Value::Text(r.short.clone()),
                Value::Text(r.long.clone()),
                Value::Text(r.mode.to_string()),
                Value::Text(r.agency.clone()),
                Value::Int(route_trips[i] as i64),
                per_hour(route_trips[i]),
            ],
            geom,
        ));
    }
    ctx.notes.info(format!(
        "{}: {} trips run, {} stop times read, {} places with departures between {} and {}",
        date,
        fmt_count(trips.iter().map(|t| t.shifts.iter().filter(|s| **s == 0).count() as u64).sum::<u64>()),
        fmt_count(lines),
        fmt_count(departures.iter().filter(|d| **d > 0).count() as u64),
        clock(from),
        clock(to)
    ));
    Ok(vec![("Stops".into(), stops_out), ("Hours".into(), hours_out), ("Stretches".into(), stretch_out), ("Routes".into(), routes_out)])
}

fn fmt_gtfs_date(d: u32) -> String {
    format!("{}-{:02}-{:02}", d / 10000, d / 100 % 100, d % 100)
}

/// Times missing within a trip, as GTFS allows between timepoints, put evenly between the
/// times given before and after. Missing at the ends they stay missing.
fn fill_times(t: &mut [i32]) {
    let given: Vec<usize> = (0..t.len()).filter(|i| t[*i] != i32::MIN).collect();
    for w in given.windows(2) {
        let (a, b) = (w[0], w[1]);
        for k in a + 1..b {
            t[k] = t[a] + ((t[b] - t[a]) as f64 * (k - a) as f64 / (b - a) as f64).round() as i32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small feed: two stations with two platforms each and a stop, a bus every 30 minutes
    /// in the morning and a tram twice, one trip of the day before past midnight, a holiday
    /// taken away by calendar_dates, and a shape for the bus.
    pub(crate) fn write_feed(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        let files = [
            ("agency.txt", "agency_id,agency_name,agency_url,agency_timezone\nA,Made-up Transit,https://example.org,Europe/Stockholm\n"),
            (
                "stops.txt",
                "\u{feff}stop_id,stop_name,stop_lat,stop_lon,location_type,parent_station\nS1,North,58.40,13.85,1,\nS1a,North,58.4001,13.8501,0,S1\nS1b,North,58.4002,13.8502,0,S1\nS2,\"Market, square\",58.39,13.86,1,\nS2a,\"Market, square\",58.3901,13.8601,0,S2\nS3,South,58.38,13.87,0,\n",
            ),
            ("routes.txt", "route_id,agency_id,route_short_name,route_long_name,route_type\nR1,A,1,North – South,700\nR2,A,T,Tram,900\n"),
            ("calendar.txt", "service_id,monday,tuesday,wednesday,thursday,friday,saturday,sunday,start_date,end_date\nWD,1,1,1,1,1,0,0,20261101,20261231\nNIGHT,1,1,1,1,1,1,1,20261101,20261231\n"),
            ("calendar_dates.txt", "service_id,date,exception_type\nWD,20261111,2\n"),
            ("shapes.txt", "shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\nSH1,58.40,13.85,1\nSH1,58.395,13.856,2\nSH1,58.39,13.86,3\nSH1,58.38,13.87,4\n"),
        ];
        for (f, t) in files {
            std::fs::write(dir.join(f), t).unwrap();
        }
        let mut trips = String::from("route_id,service_id,trip_id,shape_id,direction_id\n");
        let mut times = String::from("trip_id,arrival_time,departure_time,stop_id,stop_sequence,pickup_type\n");
        // The bus: 07:00, 07:30 … 08:30 from North, platforms a and b by turns, via Market to South.
        for k in 0..4 {
            let id = format!("B{}", k);
            trips += &format!("R1,WD,{},SH1,0\n", id);
            let t0 = 7 * 60 + 30 * k;
            let hm = |m: i32| format!("{:02}:{:02}:00", m / 60, m % 60);
            let platform = if k % 2 == 0 { "S1a" } else { "S1b" };
            times += &format!("{},{},{},{},1,0\n{},,,S2a,2,0\n{},{},{},S3,3,0\n", id, hm(t0), hm(t0), platform, id, id, hm(t0 + 10), hm(t0 + 10));
        }
        // The tram, quoted and with a line break in a quoted field that does not matter.
        trips += "R2,WD,T1,,1\nR2,WD,T2,,1\n";
        times += "T1,08:00:00,08:00:00,S3,1,0\nT1,08:05:00,08:05:00,S2a,2,0\nT2,\"12:00:00\",\"12:00:00\",S3,1,0\nT2,12:05:00,12:05:00,S2a,2,0\n";
        // A night bus of the day before at 24:30, that is 00:30 of the day.
        trips += "R1,NIGHT,N1,,0\n";
        times += "N1,24:30:00,24:30:00,S1a,1,0\nN1,24:40:00,24:40:00,S3,2,1\n";
        std::fs::write(dir.join("trips.txt"), trips).unwrap();
        std::fs::write(dir.join("stop_times.txt"), times).unwrap();
    }

    fn run(dir: &Path, params: &[(&str, &str)]) -> (Outputs, crate::io::Notes) {
        let mut all: Vec<(&str, String)> = vec![("path", dir.to_string_lossy().to_string())];
        all.extend(params.iter().map(|(k, v)| (*k, v.to_string())));
        let refs: Vec<(&str, &str)> = all.iter().map(|(k, v)| (*k, v.as_str())).collect();
        crate::nodes::run_for_test("GtfsDepartures", &refs, vec![]).unwrap()
    }

    fn rows(t: &Table, cols: &[&str]) -> Vec<Vec<String>> {
        let idx: Vec<usize> = cols.iter().map(|c| t.field_index(c).unwrap()).collect();
        t.features.iter().map(|f| idx.iter().map(|i| f.attrs[*i].to_text()).collect()).collect()
    }

    fn port<'a>(out: &'a Outputs, name: &str) -> &'a Table {
        &out.iter().find(|o| o.0 == name).unwrap().1
    }

    #[test]
    fn departures_are_counted_at_stations_within_the_hours_of_a_day() {
        let dir = std::env::temp_dir().join(format!("og-gtfs-{}", std::process::id()));
        write_feed(&dir);
        // A Tuesday, 07:00–09:00: four buses from North, at both platforms together.
        let (out, notes) = run(&dir, &[("date", "2026-11-10"), ("from", "07:00"), ("to", "09:00")]);
        assert!(notes.warnings.is_empty(), "{:?}", notes.warnings);
        let stops = port(&out, "Stops");
        assert_eq!(
            rows(stops, &["stop_id", "name", "departures", "per_hour", "minutes_between", "first", "last", "routes", "modes"]),
            [
                ["S1", "North", "4", "2", "30", "07:00", "08:30", "1", "bus"],
                // Market has no times of its own: halfway between North and South.
                ["S2", "Market, square", "4", "2", "30", "07:05", "08:35", "1", "bus"],
                ["S3", "South", "1", "0.5", "120", "08:00", "08:00", "T", "tram"],
            ]
            .map(|r| r.map(str::to_string).to_vec())
        );
        let hours = port(&out, "Hours");
        assert_eq!(
            rows(hours, &["stop_id", "hour", "departures"])[..2],
            [["S2", "7", "2"].map(str::to_string).to_vec(), ["S2", "8", "2"].map(str::to_string).to_vec()]
        );
        // North–Market four times, Market–South four times by bus and once by tram.
        let stretches = port(&out, "Stretches");
        assert_eq!(
            rows(stretches, &["from_id", "to_id", "trips", "one_way", "per_hour", "routes", "modes"]),
            [["S2", "S3", "5", "4", "2", "1, T", "bus, tram"], ["S1", "S2", "4", "4", "2", "1", "bus"]].map(|r| r.map(str::to_string).to_vec())
        );
        assert!(matches!(stretches.features[0].geom, Some(geo::Geometry::LineString(_))));
        // The bus follows its shape; the tram goes from stop to stop.
        let routes = port(&out, "Routes");
        assert_eq!(
            rows(routes, &["route_id", "mode", "agency", "trips"]),
            [["R1", "bus", "Made-up Transit", "4"], ["R2", "tram", "Made-up Transit", "1"]].map(|r| r.map(str::to_string).to_vec())
        );
        match &routes.features[0].geom {
            Some(geo::Geometry::LineString(l)) => assert_eq!(l.0.len(), 4),
            g => panic!("{:?}", g),
        }
        // Each platform by itself; only buses.
        let (out, _) = run(&dir, &[("date", "2026-11-10"), ("from", "07:00"), ("to", "09:00"), ("by", "stop"), ("modes", "bus")]);
        let stops = port(&out, "Stops");
        assert_eq!(rows(stops, &["stop_id", "departures"])[..2], [["S1a", "2"].map(str::to_string).to_vec(), ["S1b", "2"].map(str::to_string).to_vec()]);
        assert!(rows(stops, &["modes"]).iter().all(|m| m[0] != "tram"));
        // After midnight: the night bus of the day before, which lets no one off at South.
        let (out, _) = run(&dir, &[("date", "2026-11-10"), ("from", "00:00"), ("to", "01:00")]);
        assert_eq!(rows(port(&out, "Stops"), &["stop_id", "departures", "first"])[0], ["S1", "1", "00:30"].map(str::to_string).to_vec());
        // A day taken away: nothing of the weekday service runs, and the run says so.
        let (out, notes) = run(&dir, &[("date", "2026-11-11"), ("from", "07:00"), ("to", "09:00")]);
        assert!(rows(port(&out, "Stops"), &["departures"]).iter().all(|d| d[0] == "0"));
        assert!(notes.warnings.is_empty(), "the night service runs: {:?}", notes.warnings);
        let (_, notes) = run(&dir, &[("date", "2027-03-01")]);
        assert!(notes.warnings.iter().any(|w| w.contains("2026-11-01 to 2026-12-31")), "{:?}", notes.warnings);
        // The same from a zip, with the files in a folder of their own.
        let zip_path = dir.with_extension("zip");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            for f in ["agency.txt", "stops.txt", "routes.txt", "calendar.txt", "calendar_dates.txt", "shapes.txt", "trips.txt", "stop_times.txt"] {
                z.start_file(format!("feed/{}", f), zip::write::SimpleFileOptions::default()).unwrap();
                std::io::Write::write_all(&mut z, &std::fs::read(dir.join(f)).unwrap()).unwrap();
            }
            z.finish().unwrap();
        }
        let (out, _) = run(&zip_path, &[("date", "2026-11-10"), ("from", "07:00"), ("to", "09:00")]);
        assert_eq!(port(&out, "Stops").features.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&zip_path);
    }

    #[test]
    fn quoted_fields_and_times_past_midnight_are_read() {
        let mut r: Box<dyn BufRead> = Box::new(std::io::Cursor::new("a,\"b, c\",\"say \"\"hi\"\"\",\"two\r\nlines\"\r\nnext,row\n".as_bytes().to_vec()));
        let (mut line, mut row) = (String::new(), Vec::new());
        assert!(read_record(&mut r, &mut line, &mut row).unwrap());
        assert_eq!(row, ["a", "b, c", "say \"hi\"", "two\nlines"]);
        assert!(read_record(&mut r, &mut line, &mut row).unwrap());
        assert_eq!(row, ["next", "row"]);
        assert!(!read_record(&mut r, &mut line, &mut row).unwrap());
        assert_eq!(seconds("25:10:00"), Some(90_600));
        assert_eq!(seconds(" 7:05:30"), Some(25_530));
        assert_eq!(seconds(""), None);
        let mut t = [100, i32::MIN, i32::MIN, 400, i32::MIN];
        fill_times(&mut t);
        assert_eq!(t, [100, 200, 300, 400, i32::MIN]);
        assert_eq!(mode_of(700), "bus");
        assert_eq!(mode_of(2), "rail");
        assert_eq!(mode_of(401), "metro");
    }
}

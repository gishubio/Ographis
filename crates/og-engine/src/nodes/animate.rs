//! Animate positions: where each vehicle or ship is at each moment of a stretch of time, from
//! the positions it was seen at, as frames to play: points that point the way they go, for
//! Draw map to draw as arrows or icons, or simple 3D shapes of buses, trams, trains and ships
//! for Render 3D scene. Both draw one picture a frame with *Frames by*, to write as GIF or MP4.

use super::*;
use crate::live;
use crate::mesh::{Material, Mesh, Tri, NONE};
use crate::model::{err, fmt_count, Feature, Field, FieldType, GbError, Result, Table, Value};
use geo::{Coord, Geometry, LineString, Point, Polygon};
use std::collections::BTreeMap;

const LOOKS: &[(&str, &str)] = &[
    ("points", "Points that point the way they go: arrows or icons in Draw map"),
    ("shapes", "Simple 3D shapes: buses, trams, trains and ships, for Render 3D scene"),
];

const SHAPES: &[(&str, &str)] =
    &[("auto", "By what each is"), ("bus", "Bus"), ("tram", "Tram"), ("train", "Train"), ("ship", "Ship"), ("car", "Car"), ("arrow", "Arrow")];

const ANIMATE_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "id", label: "Who", kind: ParamKind::Attribute("Positions"), default: "id", hint: "What tells the vehicles or ships apart, such as id or mmsi" },
    ParamSpec {
        key: "time",
        label: "When",
        kind: ParamKind::Attribute("Positions"),
        default: "time",
        hint: "When each position was taken: ISO 8601 such as 2026-12-04T09:15:00Z, or seconds since 1970",
    },
    ParamSpec { key: "from", label: "From", kind: ParamKind::Text, default: "", hint: "The first moment, such as 2026-12-04 10:00 in local time. Empty: the first position" },
    ParamSpec { key: "to", label: "To", kind: ParamKind::Text, default: "", hint: "The last moment. Empty: the last position" },
    ParamSpec { key: "frames", label: "Frames", kind: ParamKind::Text, default: "120", hint: "How many moments to show, evenly spread from the first to the last. 10 frames a second gives 12 seconds" },
    ParamSpec {
        key: "gap",
        label: "Gone after",
        kind: ParamKind::Text,
        default: "5",
        hint: "Minutes without a position. A vehicle is moved smoothly between its positions and kept where it was last seen for so long; beyond it, it is not shown",
    },
    ParamSpec { key: "trail", label: "Trail", kind: ParamKind::Text, default: "60", hint: "Seconds of the way behind each, as lines on Trails. 0: none" },
    ParamSpec { key: "look", label: "As", kind: ParamKind::Choice(LOOKS), default: "points", hint: "Points to draw on a map, or 3D shapes to render" },
    ParamSpec { key: "shape", label: "Shape", kind: ParamKind::Choice(SHAPES), default: "auto", hint: "3D shapes: one for all, or by what each is, as the attribute below tells" },
    ParamSpec {
        key: "kind",
        label: "What each is",
        kind: ParamKind::Attribute("Positions"),
        default: "",
        hint: "An attribute that tells, such as kind of AIS, line.transportMode of Västtrafik or route_type of GTFS: bus, tram, train, ferry or the kind of a ship. Empty: found by its name",
    },
    ParamSpec { key: "size", label: "Larger by", kind: ParamKind::Text, default: "1", hint: "3D shapes: times their size, so that they are seen from afar. Ships take their length and width from AIS" },
    ParamSpec {
        key: "crs",
        label: "Coordinate system",
        kind: ParamKind::Crs,
        default: "",
        hint: "In metres, for the shapes and the movement. Empty: positions in degrees are put in SWEREF 99 TM in Sweden, and in their UTM zone elsewhere",
    },
];

/// What a vehicle is, for its shape and size.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Bus,
    Tram,
    Train,
    Ship,
    Car,
    Arrow,
}

fn kind_of_text(s: &str) -> Option<Kind> {
    let l = s.to_lowercase();
    if let Ok(n) = l.trim().parse::<i64>() {
        // route_type of GTFS, and its extended types.
        return Some(match n {
            0 | 5 | 900..=999 => Kind::Tram,
            1 | 2 | 12 | 100..=199 | 400..=499 => Kind::Train,
            3 | 11 | 700..=799 | 200..=299 => Kind::Bus,
            4 | 1000..=1299 => Kind::Ship,
            _ => return None,
        });
    }
    let has = |w: &[&str]| w.iter().any(|x| l.contains(x));
    if has(&["tram", "spårvagn", "light rail", "streetcar"]) {
        Some(Kind::Tram)
    } else if has(&["train", "tåg", "rail", "metro", "subway", "tunnelbana"]) {
        Some(Kind::Train)
    } else if has(&["bus", "coach"]) {
        Some(Kind::Bus)
    } else if has(&[
        "ferry",
        "färja",
        "boat",
        "båt",
        "ship",
        "passenger",
        "cargo",
        "tanker",
        "fishing",
        "sailing",
        "pleasure",
        "tug",
        "pilot",
        "rescue",
        "high speed",
        "dredger",
        "military",
        "diving",
        "law",
        "medical",
        "port tender",
        "vessel",
    ]) {
        Some(Kind::Ship)
    } else if has(&["car", "bil", "taxi", "van"]) {
        Some(Kind::Car)
    } else {
        None
    }
}

/// Length, width and height in metres of a kind, as most are.
fn size_of(k: Kind) -> (f64, f64, f64) {
    match k {
        Kind::Bus => (12.0, 2.55, 3.1),
        Kind::Tram => (30.0, 2.65, 3.5),
        Kind::Train => (60.0, 3.1, 4.0),
        Kind::Ship => (30.0, 8.0, 0.0),
        Kind::Car => (4.6, 1.85, 1.5),
        Kind::Arrow => (10.0, 6.0, 1.5),
    }
}

/// A coordinate system in metres for positions in degrees: SWEREF 99 TM in Sweden, else the
/// UTM zone of the middle.
fn metric_crs(lon: f64, lat: f64) -> u32 {
    if (10.0..=24.5).contains(&lon) && (55.0..=69.5).contains(&lat) {
        3006
    } else {
        let zone = (((lon + 180.0) / 6.0).floor() as i64).clamp(0, 59) as u32 + 1;
        if lat >= 0.0 {
            32600 + zone
        } else {
            32700 + zone
        }
    }
}

/// The middle meridian and false northing of SWEREF 99 TM and the UTM zones.
fn tm_of(code: u32) -> Option<(f64, f64)> {
    match code {
        3006 => Some((15.0, 0.0)),
        32601..=32660 => Some(((code - 32600) as f64 * 6.0 - 183.0, 0.0)),
        32701..=32760 => Some(((code - 32700) as f64 * 6.0 - 183.0, 10_000_000.0)),
        _ => None,
    }
}

/// Degrees to metres in Transverse Mercator on GRS 80, scale 0.9996 and false easting
/// 500 000, by the Gauss-Krüger formulas of Lantmäteriet: within a millimetre.
fn tm_forward(lon: f64, lat: f64, lon0: f64, false_north: f64) -> (f64, f64) {
    let a: f64 = 6_378_137.0;
    let f: f64 = 1.0 / 298.257_222_101;
    let k0 = 0.9996;
    let e2 = f * (2.0 - f);
    let n = f / (2.0 - f);
    let ah = a / (1.0 + n) * (1.0 + n * n / 4.0 + n.powi(4) / 64.0);
    let (aa, bb, cc, dd) = (e2, (5.0 * e2 * e2 - e2.powi(3)) / 6.0, (104.0 * e2.powi(3) - 45.0 * e2.powi(4)) / 120.0, 1237.0 * e2.powi(4) / 1260.0);
    let (phi, lam) = (lat.to_radians(), (lon - lon0).to_radians());
    let s2 = phi.sin().powi(2);
    let phi_s = phi - phi.sin() * phi.cos() * (aa + bb * s2 + cc * s2 * s2 + dd * s2.powi(3));
    let xi = (phi_s.tan() / lam.cos()).atan();
    let eta = (phi_s.cos() * lam.sin()).atanh();
    let b1 = n / 2.0 - 2.0 * n * n / 3.0 + 5.0 * n.powi(3) / 16.0 + 41.0 * n.powi(4) / 180.0;
    let b2 = 13.0 * n * n / 48.0 - 3.0 * n.powi(3) / 5.0 + 557.0 * n.powi(4) / 1440.0;
    let b3 = 61.0 * n.powi(3) / 240.0 - 103.0 * n.powi(4) / 140.0;
    let b4 = 49561.0 * n.powi(4) / 161280.0;
    let x = k0
        * ah
        * (xi
            + b1 * (2.0 * xi).sin() * (2.0 * eta).cosh()
            + b2 * (4.0 * xi).sin() * (4.0 * eta).cosh()
            + b3 * (6.0 * xi).sin() * (6.0 * eta).cosh()
            + b4 * (8.0 * xi).sin() * (8.0 * eta).cosh());
    let y = k0
        * ah
        * (eta
            + b1 * (2.0 * xi).cos() * (2.0 * eta).sinh()
            + b2 * (4.0 * xi).cos() * (4.0 * eta).sinh()
            + b3 * (6.0 * xi).cos() * (6.0 * eta).sinh()
            + b4 * (8.0 * xi).cos() * (8.0 * eta).sinh());
    (500_000.0 + y, false_north + x)
}

/// A position of one, where it was seen.
#[derive(Clone, Copy)]
struct Seen {
    t: f64,
    at: Coord<f64>,
    z: f64,
    heading: Option<f64>,
    speed: Option<f64>,
    row: usize,
}

/// Where one is at a moment: interpolated between two positions, or held at the last.
struct State {
    at: Coord<f64>,
    z: f64,
    heading: Option<f64>,
    speed: Option<f64>,
    row: usize,
}

fn bearing(a: Coord<f64>, b: Coord<f64>) -> Option<f64> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    (dx.hypot(dy) > 0.5).then(|| (dx.atan2(dy).to_degrees() + 360.0) % 360.0)
}

/// The shortest way between two headings, a part of the way along.
fn turn(a: f64, b: f64, f: f64) -> f64 {
    let d = ((b - a + 540.0) % 360.0) - 180.0;
    (a + d * f + 360.0) % 360.0
}

fn state_at(track: &[Seen], t: f64, gap: f64) -> Option<State> {
    let k = track.partition_point(|s| s.t <= t);
    if k == 0 {
        return None;
    }
    let a = &track[k - 1];
    match track.get(k) {
        Some(b) if b.t - a.t <= gap && b.t > a.t => {
            let f = (t - a.t) / (b.t - a.t);
            let at = Coord { x: a.at.x + (b.at.x - a.at.x) * f, y: a.at.y + (b.at.y - a.at.y) * f };
            // The way it goes: as it says, turning towards where it says next, or else the
            // way it moves.
            let heading = match (a.heading, b.heading) {
                (Some(h1), Some(h2)) => Some(turn(h1, h2, f)),
                (Some(h), None) | (None, Some(h)) => bearing(a.at, b.at).or(Some(h)),
                (None, None) => bearing(a.at, b.at).or_else(|| last_bearing(track, k - 1)),
            };
            let speed = match (a.speed, b.speed) {
                (Some(s1), Some(s2)) => Some(s1 + (s2 - s1) * f),
                (s, _) => s.or_else(|| Some(((b.at.x - a.at.x).hypot(b.at.y - a.at.y)) / (b.t - a.t))),
            };
            Some(State { at, z: a.z + (b.z - a.z) * f, heading, speed, row: a.row })
        }
        _ if t - a.t <= gap => Some(State { at: a.at, z: a.z, heading: a.heading.or_else(|| last_bearing(track, k - 1)), speed: a.speed, row: a.row }),
        _ => None,
    }
}

/// The way it went last, up to a position.
fn last_bearing(track: &[Seen], k: usize) -> Option<f64> {
    (1..=k).rev().find_map(|j| bearing(track[j - 1].at, track[j].at))
}

// ---------- Shapes ----------

/// An outline seen from above, forward along +y, from the back at -l/2 to the front at +l/2.
fn outline(k: Kind, l: f64, w: f64) -> Vec<(f64, f64)> {
    let (hl, hw) = (l / 2.0, w / 2.0);
    match k {
        Kind::Ship => {
            let bow = hl - (l * 0.22).min(w * 2.2);
            vec![
                (-hw * 0.9, -hl),
                (hw * 0.9, -hl),
                (hw, -hl + l * 0.08),
                (hw, bow),
                (hw * 0.45, hl - l * 0.04),
                (0.0, hl),
                (-hw * 0.45, hl - l * 0.04),
                (-hw, bow),
                (-hw, -hl + l * 0.08),
            ]
        }
        Kind::Arrow => vec![(0.0, hl), (hw, -hl), (0.0, -hl * 0.4), (-hw, -hl)],
        _ => {
            // A box with the corners at the front cut off a little.
            let c = (w * 0.18).min(l * 0.1);
            vec![(-hw, -hl), (hw, -hl), (hw, hl - c), (hw - c, hl), (-hw + c, hl), (-hw, hl - c)]
        }
    }
}

/// Builds the 3D shapes, one object per feature.
struct Builder {
    mesh: Mesh,
}

const BODY: [[f32; 3]; 6] = [[0.02, 0.38, 0.68], [0.86, 0.87, 0.88], [0.52, 0.2, 0.5], [0.93, 0.92, 0.9], [0.78, 0.55, 0.12], [0.95, 0.42, 0.08]];

impl Builder {
    fn new() -> Builder {
        let m = |name: &str, c: [f32; 3], shine: f32| Material { name: name.into(), diffuse: c, specular: [shine; 3], shininess: 40.0, ..Default::default() };
        let mats = vec![
            m("bus", BODY[0], 0.15),
            m("tram", BODY[1], 0.15),
            m("train", BODY[2], 0.15),
            m("ship", BODY[3], 0.1),
            m("car", BODY[4], 0.2),
            m("arrow", BODY[5], 0.05),
            m("glass", [0.06, 0.08, 0.1], 0.6),
            m("hull", [0.1, 0.14, 0.22], 0.05),
            m("stripe", [0.02, 0.38, 0.68], 0.1),
        ];
        Builder { mesh: Mesh { materials: mats, ..Default::default() } }
    }

    fn material(k: Kind) -> u32 {
        match k {
            Kind::Bus => 0,
            Kind::Tram => 1,
            Kind::Train => 2,
            Kind::Ship => 3,
            Kind::Car => 4,
            Kind::Arrow => 5,
        }
    }

    /// An upright prism of an outline (convex, anticlockwise) from z0 to z1, with a top.
    fn prism(&mut self, pts: &[[f64; 2]], z0: f64, z1: f64, material: u32, object: u32) {
        let m = &mut self.mesh;
        let n = pts.len();
        for k in 0..n {
            let (a, b) = (pts[k], pts[(k + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = dx.hypot(dy);
            if len < 1e-9 {
                continue;
            }
            let ni = m.normals.len() as u32;
            m.normals.push([(dy / len) as f32, (-dx / len) as f32, 0.0]);
            let v = m.positions.len() as u32;
            m.positions.extend_from_slice(&[[a[0], a[1], z0], [b[0], b[1], z0], [b[0], b[1], z1], [a[0], a[1], z1]]);
            m.tris.push(Tri { v: [v, v + 1, v + 2], n: [ni; 3], t: [NONE; 3], material, object });
            m.tris.push(Tri { v: [v, v + 2, v + 3], n: [ni; 3], t: [NONE; 3], material, object });
        }
        let ni = m.normals.len() as u32;
        m.normals.push([0.0, 0.0, 1.0]);
        let v = m.positions.len() as u32;
        m.positions.extend(pts.iter().map(|p| [p[0], p[1], z1]));
        for k in 1..n.saturating_sub(1) {
            m.tris.push(Tri { v: [v, v + k as u32, v + k as u32 + 1], n: [ni; 3], t: [NONE; 3], material, object });
        }
    }

    /// One vehicle or ship at a place, facing a way.
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, k: Kind, at: Coord<f64>, z: f64, heading: f64, l: f64, w: f64, h: f64, object: u32) {
        let (s, c) = heading.to_radians().sin_cos();
        let place = |o: &[(f64, f64)]| -> Vec<[f64; 2]> { o.iter().map(|(x, y)| [at.x + x * c + y * s, at.y - x * s + y * c]).collect() };
        let body = Self::material(k);
        match k {
            Kind::Ship => {
                // A hull, a deck and a house with a bridge towards the stern.
                let hull_h = (l * 0.06).clamp(0.6, 9.0);
                self.prism(&place(&outline(k, l, w)), z - hull_h * 0.3, z + hull_h * 0.7, 7, object);
                if l >= 8.0 {
                    let (hl, hw) = (l * 0.28, w * 0.7);
                    let back = -l / 2.0 + l * 0.12;
                    let house: Vec<(f64, f64)> = vec![(-hw / 2.0, back), (hw / 2.0, back), (hw / 2.0, back + hl), (-hw / 2.0, back + hl)];
                    let top = z + hull_h * 0.7;
                    let storey = (l * 0.035).clamp(1.5, 3.2);
                    self.prism(&place(&house), top, top + storey * 1.4, body, object);
                    let bridge: Vec<(f64, f64)> = house.iter().map(|(x, y)| (x * 0.92, back + (y - back) * 0.6 + hl * 0.4)).collect();
                    self.prism(&place(&bridge), top + storey * 1.4, top + storey * 1.95, 6, object);
                    self.prism(&place(&bridge), top + storey * 1.95, top + storey * 2.15, body, object);
                } else {
                    // A small boat: a low cabin.
                    let cabin: Vec<(f64, f64)> = vec![(-w * 0.3, -l * 0.25), (w * 0.3, -l * 0.25), (w * 0.3, l * 0.1), (-w * 0.3, l * 0.1)];
                    self.prism(&place(&cabin), z + hull_h * 0.7, z + hull_h * 0.7 + 1.2, body, object);
                }
            }
            Kind::Arrow => self.prism(&place(&outline(k, l, w)), z, z + h, body, object),
            _ => {
                // The body, a band of windows, and the roof; trams and trains with a stripe.
                let o = place(&outline(k, l, w));
                let (low, high) = (h * if k == Kind::Car { 0.5 } else { 0.38 }, h * 0.82);
                self.prism(&o, z + 0.3, z + low, body, object);
                if matches!(k, Kind::Tram | Kind::Train) {
                    self.prism(&o, z + low, z + low + h * 0.06, 8, object);
                    self.prism(&o, z + low + h * 0.06, z + high, 6, object);
                } else {
                    self.prism(&o, z + low, z + high, 6, object);
                }
                let roof: Vec<(f64, f64)> = outline(k, l, w).iter().map(|(x, y)| (x * 0.97, y * 0.99)).collect();
                self.prism(&place(&roof), z + high, z + h, body, object);
            }
        }
    }
}

fn num(p: &P, key: &str, what: &str) -> Result<Option<f64>> {
    match p.get(key).filter(|s| !s.trim().is_empty()) {
        None => Ok(None),
        Some(s) => s.trim().replace(',', ".").parse::<f64>().map(Some).map_err(|_| GbError(format!("{} should be a number, not {}.", what, s))),
    }
}

fn run_animate(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let t = input(inp, "Positions");
    if t.is_empty() {
        return err("No positions came in. Connect positions with a time, such as from Collect positions.");
    }
    let ti = t.need_field(&p.get("time").unwrap_or_else(|| "time".into()))?;
    let ii = match p.get("id").filter(|s| !s.trim().is_empty()) {
        Some(a) => Some(t.need_field(&a)?),
        None => None,
    };
    let frames = num(p, "frames", "Frames")?.unwrap_or(120.0).clamp(1.0, 5000.0) as usize;
    let gap = num(p, "gap", "Gone after")?.unwrap_or(5.0).max(0.0) * 60.0;
    let trail = num(p, "trail", "Trail")?.unwrap_or(0.0).max(0.0);
    let grow = num(p, "size", "Larger by")?.unwrap_or(1.0).clamp(0.01, 1000.0);
    let shapes = p.get("look").as_deref() == Some("shapes");
    // Where they are, in metres.
    let geographic = ctx.geographic(t.crs).unwrap_or(false);
    let mut xs = Vec::with_capacity(t.len());
    let mut ys = Vec::with_capacity(t.len());
    let mut zs = Vec::with_capacity(t.len());
    for f in &t.features {
        let c = match &f.geom {
            Some(Geometry::Point(pt)) => Some(pt.0),
            Some(g) => {
                use geo::Centroid;
                g.centroid().map(|c| c.0)
            }
            None => None,
        };
        xs.push(c.map_or(f64::NAN, |c| c.x));
        ys.push(c.map_or(f64::NAN, |c| c.y));
        zs.push(f.z.as_ref().and_then(|z| z.first().copied()).unwrap_or(0.0));
    }
    let mut crs = t.crs;
    if geographic {
        let n = xs.iter().filter(|x| x.is_finite()).count().max(1) as f64;
        let (mx, my) = (xs.iter().filter(|x| x.is_finite()).sum::<f64>() / n, ys.iter().filter(|y| y.is_finite()).sum::<f64>() / n);
        let to = match p.get("crs").filter(|c| !c.trim().is_empty()) {
            Some(c) => crate::model::parse_crs(&c)?,
            None => metric_crs(mx, my),
        };
        match (ctx.backend, tm_of(to)) {
            (Some(b), _) => b.transform(t.crs.unwrap_or(4326), to, &mut xs, &mut ys)?,
            // Without GDAL: SWEREF 99 TM and UTM, as Lantmäteriet gives the formulas.
            (None, Some((lon0, false_north))) => {
                for (x, y) in xs.iter_mut().zip(ys.iter_mut()) {
                    if x.is_finite() && y.is_finite() {
                        let (e, n) = tm_forward(*x, *y, lon0, false_north);
                        *x = e;
                        *y = n;
                    }
                }
            }
            (None, None) => return err("Moving the positions to metres needs the GDAL support, which is not loaded."),
        }
        crs = Some(to);
        ctx.notes.info(format!("in EPSG:{}", to));
    } else if let Some(c) = p.get("crs").filter(|c| !c.trim().is_empty()) {
        let to = crate::model::parse_crs(&c)?;
        if Some(to) != t.crs {
            let b = ctx.backend("Moving the positions")?;
            b.transform(t.crs.ok_or_else(|| GbError("The positions have no coordinate system to move them from.".into()))?, to, &mut xs, &mut ys)?;
            crs = Some(to);
        }
    }
    let field = |names: &[&str]| names.iter().find_map(|n| t.fields.iter().position(|f| f.name.eq_ignore_ascii_case(n)));
    let hi = field(&["heading", "bearing"]);
    let ci = field(&["course", "cog"]);
    let si = field(&["speed", "sog"]);
    let ki = match p.get("kind").filter(|s| !s.trim().is_empty()) {
        Some(a) => Some(t.need_field(&a)?),
        None => field(&["kind", "line.transportMode", "transportMode", "transport_mode", "mode", "vehicle_type", "route_type", "type"]),
    };
    let li = field(&["length"]);
    let wi = field(&["width"]);
    let ships = field(&["mmsi"]).is_some();
    // Each one's positions, in time.
    let mut tracks: BTreeMap<String, Vec<Seen>> = BTreeMap::new();
    let mut untimed = 0usize;
    for (row, f) in t.features.iter().enumerate() {
        let Some(when) = crate::expr::seconds_of(&f.attrs[ti]).or_else(|| live::parse_time(&f.attrs[ti].to_text())) else {
            untimed += 1;
            continue;
        };
        if !xs[row].is_finite() || !ys[row].is_finite() {
            continue;
        }
        let who = ii.map(|i| f.attrs[i].to_text()).unwrap_or_default();
        let heading = hi.and_then(|i| f.attrs[i].as_f64()).or_else(|| ci.and_then(|i| f.attrs[i].as_f64())).filter(|h| (0.0..360.0).contains(h));
        let speed = si.and_then(|i| f.attrs[i].as_f64());
        // A heading in degrees is turned to grid north of the map, roughly.
        tracks.entry(who).or_default().push(Seen { t: when, at: Coord { x: xs[row], y: ys[row] }, z: zs[row], heading, speed, row });
    }
    if untimed > 0 {
        ctx.notes.warn(format!("{} positions have no time that can be read, and were left out.", fmt_count(untimed as u64)));
    }
    for tr in tracks.values_mut() {
        tr.sort_by(|a, b| a.t.total_cmp(&b.t));
    }
    let first = tracks.values().filter_map(|t| t.first()).map(|s| s.t).fold(f64::INFINITY, f64::min);
    let last = tracks.values().filter_map(|t| t.last()).map(|s| s.t).fold(f64::NEG_INFINITY, f64::max);
    if !first.is_finite() {
        return err("None of the positions has both a place and a time.");
    }
    let from = match p.get("from").filter(|s| !s.trim().is_empty()) {
        Some(s) => live::parse_time(&s).ok_or_else(|| GbError(format!("From: {} is not a time that can be read.", s)))?,
        None => first,
    };
    let to = match p.get("to").filter(|s| !s.trim().is_empty()) {
        Some(s) => live::parse_time(&s).ok_or_else(|| GbError(format!("To: {} is not a time that can be read.", s)))?,
        None => last,
    };
    if to < from {
        return err("To is before From.");
    }
    let step = if frames > 1 { (to - from) / (frames - 1) as f64 } else { 0.0 };
    // The frames: what each is and where.
    let kinds: BTreeMap<&String, Kind> = tracks
        .iter()
        .map(|(who, tr)| {
            let row = tr.last().map_or(0, |s| s.row);
            let own = match p.get("shape").as_deref() {
                Some("bus") => Kind::Bus,
                Some("tram") => Kind::Tram,
                Some("train") => Kind::Train,
                Some("ship") => Kind::Ship,
                Some("car") => Kind::Car,
                Some("arrow") => Kind::Arrow,
                _ => ki.and_then(|i| kind_of_text(&t.features[row].attrs[i].to_text())).unwrap_or(if ships { Kind::Ship } else { Kind::Bus }),
            };
            (who, own)
        })
        .collect();
    let mut out = Table { crs, fields: vec![Field::new("frame", FieldType::Int), Field::new("frame_time", FieldType::Text)], ..Default::default() };
    // The attributes of the positions, with the heading and speed of the moment.
    let skip_h = hi;
    for (k, f) in t.fields.iter().enumerate() {
        if Some(k) != skip_h && Some(k) != si {
            out.fields.push(f.clone());
        }
    }
    out.fields.push(Field::new("heading", FieldType::Real));
    out.fields.push(Field::new("speed", FieldType::Real));
    out.fields.push(Field::new("shape", FieldType::Text));
    let mut trails = Table {
        crs,
        fields: vec![Field::new("frame", FieldType::Int), Field::new("frame_time", FieldType::Text), Field::new("id", FieldType::Text)],
        ..Default::default()
    };
    let mut builder = shapes.then(Builder::new);
    let mut objects = Vec::new();
    let mut shown = 0usize;
    for fr in 0..frames {
        if !ctx.gate.going() {
            return err(crate::model::STOPPED);
        }
        let now = from + step * fr as f64;
        let label = live::local(now);
        for (who, tr) in &tracks {
            let Some(s) = state_at(tr, now, gap) else { continue };
            let src = &t.features[s.row];
            let mut attrs = vec![Value::Int(fr as i64), Value::Text(label.clone())];
            for (k, v) in src.attrs.iter().enumerate() {
                if Some(k) != skip_h && Some(k) != si {
                    attrs.push(v.clone());
                }
            }
            let kind = kinds[who];
            attrs.push(s.heading.map_or(Value::Null, |h| Value::Real((h * 10.0).round() / 10.0)));
            attrs.push(s.speed.map_or(Value::Null, |v| Value::Real((v * 100.0).round() / 100.0)));
            attrs.push(Value::Text(format!("{:?}", kind).to_lowercase()));
            let geom = match &mut builder {
                Some(b) => {
                    let (dl, dw, dh) = size_of(kind);
                    let (mut l, mut w) = (
                        li.and_then(|i| src.attrs[i].as_f64()).filter(|v| *v > 0.5).unwrap_or(dl),
                        wi.and_then(|i| src.attrs[i].as_f64()).filter(|v| *v > 0.3).unwrap_or(dw),
                    );
                    if kind != Kind::Ship {
                        l = dl;
                        w = dw;
                    }
                    let (l, w, h) = (l * grow, w * grow, dh * grow);
                    let object = out.features.len() as u32;
                    b.add(kind, s.at, s.z, s.heading.unwrap_or(0.0), l, w, h, object);
                    objects.push(format!("{} {}", who, fr));
                    let o: Vec<(f64, f64)> = outline(kind, l, w);
                    let (sn, cs) = s.heading.unwrap_or(0.0).to_radians().sin_cos();
                    let ring: Vec<Coord<f64>> = o.iter().map(|(x, y)| Coord { x: s.at.x + x * cs + y * sn, y: s.at.y - x * sn + y * cs }).collect();
                    Geometry::Polygon(Polygon::new(LineString::new(ring), vec![]))
                }
                None => Geometry::Point(Point(s.at)),
            };
            out.features.push(Feature { attrs, geom: Some(geom), z: (s.z != 0.0).then(|| std::sync::Arc::from(vec![s.z])) });
            shown += 1;
            if trail > 0.0 {
                let mut line: Vec<Coord<f64>> = tr.iter().filter(|x| x.t >= now - trail && x.t < now).map(|x| x.at).collect();
                line.push(s.at);
                if line.len() >= 2 {
                    trails.features.push(Feature {
                        attrs: vec![Value::Int(fr as i64), Value::Text(label.clone()), Value::Text(who.clone())],
                        geom: Some(Geometry::LineString(LineString::new(line))),
                        z: None,
                    });
                }
            }
        }
        (ctx.progress)("frames", fr as u64 + 1, Some(frames as u64));
    }
    if let Some(b) = builder {
        let mut mesh = b.mesh;
        mesh.objects = objects;
        out.mesh = Some(std::sync::Arc::new(mesh));
    }
    ctx.notes.info(format!(
        "{} frames from {} to {}, {} apart, {} {} in all",
        frames,
        live::local(from),
        live::local(to),
        crate::model::fmt_duration(step * 1000.0),
        fmt_count(tracks.len() as u64),
        if ships { "ships" } else { "movers" }
    ));
    if shown == 0 {
        ctx.notes.warn("No one is shown in any frame: are From and To within the times of the positions?");
    }
    Ok(vec![("Frames".into(), out), ("Trails".into(), trails)])
}

fn summary_animate(p: &P) -> String {
    let look = if p.get("look").as_deref() == Some("shapes") { "3D shapes" } else { "points" };
    format!("{} frames as {}", p.get("frames").unwrap_or_else(|| "120".into()), look)
}

pub(super) const TYPES: &[NodeType] = &[NodeType {
    name: "PositionAnimator",
    title: "Animate positions",
    hidden: false,
    group: Group::Transformer,
    category: "Maps",
    desc: "Where each vehicle or ship is at each moment, from the positions it was seen at, as frames to play: evenly spread from the first to the last, each with the frame and its time (frame_time). Between two positions it is moved smoothly, turning the way it goes, and kept where it was last seen for a while. As points with their heading, for Draw map to draw as arrows or icons by what they are, or as simple 3D shapes for Render 3D scene: buses, trams, trains, cars, arrows, and ships as long and wide as AIS says, with a house and a bridge. Trails gives the way behind each as lines. Draw map and Render 3D scene draw a picture a frame with Frames by frame, and Output writes them as GIF or MP4; the map and 3D views of Ographis play them.",
    inputs: &["Positions"],
    outputs: &["Frames", "Trails"],
    ports: None,
    params: ANIMATE_PARAMS,
    run: run_animate,
    summary: summary_animate,
}];

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(t: f64, x: f64, y: f64) -> Seen {
        Seen { t, at: Coord { x, y }, z: 0.0, heading: None, speed: None, row: 0 }
    }

    #[test]
    fn a_mover_is_moved_smoothly_and_held_for_a_while() {
        let tr = vec![seen(0.0, 0.0, 0.0), seen(10.0, 100.0, 0.0), seen(1000.0, 100.0, 500.0)];
        let s = state_at(&tr, 5.0, 60.0).unwrap();
        assert_eq!((s.at.x, s.at.y), (50.0, 0.0));
        assert_eq!(s.heading, Some(90.0));
        assert!((s.speed.unwrap() - 10.0).abs() < 1e-9);
        // Beyond the gap: held for a minute, then gone, until it is seen again.
        assert_eq!(state_at(&tr, 50.0, 60.0).unwrap().at.x, 100.0);
        assert!(state_at(&tr, 200.0, 60.0).is_none());
        assert!(state_at(&tr, -1.0, 60.0).is_none());
        assert_eq!(turn(350.0, 10.0, 0.5), 0.0);
        assert_eq!(metric_crs(11.97, 57.7), 3006);
        assert_eq!(metric_crs(-0.1, 51.5), 32630);
        // Göteborg in SWEREF 99 TM and London in UTM 30, as PROJ gives them, within a
        // centimetre.
        let (e, n) = tm_forward(11.97456, 57.70887, 15.0, 0.0);
        assert!((e - 319_755.488_9).abs() < 0.01 && (n - 6_400_322.804_8).abs() < 0.01, "{} {}", e, n);
        let (e, n) = tm_forward(-0.1, 51.5, tm_of(32630).unwrap().0, 0.0);
        assert!((e - 701_277.665_1).abs() < 0.01 && (n - 5_709_417.124_8).abs() < 0.01, "{} {}", e, n);
        assert_eq!(kind_of_text("TRAM"), Some(Kind::Tram));
        assert_eq!(kind_of_text("passenger"), Some(Kind::Ship));
        assert_eq!(kind_of_text("700"), Some(Kind::Bus));
    }

    #[test]
    fn shapes_face_the_way_they_go() {
        let mut b = Builder::new();
        b.add(Kind::Bus, Coord { x: 100.0, y: 200.0 }, 0.0, 90.0, 12.0, 2.5, 3.0, 0);
        let (lo, hi) = b.mesh.bounds().unwrap();
        // Facing east: long from west to east.
        assert!((hi[0] - lo[0] - 12.0).abs() < 0.01 && (hi[1] - lo[1] - 2.5).abs() < 0.01 && (hi[2] - 3.0).abs() < 0.01);
        let mut s = Builder::new();
        s.add(Kind::Ship, Coord { x: 0.0, y: 0.0 }, 0.0, 0.0, 200.0, 28.0, 0.0, 0);
        let (lo, hi) = s.mesh.bounds().unwrap();
        assert!((hi[1] - lo[1] - 200.0).abs() < 0.01 && hi[2] > 10.0, "{:?} {:?}", lo, hi);
        // Every triangle faces out or up: the walls of an anticlockwise outline face outward.
        assert!(b.mesh.tris.iter().all(|t| t.object == 0));
    }
}

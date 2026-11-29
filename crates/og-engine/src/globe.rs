//! The earth as a globe, seen from far above a place: the orthographic projection, with
//! what lies on the far side cut away along the horizon.
//!
//! Each geometry, in longitudes and latitudes, is first laid out around the middle as
//! the azimuthal equidistant projection does: every place as far from the middle as it is
//! on the earth, in the direction it lies. The horizon is then a circle a quarter of the
//! way round the earth, and the far side is outside it, so that areas and lines are cut
//! by an ordinary circle. What is inside is then moved in, towards the middle, to where
//! it is seen from above: a place an angle c from the middle is sin c from it.

use geo::{BooleanOps, BoundingRect, Coord, Geometry, LineString, MultiLineString, MultiPolygon, Point, Polygon};
use std::f64::consts::{FRAC_PI_2, PI};

/// The radius of the earth as a sphere, in metres.
pub const RADIUS: f64 = 6_371_000.0;

/// Lines are given points at most this far apart, in degrees, so that they bend as the
/// earth does.
const STEP: f64 = 0.5;

/// The globe seen from above a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    lat0: f64,
    lon0: f64,
}

impl View {
    /// Seen from above this latitude and longitude, in degrees.
    pub fn new(lat: f64, lon: f64) -> View {
        View { lat0: lat.clamp(-90.0, 90.0).to_radians(), lon0: lon.to_radians() }
    }

    /// The place on the far side, straight through the earth, in degrees.
    fn antipode(&self) -> (f64, f64) {
        let lon = self.lon0.to_degrees() + 180.0;
        (if lon > 180.0 { lon - 360.0 } else { lon }, -self.lat0.to_degrees())
    }

    /// The place around the middle: how far, as an angle, in the direction it lies.
    fn around(&self, lon: f64, lat: f64) -> (f64, f64) {
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        let (sin0, cos0) = self.lat0.sin_cos();
        let d = lo - self.lon0;
        let cosc = (sin0 * la.sin() + cos0 * la.cos() * d.cos()).clamp(-1.0, 1.0);
        let c = cosc.acos();
        let x = la.cos() * d.sin();
        let y = cos0 * la.sin() - sin0 * la.cos() * d.cos();
        let len = x.hypot(y);
        if len < 1e-15 {
            // The middle, or the place straight through the earth.
            return (c, 0.0);
        }
        (x / len * c, y / len * c)
    }

    /// From around the middle to where it is seen from above, in metres.
    fn seen(x: f64, y: f64) -> Coord<f64> {
        let c = x.hypot(y);
        if c < 1e-15 {
            return Coord { x: 0.0, y: 0.0 };
        }
        let k = c.min(FRAC_PI_2).sin() / c * RADIUS;
        Coord { x: x * k, y: y * k }
    }

    /// Whether a place is on the side that faces us.
    pub fn faces(&self, lon: f64, lat: f64) -> bool {
        let (x, y) = self.around(lon, lat);
        x.hypot(y) < FRAC_PI_2
    }

    /// A geometry in longitudes and latitudes as it is seen on the globe, in metres from
    /// the middle; None when all of it is on the far side.
    pub fn project(&self, g: &Geometry<f64>) -> Option<Geometry<f64>> {
        match g {
            Geometry::Point(p) => self.point(p).map(Geometry::Point),
            Geometry::MultiPoint(m) => {
                let kept: Vec<Point<f64>> = m.0.iter().filter_map(|p| self.point(p)).collect();
                (!kept.is_empty()).then(|| Geometry::MultiPoint(kept.into()))
            }
            Geometry::LineString(l) => self.lines(std::slice::from_ref(l)),
            Geometry::MultiLineString(m) => self.lines(&m.0),
            Geometry::Polygon(p) => self.areas(std::slice::from_ref(p)),
            Geometry::MultiPolygon(m) => self.areas(&m.0),
            Geometry::GeometryCollection(c) => {
                let kept: Vec<Geometry<f64>> = c.0.iter().filter_map(|g| self.project(g)).collect();
                (!kept.is_empty()).then(|| Geometry::GeometryCollection(kept.into()))
            }
            Geometry::Line(l) => self.lines(&[LineString::from(vec![l.start, l.end])]),
            Geometry::Rect(r) => self.areas(&[r.to_polygon()]),
            Geometry::Triangle(t) => self.areas(&[t.to_polygon()]),
        }
    }

    fn point(&self, p: &Point<f64>) -> Option<Point<f64>> {
        let (x, y) = self.around(p.x(), p.y());
        (x.hypot(y) < FRAC_PI_2).then(|| Point(View::seen(x, y)))
    }

    fn lines(&self, lines: &[LineString<f64>]) -> Option<Geometry<f64>> {
        let around = MultiLineString::new(lines.iter().map(|l| self.ring_around(l)).collect());
        let inside = horizon().clip(&around, false);
        let seen: Vec<LineString<f64>> =
            inside.0.into_iter().filter(|l| l.0.len() > 1).map(|l| l.0.into_iter().map(|c| View::seen(c.x, c.y)).collect()).collect();
        match seen.len() {
            0 => None,
            1 => seen.into_iter().next().map(Geometry::LineString),
            _ => Some(Geometry::MultiLineString(MultiLineString::new(seen))),
        }
    }

    fn areas(&self, polys: &[Polygon<f64>]) -> Option<Geometry<f64>> {
        // Around the place straight through the earth, the layout around the middle folds
        // over: that place becomes a whole circle, and the two sides of the line along 180
        // degrees meet there. So all within 30 degrees of it, which is far out of sight,
        // is cut away first. Near a pole, all round it.
        let far = self.far_side();
        let mut out: Vec<Polygon<f64>> = Vec::new();
        for p in polys {
            let reaches = p.bounding_rect().is_some_and(|b| far.0.iter().any(|f| f.bounding_rect().is_some_and(|fb| geo::Intersects::intersects(&b, &fb))));
            let p = if reaches { p.difference(&far).0 } else { vec![p.clone()] };
            for p in p {
                let around = Polygon::new(self.ring_around(p.exterior()), p.interiors().iter().map(|r| self.ring_around(r)).collect());
                for piece in around.intersection(&horizon()).0 {
                    let seen = |r: &LineString<f64>| -> LineString<f64> { r.0.iter().map(|c| View::seen(c.x, c.y)).collect() };
                    out.push(Polygon::new(seen(piece.exterior()), piece.interiors().iter().map(seen).collect()));
                }
            }
        }
        match out.len() {
            0 => None,
            1 => out.into_iter().next().map(Geometry::Polygon),
            _ => Some(Geometry::MultiPolygon(MultiPolygon::new(out))),
        }
    }

    /// A part of the far side around the place straight through the earth, in degrees:
    /// within 30 degrees of it, and as boxes on either side of 180 degrees.
    fn far_side(&self) -> MultiPolygon<f64> {
        let (alon, alat) = self.antipode();
        let bx = |w: f64, e: f64, s: f64, n: f64| Polygon::new(LineString::from(vec![(w, s), (e, s), (e, n), (w, n), (w, s)]), vec![]);
        if alat.abs() > 60.0 {
            // All round the pole: every place that far towards it is out of sight.
            let (s, n) = if alat < 0.0 { (-91.0, alat + 30.0) } else { (alat - 30.0, 91.0) };
            return MultiPolygon::new(vec![bx(-541.0, 541.0, s, n)]);
        }
        let (s, n) = (alat - 30.0, alat + 30.0);
        MultiPolygon::new([-360.0, 0.0, 360.0].iter().map(|k| bx(alon - 30.0 + k, alon + 30.0 + k, s, n)).collect())
    }

    /// A line or ring around the middle, with points at most STEP degrees apart.
    fn ring_around(&self, l: &LineString<f64>) -> LineString<f64> {
        let mut out = Vec::with_capacity(l.0.len() * 2);
        for w in l.0.windows(2) {
            let (a, b) = (w[0], w[1]);
            let n = ((b.x - a.x).abs().max((b.y - a.y).abs()) / STEP).ceil().max(1.0) as usize;
            for i in 0..n {
                let t = i as f64 / n as f64;
                let (x, y) = self.around(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                out.push(Coord { x, y });
            }
        }
        if let Some(last) = l.0.last() {
            let (x, y) = self.around(last.x, last.y);
            out.push(Coord { x, y });
        }
        LineString::new(out)
    }

    /// The lines of longitude and latitude every so many degrees, as they are seen.
    pub fn graticule(&self, every: f64) -> Vec<LineString<f64>> {
        let every = every.clamp(1.0, 90.0);
        let mut lines = Vec::new();
        let mut lon = -180.0;
        while lon < 180.0 - 1e-9 {
            lines.push(LineString::from(vec![(lon, -90.0 + 1e-6), (lon, 90.0 - 1e-6)]));
            lon += every;
        }
        let mut lat = -90.0 + every;
        while lat < 90.0 - 1e-9 {
            lines.push(LineString::from(vec![(-180.0, lat), (0.0, lat), (180.0, lat)]));
            lat += every;
        }
        match self.lines(&lines) {
            Some(Geometry::MultiLineString(m)) => m.0,
            Some(Geometry::LineString(l)) => vec![l],
            _ => Vec::new(),
        }
    }
}

/// The horizon around the middle: the circle a quarter of the way round the earth.
fn horizon() -> Polygon<f64> {
    let r = FRAC_PI_2 - 1e-9;
    let ring: Vec<Coord<f64>> = (0..=720).map(|i| i as f64 / 720.0 * 2.0 * PI).map(|a| Coord { x: r * a.cos(), y: r * a.sin() }).collect();
    Polygon::new(LineString::new(ring), vec![])
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::Area;

    #[test]
    fn the_middle_is_in_the_middle_and_the_far_side_is_gone() {
        let v = View::new(52.0, 14.0);
        let mid = v.project(&Geometry::Point(Point::new(14.0, 52.0))).unwrap();
        let Geometry::Point(p) = mid else { panic!() };
        assert!(p.x().abs() < 1e-6 && p.y().abs() < 1e-6);
        // New Zealand is on the far side from Europe.
        assert!(v.project(&Geometry::Point(Point::new(174.0, -41.0))).is_none());
        // North is up: the pole straight above the middle.
        let Some(Geometry::Point(pole)) = v.project(&Geometry::Point(Point::new(0.0, 89.999))) else { panic!() };
        assert!(pole.x().abs() < 100.0 && pole.y() > 0.0);
    }

    #[test]
    fn an_area_across_the_horizon_is_cut_along_it() {
        // A band all round the equator, seen from above the north pole: none of it shows.
        // Seen from above the equator, the half that faces us does, cut at the horizon.
        let band = Polygon::new(LineString::from(vec![(-180.0, -10.0), (180.0, -10.0), (180.0, 10.0), (-180.0, 10.0), (-180.0, -10.0)]), vec![]);
        let v = View::new(0.0, 0.0);
        let g = v.project(&Geometry::Polygon(band)).unwrap();
        let b = g.bounding_rect().unwrap();
        assert!((b.max().x - RADIUS).abs() < RADIUS * 0.001, "it reaches the edge: {:?}", b);
        assert!((b.min().x + RADIUS).abs() < RADIUS * 0.001);
        assert!(g.unsigned_area() > 0.0);
    }

    #[test]
    fn an_area_around_the_far_side_is_not_turned_inside_out() {
        // A large square around the place straight through the earth from the middle,
        // reaching over the horizon: only its rim shows, near the edge.
        let v = View::new(52.0, 14.0);
        let (lon, lat) = v.antipode();
        let sq = Polygon::new(
            LineString::from(vec![
                (lon - 100.0, lat - 35.0),
                (lon + 100.0, lat - 35.0),
                (lon + 100.0, lat + 60.0),
                (lon - 100.0, lat + 60.0),
                (lon - 100.0, lat - 35.0),
            ]),
            vec![],
        );
        let g = v.project(&Geometry::Polygon(sq)).expect("its rim shows");
        let disc = PI * RADIUS * RADIUS;
        assert!(g.unsigned_area() < disc * 0.5, "the area is the rim, not all but it: {}", g.unsigned_area() / disc);
    }

    #[test]
    fn land_along_180_degrees_seen_from_above_a_pole_is_not_turned_inside_out() {
        // As Natural Earth gives Antarctica: a ring along 180 degrees down to the pole.
        let south =
            Polygon::new(LineString::from(vec![(-180.0, -90.0), (-180.0, -70.0), (0.0, -65.0), (180.0, -70.0), (180.0, -90.0), (-180.0, -90.0)]), vec![]);
        // From above the north pole none of it shows; from above the south pole all of it.
        assert!(View::new(90.0, 0.0).project(&Geometry::Polygon(south.clone())).is_none());
        let g = View::new(-90.0, 0.0).project(&Geometry::Polygon(south)).expect("it faces us");
        let disc = PI * RADIUS * RADIUS;
        let share = g.unsigned_area() / disc;
        assert!(share > 0.05 && share < 0.2, "a cap around the pole, not all but it: {}", share);
    }

    #[test]
    fn the_graticule_is_only_on_our_side() {
        let v = View::new(60.0, 15.0);
        let lines = v.graticule(30.0);
        assert!(!lines.is_empty());
        for l in &lines {
            for c in &l.0 {
                assert!(c.x.hypot(c.y) <= RADIUS * 1.000001);
            }
        }
    }
}

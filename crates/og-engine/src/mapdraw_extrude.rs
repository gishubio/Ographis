//! Buildings standing up from the map (2.5D): each area raised by its height, its roof
//! shifted up the picture, the walls that face the viewer shaded by the light from the
//! north-west, and a soft shadow on the ground to the south-east.

use super::*;

/// An area and its height in pixels, with its rings in pixels, the outer one first, and how
/// far down the picture it reaches.
struct Raised<'a> {
    rings: Vec<Vec<(f32, f32)>>,
    up: f32,
    bottom: f32,
    style: &'a LayerStyle,
}

/// The height of each feature from an attribute, as a number or as text such as "12.5".
fn heights(table: &Table, by: &str) -> Vec<f64> {
    let Some(k) = table.field_index(by) else { return vec![0.0; table.features.len()] };
    table
        .features
        .iter()
        .map(|f| match f.attrs.get(k) {
            Some(crate::model::Value::Text(s)) => s.trim().trim_end_matches('m').trim().replace(',', ".").parse().unwrap_or(0.0),
            Some(v) => v.as_f64().unwrap_or(0.0),
            None => 0.0,
        })
        .map(|h| if h.is_finite() { h.clamp(0.0, 1000.0) } else { 0.0 })
        .collect()
}

/// The areas of a geometry each on its own, their outer ring first and then their holes, in
/// pixels.
fn areas_of(g: &Geometry<f64>, to_px: &dyn Fn(f64, f64) -> (f32, f32)) -> Vec<Vec<Vec<(f32, f32)>>> {
    let ring = |r: &geo::LineString<f64>| r.0.iter().map(|c| to_px(c.x, c.y)).collect::<Vec<_>>();
    let rings = |p: &geo::Polygon<f64>| std::iter::once(p.exterior()).chain(p.interiors()).map(ring).filter(|r| r.len() >= 3).collect::<Vec<_>>();
    match g {
        Geometry::Polygon(p) => vec![rings(p)],
        Geometry::MultiPolygon(m) => m.0.iter().map(rings).collect(),
        Geometry::Rect(r) => vec![rings(&r.to_polygon())],
        Geometry::GeometryCollection(c) => c.0.iter().flat_map(|g| areas_of(g, to_px)).collect(),
        _ => Vec::new(),
    }
    .into_iter()
    .filter(|a| !a.is_empty())
    .collect()
}

/// Twice the area of a ring in pixels, positive when it turns clockwise on the picture
/// (where y grows downwards).
fn turn(r: &[(f32, f32)]) -> f32 {
    let mut a = 0.0;
    for i in 0..r.len() {
        let (p, q) = (r[i], r[(i + 1) % r.len()]);
        a += p.0 * q.1 - q.0 * p.1;
    }
    a
}

/// A closed shape of corners, all turning the same way, so that shapes that overlap are
/// filled once where they overlap.
fn push_turned(pb: &mut PathBuilder, pts: &[(f32, f32)]) {
    if pts.len() < 3 {
        return;
    }
    let forward = turn(pts) >= 0.0;
    let mut it: Box<dyn Iterator<Item = &(f32, f32)>> = if forward { Box::new(pts.iter()) } else { Box::new(pts.iter().rev()) };
    if let Some(p) = it.next() {
        pb.move_to(p.0, p.1);
    }
    for p in it {
        pb.line_to(p.0, p.1);
    }
    pb.close();
}

/// Draws the areas of layers raised by their heights, as `style.extrude_by` of each gives
/// them in metres, `m_per_px` metres to a pixel: all of them together, so that a building in
/// front covers the one behind it whatever layer each is in.
pub(super) fn draw_extruded(pixmap: &mut Canvas, layers: &[(&Table, &LayerStyle)], to_px: &dyn Fn(f64, f64) -> (f32, f32), m_per_px: f64) {
    let mut raised: Vec<Raised> = Vec::new();
    for (table, style) in layers {
        let hs = heights(table, &style.extrude_by);
        let tilt = if style.extrude_scale > 0.0 { style.extrude_scale } else { 0.6 };
        for (f, h) in table.features.iter().zip(&hs) {
            let Some(g) = &f.geom else { continue };
            let up = if m_per_px > 0.0 { (h * tilt as f64 / m_per_px) as f32 } else { 0.0 };
            // Each area of a feature of many on its own, so that each stands in its own place
            // among those in front of it and behind it.
            for rings in areas_of(g, to_px) {
                let bottom = rings[0].iter().map(|p| p.1).fold(f32::MIN, f32::max);
                raised.push(Raised { rings, up: up.clamp(0.0, 2000.0), bottom, style });
            }
        }
    }
    // The shadows on the ground first, all as one shape, so that they darken it once.
    let mut pb = PathBuilder::new();
    for r in raised.iter().filter(|r| r.up > 0.3 && r.style.extrude_shadow) {
        let s = (r.up * 0.75, r.up * 0.45);
        if let Some(ring) = r.rings.first() {
            let moved: Vec<(f32, f32)> = ring.iter().map(|p| (p.0 + s.0, p.1 + s.1)).collect();
            push_turned(&mut pb, &moved);
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                push_turned(&mut pb, &[a, b, (b.0 + s.0, b.1 + s.1), (a.0 + s.0, a.1 + s.1)]);
            }
        }
    }
    if let Some(path) = pb.finish() {
        pixmap.fill_path(&path, &paint([0x2a, 0x22, 0x1c, 46]), FillRule::Winding, Transform::identity(), None);
    }
    // From the back of the picture to the front, so that a building in front covers the
    // one behind it.
    raised.sort_by(|a, b| a.bottom.total_cmp(&b.bottom));
    for r in &raised {
        let style = r.style;
        let fill = style.fill.unwrap_or([0xc8, 0xb8, 0xa4, 255]);
        let edge = style.stroke.filter(|_| style.width > 0.0);
        let thin = Stroke { width: (style.width * 0.6).max(0.3), line_join: tiny_skia::LineJoin::Round, ..Stroke::default() };
        if r.up > 0.3 {
            // The walls of the outer ring: those of a yard inside are hidden by the roof.
            // Walls of a shade together, and their edges together, as few shapes as may be.
            let mut shades: Vec<(u8, PathBuilder)> = Vec::new();
            let mut edges = PathBuilder::new();
            if let Some(ring) = r.rings.first() {
                let clockwise = turn(ring) >= 0.0;
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let len = dx.hypot(dy);
                    if len < 0.01 {
                        continue;
                    }
                    // The outward normal, by the way the ring turns.
                    let (nx, ny) = if clockwise { (dy / len, -dx / len) } else { (-dy / len, dx / len) };
                    if ny <= 0.0 {
                        continue;
                    }
                    // Lit from the west: walls turned that way lighter, those to the east darker.
                    let shade = ((0.30 + 0.16 * nx).clamp(0.1, 0.5) * 50.0).round() as u8;
                    let k = match shades.iter().position(|(s, _)| *s == shade) {
                        Some(k) => k,
                        None => {
                            shades.push((shade, PathBuilder::new()));
                            shades.len() - 1
                        }
                    };
                    for pb in [&mut shades[k].1, &mut edges] {
                        pb.move_to(a.0, a.1);
                        pb.line_to(b.0, b.1);
                        pb.line_to(b.0, b.1 - r.up);
                        pb.line_to(a.0, a.1 - r.up);
                        pb.close();
                    }
                }
            }
            for (shade, pb) in shades {
                if let Some(p) = pb.finish() {
                    let wall = mix(fill, [0x3a, 0x2c, 0x22], shade as f32 / 50.0);
                    pixmap.fill_path(&p, &paint(wall), FillRule::Winding, Transform::identity(), None);
                }
            }
            if let (Some(c), Some(p)) = (edge, edges.finish()) {
                pixmap.stroke_path(&p, &paint([c[0], c[1], c[2], c[3] / 2]), &thin, Transform::identity(), None);
            }
        }
        let mut pb = PathBuilder::new();
        for ring in &r.rings {
            for (i, p) in ring.iter().enumerate() {
                if i == 0 {
                    pb.move_to(p.0, p.1 - r.up);
                } else {
                    pb.line_to(p.0, p.1 - r.up);
                }
            }
            pb.close();
        }
        if let Some(p) = pb.finish() {
            // The roofs of tall buildings a little lighter, as they catch more light.
            let roof = if r.up > 0.3 { mix(fill, [0xff, 0xfb, 0xf4], (r.up / 80.0).min(0.18)) } else { fill };
            pixmap.fill_path(&p, &paint(roof), FillRule::EvenOdd, Transform::identity(), None);
            if let Some(c) = edge {
                pixmap.stroke_path(
                    &p,
                    &paint(c),
                    &Stroke { width: style.width, line_join: tiny_skia::LineJoin::Round, ..Stroke::default() },
                    Transform::identity(),
                    None,
                );
            }
        }
    }
}

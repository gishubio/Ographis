//! Compass roses at points of the map, as on an old chart, and the lines that run out from
//! them over the map in the directions of the winds (rhumb lines).

use super::*;

/// The points of a layer, in pixels.
fn points_of(table: &Table, to_px: &dyn Fn(f64, f64) -> (f32, f32)) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for g in table.features.iter().filter_map(|f| f.geom.as_ref()) {
        match g {
            Geometry::Point(p) => out.push(to_px(p.x(), p.y())),
            Geometry::MultiPoint(m) => out.extend(m.0.iter().map(|p| to_px(p.x(), p.y()))),
            _ => {}
        }
    }
    out
}

/// The radius of a rose: the point size of the layer, or a part of the picture when the
/// point size is small.
fn radius(style: &LayerStyle, pw: f32, ph: f32) -> f32 {
    if style.size >= 20.0 {
        style.size / 2.0
    } else {
        pw.min(ph) * 0.07
    }
}

/// Draws the points of a layer as compass roses, their lines, or both, as `style.compass`
/// says: "rose", "lines" or "both".
pub(super) fn draw_compass(pixmap: &mut Canvas, table: &Table, style: &LayerStyle, to_px: &dyn Fn(f64, f64) -> (f32, f32)) -> Result<()> {
    let (pw, ph) = (pixmap.width() as f32, pixmap.height() as f32);
    let ink = style.stroke.unwrap_or([0x2a, 0x22, 0x1a, 255]);
    let light = style.fill.unwrap_or([255, 255, 255, 255]);
    let points = points_of(table, to_px);
    let lines = matches!(style.compass.as_str(), "lines" | "both");
    let roses = matches!(style.compass.as_str(), "rose" | "both");
    if lines {
        // Out to past the corners of the picture, the eight main winds a little heavier.
        let n = if style.compass_lines >= 4 { style.compass_lines } else { 32 };
        let far = (pw * pw + ph * ph).sqrt() * 2.0;
        let width = style.width.max(0.3);
        let (mut main, mut rest) = (PathBuilder::new(), PathBuilder::new());
        for &(x, y) in &points {
            let r0 = if roses { radius(style, pw, ph) } else { 0.0 };
            for i in 0..n {
                let a = i as f32 * std::f32::consts::TAU / n as f32;
                let (dx, dy) = (a.sin(), -a.cos());
                let pb = if (i * 8) % n == 0 { &mut main } else { &mut rest };
                pb.move_to(x + dx * r0, y + dy * r0);
                pb.line_to(x + dx * far, y + dy * far);
            }
        }
        for (pb, w) in [(rest, width), (main, width * 1.6)] {
            if let Some(p) = pb.finish() {
                pixmap.stroke_path(&p, &paint(ink), &Stroke { width: w, ..Stroke::default() }, Transform::identity(), None);
            }
        }
    }
    if roses {
        for &(x, y) in &points {
            draw_rose(pixmap, x, y, radius(style, pw, ph), ink, light)?;
        }
    }
    Ok(())
}

/// A rose of sixteen points inside a ring marked with the thirty-two winds, north marked
/// with an N.
pub(super) fn draw_rose(pixmap: &mut Canvas, cx: f32, cy: f32, r: f32, ink: [u8; 4], light: [u8; 4]) -> Result<()> {
    let thin = Stroke { width: (r / 90.0).max(0.6), line_join: tiny_skia::LineJoin::Round, ..Stroke::default() };
    // The ring, light inside, with a tick for each wind.
    let ring = r * 0.86;
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r);
    pb.push_circle(cx, cy, ring);
    if let Some(p) = pb.finish() {
        pixmap.fill_path(&p, &paint(light), FillRule::EvenOdd, Transform::identity(), None);
        pixmap.stroke_path(&p, &paint(ink), &thin, Transform::identity(), None);
    }
    let mut ticks = PathBuilder::new();
    for i in 0..32 {
        let a = i as f32 * std::f32::consts::TAU / 32.0;
        let (dx, dy) = (a.sin(), -a.cos());
        let inner = if i % 4 == 0 {
            ring
        } else if i % 2 == 0 {
            r * 0.9
        } else {
            r * 0.94
        };
        ticks.move_to(cx + dx * inner, cy + dy * inner);
        ticks.line_to(cx + dx * r, cy + dy * r);
    }
    if let Some(p) = ticks.finish() {
        pixmap.stroke_path(&p, &paint(ink), &thin, Transform::identity(), None);
    }
    // The points, the shortest first so that the longer lie over them: each half dark and
    // half light, as if lit from one side.
    for (count, start, length, width) in [(8, 22.5f32, 0.5, 0.11), (4, 45.0, 0.66, 0.16), (4, 0.0, ring / r, 0.2)] {
        for i in 0..count {
            let a = (start + i as f32 * 360.0 / count as f32).to_radians();
            let (dx, dy) = (a.sin(), -a.cos());
            let (sx, sy) = (-dy, dx);
            let tip = (cx + dx * r * length, cy + dy * r * length);
            let side = r * width;
            for (half, colour) in [(1.0f32, ink), (-1.0, light)] {
                let mut pb = PathBuilder::new();
                pb.move_to(tip.0, tip.1);
                pb.line_to(cx + sx * side * half, cy + sy * side * half);
                pb.line_to(cx, cy);
                pb.close();
                if let Some(p) = pb.finish() {
                    pixmap.fill_path(&p, &paint(colour), FillRule::Winding, Transform::identity(), None);
                    pixmap.stroke_path(&p, &paint(ink), &thin, Transform::identity(), None);
                }
            }
        }
    }
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r * 0.05);
    if let Some(p) = pb.finish() {
        pixmap.fill_path(&p, &paint(light), FillRule::Winding, Transform::identity(), None);
        pixmap.stroke_path(&p, &paint(ink), &thin, Transform::identity(), None);
    }
    // N above the ring.
    let t = crate::chart::Text::new()?;
    let size = r * 0.3;
    let w = t.width("N", size, true);
    halo_text(pixmap, &t, "N", cx - w / 2.0, cy - r - size * 0.25, size, true, ink);
    Ok(())
}

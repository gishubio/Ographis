//! Tests of Draw map in 0.97.5: compass roses and their lines, the frame with fields,
//! hachures in rows and hills seen from the side, letters a font lacks, a legend outside the
//! map, sizes for print, notes that keep clear, smooth rasters, ramps of one's own, an
//! overview with an area that stands out, and the names left out when there is an inset.

use super::*;
use crate::model::{Feature, Grid};

fn request<'a>(layers: Vec<(&'a Table, LayerStyle)>, rasters: Vec<Option<crate::rasterlook::Prepared>>, furniture: Furniture) -> Request<'a> {
    Request {
        rasters,
        width: 400,
        margin: 0.0,
        background: Some([240, 230, 200, 255]),
        backdrop: None,
        attribution: None,
        furniture,
        names: Vec::new(),
        overview: None,
        map_style: String::new(),
        themes: vec![],
        labels: vec![None; layers.len()],
        icons: vec![],
        charts: vec![],
        legend: None,
        layers,
    }
}

fn px(img: &RasterImage, x: usize, y: usize) -> [u8; 3] {
    let i = (y * img.width + x) * 4;
    [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
}

fn dark(c: [u8; 3]) -> bool {
    (c[0] as u16 + c[1] as u16 + c[2] as u16) < 300
}

/// A square of 1000 m with a point in its middle.
fn square_with_point() -> Table {
    let mut t = Table { crs: Some(3006), ..Default::default() };
    t.features.push(Feature::new(vec![], Some(Geometry::Polygon(geo::Rect::new((0.0, 0.0), (1000.0, 1000.0)).to_polygon()))));
    t.features.push(Feature::new(vec![], Some(Geometry::Point(geo::Point::new(500.0, 500.0)))));
    t
}

#[test]
fn points_are_drawn_as_compass_roses_with_their_lines() {
    let t = square_with_point();
    let style = LayerStyle { fill: None, stroke: Some([0x20, 0x20, 0x20, 255]), width: 1.0, size: 120.0, compass: "both".into(), ..LayerStyle::default() };
    let img = draw(&request(vec![(&t, style)], vec![None], Furniture::default()), &|| true).unwrap();
    assert_eq!((img.width, img.height), (400, 400));
    // The rose in the middle is dark, the N above it too, and a line runs due east to the
    // edge; between the winds the paper shows.
    assert!(dark(px(&img, 200, 170)), "the point to the north");
    assert!((140..=200).any(|y| dark(px(&img, 200, y))));
    assert!(dark(px(&img, 390, 200)), "the line to the east");
    assert!(!dark(px(&img, 390, 190)), "between the lines");
    // Lines only: nothing in the middle but where the lines meet.
    let lines = LayerStyle { stroke: Some([0x20, 0x20, 0x20, 255]), width: 1.0, compass: "lines".into(), compass_lines: 8, ..LayerStyle::default() };
    let img = draw(&request(vec![(&t, lines)], vec![None], Furniture::default()), &|| true).unwrap();
    assert!(dark(px(&img, 390, 200)) && dark(px(&img, 390, 390)));
    assert!(!dark(px(&img, 300, 160)), "no rose");
}

#[test]
fn a_frame_with_fields_has_dark_and_light_by_turns() {
    let t = square_with_point();
    let style = LayerStyle { fill: Some([200, 220, 200, 255]), stroke: None, ..LayerStyle::default() };
    let f = Furniture { frame: true, frame_fields: true, grid: "plain".into(), grid_every: Some(250.0), ..Furniture::default() };
    let img = draw_framed(&request(vec![(&t, style.clone())], vec![None], f), &|| true).unwrap();
    // The margin is the colour of the background, and along the top of the map the band
    // has fields of both kinds.
    assert_eq!(px(&img, 2, 2), [240, 230, 200]);
    let band_y = (0..img.height / 2).find(|y| dark(px(&img, img.width / 2, *y))).expect("a band at the top");
    let row: Vec<bool> = (0..img.width).map(|x| dark(px(&img, x, band_y + 2))).collect();
    let changes = row.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(changes >= 6, "{} changes", changes);
    // Without fields there is no band.
    let plain = Furniture { frame: true, grid: "plain".into(), grid_every: Some(250.0), ..Furniture::default() };
    let img2 = draw_framed(&request(vec![(&t, style)], vec![None], plain), &|| true).unwrap();
    let row2: Vec<bool> = (0..img2.width).map(|x| dark(px(&img2, x, band_y + 2))).collect();
    assert!(row2.windows(2).filter(|w| w[0] != w[1]).count() < changes);
}

/// A hill: a cone 500 m high in the middle of a grid of 100 by 100 cells of 10 m, the land
/// around it at 0.
fn hill() -> Grid {
    let n = 100usize;
    let values = (0..n * n)
        .map(|i| {
            let (c, r) = ((i % n) as f64 - 49.5, (i / n) as f64 - 49.5);
            (500.0 - 12.0 * c.hypot(r)).max(0.0) as f32
        })
        .collect();
    Grid { width: n, height: n, values, geotransform: [0.0, 10.0, 0.0, 1000.0, 0.0, -10.0], crs: Some(3006), bands: Vec::new(), meta: Default::default() }
}

#[test]
fn hachures_in_rows_run_down_the_slope_and_hills_stand_on_the_heights() {
    let g = hill();
    // A pixel of 2.5 m: the picture is 400 pixels across.
    let strokes = crate::rasterlook::hachure_rows(&g, [0.0, 1000.0], 2.5, (400, 400), 14.0);
    assert!(strokes.len() > 50, "{}", strokes.len());
    // Each stroke runs away from the top, which is in the middle.
    let away = strokes
        .iter()
        .filter(|(pts, _)| {
            let (a, b) = (pts[0], pts[pts.len() - 1]);
            (b[0] - 200.0).hypot(b[1] - 200.0) > (a[0] - 200.0).hypot(a[1] - 200.0)
        })
        .count();
    assert!(away * 10 >= strokes.len() * 9, "{} of {}", away, strokes.len());
    // None on the flat land around.
    assert!(strokes.iter().all(|(pts, _)| pts.iter().all(|p| (p[0] - 200.0).hypot(p[1] - 200.0) < 180.0)));
    let hills = crate::rasterlook::molehills(&g, [0.0, 1000.0], 2.5, (400, 400), 40.0);
    assert!(!hills.is_empty());
    // From the north down, so that those in front cover those behind, and the largest near
    // the top.
    assert!(hills.windows(2).all(|w| w[0].y <= w[1].y));
    let biggest = hills.iter().max_by(|a, b| a.width.total_cmp(&b.width)).unwrap();
    assert!((biggest.x - 200.0).hypot(biggest.y - 200.0) < 80.0, "{:?}", biggest);
    // Both are drawn on a map.
    let t = g.into_table();
    for mode in ["hachure_rows", "molehills"] {
        let spec = crate::rasterlook::RasterSpec { mode: mode.into(), ..Default::default() };
        let r = crate::rasterlook::prepare(&t, &spec).unwrap();
        let img = draw(&request(vec![(&t, LayerStyle::default())], vec![r], Furniture::default()), &|| true).unwrap();
        // Pixels darker than the paper.
        let inked = (0..img.width * img.height).filter(|i| px(&img, i % img.width, i / img.width).iter().map(|c| *c as u16).sum::<u16>() < 600).count();
        assert!(inked > 200, "{}: {}", mode, inked);
    }
}

#[test]
fn a_letter_a_font_lacks_is_taken_from_the_built_in_font() {
    let font = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/fonts/IMFeENrm28P.ttf")).unwrap();
    let t = crate::chart::Text::with_font(font).unwrap();
    // IM FELL English has no prime: it comes from the built-in font, as wide as there.
    let built_in = crate::chart::Text::new().unwrap();
    assert!((t.width("′", 20.0, false) - built_in.width("′", 20.0, false)).abs() < 0.01);
    assert!(t.path("5°15′E", 20.0, false).is_some());
    // Letters it has stay its own.
    assert!((t.width("Valda", 20.0, false) - built_in.width("Valda", 20.0, false)).abs() > 0.1);
}

/// A legend of one area layer.
fn legend(corner: &str) -> Legend {
    Legend {
        corner: corner.into(),
        title: "Key".into(),
        items: vec![LegendItem {
            name: "Fields".into(),
            style: LayerStyle { fill: Some([200, 220, 200, 255]), ..LayerStyle::default() },
            shape: "area",
            ..LegendItem::default()
        }],
        ..Legend::default()
    }
}

#[test]
fn a_legend_beside_or_under_the_map_covers_none_of_it() {
    let t = square_with_point();
    let style = LayerStyle { fill: Some([200, 220, 200, 255]), stroke: None, ..LayerStyle::default() };
    let plain = draw(&request(vec![(&t, style.clone())], vec![None], Furniture::default()), &|| true).unwrap();
    for (corner, wider) in [("beside", true), ("under", false)] {
        let mut req = request(vec![(&t, style.clone())], vec![None], Furniture::default());
        req.legend = Some(legend(corner));
        let img = draw(&req, &|| true).unwrap();
        // The picture grows by the space of the legend, and the map is as it was.
        assert_eq!(img.width > plain.width, wider, "{corner}");
        assert_eq!(img.height > plain.height, !wider, "{corner}");
        for (x, y) in [(10, 10), (390, 390), (390, 10)] {
            assert_eq!(px(&img, x, y), px(&plain, x, y), "{corner} at {x}, {y}");
        }
        assert_eq!(img.geotransform, plain.geotransform);
        // The legend is drawn in its space: something dark there, the title.
        let (x0, y0) = if wider { (plain.width, 0) } else { (0, plain.height) };
        let inked = (y0..img.height).flat_map(|y| (x0..img.width).map(move |x| (x, y))).filter(|(x, y)| dark(px(&img, *x, *y))).count();
        assert!(inked > 20, "{corner}: {inked}");
    }
}

#[test]
fn for_print_what_is_around_the_map_is_as_large_on_any_paper() {
    // On a screen the legend grows with the picture; for print it keeps its size on paper.
    let size_of = |width: u32, dpi: f32| {
        let _print = PrintScale::set(dpi);
        let mut c = Canvas::new(width, width, false).unwrap();
        draw_legend_at(&mut c, &legend("top-left"), None, true).unwrap()
    };
    let (small, large) = (size_of(800, 0.0), size_of(3200, 0.0));
    assert!(large.0 > small.0 * 2.0);
    let (a4, a2) = (size_of(2000, 300.0), size_of(4000, 300.0));
    assert!((a4.0 - a2.0).abs() < 0.5 && (a4.1 - a2.1).abs() < 0.5, "{a4:?} {a2:?}");
    // And as before on an A4 page at 300 to the inch, about 2 000 pixels across.
    let screen_a4 = size_of(2126, 0.0);
    assert!((screen_a4.0 / a4.0 - 1.0).abs() < 0.05, "{screen_a4:?} {a4:?}");
    // After the drawing the screen sizes are back.
    assert_eq!(size_of(800, 0.0), small);
}

#[test]
fn notes_keep_clear_of_the_legend_and_of_each_other() {
    let t = square_with_point();
    let style = LayerStyle { fill: Some([200, 220, 200, 255]), stroke: None, ..LayerStyle::default() };
    let mut req = request(vec![(&t, style)], vec![None], Furniture::default());
    req.legend = Some(legend("top-right"));
    req.furniture.notes = vec![(700.0, 700.0, "A note about a place".into()), (700.0, 700.0, "Another about the same".into())];
    let canvas = Canvas::new(400, 400, false).unwrap();
    let to_px = |x: f64, y: f64| (x as f32 * 0.4, (1000.0 - y) as f32 * 0.4);
    // The legend in the upper right, as the plan puts it.
    let (lw, lh) = {
        let mut c = Canvas::new(400, 400, false).unwrap();
        draw_legend_at(&mut c, req.legend.as_ref().unwrap(), None, true).unwrap()
    };
    let taken = vec![[400.0 - lw - 10.0, 0.0, 400.0, lh + 10.0]];
    let notes = place_notes(&canvas, &req.furniture, &to_px, &taken).unwrap();
    assert_eq!(notes.len(), 2);
    let overlap = |a: [f32; 4], b: [f32; 4]| a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];
    assert!(!overlap(notes[0].2, notes[1].2), "{:?}", notes);
    for n in &notes {
        assert!(!overlap(n.2, taken[0]), "{:?} on the legend {:?}", n.2, taken[0]);
    }
}

#[test]
fn rasters_are_smooth_between_the_cells_when_asked() {
    // Two classes in 2 by 2 cells of 500 m on a map 400 pixels across: three of one, the
    // lower right of the other.
    let g = Grid {
        width: 2,
        height: 2,
        values: vec![1.0, 1.0, 1.0, 2.0],
        geotransform: [0.0, 500.0, 0.0, 1000.0, 0.0, -500.0],
        crs: Some(3006),
        bands: Vec::new(),
        meta: Default::default(),
    };
    let paint = crate::rasterlook::Paint::Classes(vec![(1.0, Some([255, 0, 0, 255])), (2.0, Some([0, 0, 255, 255]))]);
    // Near the middle of a cell, its own class; between them, the class with most weight,
    // which cuts the corners of the squares.
    assert_eq!(smooth_colour(&g, &paint, 0.05, 0.05), Some([255, 0, 0, 255]));
    assert_eq!(smooth_colour(&g, &paint, 0.95, 0.95), Some([0, 0, 255, 255]));
    assert_eq!(smooth_colour(&g, &paint, 0.6, 0.6), Some([255, 0, 0, 255]), "the corner of the lone cell is cut");
    // A ramp of one's own is read between the cells.
    let stops = crate::rasterlook::Paint::Stops(vec![(1.0, [0, 0, 0, 255]), (2.0, [200, 200, 200, 255])]);
    assert_eq!(smooth_colour(&g, &stops, 1.0, 0.5), Some([100, 100, 100, 255]));
    // Drawn: without smoothing the edge between two cells is a straight line along the
    // squares; with it, some pixels of a square near the corner take the other class.
    let t = g.clone().into_table();
    let spec = crate::rasterlook::RasterSpec {
        mode: "classes".into(),
        colors: vec![("1".into(), "#ff0000".into(), String::new()), ("2".into(), "#0000ff".into(), String::new())],
        ..Default::default()
    };
    let squares = crate::rasterlook::prepare(&t, &spec).unwrap();
    let smooth = crate::rasterlook::prepare(&t, &crate::rasterlook::RasterSpec { smooth: true, ..spec }).unwrap();
    let a = draw(&request(vec![(&t, LayerStyle::default())], vec![squares], Furniture::default()), &|| true).unwrap();
    let b = draw(&request(vec![(&t, LayerStyle::default())], vec![smooth], Furniture::default()), &|| true).unwrap();
    let differ = (0..a.width * a.height).filter(|i| px(&a, i % a.width, i / a.width) != px(&b, i % b.width, i / b.width)).count();
    assert!(differ > 500, "{differ}");
    // Far inside a cell nothing changes.
    assert_eq!(px(&a, 40, 40), px(&b, 40, 40));
}

#[test]
fn a_ramp_of_ones_own_and_its_legend() {
    let g = Grid {
        width: 3,
        height: 1,
        values: vec![500.0, 2000.0, 4000.0],
        geotransform: [0.0, 10.0, 0.0, 10.0, 0.0, -10.0],
        crs: Some(3006),
        bands: Vec::new(),
        meta: Default::default(),
    };
    let t = g.into_table();
    let spec = crate::rasterlook::RasterSpec {
        mode: "ramp".into(),
        ramp: "own".into(),
        colors: vec![("4000".into(), "#ffffff".into(), "Tops".into()), ("500".into(), "#008000".into(), String::new())],
        ..Default::default()
    };
    let r = crate::rasterlook::prepare(&t, &spec).unwrap().unwrap();
    let crate::rasterlook::Paint::Stops(stops) = &r.paint else { panic!("{:?}", r.paint) };
    // In order of value, whatever the order given.
    assert_eq!(stops.iter().map(|s| s.0).collect::<Vec<_>>(), [500.0, 4000.0]);
    assert_eq!(crate::rasterlook::colour_of(&r.paint, 500.0), Some([0, 128, 0, 255]));
    assert_eq!(crate::rasterlook::colour_of(&r.paint, 9000.0), Some([255, 255, 255, 255]));
    assert_eq!(crate::rasterlook::colour_of(&r.paint, 2250.0), Some([128, 192, 128, 255]));
    assert_eq!(r.keys.iter().map(|k| k.text.as_str()).collect::<Vec<_>>(), ["Tops", "500"]);
    let band = crate::rasterlook::ramp_legend(&r.paint).unwrap();
    assert_eq!(band.colours.first(), Some(&[0, 128, 0, 255]));
    // One colour is not a ramp.
    let one = crate::rasterlook::RasterSpec { colors: vec![("1".into(), "#ffffff".into(), String::new())], ..spec };
    assert!(crate::rasterlook::prepare(&t, &one).is_err());
}

#[test]
fn the_overview_lets_an_area_stand_out() {
    let mut countries = Table { crs: Some(3006), ..Default::default() };
    for x in [0.0, 2000.0] {
        countries.features.push(Feature::new(vec![], Some(Geometry::Polygon(geo::Rect::new((x, 0.0), (x + 2000.0, 2000.0)).to_polygon()))));
    }
    let ov = Overview {
        corner: "top-right".into(),
        share: 0.5,
        layers: vec![(countries, LayerStyle { fill: Some([220, 220, 220, 255]), stroke: Some([90, 90, 90, 255]), width: 0.8, ..LayerStyle::default() })],
        focus: vec![vec![false, true]],
        focus_fill: Some([250, 200, 100, 255]),
        ..Overview::default()
    };
    let mut c = Canvas::new(400, 400, false).unwrap();
    draw_overview(&mut c, &ov, [900.0, 900.0, 1100.0, 1100.0], &[], None, Some((0.0, 0.0)));
    let colours: Vec<[u8; 4]> = c
        .pixels()
        .iter()
        .map(|p| {
            let d = p.demultiply();
            [d.red(), d.green(), d.blue(), d.alpha()]
        })
        .collect();
    assert!(colours.iter().filter(|c| **c == [250, 200, 100, 255]).count() > 1000, "the one that stands out");
    assert!(colours.iter().filter(|c| **c == [220, 220, 220, 255]).count() > 1000, "the other as the rest");
}

#[test]
fn an_inset_keeps_the_names_the_map_left_out() {
    DROPPED.with(|d| d.borrow_mut().push("A name of the map".into()));
    let t = square_with_point();
    let inner = request(vec![(&t, LayerStyle::default())], vec![None], Furniture::default());
    draw_map_simple(&inner, &|| true).unwrap();
    assert_eq!(DROPPED.with(|d| d.borrow().clone()), ["A name of the map"]);
    DROPPED.with(|d| d.borrow_mut().clear());
}

#[test]
fn a_line_shorter_than_the_repeat_still_gets_its_label() {
    let short = Geometry::LineString(geo::LineString::from(vec![(0.0, 0.0), (100.0, 0.0)]));
    let long = Geometry::LineString(geo::LineString::from(vec![(0.0, 0.0), (1000.0, 0.0), (2000.0, 0.0), (3000.0, 0.0)]));
    let to_px = |x: f64, y: f64| (x as f32, y as f32);
    assert_eq!(pieces_along(&short, 600.0, &to_px).len(), 1);
    assert_eq!(pieces_along(&long, 600.0, &to_px).len(), 3);
}

/// A layer of one point labelled with these words.
fn labelled_point(x: f64, y: f64) -> Table {
    let mut t = Table { crs: Some(3006), ..Default::default() };
    t.features.push(Feature::new(vec![], Some(Geometry::Point(geo::Point::new(x, y)))));
    t
}

fn labels(text: &str, size: f32, spec: LabelSpec) -> Option<Labels> {
    Some(Labels { spec, items: vec![LabelItem { feature: 0, text: text.into(), size, priority: 0.0, bold: false, at: None }] })
}

#[test]
fn a_label_with_no_room_shrinks_before_it_is_left_out() {
    let frame = square_with_point();
    let t = labelled_point(500.0, 500.0);
    let words = "Onze-Lieve-Vrouwekerkhof-Zuid";
    for (size_min, left_out) in [(0.0, true), (8.0, false)] {
        let mut req = request(
            vec![(&frame, LayerStyle { fill: None, stroke: None, ..LayerStyle::default() }), (&t, LayerStyle::default())],
            vec![None, None],
            Furniture::default(),
        );
        req.labels = vec![None, labels(words, 60.0, LabelSpec { text: "x".into(), size_min, ..LabelSpec::default() })];
        draw(&req, &|| true).unwrap();
        let dropped = req.furniture.dropped.lock().unwrap().clone();
        assert_eq!(dropped.contains(&words.to_string()), left_out, "smallest {}", size_min);
    }
}

#[test]
fn the_same_name_close_by_is_written_once() {
    let frame = square_with_point();
    let square = labelled_point(500.0, 500.0);
    let street = labelled_point(530.0, 470.0);
    for (unique, count) in [(0.0, 2), (120.0, 1)] {
        let mut req = request(
            vec![
                (&frame, LayerStyle { fill: None, stroke: None, ..LayerStyle::default() }),
                (&street, LayerStyle::default()),
                (&square, LayerStyle::default()),
            ],
            vec![None, None, None],
            Furniture::default(),
        );
        req.labels = vec![
            None,
            labels("Burg", 14.0, LabelSpec { text: "x".into(), unique, rank: 1, ..LabelSpec::default() }),
            labels("BURG", 14.0, LabelSpec { text: "x".into(), rank: 3, ..LabelSpec::default() }),
        ];
        draw(&req, &|| true).unwrap();
        let named = NAMED.with(|n| n.borrow().iter().filter(|(t, _, _)| t == "burg").count());
        assert_eq!(named, count, "within {}", unique);
    }
}

#[test]
fn a_variable_font_has_its_weights() {
    let font = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/fonts/EBGaramond-VF.ttf")).unwrap();
    let t = crate::chart::Text::with_font(font.clone()).unwrap();
    // Bold is the same letters, heavier and so a little wider.
    assert!(t.width("Belfort", 30.0, true) > t.width("Belfort", 30.0, false) + 0.5);
    let heavy = crate::chart::Text::with_font_weight(font, 800.0).unwrap();
    assert!(heavy.width("Belfort", 30.0, false) > t.width("Belfort", 30.0, false) + 0.5);
    // A font without weights is as it is.
    let fell = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/fonts/IMFeENrm28P.ttf")).unwrap();
    let a = crate::chart::Text::with_font(fell.clone()).unwrap();
    let b = crate::chart::Text::with_font_weight(fell, 700.0).unwrap();
    assert!((a.width("Valda", 20.0, false) - b.width("Valda", 20.0, false)).abs() < 0.01);
}

/// A map covered by one colour, and a square in its middle that the map is about.
fn focus_request<'a>(t: &'a Table, f: Furniture) -> Request<'a> {
    let style = LayerStyle { fill: Some([200, 220, 200, 255]), stroke: None, ..LayerStyle::default() };
    let area = Geometry::Polygon(geo::Rect::new((300.0, 300.0), (700.0, 700.0)).to_polygon());
    request(vec![(t, style)], vec![None], Furniture { focus: vec![area], ..f })
}

#[test]
fn the_focus_shadow_falls_outwards_and_its_line_is_ones_own() {
    let t = square_with_point();
    let img = draw(&focus_request(&t, Furniture { focus_fade: 0.0, focus_effect: "shadow".into(), ..Furniture::default() }), &|| true).unwrap();
    // The square is at 120..280: inside it is as it is, outside to the south-east darker.
    assert_eq!(px(&img, 270, 270), [200, 220, 200], "inside");
    let out = px(&img, 284, 284);
    assert!(out[1] < 215, "outside {:?}", out);
    assert_eq!(px(&img, 110, 110), [200, 220, 200], "not to the north-west");
    // The line in a colour of its own, and none.
    let brown =
        draw(&focus_request(&t, Furniture { focus_fade: 0.5, focus_line: Some([120, 80, 40, 255]), focus_line_width: 3.0, ..Furniture::default() }), &|| true)
            .unwrap();
    assert_eq!(px(&brown, 120, 200), [120, 80, 40]);
    let none = draw(&focus_request(&t, Furniture { focus_fade: 0.5, focus_line: Some([0, 0, 0, 0]), ..Furniture::default() }), &|| true).unwrap();
    assert!(!dark(px(&none, 120, 200)));
}

#[test]
fn waterlines_inside_follow_the_quays() {
    let t = square_with_point();
    let water = LayerStyle { fill: Some([170, 200, 225, 255]), stroke: None, waterlines_in: true, ..LayerStyle::default() };
    let img = draw(&request(vec![(&t, water)], vec![None], Furniture::default()), &|| true).unwrap();
    assert_eq!(px(&img, 200, 200), [170, 200, 225], "the middle");
    let lines = (1..16).filter(|x| px(&img, *x, 200) != [170, 200, 225]).count();
    assert!(lines >= 2, "{} lines along the edge", lines);
}

#[test]
fn buildings_stand_up_by_their_height() {
    let frame = square_with_point();
    let mut t = Table { crs: Some(3006), fields: vec![crate::model::Field::new("height", crate::model::FieldType::Real)], ..Default::default() };
    t.features.push(Feature::new(vec![crate::model::Value::Real(100.0)], Some(Geometry::Polygon(geo::Rect::new((400.0, 400.0), (600.0, 600.0)).to_polygon()))));
    let paper = LayerStyle { fill: None, stroke: None, ..LayerStyle::default() };
    let roof = [190, 120, 90, 255];
    let raised = LayerStyle { fill: Some(roof), stroke: None, extrude_by: "height".into(), extrude_scale: 1.0, extrude_shadow: true, ..LayerStyle::default() };
    let img = draw(&request(vec![(&frame, paper), (&t, raised)], vec![None, None], Furniture::default()), &|| true).unwrap();
    // The footprint is at 160..240; 100 m up is 40 pixels: the roof from 120 to 200.
    // The roof of a tall building a little lighter than its fill.
    let top = px(&img, 200, 130);
    assert!((190..=215).contains(&top[0]) && (120..=150).contains(&top[1]), "the roof above the footprint: {:?}", top);
    let wall = px(&img, 200, 225);
    assert!(wall[0] < 170, "the wall facing south darker: {:?}", wall);
    let shadow = px(&img, 255, 250);
    assert!(shadow[0] < 235, "a shadow to the south-east: {:?}", shadow);
    // Flat when there is no such attribute.
    let flat = LayerStyle { fill: Some(roof), stroke: None, extrude_by: "levels".into(), ..LayerStyle::default() };
    let img = draw(
        &request(vec![(&frame, LayerStyle { fill: None, stroke: None, ..LayerStyle::default() }), (&t, flat)], vec![None, None], Furniture::default()),
        &|| true,
    )
    .unwrap();
    assert_eq!(px(&img, 200, 130), [240, 230, 200]);
}

#[test]
fn a_compass_rose_in_a_corner() {
    let t = square_with_point();
    let style = LayerStyle { fill: None, stroke: None, ..LayerStyle::default() };
    let f = Furniture { north: "top-right".into(), north_style: "rose".into(), ..Furniture::default() };
    let img = draw(&request(vec![(&t, style)], vec![None], f), &|| true).unwrap();
    let inked = (300..400).flat_map(|x| (0..100).map(move |y| (x, y))).filter(|(x, y)| dark(px(&img, *x, *y))).count();
    assert!(inked > 150, "{} dark pixels in the corner", inked);
}

#[test]
fn the_index_is_printed_beside_or_under_the_map() {
    let t = square_with_point();
    let rows = index_rows(&[("Markt".into(), "C3".into()), ("Burg".into(), "D2".into()), ("Markt".into(), "B3".into()), ("Markt".into(), "C3".into())]);
    assert_eq!(rows, [("Burg".to_string(), "D2".to_string()), ("Markt".to_string(), "B3, C3".to_string())]);
    let list: Vec<(String, String)> = (0..60).map(|i| (format!("Straat {}", i), "A1".to_string())).collect();
    for (at, wider) in [("beside", true), ("under", false)] {
        let f = Furniture { index_grid: 4, index_list: list.clone(), index_list_at: at.into(), index_list_title: "Streets".into(), ..Furniture::default() };
        let img = draw(&request(vec![(&t, LayerStyle::default())], vec![None], f), &|| true).unwrap();
        assert_eq!((img.width > 400, img.height > 400), (wider, !wider), "{}: {} × {}", at, img.width, img.height);
        // The map keeps its place in the upper left corner.
        assert_eq!(img.geotransform[0], 0.0);
    }
}

#[test]
fn raised_layers_are_drawn_together_front_over_back() {
    let frame = square_with_point();
    let block = |y0: f64, y1: f64, h: f64| {
        let mut t = Table { crs: Some(3006), fields: vec![crate::model::Field::new("height", crate::model::FieldType::Real)], ..Default::default() };
        t.features.push(Feature::new(vec![crate::model::Value::Real(h)], Some(Geometry::Polygon(geo::Rect::new((400.0, y0), (600.0, y1)).to_polygon()))));
        t
    };
    // A low building behind, to the north, in the layer on top; a tall one in front.
    let back = block(560.0, 640.0, 1.0);
    let front = block(480.0, 540.0, 100.0);
    let style = |c: [u8; 4]| LayerStyle { fill: Some(c), stroke: None, extrude_by: "height".into(), extrude_scale: 1.0, ..LayerStyle::default() };
    let paper = LayerStyle { fill: None, stroke: None, ..LayerStyle::default() };
    let img = draw(
        &request(vec![(&frame, paper), (&front, style([40, 60, 200, 255])), (&back, style([200, 40, 40, 255]))], vec![None, None, None], Furniture::default()),
        &|| true,
    )
    .unwrap();
    // Where the roof of the one in front stands over the one behind, the roof is seen.
    let c = px(&img, 200, 152);
    assert!(c[2] > c[0], "the roof in front: {:?}", c);
}

#[test]
fn a_stroke_keeps_only_the_label_holes_it_reaches() {
    let mut c = Canvas::new(400, 400, true).unwrap();
    c.set_holes((0..100).map(|i| [i as f32 * 4.0, 300.0, i as f32 * 4.0 + 3.0, 310.0]).collect());
    let mut pb = PathBuilder::new();
    pb.move_to(10.0, 290.0);
    pb.line_to(20.0, 320.0);
    c.stroke_path(&pb.finish().unwrap(), &paint([0, 0, 0, 255]), &Stroke { width: 1.0, ..Stroke::default() }, Transform::identity(), None);
    let pic = c.picture().unwrap();
    let held: Vec<usize> = pic.ops.iter().filter_map(|op| if let crate::vector::Op::Stroke { holes, .. } = op { Some(holes.len()) } else { None }).collect();
    assert_eq!(held.len(), 1);
    assert!((2..=5).contains(&held[0]), "{} holes", held[0]);
}

#[test]
fn a_street_named_again_and_again_skips_its_square() {
    let frame = square_with_point();
    let square = labelled_point(500.0, 500.0);
    let mut street = Table { crs: Some(3006), ..Default::default() };
    street.features.push(Feature::new(vec![], Some(Geometry::LineString(geo::LineString::from(vec![(380.0, 540.0), (620.0, 540.0)])))));
    let mut req = request(
        vec![(&frame, LayerStyle { fill: None, stroke: None, ..LayerStyle::default() }), (&street, LayerStyle::default()), (&square, LayerStyle::default())],
        vec![None, None, None],
        Furniture::default(),
    );
    req.labels = vec![
        None,
        labels("Burg", 12.0, LabelSpec { text: "x".into(), unique: 80.0, repeat: 300.0, rank: 1, ..LabelSpec::default() }),
        labels("Burg", 14.0, LabelSpec { text: "x".into(), rank: 3, ..LabelSpec::default() }),
    ];
    draw(&req, &|| true).unwrap();
    assert_eq!(NAMED.with(|n| n.borrow().iter().filter(|(t, _, _)| t == "burg").count()), 1);
}

#[test]
fn waterlines_inside_run_on_where_two_pieces_meet() {
    let mut t = Table { crs: Some(3006), ..Default::default() };
    for (x0, x1) in [(0.0, 500.0), (500.0, 1000.0)] {
        t.features.push(Feature::new(vec![], Some(Geometry::Polygon(geo::Rect::new((x0, 0.0), (x1, 1000.0)).to_polygon()))));
    }
    let water = LayerStyle { fill: Some([170, 200, 225, 255]), stroke: Some([40, 80, 110, 255]), width: 1.0, waterlines_in: true, ..LayerStyle::default() };
    let img = draw(&request(vec![(&t, water)], vec![None], Furniture::default()), &|| true).unwrap();
    // No lines across the water where the two pieces meet, in the middle of the picture,
    // neither waterlines nor the edge of the pieces.
    assert!((190..=210).all(|x| px(&img, x, 200) == [170, 200, 225]), "{:?}", (190..=210).map(|x| px(&img, x, 200)).collect::<Vec<_>>());
    // Along the outer edge they are there.
    assert!((1..16).filter(|x| px(&img, *x, 200) != [170, 200, 225]).count() >= 2);
}

#[test]
fn colours_of_ones_own_with_headings_in_the_legend() {
    use crate::thematic::{ClassKey, OwnClass};
    let mut t = Table { fields: vec![crate::model::Field::new("unit", crate::model::FieldType::Text)], ..Default::default() };
    for u in ["J1", "T", "X"] {
        t.features.push(Feature::new(vec![crate::model::Value::Text(u.into())], Some(Geometry::Polygon(geo::Rect::new((0.0, 0.0), (1.0, 1.0)).to_polygon()))));
    }
    let own = vec![
        OwnClass { key: ClassKey::Value(String::new()), colour: [0, 0, 0, 0], label: "MESOZOIC".into() },
        OwnClass { key: ClassKey::Value("J1".into()), colour: [66, 174, 208, 255], label: "Early Jurassic".into() },
        OwnClass { key: ClassKey::Value("T".into()), colour: [129, 43, 146, 255], label: "Triassic".into() },
    ];
    let spec = crate::thematic::ThemeSpec { color_by: "unit".into(), ramp: "own".into(), own, ..Default::default() };
    let style = LayerStyle { fill: Some([200, 200, 200, 255]), ..LayerStyle::default() };
    let th = crate::thematic::prepare(&t, &style, &spec).unwrap();
    let looks = th.looks.unwrap();
    assert_eq!(looks[0].fill, Some([66, 174, 208, 255]));
    assert_eq!(looks[1].fill, Some([129, 43, 146, 255]));
    // The heading first in the legend, with no colour; the colours in the order given.
    assert_eq!(th.keys[0].text, "MESOZOIC");
    assert!(th.keys[0].look.fill.is_none() && th.keys[0].look.stroke.is_none());
    assert_eq!(th.keys[1].text, "Early Jurassic");
    assert_eq!(th.keys[2].text, "Triassic");
}

#[test]
fn a_thrust_has_its_teeth_on_one_side() {
    let frame = square_with_point();
    let mut t = Table { crs: Some(3006), ..Default::default() };
    t.features.push(Feature::new(vec![], Some(Geometry::LineString(geo::LineString::from(vec![(100.0, 500.0), (900.0, 500.0)])))));
    let paper = LayerStyle { fill: None, stroke: None, ..LayerStyle::default() };
    let inked = |dash: &str, from: usize, to: usize| {
        let style = LayerStyle { stroke: Some([20, 20, 20, 255]), width: 1.5, dash: dash.into(), ..LayerStyle::default() };
        let img = draw(&request(vec![(&frame, paper.clone()), (&t, style)], vec![None, None], Furniture::default()), &|| true).unwrap();
        (from..to).flat_map(|y| (40..360).map(move |x| (x, y))).filter(|(x, y)| dark(px(&img, *x, *y))).count()
    };
    // Going east, the left is north: up the picture.
    assert!(inked("thrust", 190, 198) > 20, "teeth above");
    assert_eq!(inked("thrust", 202, 212), 0, "none below");
    assert!(inked("thrust_right", 202, 212) > 20, "teeth below");
    assert_eq!(inked("", 190, 198), 0, "a plain line has none");
}

#[test]
fn a_long_note_is_wrapped_under_its_heading() {
    let t = crate::chart::Text::new().unwrap();
    let lines = note_lines(&t, "The Moine Thrust: older rocks pushed tens of kilometres west over younger ones, 430 million years ago", 13.0);
    assert_eq!(lines[0], ("The Moine Thrust".to_string(), true));
    assert!(lines.len() >= 3 && lines[1..].iter().all(|(l, bold)| !bold && t.width(l, 13.0, false) <= 13.0 * 13.0 + 1.0));
    assert_eq!(note_lines(&t, "Jungfraujoch", 13.0), vec![("Jungfraujoch".to_string(), false)]);
}

#[test]
fn a_legend_and_notes_can_be_larger() {
    let c = Canvas::new(800, 800, false).unwrap();
    let mut c2 = Canvas::new(800, 800, false).unwrap();
    let small = draw_legend_at(&mut c2, &legend("top-right"), None, true).unwrap();
    let mut c3 = Canvas::new(800, 800, false).unwrap();
    let large = draw_legend_at(&mut c3, &Legend { size: 1.5, ..legend("top-right") }, None, true).unwrap();
    assert!((large.0 / small.0 - 1.5).abs() < 0.15 && (large.1 / small.1 - 1.5).abs() < 0.15, "{:?} {:?}", small, large);
    let f = |s: f32| Furniture { notes: vec![(500.0, 500.0, "A note".into())], notes_size: s, ..Furniture::default() };
    let to_px = |x: f64, y: f64| ((x * 0.4) as f32, (400.0 - y * 0.4) as f32);
    let one = place_notes(&c, &f(1.0), &to_px, &[]).unwrap();
    let two = place_notes(&c, &f(2.0), &to_px, &[]).unwrap();
    let w = |n: &[Note]| n[0].2[2] - n[0].2[0];
    assert!((w(&two) / w(&one) - 2.0).abs() < 0.2);
}

/// Notes in colours of their own, such as parchment and brown ink on an old map.
#[test]
fn notes_can_have_a_box_and_ink_of_their_own() {
    let mut c = Canvas::new(400, 300, false).unwrap();
    let f = Furniture { notes: vec![(200.0, 150.0, "An old note".into())], ..Furniture::default() };
    let to_px = |x: f64, y: f64| (x as f32, (300.0 - y) as f32);
    let notes = place_notes(&c, &f, &to_px, &[]).unwrap();
    let (paper, ink) = ([0xf3, 0xe8, 0xcd, 255], [0x3b, 0x2a, 0x1a, 255]);
    draw_notes(&mut c, &notes, 1.0, ink, paper).unwrap();
    let px = c.pixels();
    let b = notes[0].2;
    // Inside the box, away from its words, the parchment shows; its frame is in the ink.
    let at = |x: f32, y: f32| px[(y as usize) * 400 + x as usize].demultiply();
    let inside = at(b[2] - 3.0, b[3] - 3.0);
    assert!((inside.red() as i32 - 0xf3).abs() <= 6 && (inside.blue() as i32 - 0xcd).abs() <= 8, "{:?}", inside);
    let edge = at(b[0], (b[1] + b[3]) / 2.0);
    assert!(edge.red() < 0x90 && edge.red() > edge.blue(), "a brown frame: {:?}", edge);
}

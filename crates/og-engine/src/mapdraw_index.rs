//! The index of names printed with the map, as on a town map: each name and its squares, in
//! columns in a space of its own beside the map or under it.

use super::*;

/// The map with its index of names beside it on the right or under it, the picture larger by
/// the space of the index. The map keeps its coordinates, as it starts in the upper left
/// corner.
pub(super) fn with_index(req: &Request, img: RasterImage) -> Result<RasterImage> {
    let f = &req.furniture;
    let _font = crate::chart::own_font(&f.map_font)?;
    let _print = PrintScale::set(f.dpi);
    let t = crate::chart::Text::new()?;
    let beside = f.index_list_at == "beside";
    let (iw, ih) = (img.width as f32, img.height as f32);
    let k = ui_k(iw, ih);
    let size = (9.5 * k).max(6.0);
    let line = size * 1.32;
    let gap = (16.0 * k).round();
    let title = if f.index_list_title.trim().is_empty() { "Index" } else { f.index_list_title.trim() };
    let title_size = size * 1.5;
    let head = title_size * 1.9;
    // The widest entry decides the width of a column: the name, a space and its squares.
    let space = size * 1.4;
    let widest = f.index_list.iter().map(|(n, s)| t.width(n, size, false) + space + t.width(s, size, false)).fold(0.0f32, f32::max);
    let col_w = widest + size * 1.6;
    let n = f.index_list.len();
    // Beside: as many rows as the height of the map has room for. Under: as many columns as
    // its width has room for.
    let (cols, rows) = if beside {
        let rows = (((ih - 2.0 * gap - head) / line).floor() as usize).max(1);
        (n.div_ceil(rows), rows)
    } else {
        let cols = (((iw - 2.0 * gap) / col_w).floor() as usize).max(1);
        (cols, n.div_ceil(cols))
    };
    let panel_w = cols as f32 * col_w;
    let panel_h = head + rows as f32 * line;
    let (wide, high) = if beside { (iw + panel_w + 2.0 * gap, ih.max(panel_h + 2.0 * gap)) } else { (iw.max(panel_w + 2.0 * gap), ih + panel_h + 2.0 * gap) };
    let mut pixmap =
        Canvas::new(wide.round() as u32, high.round() as u32, true).ok_or_else(|| GbError("There is not memory enough for a picture that large.".into()))?;
    pixmap.layer(Some("Index"));
    let paper = req.background.unwrap_or([255, 255, 255, 255]);
    pixmap.fill(Color::from_rgba8(paper[0], paper[1], paper[2], 255));
    pixmap.draw_picture(&img, 0.0, 0.0);
    pixmap.layer(Some("Index"));
    let dark = (paper[0] as u16 + paper[1] as u16 + paper[2] as u16) < 300;
    let ink = if dark { [0xee, 0xe8, 0xdc] } else { [0x2a, 0x24, 0x1e] };
    let soft = if dark { [0xb8, 0xb0, 0xa4] } else { [0x6e, 0x62, 0x55] };
    let (x0, y0) = if beside { (iw + gap, gap) } else { (gap, ih + gap) };
    write_text(&mut pixmap, &t, title, x0, y0 + title_size, title_size, true, ink, 0.0);
    // A thin rule under the heading, as wide as the columns.
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0 + title_size * 1.45);
    pb.line_to(x0 + panel_w - size * 1.6, y0 + title_size * 1.45);
    if let Some(p) = pb.finish() {
        pixmap.stroke_path(
            &p,
            &paint([soft[0], soft[1], soft[2], 200]),
            &Stroke { width: (0.8 * k).max(0.5), ..Stroke::default() },
            Transform::identity(),
            None,
        );
    }
    // Down each column, then on to the next; the first letter of a new letter a little apart.
    let mut last_letter: Option<char> = None;
    for (i, (name, squares)) in f.index_list.iter().enumerate() {
        let (c, r) = (i / rows, i % rows);
        let x = x0 + c as f32 * col_w;
        let y = y0 + head + (r as f32 + 0.8) * line;
        let letter = crate::nodes::alphabetical(name).chars().next();
        let new_letter = letter != last_letter && last_letter.is_some();
        last_letter = letter;
        write_text(&mut pixmap, &t, name, x, y, size, new_letter, ink, 0.0);
        write_text(&mut pixmap, &t, squares, x + col_w - size * 1.6, y, size, false, soft, 1.0);
    }
    Ok(finish(pixmap, img.geotransform))
}

/// The names and their squares, one row for each name, its squares in order and joined.
pub fn index_rows(names: &[(String, String)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for (n, s) in names {
        match out.iter_mut().find(|(m, _)| m == n) {
            Some((_, list)) => {
                if !list.contains(s) {
                    list.push(s.clone());
                }
            }
            None => out.push((n.clone(), vec![s.clone()])),
        }
    }
    out.sort_by_key(|a| crate::nodes::alphabetical(&a.0));
    out.into_iter()
        .map(|(n, mut s)| {
            s.sort_by(|a, b| {
                let key = |x: &str| {
                    (
                        x.chars().take_while(|c| c.is_alphabetic()).collect::<String>(),
                        x.chars().skip_while(|c| c.is_alphabetic()).collect::<String>().parse::<u32>().unwrap_or(0),
                    )
                };
                key(a).cmp(&key(b))
            });
            (n, s.join(", "))
        })
        .collect()
}

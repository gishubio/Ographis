//! A model laid out so that nothing on its canvas lies over anything else. The columns are
//! made as wide, and the rows as high, as what is in them needs. The order of the columns,
//! of the rows and of the nodes in them is kept, and so is the room between them where it
//! was already enough. Groups are fitted around their nodes again, and notes follow the
//! columns and rows they stood in.

use crate::model::Result;
use crate::modelpic;
use crate::run::Workspace;

/// The least room between two columns and between two rows.
const GAP_X: f64 = 60.0;
const GAP_Y: f64 = 30.0;
/// Nodes this close across are one column, and this close down are one row.
const SAME_X: f64 = 40.0;
const SAME_Y: f64 = 12.0;
/// The canvas measures its letters a little differently from the picture of a model, may
/// show a node wider, up to about the width it wraps settings at, and may wrap a comment to
/// one more line: room for that.
const WIDER: f64 = 1.15;
const WIDER_BY: f64 = 80.0;
const CANVAS_WIDE: f64 = 215.0;
const TALLER: f64 = 1.12;
const COMMENT_LINE: f64 = 14.0;
/// The least room between a group box and the nodes in it, and above them for its name.
const GROUP_PAD: f64 = 12.0;
const GROUP_TOP: f64 = 34.0;

/// What a node takes up with its comment, from its upper left corner: left, top, right and
/// bottom.
type Extent = [f64; 4];

/// Clusters of values: the index of the cluster of each value, and where each cluster
/// starts. A cluster starts at its smallest value and holds those within `near` of it.
fn clusters(values: &[f64], near: f64) -> (Vec<usize>, Vec<f64>) {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|a, b| values[*a].total_cmp(&values[*b]));
    let (mut of, mut starts) = (vec![0; values.len()], Vec::<f64>::new());
    for i in order {
        if starts.last().is_none_or(|s| values[i] - s > near) {
            starts.push(values[i]);
        }
        of[i] = starts.len() - 1;
    }
    (of, starts)
}

/// Where a place that stood at `v` goes, when the clusters that started at `starts` now
/// start at `to`.
fn follow(v: f64, starts: &[f64], to: &[f64]) -> f64 {
    match starts.iter().rposition(|s| *s <= v) {
        Some(k) => to[k] + (v - starts[k]),
        None => v + to.first().zip(starts.first()).map_or(0.0, |(t, s)| t - s),
    }
}

/// Lays out the model in place so that no node, comment, note or group lies over another.
pub fn tidy(ws: &mut Workspace) -> Result<()> {
    if ws.nodes.is_empty() {
        return Ok(());
    }
    let boxes = modelpic::boxes(ws)?;
    let ext: Vec<Extent> = boxes
        .iter()
        .map(|(_, [x, y, w, h], c)| {
            let w = *w as f64;
            let mut e = [0.0, 0.0, (w * WIDER).max((w + WIDER_BY).min(CANVAS_WIDE)), *h as f64 * TALLER + 4.0];
            if let Some([cx, cy, cw, ch]) = c {
                let (dx, dy) = ((cx - x) as f64, (cy - y) as f64);
                e[0] = e[0].min(dx);
                e[1] = e[1].min(dy - COMMENT_LINE);
                e[2] = e[2].max(dx + *cw as f64 * WIDER);
                e[3] = e[3].max(dy + *ch as f64 + COMMENT_LINE);
            }
            // In whole points, out from the node, so that places stay whole and a model laid
            // out once is laid out the same again.
            [e[0].floor(), e[1].floor(), e[2].ceil(), e[3].ceil()]
        })
        .collect();
    let xs: Vec<f64> = ws.nodes.iter().map(|n| n.x).collect();
    let ys: Vec<f64> = ws.nodes.iter().map(|n| n.y).collect();
    let (col, col_at) = clusters(&xs, SAME_X);
    let (row, row_at) = clusters(&ys, SAME_Y);

    // The columns: each as far from the one before as it was, or further if the one before
    // is wider than that.
    let mut lo = vec![f64::INFINITY; col_at.len()];
    let mut hi = vec![f64::NEG_INFINITY; col_at.len()];
    for (i, e) in ext.iter().enumerate() {
        let k = col[i];
        lo[k] = lo[k].min(xs[i] - col_at[k] + e[0]);
        hi[k] = hi[k].max(xs[i] - col_at[k] + e[2]);
    }
    let mut col_to = vec![col_at[0]];
    for k in 1..col_at.len() {
        let before = col_to[k - 1];
        col_to.push((before + col_at[k] - col_at[k - 1]).max(before + hi[k - 1] + GAP_X - lo[k]));
    }

    // The rows, from the top: each as far below the one before as it was, or further if a
    // node in it would come too near what is above it in its column.
    let mut bottom: Vec<Option<f64>> = vec![None; col_at.len()];
    let mut new_y = vec![0.0; ws.nodes.len()];
    let mut row_to: Vec<f64> = Vec::new();
    for r in 0..row_at.len() {
        let mut members: Vec<usize> = (0..ws.nodes.len()).filter(|i| row[*i] == r).collect();
        members.sort_by(|a, b| ys[*a].total_cmp(&ys[*b]).then(xs[*a].total_cmp(&xs[*b])));
        let mut at = match r {
            0 => row_at[0],
            _ => row_to[r - 1] + row_at[r] - row_at[r - 1],
        };
        let mut seen = vec![false; col_at.len()];
        for &i in &members {
            if !seen[col[i]] {
                seen[col[i]] = true;
                if let Some(b) = bottom[col[i]] {
                    at = at.max(b + GAP_Y - ext[i][1] - (ys[i] - row_at[r]));
                }
            }
        }
        if let Some(before) = row_to.last() {
            at = at.max(*before);
        }
        row_to.push(at);
        // Two nodes of one row in one column: the second goes under the first.
        for &i in &members {
            let mut y = at + ys[i] - row_at[r];
            if let Some(b) = bottom[col[i]] {
                y = y.max(b + GAP_Y - ext[i][1]);
            }
            new_y[i] = y;
            bottom[col[i]] = Some(bottom[col[i]].map_or(y + ext[i][3], |b| b.max(y + ext[i][3])));
        }
    }

    // The groups hold the nodes whose header was inside them: a node may be drawn wider here
    // than on the canvas, so its middle could be in the group beside it.
    let groups: Vec<Vec<usize>> = ws
        .groups
        .iter()
        .map(|g| {
            (0..ws.nodes.len())
                .filter(|i| {
                    let (hx, hy) = (xs[*i] + 40.0, ys[*i] + 14.0);
                    hx > g.x && hx < g.x + g.w && hy > g.y && hy < g.y + g.h
                })
                .collect()
        })
        .collect();
    let around = |at: &dyn Fn(usize) -> (f64, f64), members: &[usize]| {
        members.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, &i| {
            let (x, y) = at(i);
            [b[0].min(x + ext[i][0]), b[1].min(y + ext[i][1]), b[2].max(x + ext[i][2]), b[3].max(y + ext[i][3])]
        })
    };
    let was = |i: usize| (xs[i], ys[i]);
    let pads: Vec<[f64; 4]> = ws
        .groups
        .iter()
        .zip(&groups)
        .map(|(g, members)| {
            let b = around(&was, members);
            [(b[0] - g.x).max(GROUP_PAD), (b[1] - g.y).max(GROUP_TOP), (g.x + g.w - b[2]).max(GROUP_PAD), (g.y + g.h - b[3]).max(GROUP_PAD)]
        })
        .collect();

    for (i, n) in ws.nodes.iter_mut().enumerate() {
        n.x = (col_to[col[i]] + xs[i] - col_at[col[i]]).round();
        n.y = new_y[i].round();
    }
    let now: Vec<(f64, f64)> = ws.nodes.iter().map(|n| (n.x, n.y)).collect();
    let is = |i: usize| now[i];
    for ((g, members), pad) in ws.groups.iter_mut().zip(&groups).zip(&pads) {
        if members.is_empty() {
            g.x = follow(g.x, &col_at, &col_to).round();
            g.y = follow(g.y, &row_at, &row_to).round();
            continue;
        }
        let b = around(&is, members);
        g.x = (b[0] - pad[0]).round();
        g.y = (b[1] - pad[1]).round();
        g.w = (b[2] - b[0] + pad[0] + pad[2]).round();
        g.h = (b[3] - b[1] + pad[1] + pad[3]).round();
    }
    for note in &mut ws.notes {
        note.x = follow(note.x, &col_at, &col_to).round();
        note.y = follow(note.y, &row_at, &row_to).round();
    }
    Ok(())
}

/// What lies over what on the canvas of a model, as the picture of it draws it: nodes,
/// comments and notes over each other, and groups over nodes that are not in them.
pub fn overlaps(ws: &Workspace) -> Result<Vec<(String, String)>> {
    let mut boxes: Vec<(String, [f32; 4])> = Vec::new();
    for (id, node, comment) in modelpic::boxes(ws)? {
        boxes.push((format!("node {}", id), node));
        if let Some(c) = comment {
            boxes.push((format!("the comment of {}", id), c));
        }
    }
    let nodes = boxes.len();
    for (k, b) in modelpic::note_boxes(ws)?.into_iter().enumerate() {
        boxes.push((format!("note {}", k + 1), b));
    }
    let over = |a: &[f32; 4], b: &[f32; 4]| a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
    let inside = |a: &[f32; 4], g: &[f32; 4]| a[0] >= g[0] && a[1] >= g[1] && a[0] + a[2] <= g[0] + g[2] && a[1] + a[3] <= g[1] + g[3];
    let mut out = Vec::new();
    for (k, (a, ra)) in boxes.iter().enumerate() {
        for (b, rb) in &boxes[k + 1..] {
            if over(ra, rb) {
                out.push((a.clone(), b.clone()));
            }
        }
    }
    // A group may hold a node whole, but not cut through one.
    for g in &ws.groups {
        let rg = [g.x as f32, g.y as f32, g.w as f32, g.h as f32];
        for (a, ra) in &boxes[..nodes] {
            if over(ra, &rg) && !inside(ra, &rg) {
                out.push((format!("group {}", g.name), a.clone()));
            }
        }
    }
    Ok(out)
}

/// The connections that cross each other as the picture of the model draws them, each pair
/// once, named by where they come from and go to. Connections from the same output or into
/// the same input run together at that end and are not counted there.
pub fn crossings(ws: &Workspace) -> Result<Vec<(String, String)>> {
    let lines = modelpic::wires(ws)?;
    let name = |i: usize| {
        let e = &ws.edges[i];
        format!("{}:{} → {}:{}", e.from.0, e.from.1, e.to.0, e.to.1)
    };
    let bounds = |l: &[(f32, f32)]| {
        l.iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])
    };
    let boxes: Vec<[f32; 4]> = lines.iter().map(|l| bounds(l)).collect();
    let mut out = Vec::new();
    for i in 0..lines.len() {
        for j in i + 1..lines.len() {
            let (a, b) = (&ws.edges[i], &ws.edges[j]);
            if a.from == b.from || a.to == b.to {
                continue;
            }
            let (p, q) = (boxes[i], boxes[j]);
            if lines[i].len() < 2 || lines[j].len() < 2 || p[2] < q[0] || q[2] < p[0] || p[3] < q[1] || q[3] < p[1] {
                continue;
            }
            // Two connections that meet only where one ends, at a node they share, do not cross.
            let shared = |t: (f32, f32)| {
                [lines[i][0], *lines[i].last().unwrap(), lines[j][0], *lines[j].last().unwrap()]
                    .iter()
                    .filter(|e| (e.0 - t.0).abs() < 1.0 && (e.1 - t.1).abs() < 1.0)
                    .count()
                    > 1
            };
            let crosses = lines[i].windows(2).any(|s| {
                lines[j].windows(2).any(|t| match cut(s[0], s[1], t[0], t[1]) {
                    Some(at) => !shared(at),
                    None => false,
                })
            });
            if crosses {
                out.push((name(i), name(j)));
            }
        }
    }
    Ok(out)
}

/// The connections that pass under a node they do not belong to, as the picture of the model
/// draws them: the connection, named by where it comes from and goes to, and the node.
pub fn hidden_wires(ws: &Workspace) -> Result<Vec<(String, String)>> {
    let lines = modelpic::wires(ws)?;
    let boxes = modelpic::boxes(ws)?;
    let mut out = Vec::new();
    for (e, line) in ws.edges.iter().zip(&lines) {
        for (id, [x, y, w, h], _) in &boxes {
            if *id == e.from.0 || *id == e.to.0 {
                continue;
            }
            if line.iter().any(|p| p.0 > x + 2.0 && p.0 < x + w - 2.0 && p.1 > y + 2.0 && p.1 < y + h - 2.0) {
                out.push((format!("{}:{} → {}:{}", e.from.0, e.from.1, e.to.0, e.to.1), id.clone()));
            }
        }
    }
    Ok(out)
}

/// Where two straight pieces cross, if they do; not where they only touch at an end.
fn cut(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> Option<(f32, f32)> {
    let r = (b.0 - a.0, b.1 - a.1);
    let s = (d.0 - c.0, d.1 - c.1);
    let den = r.0 * s.1 - r.1 * s.0;
    if den.abs() < 1e-6 {
        return None;
    }
    let t = ((c.0 - a.0) * s.1 - (c.1 - a.1) * s.0) / den;
    let u = ((c.0 - a.0) * r.1 - (c.1 - a.1) * r.0) / den;
    (t > 1e-4 && t < 1.0 - 1e-4 && u > 1e-4 && u < 1.0 - 1e-4).then_some((a.0 + t * r.0, a.1 + t * r.1))
}

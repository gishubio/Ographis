//! A QGIS style (.qml) on a layer of a map: its colours, widths, classes, labels and scales
//! put in the place of the settings of the layer, so that a look made in QGIS can be drawn
//! by Draw map, written to a QGIS project or to SLD. The style is read each time the model
//! runs, so that a change made in QGIS follows. What Ographis cannot draw, such as markers
//! along lines or rules with filters of their own, is said in the log.

use crate::mapdraw::LayerStyle;
use crate::model::{parse_number, GbError, Result};
use crate::nodes::MapLayer;
use crate::thematic::{ClassKey, OwnClass};
use roxmltree::{Document, Node};

/// Pixels to a millimetre and to a point, as Ographis draws at 96 to the inch.
const PX_PER_MM: f64 = 96.0 / 25.4;
const PX_PER_PT: f64 = 96.0 / 72.0;

/// Puts the style in `text` on the layer. What it could not take over is pushed to `notes`.
pub fn apply(text: &str, layer: &mut MapLayer, notes: &mut Vec<String>) -> Result<()> {
    // QGIS begins its styles with a DOCTYPE, which says nothing that is needed here.
    let opts = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = Document::parse_with_options(text, opts).map_err(|e| GbError(format!("This is not a QGIS style that can be read: {}", e)))?;
    let root = doc.root_element();
    if root.tag_name().name() != "qgis" {
        return Err(GbError("This is not a QGIS style: it does not begin with <qgis>.".into()));
    }
    if child(root, "pipe").is_some() || child(root, "rasterrenderer").is_some() {
        return Err(GbError("This is a style of a raster, and only styles of points, lines and areas are read.".into()));
    }
    // What is drawn at which scales: QGIS calls the farthest the minimum.
    if root.attribute("hasScaleBasedVisibilityFlag") == Some("1") {
        layer.style.scale_min = num_attr(root, "maxScale").unwrap_or(0.0).max(0.0);
        layer.style.scale_max = num_attr(root, "minScale").unwrap_or(0.0).max(0.0);
    }
    if let Some(o) = child(root, "layerOpacity").and_then(|n| n.text()).and_then(parse_number) {
        layer.style.opacity = o.clamp(0.0, 1.0) as f32;
    }
    if let Some(b) = child(root, "blendMode").and_then(|n| n.text()).and_then(|t| t.trim().parse::<i32>().ok()) {
        layer.style.blend = match b {
            0 => "",
            1 => "lighten",
            2 => "screen",
            5 => "darken",
            6 => "multiply",
            8 => "overlay",
            _ => {
                notes.push("its way of laying the layer on what is under it, which is drawn as normal".into());
                ""
            }
        }
        .to_string();
    }
    match child(root, "renderer-v2") {
        Some(r) => renderer(r, layer, notes),
        None => notes.push("no symbols, so the layer keeps its own".into()),
    }
    labels(root, layer, notes);
    Ok(())
}

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

fn children<'a, 'i>(n: Node<'a, 'i>, name: &'a str) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    n.children().filter(move |c| c.is_element() && c.tag_name().name() == name)
}

fn num_attr(n: Node, name: &str) -> Option<f64> {
    n.attribute(name).and_then(parse_number)
}

/// The properties of a symbol layer: the options of QGIS 3, or the older props.
fn props(layer: Node) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(map) = child(layer, "Option") {
        for o in children(map, "Option") {
            if let (Some(k), Some(v)) = (o.attribute("name"), o.attribute("value")) {
                out.push((k.to_string(), v.to_string()));
            }
        }
    }
    for p in children(layer, "prop") {
        if let (Some(k), Some(v)) = (p.attribute("k"), p.attribute("v")) {
            out.push((k.to_string(), v.to_string()));
        }
    }
    out
}

fn prop<'p>(ps: &'p [(String, String)], key: &str) -> Option<&'p str> {
    ps.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// A colour as QGIS writes it: "r,g,b,a", with "rgb:…" after it in later versions, "rgb:"
/// with fractions, or "#rrggbb".
pub fn colour(text: &str) -> Option<[u8; 4]> {
    let t = text.trim();
    if t.starts_with('#') {
        return crate::mapdraw::parse_color(t).ok().flatten();
    }
    if let Some(rest) = t.strip_prefix("rgb:") {
        let v: Vec<f64> = rest.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() >= 3 {
            let c = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
            return Some([c(v[0]), c(v[1]), c(v[2]), c(*v.get(3).unwrap_or(&1.0))]);
        }
        return None;
    }
    let v: Vec<u8> = t.split(',').take(4).filter_map(|x| x.trim().parse::<u8>().ok()).collect();
    match v.len() {
        3 => Some([v[0], v[1], v[2], 255]),
        4 => Some([v[0], v[1], v[2], v[3]]),
        _ => None,
    }
}

/// A length in pixels, from its value and the unit QGIS gives it. QGIS takes millimetres
/// where no unit is given. Map units cannot be known without the map, and are taken as
/// pixels.
fn length(value: Option<&str>, unit: Option<&str>, notes: &mut Vec<String>) -> Option<f32> {
    let v = value.and_then(parse_number)?;
    let px = match unit.unwrap_or("MM") {
        "Pixel" => v,
        "Point" => v * PX_PER_PT,
        "Inch" => v * 96.0,
        "MapUnit" | "RenderMetersInMapUnits" => {
            if !notes.iter().any(|n| n.starts_with("sizes in map units")) {
                notes.push("sizes in map units, which are taken as pixels".into());
            }
            v
        }
        _ => v * PX_PER_MM,
    };
    Some(px as f32)
}

/// What a symbol says: the colours and widths of the layer, and its main colour, that which
/// classes differ by.
struct Symbol {
    kind: String,
    fill: Option<[u8; 4]>,
    stroke: Option<[u8; 4]>,
    width: Option<f32>,
    size: Option<f32>,
    dash: Option<String>,
    casing: Option<([u8; 4], f32)>,
    pattern: Option<(String, Option<[u8; 4]>, Option<f32>)>,
    alpha: f32,
}

impl Symbol {
    /// The colour a class is told by: the fill of areas and points, the line of lines.
    fn main(&self) -> Option<[u8; 4]> {
        if self.kind == "line" {
            self.stroke
        } else {
            self.fill.or(self.stroke).or(self.pattern.as_ref().and_then(|p| p.1))
        }
    }
}

fn dash_of(style: Option<&str>) -> Option<String> {
    Some(
        match style? {
            "dash" => "dash",
            "dot" => "dot",
            "dash dot" | "dash dot dot" => "dashdot",
            _ => "",
        }
        .to_string(),
    )
}

/// The pattern of Ographis for a fill style of QGIS, or for the angle of hatched lines.
fn pattern_of_style(style: &str) -> Option<&'static str> {
    Some(match style {
        "b_diagonal" => "hatch",
        "f_diagonal" => "back",
        "diagonal_x" => "cross",
        "horizontal" => "horizontal",
        "vertical" => "vertical",
        "cross" => "grid",
        s if s.starts_with("dense") => "dots",
        _ => return None,
    })
}

fn pattern_of_angle(angle: f64) -> &'static str {
    let a = angle.rem_euclid(180.0);
    if !(22.5..157.5).contains(&a) {
        "horizontal"
    } else if a < 67.5 {
        "hatch"
    } else if a < 112.5 {
        "vertical"
    } else {
        "back"
    }
}

fn symbol(s: Node, notes: &mut Vec<String>) -> Symbol {
    let kind = s.attribute("type").unwrap_or("").to_string();
    let mut out = Symbol {
        kind: kind.clone(),
        fill: None,
        stroke: None,
        width: None,
        size: None,
        dash: None,
        casing: None,
        pattern: None,
        alpha: s.attribute("alpha").and_then(parse_number).unwrap_or(1.0).clamp(0.0, 1.0) as f32,
    };
    let layers: Vec<Node> = children(s, "layer").filter(|l| l.attribute("enabled") != Some("0")).collect();
    let mut lines: Vec<([u8; 4], f32, Option<String>)> = Vec::new();
    for l in &layers {
        let ps = props(*l);
        if l.descendants().any(|d| d.tag_name().name() == "Option" && d.attribute("name") == Some("active") && d.attribute("value") == Some("true")) {
            note_once(notes, "values that QGIS takes from the attributes, such as a colour from an expression");
        }
        match l.attribute("class").unwrap_or("") {
            "SimpleFill" => {
                let style = prop(&ps, "style").unwrap_or("solid");
                let c = prop(&ps, "color").and_then(colour);
                match style {
                    "solid" => out.fill = c,
                    "no" => out.fill = None,
                    s => match pattern_of_style(s) {
                        Some(p) => out.pattern = Some((p.to_string(), c, None)),
                        None => out.fill = c,
                    },
                }
                if prop(&ps, "outline_style") != Some("no") {
                    out.stroke = prop(&ps, "outline_color").and_then(colour);
                    out.width = length(prop(&ps, "outline_width"), prop(&ps, "outline_width_unit"), notes);
                    out.dash = dash_of(prop(&ps, "outline_style"));
                }
            }
            "LinePatternFill" => {
                let angle = prop(&ps, "angle").and_then(parse_number).unwrap_or(45.0);
                let every = length(prop(&ps, "distance"), prop(&ps, "distance_unit"), notes);
                let c = child(*l, "symbol").map(|sub| symbol(sub, notes)).and_then(|sub| sub.stroke);
                out.pattern = Some((pattern_of_angle(angle).to_string(), c, every));
            }
            "PointPatternFill" => {
                let every = length(prop(&ps, "distance_x"), prop(&ps, "distance_x_unit"), notes);
                let c = child(*l, "symbol").map(|sub| symbol(sub, notes)).and_then(|sub| sub.fill);
                out.pattern = Some(("dots".to_string(), c, every));
            }
            "SimpleLine" => {
                if prop(&ps, "line_style") == Some("no") {
                    continue;
                }
                if let Some(c) = prop(&ps, "line_color").and_then(colour) {
                    let w = length(prop(&ps, "line_width"), prop(&ps, "line_width_unit"), notes).unwrap_or(1.0);
                    lines.push((c, w, dash_of(prop(&ps, "line_style"))));
                }
            }
            "SimpleMarker" | "EllipseMarker" => {
                let shape = prop(&ps, "name").unwrap_or("circle");
                if shape != "circle" {
                    note_once(notes, "markers other than circles, which are drawn as circles");
                }
                out.fill = prop(&ps, "color").and_then(colour);
                if prop(&ps, "outline_style") != Some("no") {
                    out.stroke = prop(&ps, "outline_color").and_then(colour);
                    out.width = length(prop(&ps, "outline_width"), prop(&ps, "outline_width_unit"), notes);
                }
                out.size = length(prop(&ps, "size"), prop(&ps, "size_unit"), notes);
            }
            "SvgMarker" | "FontMarker" | "RasterMarker" => {
                note_once(notes, "pictures and font symbols as markers, which are drawn as circles");
                out.size = length(prop(&ps, "size"), prop(&ps, "size_unit"), notes);
            }
            "GradientFill" | "ShapeburstFill" => {
                note_once(notes, "fills that fade, which are drawn in their first colour");
                out.fill = prop(&ps, "color").or(prop(&ps, "color1")).and_then(colour);
            }
            other => note_once(notes, &format!("symbol layers of the kind {}", if other.is_empty() { "unknown" } else { other })),
        }
    }
    // The lines of a line: the widest under is the edge, the top one the line itself.
    if let Some((c, w, d)) = lines.last().cloned() {
        out.stroke = Some(c);
        out.width = Some(w);
        out.dash = d;
        if lines.len() >= 2 {
            let (bc, bw, _) = lines[0];
            if bw > w {
                out.casing = Some((bc, (bw - w) / 2.0));
            }
        }
    }
    out
}

fn note_once(notes: &mut Vec<String>, text: &str) {
    if !notes.iter().any(|n| n == text) {
        notes.push(text.to_string());
    }
}

/// Puts the look of a symbol on the style of the layer.
fn put(sym: &Symbol, st: &mut LayerStyle) {
    match sym.kind.as_str() {
        "line" => {
            st.stroke = sym.stroke;
            st.fill = None;
        }
        _ => {
            st.fill = sym.fill;
            st.stroke = sym.stroke;
        }
    }
    if let Some(w) = sym.width {
        st.width = w;
    } else if sym.stroke.is_none() {
        st.width = 0.0;
    }
    if let Some(s) = sym.size {
        st.size = s;
    }
    st.dash = sym.dash.clone().unwrap_or_default();
    match sym.casing {
        Some((c, w)) => {
            st.casing = Some(c);
            st.casing_width = w;
        }
        None => st.casing = None,
    }
    match &sym.pattern {
        Some((p, c, every)) => {
            st.pattern = p.clone();
            st.pattern_colour = *c;
            if let Some(e) = every {
                st.pattern_every = e.max(1.0);
            }
        }
        None => st.pattern = String::new(),
    }
    if sym.alpha < 1.0 {
        st.opacity *= sym.alpha;
    }
}

/// The symbols of a renderer, by their names.
fn symbols<'a, 'i>(r: Node<'a, 'i>) -> Vec<(String, Node<'a, 'i>)> {
    child(r, "symbols").map(|s| children(s, "symbol").map(|n| (n.attribute("name").unwrap_or("").to_string(), n)).collect()).unwrap_or_default()
}

/// The attribute a renderer goes by: a field, written plain or in double quotes. An
/// expression is not an attribute.
fn attribute(attr: &str) -> Option<String> {
    let a = attr.trim();
    if a.len() >= 2 && a.starts_with('"') && a.ends_with('"') && !a[1..a.len() - 1].contains('"') {
        return Some(a[1..a.len() - 1].to_string());
    }
    (!a.is_empty() && a.chars().all(|c| c.is_alphanumeric() || c == '_')).then(|| a.to_string())
}

fn renderer(r: Node, layer: &mut MapLayer, notes: &mut Vec<String>) {
    let kind = r.attribute("type").unwrap_or("");
    let syms = symbols(r);
    let find = |name: &str| syms.iter().find(|(n, _)| n == name).map(|(_, s)| *s);
    match kind {
        "singleSymbol" => {
            if let Some(s) = find("0").or(syms.first().map(|x| x.1)) {
                put(&symbol(s, notes), &mut layer.style);
            }
            layer.theme.color_by.clear();
            layer.theme.own.clear();
        }
        "categorizedSymbol" | "graduatedSymbol" => {
            let Some(attr) = attribute(r.attribute("attr").unwrap_or("")) else {
                notes.push(format!("classes by the expression {}, so the layer is drawn in one colour", r.attribute("attr").unwrap_or("")));
                if let Some(s) = syms.first() {
                    put(&symbol(s.1, notes), &mut layer.style);
                }
                return;
            };
            let graduated = kind == "graduatedSymbol";
            let items: Vec<Node> = if graduated {
                child(r, "ranges").map(|x| children(x, "range").collect()).unwrap_or_default()
            } else {
                child(r, "categories").map(|x| children(x, "category").collect()).unwrap_or_default()
            };
            let mut classes = Vec::new();
            let mut first: Option<Symbol> = None;
            let mut sizes: Vec<f32> = Vec::new();
            let mut hidden = 0;
            let mut patterns: Vec<String> = Vec::new();
            for it in &items {
                if it.attribute("render") == Some("false") {
                    hidden += 1;
                    continue;
                }
                let Some(s) = it.attribute("symbol").and_then(find) else { continue };
                let sym = symbol(s, notes);
                let pattern = sym.pattern.as_ref().map(|p| p.0.clone()).unwrap_or_default();
                if !patterns.contains(&pattern) {
                    patterns.push(pattern);
                }
                let label = it.attribute("label").unwrap_or("").to_string();
                let colour = sym.main().unwrap_or([128, 128, 128, 255]);
                if let Some(z) = sym.size {
                    sizes.push(z);
                }
                if graduated {
                    let (Some(lo), Some(hi)) = (num_attr(*it, "lower"), num_attr(*it, "upper")) else { continue };
                    classes.push(OwnClass { key: ClassKey::Range(lo, hi), colour, label });
                } else {
                    // Several values in one class come as a list.
                    let values: Vec<String> = match it.attribute("value") {
                        Some(v) => vec![v.to_string()],
                        None => it.descendants().filter(|d| d.tag_name().name() == "Option").filter_map(|d| d.attribute("value").map(str::to_string)).collect(),
                    };
                    for v in values {
                        let key = if v.is_empty() || v == "NULL" { ClassKey::Other } else { ClassKey::Value(v) };
                        classes.push(OwnClass { key, colour, label: label.clone() });
                    }
                }
                if first.is_none() {
                    first = Some(sym);
                }
            }
            if patterns.len() > 1 {
                notes.push("hatching in some classes and not in others, so each class is drawn as the first, in its own colour".into());
            }
            if hidden > 0 {
                notes.push(format!(
                    "{} {} turned off, whose features are drawn in the colour of no value",
                    hidden,
                    if hidden == 1 { "class" } else { "classes" }
                ));
            }
            if let Some(sym) = &first {
                put(sym, &mut layer.style);
            }
            if graduated && r.attribute("graduatedMethod") == Some("GraduatedSize") {
                // Sizes after the value: from the smallest symbol to the largest.
                layer.theme.size_by = attr;
                if let (Some(lo), Some(hi)) = (sizes.iter().copied().reduce(f32::min), sizes.iter().copied().reduce(f32::max)) {
                    layer.theme.size_min = lo;
                    layer.theme.size_max = hi;
                }
                note_once(notes, "sizes in classes, which grow evenly with the value instead");
                layer.theme.color_by.clear();
                layer.theme.own.clear();
            } else {
                layer.theme.color_by = attr;
                layer.theme.color_by2.clear();
                layer.theme.own = classes;
            }
        }
        "RuleRenderer" => rules(r, layer, notes),
        "heatmapRenderer" => {
            let radius = length(r.attribute("radius"), r.attribute("radius_unit").map(unit_name), notes).unwrap_or(20.0);
            layer.theme.heat = radius.max(1.0);
            layer.theme.heat_by = attribute(r.attribute("weight_expression").unwrap_or("")).unwrap_or_default();
        }
        "pointCluster" | "pointDisplacement" | "invertedPolygonRenderer" | "25dRenderer" | "mergedFeatureRenderer" => {
            if kind == "pointCluster" {
                layer.theme.cluster = length(r.attribute("tolerance"), r.attribute("toleranceUnit"), notes).unwrap_or(10.0);
            } else {
                note_once(notes, &format!("the renderer {}, of which the symbols inside are drawn", kind));
            }
            if let Some(inner) = child(r, "renderer-v2") {
                renderer(inner, layer, notes);
            }
        }
        "nullSymbol" => {
            layer.show = false;
            notes.push("no symbols, so the layer is turned off".into());
        }
        other => {
            notes.push(format!("the renderer {}, so the layer is drawn with its first symbol", other));
            if let Some(s) = syms.first() {
                put(&symbol(s.1, notes), &mut layer.style);
            }
        }
    }
}

/// The units of the heatmap are written as numbers in older styles.
fn unit_name(u: &str) -> &str {
    match u {
        "0" => "MM",
        "1" => "MapUnit",
        "2" => "Pixel",
        "4" => "Point",
        "5" => "Inch",
        x => x,
    }
}

/// Rules: as classes when each says that an attribute is a value, such as "type" = 'road',
/// with an ELSE for the rest. Otherwise the first rule's symbol for the whole layer.
fn rules(r: Node, layer: &mut MapLayer, notes: &mut Vec<String>) {
    let syms = symbols(r);
    let find = |name: &str| syms.iter().find(|(n, _)| n == name).map(|(_, s)| *s);
    let leaves: Vec<Node> =
        r.descendants().filter(|d| d.tag_name().name() == "rule" && d.attribute("symbol").is_some() && d.attribute("checkstate") != Some("0")).collect();
    let mut attr: Option<String> = None;
    let mut classes = Vec::new();
    let mut first: Option<Symbol> = None;
    let mut plain = true;
    for rule in &leaves {
        let Some(s) = rule.attribute("symbol").and_then(find) else { continue };
        let sym = symbol(s, notes);
        let colour = sym.main().unwrap_or([128, 128, 128, 255]);
        let label = rule.attribute("label").unwrap_or("").to_string();
        let filter = rule.attribute("filter").unwrap_or("").trim().to_string();
        if filter.eq_ignore_ascii_case("ELSE") {
            classes.push(OwnClass { key: ClassKey::Other, colour, label });
        } else if let Some((a, v)) = equals(&filter) {
            if attr.as_ref().is_some_and(|x| *x != a) {
                plain = false;
            }
            attr = Some(a);
            classes.push(OwnClass { key: ClassKey::Value(v), colour, label });
        } else {
            plain = false;
        }
        if first.is_none() {
            first = Some(sym);
        }
    }
    if let Some(sym) = &first {
        put(sym, &mut layer.style);
    }
    match attr {
        Some(a) if plain && classes.len() >= 2 => {
            layer.theme.color_by = a;
            layer.theme.own = classes;
        }
        _ => {
            if leaves.len() > 1 {
                notes.push("rules with filters of their own, so the layer is drawn with the symbol of the first rule".into());
            }
            layer.theme.color_by.clear();
            layer.theme.own.clear();
        }
    }
}

/// The attribute and value of a filter such as "type" = 'road' or kind = 3.
fn equals(filter: &str) -> Option<(String, String)> {
    let (a, v) = filter.split_once('=')?;
    let a = attribute(a)?;
    let v = v.trim();
    if v.contains(['=', '<', '>']) || v.to_ascii_uppercase().contains(" AND ") || v.to_ascii_uppercase().contains(" OR ") {
        return None;
    }
    let v = if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        v[1..v.len() - 1].replace("''", "'")
    } else {
        parse_number(v)?;
        v.to_string()
    };
    Some((a, v))
}

fn labels(root: Node, layer: &mut MapLayer, notes: &mut Vec<String>) {
    let Some(lab) = child(root, "labeling") else {
        if root.attribute("labelsEnabled") == Some("0") {
            layer.labels.text.clear();
        }
        return;
    };
    if root.attribute("labelsEnabled") == Some("0") {
        layer.labels.text.clear();
        return;
    }
    let settings = if lab.attribute("type") == Some("rule-based") {
        let s = lab.descendants().find(|d| d.tag_name().name() == "settings");
        if lab.descendants().filter(|d| d.tag_name().name() == "rule").count() > 1 {
            notes.push("labels by rules, of which the first is used for all".into());
        }
        s
    } else {
        child(lab, "settings")
    };
    let Some(settings) = settings else { return };
    let Some(ts) = child(settings, "text-style") else { return };
    let l = &mut layer.labels;
    l.text = ts.attribute("fieldName").unwrap_or("").trim().to_string();
    if ts.attribute("isExpression") == Some("1") && attribute(&l.text).is_none() {
        note_once(notes, "a label from an expression, which Ographis reads in its own way");
    } else if let Some(a) = attribute(&l.text) {
        l.text = a;
    }
    let unit = ts.attribute("fontSizeUnit").unwrap_or("Point");
    if let Some(z) = length(ts.attribute("fontSize"), Some(unit), notes) {
        l.size = z.clamp(4.0, 200.0);
    }
    if let Some(c) = ts.attribute("textColor").and_then(colour) {
        let a = ts.attribute("textOpacity").and_then(parse_number).unwrap_or(1.0).clamp(0.0, 1.0);
        l.colour = [c[0], c[1], c[2], (c[3] as f64 * a).round() as u8];
    }
    let weight = num_attr(ts, "fontWeight").unwrap_or(50.0);
    let named = ts.attribute("namedStyle").unwrap_or("").to_lowercase();
    // Bold is 75 in older versions of Qt and 700 in later.
    l.bold = (63.0..100.0).contains(&weight) || weight >= 600.0 || named.contains("bold");
    l.italic = ts.attribute("fontItalic") == Some("1") || named.contains("italic");
    match ts.attribute("fontCapitals") {
        Some("1") => l.upper = true,
        Some("3") => l.small_caps = true,
        _ => {}
    }
    if let Some(s) = num_attr(ts, "fontLetterSpacing").filter(|s| *s > 0.0) {
        l.tracking = ((s * PX_PER_PT) as f32 / l.size.max(1.0)).clamp(0.0, 2.0);
    }
    match child(ts, "text-buffer") {
        Some(b) if b.attribute("bufferDraw") == Some("1") => {
            l.halo = b.attribute("bufferColor").and_then(colour);
            l.halo_width = length(b.attribute("bufferSize"), Some(b.attribute("bufferSizeUnits").unwrap_or("MM")), notes).unwrap_or(1.0);
        }
        Some(_) => l.halo = None,
        None => {}
    }
    if let Some(p) = child(settings, "placement") {
        let (place, curved) = match p.attribute("placement") {
            Some("1") => ("center", false),
            Some("2") | Some("4") => ("straight", false),
            Some("3") | Some("7") => ("auto", true),
            _ => ("auto", false),
        };
        l.place = place.into();
        l.curved = curved;
    }
    if let Some(rd) = child(settings, "rendering") {
        l.all = rd.attribute("displayAll") == Some("1");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer() -> MapLayer {
        let mut rows = crate::nodes::arrange_layers(&[], &["roads".to_string()]);
        rows.remove(0)
    }

    const CATEGORIZED: &str = r##"<!DOCTYPE qgis PUBLIC 'http://mrcc.com/qgis.dtd' 'SYSTEM'>
<qgis version="3.34.4-Prizren" styleCategories="AllStyleCategories" hasScaleBasedVisibilityFlag="1" maxScale="1000" minScale="250000" labelsEnabled="1">
  <renderer-v2 type="categorizedSymbol" attr="&quot;kind&quot;" symbollevels="0" enableorderby="0" forceraster="0">
    <categories>
      <category value="road" symbol="0" label="Roads" render="true" type="string"/>
      <category value="path" symbol="1" label="Paths" render="true" type="string"/>
      <category value="" symbol="2" label="Other" render="true" type="string"/>
    </categories>
    <symbols>
      <symbol type="line" name="0" alpha="1" clip_to_extent="1" force_rhr="0">
        <layer class="SimpleLine" enabled="1" pass="0" locked="0">
          <Option type="Map">
            <Option name="line_color" value="40,40,40,255,rgb:0.16,0.16,0.16,1" type="QString"/>
            <Option name="line_width" value="1.2" type="QString"/>
            <Option name="line_width_unit" value="MM" type="QString"/>
            <Option name="line_style" value="solid" type="QString"/>
          </Option>
        </layer>
        <layer class="SimpleLine" enabled="1" pass="0" locked="0">
          <Option type="Map">
            <Option name="line_color" value="255,200,0,255" type="QString"/>
            <Option name="line_width" value="0.8" type="QString"/>
            <Option name="line_width_unit" value="MM" type="QString"/>
          </Option>
        </layer>
      </symbol>
      <symbol type="line" name="1" alpha="1">
        <layer class="SimpleLine" enabled="1"><prop k="line_color" v="120,80,40,255"/><prop k="line_width" v="2"/><prop k="line_width_unit" v="Pixel"/><prop k="line_style" v="dash"/></layer>
      </symbol>
      <symbol type="line" name="2" alpha="1">
        <layer class="SimpleLine" enabled="1"><prop k="line_color" v="#999999"/></layer>
      </symbol>
    </symbols>
  </renderer-v2>
  <labeling type="simple">
    <settings calloutType="simple">
      <text-style fieldName="name" isExpression="0" fontSize="9" fontSizeUnit="Point" fontWeight="75" fontItalic="0" textColor="10,20,30,255" fontCapitals="1">
        <text-buffer bufferDraw="1" bufferSize="0.5" bufferSizeUnits="MM" bufferColor="255,255,255,255"/>
      </text-style>
      <placement placement="3"/>
      <rendering displayAll="1"/>
    </settings>
  </labeling>
  <blendMode>6</blendMode>
  <layerOpacity>0.8</layerOpacity>
</qgis>"##;

    #[test]
    fn a_categorized_style_becomes_classes_an_edge_and_labels() {
        let mut l = layer();
        let mut notes = Vec::new();
        apply(CATEGORIZED, &mut l, &mut notes).unwrap();
        assert_eq!(l.theme.color_by, "kind");
        assert_eq!(l.theme.own.len(), 3);
        assert_eq!(l.theme.own[0], OwnClass { key: ClassKey::Value("road".into()), colour: [255, 200, 0, 255], label: "Roads".into() });
        assert_eq!(l.theme.own[2].key, ClassKey::Other);
        // The road: a yellow line on a wider dark one, in pixels at 96 to the inch.
        assert_eq!(l.style.stroke, Some([255, 200, 0, 255]));
        assert!((l.style.width - 0.8 * 96.0 / 25.4).abs() < 0.01);
        assert_eq!(l.style.casing, Some([40, 40, 40, 255]));
        assert!((l.style.casing_width - 0.2 * 96.0 / 25.4).abs() < 0.01);
        assert_eq!((l.style.scale_min, l.style.scale_max), (1000.0, 250000.0));
        assert_eq!((l.style.blend.as_str(), l.style.opacity), ("multiply", 0.8));
        assert_eq!(l.labels.text, "name");
        assert!(l.labels.bold && l.labels.upper && l.labels.curved && l.labels.all);
        assert!((l.labels.size - 12.0).abs() < 0.01);
        assert_eq!(l.labels.colour, [10, 20, 30, 255]);
        assert_eq!(l.labels.halo, Some([255, 255, 255, 255]));
        assert!(notes.is_empty(), "{:?}", notes);
    }

    #[test]
    fn a_graduated_style_becomes_ranges_and_an_area_its_fill() {
        let qml = r#"<qgis version="3.28">
  <renderer-v2 type="graduatedSymbol" attr="pop" graduatedMethod="GraduatedColor">
    <ranges>
      <range lower="0" upper="1000" symbol="0" label="Few" render="true"/>
      <range lower="1000" upper="5000" symbol="1" label="Many" render="false"/>
    </ranges>
    <symbols>
      <symbol type="fill" name="0" alpha="0.5"><layer class="SimpleFill" enabled="1"><Option type="Map">
        <Option name="color" value="200,0,0,255"/><Option name="outline_color" value="0,0,0,255"/>
        <Option name="outline_width" value="2"/><Option name="outline_width_unit" value="Pixel"/><Option name="outline_style" value="dot"/>
      </Option></layer></symbol>
      <symbol type="fill" name="1"><layer class="SimpleFill" enabled="1"><Option type="Map"><Option name="color" value="0,0,200,255"/></Option></layer></symbol>
    </symbols>
  </renderer-v2>
</qgis>"#;
        let mut l = layer();
        let mut notes = Vec::new();
        apply(qml, &mut l, &mut notes).unwrap();
        assert_eq!(l.theme.color_by, "pop");
        assert_eq!(l.theme.own, vec![OwnClass { key: ClassKey::Range(0.0, 1000.0), colour: [200, 0, 0, 255], label: "Few".into() }]);
        assert_eq!((l.style.fill, l.style.stroke, l.style.width, l.style.dash.as_str()), (Some([200, 0, 0, 255]), Some([0, 0, 0, 255]), 2.0, "dot"));
        assert_eq!(l.style.opacity, 0.5);
        assert!(notes.iter().any(|n| n.contains("turned off")));
    }

    #[test]
    fn rules_that_name_values_become_classes_and_others_say_so() {
        let qml = r#"<qgis>
  <renderer-v2 type="RuleRenderer"><rules key="r">
    <rule key="a" filter="&quot;type&quot; = 'lake'" symbol="0" label="Lake"/>
    <rule key="b" filter="ELSE" symbol="1" label="Rest"/>
  </rules><symbols>
    <symbol type="fill" name="0"><layer class="SimpleFill"><prop k="color" v="0,0,255,255"/><prop k="style" v="b_diagonal"/></layer></symbol>
    <symbol type="fill" name="1"><layer class="SimpleFill"><prop k="color" v="0,255,0,255"/></layer></symbol>
  </symbols></renderer-v2>
</qgis>"#;
        let mut l = layer();
        let mut notes = Vec::new();
        apply(qml, &mut l, &mut notes).unwrap();
        assert_eq!(l.theme.color_by, "type");
        assert_eq!(l.theme.own[0].key, ClassKey::Value("lake".into()));
        assert_eq!(l.theme.own[1].key, ClassKey::Other);
        assert_eq!((l.style.pattern.as_str(), l.style.fill), ("hatch", None));

        let odd = qml.replace("&quot;type&quot; = 'lake'", "&quot;area&quot; &gt; 100");
        let mut l = layer();
        let mut notes = Vec::new();
        apply(&odd, &mut l, &mut notes).unwrap();
        assert!(l.theme.color_by.is_empty() && notes.iter().any(|n| n.contains("first rule")));
    }

    #[test]
    fn what_is_not_a_style_of_features_is_refused() {
        let mut l = layer();
        assert!(apply("<html/>", &mut l, &mut Vec::new()).is_err());
        assert!(apply("<qgis><pipe><rasterrenderer/></pipe></qgis>", &mut l, &mut Vec::new()).is_err());
        assert!(apply("not xml", &mut l, &mut Vec::new()).is_err());
    }

    #[test]
    fn colours_in_each_way_qgis_writes_them() {
        assert_eq!(colour("1,2,3,4"), Some([1, 2, 3, 4]));
        assert_eq!(colour("1,2,3,255,rgb:0,0,0,1"), Some([1, 2, 3, 255]));
        assert_eq!(colour("rgb:1,0,0.5,1"), Some([255, 0, 128, 255]));
        assert_eq!(colour("#ff0000"), Some([255, 0, 0, 255]));
        assert_eq!(colour("red"), None);
    }
}

/// Styles saved by QGIS 3.34 itself, as a user would save them.
#[cfg(test)]
mod saved_by_qgis {
    use super::*;

    fn layer() -> MapLayer {
        crate::nodes::arrange_layers(&[], &["x".to_string()]).remove(0)
    }

    #[test]
    fn categorized_areas_with_hatching_scales_and_labels() {
        let mut l = layer();
        let mut notes = Vec::new();
        apply(include_str!("../tests/data/qml/areas_categorized.qml"), &mut l, &mut notes).unwrap();
        let keys: Vec<&ClassKey> = l.theme.own.iter().map(|c| &c.key).collect();
        assert_eq!(keys, [&ClassKey::Value("lake".into()), &ClassKey::Value("field".into()), &ClassKey::Value("forest".into()), &ClassKey::Other]);
        assert_eq!(l.theme.own[0].colour, [0, 90, 200, 255]);
        assert_eq!(l.theme.own[2].colour, [0, 120, 0, 255], "the colour of the hatching");
        assert_eq!((l.style.scale_min, l.style.scale_max, l.style.opacity, l.style.blend.as_str()), (1000.0, 250000.0, 0.8, "multiply"));
        assert_eq!((l.labels.text.as_str(), l.labels.bold), ("name", true));
        assert!(notes.iter().any(|n| n.starts_with("hatching in some classes")), "{:?}", notes);
    }

    #[test]
    fn a_road_of_two_lines_and_a_dashed_path() {
        let mut l = layer();
        let mut notes = Vec::new();
        apply(include_str!("../tests/data/qml/roads.qml"), &mut l, &mut notes).unwrap();
        assert_eq!(l.theme.own[0].colour, [255, 200, 0, 255]);
        assert_eq!(l.style.casing, Some([60, 60, 60, 255]));
        assert_eq!(l.theme.own[1].colour, [120, 80, 40, 255]);
        assert!(l.labels.curved);
        assert!(notes.is_empty(), "{:?}", notes);
    }
}

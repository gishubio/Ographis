//! A layer of a map as a Styled Layer Descriptor (SLD 1.0.0), for GeoServer and other map
//! servers to draw it as Ographis does: its colours and widths, the edges of roads, patterns,
//! classes of colour, sizes after a number, labels and the scales it is drawn at. What SLD
//! cannot say, such as a heatmap, is said in the notes.

use crate::mapdraw::{LabelSpec, LayerStyle};
use crate::thematic::{ClassKey, Look, Theme, ThemeSpec};
use std::fmt::Write as _;

/// A layer to write a style for.
pub struct SldLayer<'a> {
    /// The name of the style, as GeoServer lists it.
    pub name: &'a str,
    /// What its features are: points, lines and areas, as many as it has.
    pub families: &'a [crate::geom::Family],
    pub style: &'a LayerStyle,
    pub theme: &'a Theme,
    pub spec: &'a ThemeSpec,
    pub labels: &'a LabelSpec,
    /// The smallest and largest value sizes go by, when they go by one.
    pub size_range: Option<(f64, f64)>,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn hex(c: [u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// A number as short as it can be written.
fn n(x: f64) -> String {
    let r = (x * 1000.0).round() / 1000.0;
    if r == r.trunc() {
        format!("{}", r as i64)
    } else {
        format!("{}", r)
    }
}

fn css(name: &str, value: &str) -> String {
    format!("<CssParameter name=\"{}\">{}</CssParameter>", name, value)
}

fn property(name: &str) -> String {
    format!("<ogc:PropertyName>{}</ogc:PropertyName>", esc(name.trim()))
}

/// The opacity of a colour in a layer that is itself partly seen through.
fn alpha(c: [u8; 4], layer: f32) -> String {
    n(c[3] as f64 / 255.0 * layer.clamp(0.0, 1.0) as f64)
}

/// The dashes of a line as SLD gives them, in pixels.
fn dasharray(st: &LayerStyle, width: f32) -> Option<String> {
    let unit = width.max(1.0);
    let w = (width * 1.6).max(2.0);
    let v: Vec<f32> = match st.dash.as_str() {
        "dash" => vec![unit * 4.0, unit * 2.5],
        // A dot is a short dash with round ends.
        "dot" => vec![1.0, unit * 2.0],
        "dashdot" => vec![unit * 4.0, unit * 2.0, 1.0, unit * 2.0],
        "border_country" => vec![w * 7.0, w * 1.8, 1.0, w * 1.8],
        "border_region" => vec![w * 5.0, w * 1.5, 1.0, w * 1.5, 1.0, w * 1.5],
        "border_local" => vec![w * 3.0, w * 1.6],
        _ => return None,
    };
    Some(v.iter().map(|x| n(*x as f64)).collect::<Vec<_>>().join(" "))
}

/// A stroke: its colour, width and dashes. `width` may be an expression, for lines sized by
/// a value, and `value` an attribute that holds the colour.
fn stroke(c: [u8; 4], value: Option<&str>, width: &str, st: &LayerStyle, w: f32, cap: &str) -> String {
    let mut s = String::from("<Stroke>");
    s.push_str(&css("stroke", &value.map_or_else(|| hex(c), property)));
    s.push_str(&css("stroke-width", width));
    if c[3] < 255 || st.opacity < 1.0 {
        s.push_str(&css("stroke-opacity", &alpha(c, st.opacity)));
    }
    s.push_str(&css("stroke-linejoin", "round"));
    s.push_str(&css("stroke-linecap", cap));
    if let Some(d) = dasharray(st, w) {
        s.push_str(&css("stroke-dasharray", &d));
    }
    s.push_str("</Stroke>");
    s
}

/// The well-known mark of GeoServer that draws a pattern of Ographis.
fn pattern_mark(p: &str) -> &'static str {
    match p {
        "hatch" => "shape://slash",
        "back" => "shape://backslash",
        "cross" => "shape://times",
        "horizontal" => "shape://horline",
        "vertical" => "shape://vertline",
        "grid" => "shape://plus",
        _ => "circle",
    }
}

/// An expression for the size of a point or the width of a line after a value: from the
/// smallest to the largest, the area of a point growing with the value as in Ographis.
fn size_after(spec: &ThemeSpec, range: (f64, f64), lines: bool) -> String {
    let (lo, hi) = range;
    let (smin, smax) = (spec.size_min.max(1.0) as f64, spec.size_max.max(spec.size_min.max(1.0)) as f64);
    if hi <= lo {
        return n((smin + smax) / 2.0);
    }
    let mut s = format!("<ogc:Function name=\"Interpolate\">{}", property(&spec.size_by));
    for k in 0..=4 {
        let t = k as f64 / 4.0;
        let size = if lines { smin + (smax - smin) * t } else { (smin * smin + (smax * smax - smin * smin) * t).sqrt() };
        let _ = write!(s, "<ogc:Literal>{}</ogc:Literal><ogc:Literal>{}</ogc:Literal>", n(lo + (hi - lo) * t), n(size));
    }
    s.push_str("<ogc:Literal>numeric</ogc:Literal></ogc:Function>");
    s
}

/// The symbolizers of one look, for the families of the layer.
fn symbolizers(l: &SldLayer, look: &Look, colour_from: Option<&str>, out: &mut String) {
    let st = l.style;
    let w = st.width;
    let lines_sized = l.theme.sized_lines && !l.spec.size_by.trim().is_empty();
    let width = match l.size_range {
        Some(r) if lines_sized => size_after(l.spec, r, true),
        _ => n(w as f64),
    };
    // A colour from an attribute, as written in it, or that of the class.
    let colour = |c: Option<[u8; 4]>| -> Option<String> {
        match colour_from {
            Some(a) => Some(property(a)),
            None => c.map(hex),
        }
    };
    for f in l.families {
        match f {
            crate::geom::Family::Area => {
                out.push_str("<PolygonSymbolizer>");
                if let (Some(c), Some(v)) = (look.fill, colour(look.fill)) {
                    let _ = write!(out, "<Fill>{}{}</Fill>", css("fill", &v), css("fill-opacity", &alpha(c, st.opacity)));
                }
                if let Some(c) = look.stroke.filter(|_| w > 0.0) {
                    out.push_str(&stroke(c, None, &width, st, w, "round"));
                }
                out.push_str("</PolygonSymbolizer>");
                // A pattern over the fill, of lines or dots.
                if !st.pattern.is_empty() {
                    let c = st.pattern_colour.or(look.stroke).unwrap_or([0, 0, 0, 255]);
                    let every = st.pattern_every.max(2.0) as f64;
                    let mark = pattern_mark(&st.pattern);
                    let _ = write!(out, "<PolygonSymbolizer><Fill><GraphicFill><Graphic><Mark><WellKnownName>{}</WellKnownName>", mark);
                    if mark == "circle" {
                        let _ = write!(out, "<Fill>{}</Fill>", css("fill", &hex(c)));
                    }
                    let _ = write!(
                        out,
                        "<Stroke>{}{}</Stroke></Mark><Size>{}</Size></Graphic></GraphicFill></Fill></PolygonSymbolizer>",
                        css("stroke", &hex(c)),
                        css("stroke-width", "1"),
                        n(every)
                    );
                }
            }
            crate::geom::Family::Line => {
                if let Some(c) = look.stroke {
                    let cap = if st.dash.is_empty() { "round" } else { "butt" };
                    let _ = write!(out, "<LineSymbolizer>{}</LineSymbolizer>", stroke(c, colour_from, &width, st, w, cap));
                }
            }
            crate::geom::Family::Point => {
                let size = match l.size_range {
                    Some(r) if !l.spec.size_by.trim().is_empty() && !lines_sized => size_after(l.spec, r, false),
                    _ => n(look.size.max(1.0) as f64),
                };
                out.push_str("<PointSymbolizer><Graphic><Mark><WellKnownName>circle</WellKnownName>");
                if let (Some(c), Some(v)) = (look.fill, colour(look.fill)) {
                    let _ = write!(out, "<Fill>{}{}</Fill>", css("fill", &v), css("fill-opacity", &alpha(c, st.opacity)));
                }
                if let Some(c) = look.stroke.filter(|_| w > 0.0) {
                    let _ = write!(
                        out,
                        "<Stroke>{}{}{}</Stroke>",
                        css("stroke", &hex(c)),
                        css("stroke-width", &n(w as f64)),
                        css("stroke-opacity", &alpha(c, st.opacity))
                    );
                }
                let _ = write!(out, "</Mark><Size>{}</Size></Graphic></PointSymbolizer>", size);
            }
            crate::geom::Family::Other => {}
        }
    }
}

/// The scales a rule is drawn at, as SLD gives them: the closest first.
fn scales(st: &LayerStyle) -> String {
    let mut s = String::new();
    if st.scale_min > 0.0 {
        let _ = write!(s, "<MinScaleDenominator>{}</MinScaleDenominator>", n(st.scale_min));
    }
    if st.scale_max > 0.0 {
        let _ = write!(s, "<MaxScaleDenominator>{}</MaxScaleDenominator>", n(st.scale_max));
    }
    s
}

/// A filter that holds the features of a class.
fn filter(key: &ClassKey, attr: &str, first: bool) -> Option<String> {
    let p = property(attr);
    Some(match key {
        ClassKey::Range(lo, hi) if lo == hi => {
            format!("<ogc:Filter><ogc:PropertyIsEqualTo>{}<ogc:Literal>{}</ogc:Literal></ogc:PropertyIsEqualTo></ogc:Filter>", p, n(*lo))
        }
        ClassKey::Range(lo, hi) => {
            // The first class holds its lowest value; the others begin above it, as in Ographis.
            let low = if first { "PropertyIsGreaterThanOrEqualTo" } else { "PropertyIsGreaterThan" };
            format!(
                "<ogc:Filter><ogc:And><ogc:{low}>{p}<ogc:Literal>{}</ogc:Literal></ogc:{low}><ogc:PropertyIsLessThanOrEqualTo>{p}<ogc:Literal>{}</ogc:Literal></ogc:PropertyIsLessThanOrEqualTo></ogc:And></ogc:Filter>",
                n(*lo),
                n(*hi)
            )
        }
        ClassKey::Value(v) => {
            format!("<ogc:Filter><ogc:PropertyIsEqualTo>{}<ogc:Literal>{}</ogc:Literal></ogc:PropertyIsEqualTo></ogc:Filter>", p, esc(v))
        }
        ClassKey::NoValue => format!("<ogc:Filter><ogc:PropertyIsNull>{}</ogc:PropertyIsNull></ogc:Filter>", p),
        ClassKey::Other => "<ElseFilter/>".to_string(),
        ClassKey::Written => return None,
    })
}

/// The labels of the layer, as a symbolizer.
fn text_symbolizer(l: &SldLayer, notes: &mut Vec<String>) -> Option<String> {
    let lab = l.labels;
    let text = lab.text.trim();
    if text.is_empty() {
        return None;
    }
    if !text.chars().all(|c| c.is_alphanumeric() || c == '_') {
        notes.push(format!("the labels by the expression {}, which SLD cannot say, so they are left out", text));
        return None;
    }
    let mut label = property(text);
    if lab.upper {
        label = format!("<ogc:Function name=\"strToUpperCase\">{}</ogc:Function>", label);
    }
    let mut s = format!("<TextSymbolizer><Label>{}</Label><Font>", label);
    s.push_str(&css("font-family", "SansSerif"));
    s.push_str(&css("font-size", &n(lab.size as f64)));
    s.push_str(&css("font-style", if lab.italic { "italic" } else { "normal" }));
    s.push_str(&css("font-weight", if lab.bold { "bold" } else { "normal" }));
    s.push_str("</Font><LabelPlacement>");
    let lines = l.families.contains(&crate::geom::Family::Line);
    if lines {
        s.push_str("<LinePlacement/>");
    } else if lab.place == "center" || l.families.contains(&crate::geom::Family::Area) {
        s.push_str("<PointPlacement><AnchorPoint><AnchorPointX>0.5</AnchorPointX><AnchorPointY>0.5</AnchorPointY></AnchorPoint></PointPlacement>");
    } else {
        // Beside the point, up and to the right.
        let _ = write!(
            s,
            "<PointPlacement><AnchorPoint><AnchorPointX>0</AnchorPointX><AnchorPointY>0.5</AnchorPointY></AnchorPoint><Displacement><DisplacementX>{}</DisplacementX><DisplacementY>0</DisplacementY></Displacement></PointPlacement>",
            n((l.style.size / 2.0 + 3.0) as f64)
        );
    }
    s.push_str("</LabelPlacement>");
    if let Some(h) = lab.halo.filter(|_| lab.halo_width > 0.0) {
        let _ =
            write!(s, "<Halo><Radius>{}</Radius><Fill>{}{}</Fill></Halo>", n(lab.halo_width as f64), css("fill", &hex(h)), css("fill-opacity", &alpha(h, 1.0)));
    }
    let _ = write!(s, "<Fill>{}{}</Fill>", css("fill", &hex(lab.colour)), css("fill-opacity", &alpha(lab.colour, 1.0)));
    // What GeoServer knows beyond SLD: lines followed, and labels that may overlap.
    if lines && (lab.curved || lab.place == "auto") {
        s.push_str("<VendorOption name=\"followLine\">true</VendorOption><VendorOption name=\"maxAngleDelta\">30</VendorOption>");
    }
    if lines && lab.repeat > 0.0 {
        let _ = write!(s, "<VendorOption name=\"repeat\">{}</VendorOption>", n(lab.repeat as f64));
    }
    if lab.all {
        s.push_str("<VendorOption name=\"conflictResolution\">false</VendorOption>");
    }
    s.push_str("<VendorOption name=\"group\">yes</VendorOption></TextSymbolizer>");
    Some(s)
}

/// The SLD of a layer, and what of its look SLD cannot say.
pub fn layer_sld(l: &SldLayer) -> (String, Vec<String>) {
    let mut notes = Vec::new();
    let st = l.style;
    let spec = l.spec;
    if spec.heat > 0.0 {
        notes.push("a heatmap, which is drawn as points".into());
    }
    if spec.cluster > 0.0 {
        notes.push("clusters, which GeoServer makes with a transformation of its own".into());
    }
    if !spec.arrow_by.trim().is_empty() {
        notes.push("arrows after a direction".into());
    }
    if !spec.dots_by.trim().is_empty() {
        notes.push("dots after a value".into());
    }
    if l.theme.bivariate.is_some() {
        notes.push("two attributes in one colour".into());
    }
    if !st.arrows.is_empty() {
        notes.push("arrow heads on lines".into());
    }
    if !st.glow.is_empty() {
        notes.push(format!("a {}", st.glow));
    }
    if !st.blend.is_empty() {
        notes.push(format!("{} on what is under it", st.blend));
    }
    let base = Look { fill: st.fill, stroke: st.stroke, size: st.size };
    let classes = &l.theme.classes;
    let attr = spec.color_by.trim();
    let written = classes.iter().any(|c| c.0 == ClassKey::Written);
    let scale = scales(st);
    let mut body = String::new();
    // The edges of lines first, all under the lines themselves.
    if let Some(c) = st.casing.filter(|_| l.families.contains(&crate::geom::Family::Line)) {
        let w = st.width + 2.0 * st.casing_width;
        let edge = LayerStyle { dash: String::new(), ..st.clone() };
        let _ = write!(
            body,
            "<FeatureTypeStyle><Rule><Name>edge</Name>{}<LineSymbolizer>{}</LineSymbolizer></Rule></FeatureTypeStyle>",
            scale,
            stroke(c, None, &n(w as f64), &edge, w, "round")
        );
    }
    body.push_str("<FeatureTypeStyle>");
    if classes.is_empty() || attr.is_empty() || written {
        let _ = write!(body, "<Rule><Name>{}</Name><Title>{}</Title>{}", esc(l.name), esc(l.name), scale);
        symbolizers(l, &base, written.then_some(attr), &mut body);
        body.push_str("</Rule>");
    } else {
        let mut first = true;
        for (k, (key, look)) in classes.iter().enumerate() {
            let Some(f) = filter(key, attr, first) else { continue };
            if matches!(key, ClassKey::Range(..)) {
                first = false;
            }
            let title = l.theme.keys.get(k).map(|x| x.text.clone()).unwrap_or_default();
            let look = Look { fill: look.fill, stroke: look.stroke, size: base.size };
            let _ = write!(body, "<Rule><Name>class{}</Name><Title>{}</Title>{}{}", k + 1, esc(&title), f, scale);
            symbolizers(l, &look, None, &mut body);
            body.push_str("</Rule>");
        }
    }
    body.push_str("</FeatureTypeStyle>");
    if let Some(t) = text_symbolizer(l, &mut notes) {
        let _ = write!(body, "<FeatureTypeStyle><Rule><Name>labels</Name>{}{}</Rule></FeatureTypeStyle>", scale, t);
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<StyledLayerDescriptor version=\"1.0.0\" xmlns=\"http://www.opengis.net/sld\" xmlns:ogc=\"http://www.opengis.net/ogc\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:schemaLocation=\"http://www.opengis.net/sld http://schemas.opengis.net/sld/1.0.0/StyledLayerDescriptor.xsd\"><NamedLayer><Name>{name}</Name><UserStyle><Name>{name}</Name><Title>{name}</Title>{body}</UserStyle></NamedLayer></StyledLayerDescriptor>\n",
        name = esc(l.name),
        body = body
    );
    (indented(&xml), notes)
}

/// The XML with each element on a line of its own, indented by its depth, and an element
/// that holds only text on one line, so that it reads well in the editor of GeoServer.
fn indented(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len() * 2);
    let mut depth = 0usize;
    let mut rest = xml.trim();
    while let Some(start) = rest.find('<') {
        let Some(end) = rest[start..].find('>').map(|e| start + e + 1) else { break };
        let tag = &rest[start..end];
        rest = &rest[end..];
        let pad = |d: usize| "  ".repeat(d);
        if tag.starts_with("<?") || tag.ends_with("/>") {
            out.push_str(&pad(depth));
            out.push_str(tag);
            out.push('\n');
        } else if tag.starts_with("</") {
            depth = depth.saturating_sub(1);
            out.push_str(&pad(depth));
            out.push_str(tag);
            out.push('\n');
        } else {
            // An element with only text in it: on one line with its end.
            let text_end = rest.find('<').unwrap_or(rest.len());
            if rest[text_end..].starts_with("</") && !rest[..text_end].is_empty() {
                let close = rest[text_end..].find('>').map_or(rest.len(), |e| text_end + e + 1);
                out.push_str(&pad(depth));
                out.push_str(tag);
                out.push_str(&rest[..close]);
                out.push('\n');
                rest = &rest[close..];
            } else {
                out.push_str(&pad(depth));
                out.push_str(tag);
                out.push('\n');
                depth += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Family;

    fn parse(xml: &str) -> roxmltree::Document<'_> {
        roxmltree::Document::parse(xml).expect("well-formed XML")
    }

    #[test]
    fn a_road_with_an_edge_classes_and_labels() {
        let style = LayerStyle {
            stroke: Some([255, 200, 0, 255]),
            width: 3.0,
            casing: Some([40, 40, 40, 255]),
            casing_width: 1.0,
            scale_max: 50000.0,
            ..LayerStyle::default_for(0)
        };
        let spec = ThemeSpec { color_by: "kind".into(), ..Default::default() };
        let theme = Theme {
            classes: vec![
                (ClassKey::Value("road".into()), Look { fill: None, stroke: Some([255, 200, 0, 255]), size: 4.0 }),
                (ClassKey::Other, Look { fill: None, stroke: Some([150, 150, 150, 255]), size: 4.0 }),
            ],
            keys: vec![crate::thematic::Key { look: Look { fill: None, stroke: None, size: 1.0 }, text: "Roads & <streets>".into() }],
            ..Default::default()
        };
        let labels = LabelSpec { text: "name".into(), upper: true, ..Default::default() };
        let l = SldLayer { name: "roads", families: &[Family::Line], style: &style, theme: &theme, spec: &spec, labels: &labels, size_range: None };
        let (xml, notes) = layer_sld(&l);
        let doc = parse(&xml);
        let styles: Vec<_> = doc.descendants().filter(|n| n.tag_name().name() == "FeatureTypeStyle").collect();
        // The edge, the classes and the labels, each on its own.
        assert_eq!(styles.len(), 3);
        assert!(xml.contains("<CssParameter name=\"stroke-width\">5</CssParameter>"), "{}", xml);
        assert!(xml.contains("<ogc:Literal>road</ogc:Literal>") && xml.contains("<ElseFilter/>"));
        assert!(xml.contains("Roads &amp; &lt;streets&gt;"));
        assert!(xml.contains("<MaxScaleDenominator>50000</MaxScaleDenominator>"));
        assert!(xml.contains("strToUpperCase") && xml.contains("followLine"));
        assert!(notes.is_empty(), "{:?}", notes);
    }

    #[test]
    fn ranges_hold_their_upper_value_and_the_first_its_lower() {
        let style = LayerStyle { fill: Some([200, 0, 0, 128]), ..LayerStyle::default_for(0) };
        let spec = ThemeSpec { color_by: "pop".into(), ..Default::default() };
        let look = Look { fill: Some([200, 0, 0, 128]), stroke: None, size: 4.0 };
        let theme = Theme { classes: vec![(ClassKey::Range(0.0, 10.0), look), (ClassKey::Range(10.0, 20.5), look)], ..Default::default() };
        let labels = LabelSpec::default();
        let l = SldLayer { name: "areas", families: &[Family::Area], style: &style, theme: &theme, spec: &spec, labels: &labels, size_range: None };
        let (xml, _) = layer_sld(&l);
        parse(&xml);
        assert_eq!(xml.matches("PropertyIsGreaterThanOrEqualTo>").count(), 2, "{}", xml);
        assert_eq!(xml.matches("<ogc:PropertyIsGreaterThan>").count(), 1);
        assert!(xml.contains("<ogc:Literal>20.5</ogc:Literal>"));
        assert!(xml.contains("<CssParameter name=\"fill-opacity\">0.502</CssParameter>"));
        // Each element on its own line, indented by its depth.
        assert!(xml.contains("\n  <NamedLayer>\n    <Name>areas</Name>\n"), "{}", xml);
    }

    #[test]
    fn points_sized_by_a_value_and_what_sld_cannot_say() {
        let style = LayerStyle { pattern: "hatch".into(), dash: "dash".into(), ..LayerStyle::default_for(1) };
        let spec = ThemeSpec { size_by: "n".into(), heat: 0.0, arrow_by: "dir".into(), ..Default::default() };
        let theme = Theme::default();
        let labels = LabelSpec { text: "name || ' ' || year".into(), ..Default::default() };
        let l = SldLayer {
            name: "p",
            families: &[Family::Point, Family::Area],
            style: &style,
            theme: &theme,
            spec: &spec,
            labels: &labels,
            size_range: Some((1.0, 100.0)),
        };
        let (xml, notes) = layer_sld(&l);
        parse(&xml);
        assert!(xml.contains("<ogc:Function name=\"Interpolate\">\n") && xml.contains("<ogc:PropertyName>n</ogc:PropertyName>"));
        assert!(xml.contains("shape://slash") && xml.contains("stroke-dasharray"));
        assert!(notes.iter().any(|n| n.contains("arrows")) && notes.iter().any(|n| n.contains("expression")));
    }
}

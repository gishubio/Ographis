//! XML as data: a file or a text made into the same JSON that the JSON tools read, so that
//! records are found, flattened and picked by path in the same way; and features written as
//! XML.

use crate::model::{GbError, Result, Value};
use quick_xml::events::Event;
use serde_json::{Map, Value as Json};

/// A text that reads as a number: without a leading zero, so that codes such as 0123 stay
/// text, as they are meant.
fn number_of(s: &str) -> Option<Json> {
    let t = s.trim();
    if t.is_empty() || t.len() > 20 {
        return None;
    }
    let digits = t.trim_start_matches('-');
    if digits.len() > 1 && digits.starts_with('0') && !digits.starts_with("0.") {
        return None;
    }
    if !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | '.' | 'e' | 'E' | '+')) {
        return None;
    }
    if let Ok(i) = t.parse::<i64>() {
        return Some(Json::from(i));
    }
    t.parse::<f64>().ok().filter(|f| f.is_finite()).and_then(|f| serde_json::Number::from_f64(f).map(Json::Number))
}

/// A name without the prefix of its namespace, gml:name as name, unless prefixes are kept.
fn local(name: &str, keep: bool) -> String {
    if keep {
        return name.to_string();
    }
    name.rsplit(':').next().unwrap_or(name).to_string()
}

/// An element being read: its attributes and children so far, and its text.
struct Open {
    name: String,
    obj: Map<String, Json>,
    /// The names in `obj` that are attributes.
    attrs: Vec<String>,
    text: String,
}

impl Open {
    fn new(name: String, attrs: Map<String, Json>) -> Open {
        let names = attrs.keys().cloned().collect();
        Open { name, obj: attrs, attrs: names, text: String::new() }
    }

    /// A child element: a name that comes again becomes a list of its values, and an
    /// attribute of the same name gets an @ in front.
    fn child(&mut self, key: String, v: Json) {
        if let Some(i) = self.attrs.iter().position(|a| *a == key) {
            self.attrs.remove(i);
            if let Some(a) = self.obj.remove(&key) {
                self.obj.insert(format!("@{}", key), a);
            }
        }
        match self.obj.get_mut(&key) {
            Some(old) => {
                let first = old.take();
                *old = match first {
                    Json::Array(mut a) if a.len() > 1 => {
                        a.push(v);
                        Json::Array(a)
                    }
                    first => Json::Array(vec![first, v]),
                };
            }
            None => {
                self.obj.insert(key, v);
            }
        }
    }
}

/// What an element becomes: its text as a value when it has nothing else, or an object of
/// its attributes and children, with its text as `value`.
fn close(e: Open) -> Json {
    let text = e.text.trim();
    if e.obj.is_empty() {
        return number_of(text).unwrap_or_else(|| if text.is_empty() { Json::Null } else { Json::String(text.to_string()) });
    }
    let mut obj = e.obj;
    if !text.is_empty() {
        obj.insert("value".into(), number_of(text).unwrap_or_else(|| Json::String(text.to_string())));
    }
    Json::Object(obj)
}

/// An XML text as JSON: an object with the root element under its name. Attributes are
/// values under their names (with @ in front when a child element has the same name),
/// elements that come again are lists, and prefixes of namespaces are left off.
pub fn to_json(text: &str) -> Result<Json> {
    to_json_with(text, false)
}

/// As [`to_json`], with the prefixes of namespaces kept when `keep_prefixes`: gml:name
/// stays gml:name, so that it is not taken for another name.
pub fn to_json_with(text: &str, keep_prefixes: bool) -> Result<Json> {
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<Open> = Vec::new();
    let mut root: Option<(String, Json)> = None;
    let attrs_of = |e: &quick_xml::events::BytesStart| -> Map<String, Json> {
        let mut m = Map::new();
        for a in e.attributes().flatten() {
            let key = local(a.key.as_ref(), keep_prefixes);
            if a.key.as_ref().starts_with("xmlns") || key == "schemaLocation" {
                continue;
            }
            let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|c| c.into_owned()).unwrap_or_default();
            m.insert(key, number_of(&v).unwrap_or(Json::String(v)));
        }
        m
    };
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => stack.push(Open::new(local(e.name().as_ref(), keep_prefixes), attrs_of(&e))),
            Ok(Event::Empty(e)) => {
                let name = local(e.name().as_ref(), keep_prefixes);
                let v = close(Open::new(name.clone(), attrs_of(&e)));
                match stack.last_mut() {
                    Some(parent) => parent.child(name, v),
                    None => root = Some((name, v)),
                }
            }
            Ok(Event::Text(t)) => {
                if let Some(top) = stack.last_mut() {
                    let raw = std::borrow::Cow::<str>::Borrowed(t.as_ref()).into_owned();
                    top.text.push_str(&quick_xml::escape::unescape(&raw).map(|c| c.into_owned()).unwrap_or(raw));
                }
            }
            Ok(Event::CData(t)) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&std::borrow::Cow::<str>::Borrowed(t.as_ref()));
                }
            }
            Ok(Event::GeneralRef(r)) => {
                if let Some(top) = stack.last_mut() {
                    let name = std::borrow::Cow::<str>::Borrowed(r.as_ref()).into_owned();
                    let c = quick_xml::escape::unescape(&format!("&{};", name)).map(|c| c.into_owned()).unwrap_or_default();
                    top.text.push_str(&c);
                }
            }
            Ok(Event::End(_)) => {
                let Some(e) = stack.pop() else { break };
                let name = e.name.clone();
                let v = close(e);
                match stack.last_mut() {
                    Some(parent) => parent.child(name, v),
                    None => root = Some((name, v)),
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(GbError(format!("The XML could not be read at byte {}: {}", reader.buffer_position(), e))),
        }
    }
    let (name, v) = root.ok_or_else(|| GbError("The XML has no element.".into()))?;
    let mut m = Map::new();
    m.insert(name, v);
    Ok(Json::Object(m))
}

/// Whether a file is XML to read as records: not CityGML or LandXML, which are read as
/// what they are.
pub fn is_plain_xml(file: &std::path::Path) -> bool {
    let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ext == "xml" && !crate::citymodel::is_citygml(file) && !crate::landxml::is_landxml(file)
}

/// The namespaces of a text such as `gml=http://www.opengis.net/gml/3.2; urn:default`, one
/// by one by `;` or line: a prefix and its address, or an address alone for the namespace of
/// names without a prefix.
pub fn namespaces(text: &str) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for part in text.split([';', '\n']).map(str::trim).filter(|p| !p.is_empty()) {
        let (prefix, uri) = match part.split_once('=') {
            // An address with = in it, such as a query, has a : or / before the =.
            Some((pr, uri)) if !pr.contains([':', '/']) => (pr.trim().trim_start_matches("xmlns:").trim_start_matches("xmlns").to_string(), uri.trim()),
            _ => (String::new(), part),
        };
        let uri = uri.trim_matches('"');
        if uri.is_empty() {
            return Err(GbError(format!("The namespace {} has no address.", if prefix.is_empty() { "without a prefix" } else { &prefix })));
        }
        if !prefix.is_empty() && !prefix.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.')) {
            return Err(GbError(format!("\"{}\" cannot be the prefix of a namespace: letters, digits, _ and -.", prefix)));
        }
        out.push((prefix, uri.to_string()));
    }
    Ok(out)
}

fn esc_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn esc_attr(s: &str) -> String {
    esc_text(s).replace('"', "&quot;")
}

/// A name that XML allows: letters, digits, _, -, . and the : of a prefix, not starting with
/// a digit.
fn tag(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':') { c } else { '_' }).collect();
    if t.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') {
        t
    } else {
        format!("_{}", t)
    }
}

fn scalar(v: &Json) -> String {
    match v {
        Json::String(s) => s.clone(),
        Json::Null => String::new(),
        Json::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => i.to_string(),
            (None, Some(f)) => Value::Real(f).to_text(),
            _ => n.to_string(),
        },
        other => other.to_string(),
    }
}

/// An element of a value: an object as an element with its names as elements within it,
/// those starting with @ as XML attributes and #text as its text (or value, beside nothing
/// but XML attributes, as XML is read); a list as the element once for each; nothing as an
/// empty element. `extra` goes into the start tag, such as the namespaces of the outermost.
fn element(out: &mut String, name: &str, v: &Json, depth: usize, pretty: bool, extra: &str) {
    let (ind, nl) = if pretty { ("  ".repeat(depth), "\n") } else { (String::new(), "") };
    let name = tag(name);
    match v {
        Json::Array(items) => {
            for item in items {
                element(out, &name, item, depth, pretty, extra);
            }
        }
        Json::Object(m) => {
            let only_attrs = m.keys().filter(|k| *k != "value").all(|k| k.starts_with('@')) && m.keys().any(|k| k.starts_with('@'));
            let is_text = |k: &str| k == "#text" || (k == "value" && only_attrs && !m.contains_key("#text"));
            let mut start = format!("<{}{}", name, extra);
            for (k, a) in m.iter().filter(|(k, _)| k.starts_with('@')) {
                if !a.is_null() {
                    start.push_str(&format!(" {}=\"{}\"", tag(&k[1..]), esc_attr(&scalar(a))));
                }
            }
            let text = m.iter().find(|(k, _)| is_text(k)).map(|(_, t)| esc_text(&scalar(t))).unwrap_or_default();
            let children: Vec<(&String, &Json)> = m.iter().filter(|(k, _)| !k.starts_with('@') && !is_text(k)).collect();
            if children.is_empty() {
                if text.is_empty() {
                    out.push_str(&format!("{}{}/>{}", ind, start, nl));
                } else {
                    out.push_str(&format!("{}{}>{}</{}>{}", ind, start, text, name, nl));
                }
                return;
            }
            out.push_str(&format!("{}{}>{}{}", ind, start, text, nl));
            for (k, c) in children {
                element(out, k, c, depth + 1, pretty, "");
            }
            out.push_str(&format!("{}</{}>{}", ind, name, nl));
        }
        Json::Null => out.push_str(&format!("{}<{}{}/>{}", ind, name, extra, nl)),
        other => out.push_str(&format!("{}<{}{}>{}</{}>{}", ind, name, extra, esc_text(&scalar(other)), name, nl)),
    }
}

/// An XML document of objects: each an element `row`, within an element `outer` when there
/// is one, and otherwise the one object alone. The namespaces go on the outermost element.
pub fn document(outer: Option<&str>, row: &str, items: &[Json], ns: &[(String, String)], declaration: bool, pretty: bool) -> String {
    let xmlns: String =
        ns.iter().map(|(p, u)| if p.is_empty() { format!(" xmlns=\"{}\"", esc_attr(u)) } else { format!(" xmlns:{}=\"{}\"", p, esc_attr(u)) }).collect();
    let mut out = String::new();
    if declaration {
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
        out.push_str(if pretty { "\n" } else { "" });
    }
    match outer {
        Some(outer) => {
            let nl = if pretty { "\n" } else { "" };
            if items.is_empty() {
                out.push_str(&format!("<{}{}/>{}", tag(outer), xmlns, nl));
            } else {
                out.push_str(&format!("<{}{}>{}", tag(outer), xmlns, nl));
                for item in items {
                    element(&mut out, row, item, 1, pretty, "");
                }
                out.push_str(&format!("</{}>{}", tag(outer), nl));
            }
        }
        None => {
            for item in items {
                element(&mut out, row, item, 0, pretty, &xmlns);
            }
        }
    }
    if !pretty && !out.is_empty() && declaration {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_becomes_json_and_features_become_xml() {
        let x = r#"<?xml version="1.0"?><reg:Fastigheter xmlns:reg="urn:x"><Fastighet id="5"><Namn>Borås 1:2</Namn><Kod>0123</Kod><Area>40.5</Area><Adress typ="post"><Ort>Borås</Ort></Adress><Tel>1</Tel><Tel>2</Tel></Fastighet><Fastighet id="6"><Namn>A &amp; B</Namn></Fastighet></reg:Fastigheter>"#;
        let v = to_json(x).unwrap();
        let list = &v["Fastigheter"]["Fastighet"];
        assert_eq!(list[0]["id"], 5);
        assert_eq!(list[0]["Kod"], "0123", "a code with a leading zero stays text");
        assert_eq!(list[0]["Area"], 40.5);
        assert_eq!(list[0]["Adress"]["Ort"], "Borås");
        assert_eq!(list[0]["Adress"]["typ"], "post");
        assert_eq!(list[0]["Tel"], serde_json::json!([1, 2]));
        assert_eq!(list[1]["Namn"], "A & B");
        let item = serde_json::json!({"namn": "A<B", "adress": {"ort": "Borås", "nr": 3, "@typ": "post"}, "tel": [1, 2], "tom": null});
        let w = document(Some("rows"), "row", &[item], &namespaces("urn:x; gml=http://www.opengis.net/gml/3.2").unwrap(), true, true);
        assert!(w.contains("<rows xmlns=\"urn:x\" xmlns:gml=\"http://www.opengis.net/gml/3.2\">"), "{}", w);
        assert!(w.contains("<namn>A&lt;B</namn>") && w.contains("<adress typ=\"post\">") && w.contains("<nr>3</nr>"), "{}", w);
        assert!(w.contains("<tel>1</tel>") && w.contains("<tel>2</tel>") && w.contains("<tom/>"), "{}", w);
        // Text beside XML attributes, as XML is read.
        let one = document(None, "Pris", &[serde_json::json!({"@valuta": "SEK", "value": 12.5})], &[], false, false);
        assert_eq!(one, "<Pris valuta=\"SEK\">12.5</Pris>");
        assert_eq!(to_json(&one).unwrap()["Pris"]["valuta"], "SEK");
        // Prefixes kept or left off.
        let g = "<a:x xmlns:a=\"urn:a\"><a:name>1</a:name><b:name xmlns:b=\"urn:b\">2</b:name></a:x>";
        assert_eq!(to_json_with(g, true).unwrap()["a:x"]["b:name"], 2);
        assert_eq!(to_json(g).unwrap()["x"]["name"], serde_json::json!([1, 2]));
        assert!(to_json(&w).is_ok());
    }
}

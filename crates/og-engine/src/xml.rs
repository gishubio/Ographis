//! XML as data: a file or a text made into the same JSON that the JSON tools read, so that
//! records are found, flattened and picked by path in the same way; and features written as
//! XML.

use crate::model::{GbError, Result, Value};
use quick_xml::events::Event;
use serde_json::{Map, Value as Json};
use std::collections::HashMap;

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

/// From this size on, XML is read as it streams by, record by record, rather than whole.
pub const STREAM_FROM: u64 = 32 << 20;

/// Whether a file is in UTF-8, as streaming reads it: no other encoding declared, and no
/// byte order mark of UTF-16.
pub fn is_utf8(file: &std::path::Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 256];
    let n = std::fs::File::open(file).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    let head = &head[..n];
    if head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]) {
        return false;
    }
    let text = String::from_utf8_lossy(head).to_ascii_lowercase();
    match text.find("encoding=") {
        Some(k) => {
            let rest = text[k + 9..].trim_start_matches(['"', '\'']);
            rest.starts_with("utf-8") || rest.starts_with("utf8")
        }
        None => true,
    }
}

/// Reads the records of a large XML file as it streams by, without the whole file or the
/// whole tree in memory: each record becomes JSON as `to_json` makes it, and is handed on.
/// The records are those at the path, such as Fastigheter.Fastighet, or else the longest
/// list of elements with elements or attributes of their own, as `json::find_records` finds
/// them in the whole tree. Gives the path read, or None when there is no such list and the
/// file must be read whole. `going` is told how many bytes are read, and stops it when false.
pub fn stream_records(
    file: &std::path::Path,
    keep_prefixes: bool,
    records: Option<&str>,
    going: &dyn Fn(u64) -> bool,
    each: &mut dyn FnMut(Json),
) -> Result<Option<String>> {
    let open = || -> Result<quick_xml::Reader<std::io::BufReader<std::fs::File>>> {
        let f = std::fs::File::open(file).map_err(|e| GbError(format!("Cannot read {}: {}", file.display(), e)))?;
        Ok(quick_xml::Reader::from_reader(std::io::BufReader::with_capacity(1 << 20, f)))
    };
    let failed = |r: &quick_xml::Reader<std::io::BufReader<std::fs::File>>, e: quick_xml::Error| {
        GbError(format!("The XML could not be read at byte {}: {}", r.buffer_position(), e))
    };
    let mut buf = Vec::new();
    // The path to the records: as given, or the longest list, found in a first reading that
    // only counts.
    let target: Vec<String> = match records.map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) if r.contains(['[', ']']) => return Ok(None),
        Some(r) => r.split('.').map(|s| s.to_string()).collect(),
        None => {
            let mut reader = open()?;
            let mut path: Vec<String> = Vec::new();
            // For each open element: how many of each child it has, and which children were
            // objects (with attributes or elements).
            let mut counts: Vec<HashMap<String, usize>> = Vec::new();
            let mut objecty: Vec<bool> = Vec::new();
            let mut best: Option<(Vec<String>, usize)> = None;
            let child_of = |counts: &mut Vec<HashMap<String, usize>>, name: &str| {
                if let Some(c) = counts.last_mut() {
                    *c.entry(name.to_string()).or_default() += 1;
                }
            };
            let mut objects: std::collections::HashSet<Vec<String>> = Default::default();
            let mut events = 0u64;
            loop {
                buf.clear();
                match reader.read_event_into(&mut buf) {
                    Ok(Event::Start(e)) => {
                        let name = local(e.name().as_ref(), keep_prefixes);
                        child_of(&mut counts, &name);
                        if let Some(o) = objecty.last_mut() {
                            *o = true;
                        }
                        path.push(name);
                        counts.push(HashMap::new());
                        objecty.push(e.attributes().flatten().any(|a| !a.key.as_ref().starts_with("xmlns")));
                    }
                    Ok(Event::Empty(e)) => {
                        let name = local(e.name().as_ref(), keep_prefixes);
                        child_of(&mut counts, &name);
                        if let Some(o) = objecty.last_mut() {
                            *o = true;
                        }
                        if e.attributes().flatten().any(|a| !a.key.as_ref().starts_with("xmlns")) {
                            let mut p = path.clone();
                            p.push(name);
                            objects.insert(p);
                        }
                    }
                    Ok(Event::End(_)) => {
                        let Some(c) = counts.pop() else { break };
                        if objecty.pop() == Some(true) {
                            objects.insert(path.clone());
                        }
                        for (child, n) in c {
                            let mut p = path.clone();
                            p.push(child);
                            if n > 1 && p.len() <= 9 && best.as_ref().is_none_or(|b| n > b.1) {
                                best = Some((p, n));
                            }
                        }
                        path.pop();
                    }
                    Ok(Event::Eof) => break,
                    Ok(_) => {}
                    Err(e) => return Err(failed(&reader, e)),
                }
                events += 1;
                if events.is_multiple_of(4096) && !going(reader.buffer_position()) {
                    return Err(GbError("Stopped.".into()));
                }
            }
            // The longest list whose elements are objects.
            match best.filter(|b| objects.contains(&b.0)) {
                Some((p, _)) => p,
                None => return Ok(None),
            }
        }
    };
    let mut reader = open()?;
    let mut path: Vec<String> = Vec::new();
    // The record being read, and the elements open within it.
    let mut stack: Vec<Open> = Vec::new();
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
    let mut found = 0usize;
    let mut events = 0u64;
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = local(e.name().as_ref(), keep_prefixes);
                path.push(name.clone());
                if !stack.is_empty() || path == target {
                    stack.push(Open::new(name, attrs_of(&e)));
                }
            }
            Ok(Event::Empty(e)) => {
                let name = local(e.name().as_ref(), keep_prefixes);
                if !stack.is_empty() {
                    let v = close(Open::new(name.clone(), attrs_of(&e)));
                    if let Some(parent) = stack.last_mut() {
                        parent.child(name, v);
                    }
                } else {
                    path.push(name.clone());
                    if path == target {
                        found += 1;
                        each(close(Open::new(name, attrs_of(&e))));
                    }
                    path.pop();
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
                if let Some(e) = stack.pop() {
                    let name = e.name.clone();
                    let v = close(e);
                    match stack.last_mut() {
                        Some(parent) => parent.child(name, v),
                        None => {
                            found += 1;
                            each(v);
                        }
                    }
                }
                path.pop();
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(failed(&reader, e)),
        }
        events += 1;
        if events.is_multiple_of(4096) && !going(reader.buffer_position()) {
            return Err(GbError("Stopped.".into()));
        }
    }
    if found == 0 && records.is_some() {
        return Err(GbError(format!("There is nothing at {} in the XML.", target.join("."))));
    }
    Ok(Some(target.join(".")))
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

    #[test]
    fn records_streamed_are_those_of_the_whole_tree() {
        let text = r#"<?xml version="1.0" encoding="UTF-8"?>
<Register xmlns:x="urn:x"><Meta><Made>2026</Made></Meta>
  <Fastigheter>
    <Fastighet id="1"><Namn>Gården 1:2</Namn><Adress><Gata>Storgatan &amp; Co</Gata><Nr>4</Nr></Adress><Agare>A</Agare><Agare>B</Agare></Fastighet>
    <Fastighet id="2"><Namn><![CDATA[Ån <3>]]></Namn></Fastighet>
    <Fastighet id="3"/>
  </Fastigheter>
  <Kommun><Kod>1384</Kod></Kommun><Kommun><Kod>1480</Kod></Kommun>
</Register>"#;
        let dir = std::env::temp_dir().join(format!("og-xmlstream-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("r.xml");
        std::fs::write(&file, text).unwrap();
        assert!(is_utf8(&file));
        let lists = crate::json::Lists::Text;
        let whole = |records: Option<&str>| {
            let v = to_json(text).unwrap();
            crate::json::table_of(&v, records, lists, false, &mut Default::default()).unwrap()
        };
        let streamed = |records: Option<&str>| {
            let mut rows = crate::json::Rows::default();
            let at = stream_records(&file, false, records, &|_| true, &mut |r| rows.push(crate::json::row_of(&r, lists, false))).unwrap().unwrap();
            (rows.table(), at)
        };
        for records in [None, Some("Register.Kommun")] {
            let (t, at) = streamed(records);
            let w = whole(records);
            assert_eq!(at, records.unwrap_or("Register.Fastigheter.Fastighet"));
            assert_eq!(t.fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>(), w.fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>());
            assert_eq!(t.features.iter().map(|f| f.attrs.clone()).collect::<Vec<_>>(), w.features.iter().map(|f| f.attrs.clone()).collect::<Vec<_>>());
        }
        assert_eq!(streamed(None).0.len(), 3);
        // Another encoding is read whole.
        std::fs::write(&file, "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a/>").unwrap();
        assert!(!is_utf8(&file));
        let _ = std::fs::remove_dir_all(dir);
    }
}

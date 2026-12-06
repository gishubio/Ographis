//! IDS 1.0 on the IFC model itself: what objects must have, as buildingSMART specifies it
//! and its test cases hold implementations to. Each specification picks the objects it
//! applies to by entity, attribute, classification, property, material and what they are part
//! of, and says what they must, may or must not have. Values follow the IFC model as it is:
//! the types of attributes and properties, the units of the project, classification
//! references and their parents, materials of layers, profiles and constituents, and what an
//! occurrence has from its type.

use super::eval::{Cx, Model};
use super::express::{Ty, TypeKind};
use super::step::{File, SV};
use std::collections::HashMap;

// ---------- Reading an IDS ----------

/// A value as IDS gives it: one value, or a restriction of those allowed.
#[derive(Debug, Clone)]
pub enum IdsValue {
    Simple(String),
    Restriction(Restriction),
}

#[derive(Debug, Clone, Default)]
pub struct Restriction {
    pub enumeration: Vec<String>,
    pub patterns: Vec<regex::Regex>,
    pub min: Option<(String, bool)>,
    pub max: Option<(String, bool)>,
    pub length: Option<usize>,
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
}

#[derive(Debug, Clone)]
pub enum Facet {
    Entity { name: IdsValue, predefined: Option<IdsValue> },
    Attribute { name: IdsValue, value: Option<IdsValue> },
    Classification { system: Option<IdsValue>, value: Option<IdsValue> },
    Property { set: IdsValue, name: IdsValue, value: Option<IdsValue>, data_type: Option<String> },
    Material { value: Option<IdsValue> },
    PartOf { relation: Option<String>, entity: Option<(IdsValue, Option<IdsValue>)> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    Required,
    Optional,
    Prohibited,
}

#[derive(Debug, Clone)]
pub struct Spec {
    pub name: String,
    pub min: u32,
    /// None: unbounded.
    pub max: Option<u32>,
    pub applicability: Vec<Facet>,
    pub requirements: Vec<(Facet, Card)>,
    /// Why the specification can never be met, as when it is prohibited and still has requirements.
    pub invalid: Option<String>,
}

/// A small XML tree, in the order written, with names without their prefixes.
#[derive(Debug, Clone, Default)]
struct El {
    name: String,
    attrs: Vec<(String, String)>,
    kids: Vec<El>,
    text: String,
}

impl El {
    fn kid(&self, n: &str) -> Option<&El> {
        self.kids.iter().find(|k| k.name == n)
    }
    fn all<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a El> + 'a {
        self.kids.iter().filter(move |k| k.name == n)
    }
    fn attr(&self, n: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == n).map(|a| a.1.as_str())
    }
}

fn local(s: &str) -> String {
    s.rsplit(':').next().unwrap_or(s).to_string()
}

fn parse_xml(text: &str) -> Result<El, String> {
    use quick_xml::events::Event;
    let mut r = quick_xml::Reader::from_str(text);
    let mut stack = vec![El::default()];
    let open = |e: &quick_xml::events::BytesStart| -> El {
        let attrs = e
            .attributes()
            .flatten()
            .map(|a| (local(a.key.as_ref()), a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|v| v.into_owned()).unwrap_or_default()))
            .collect();
        El { name: local(e.name().as_ref()), attrs, ..Default::default() }
    };
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => stack.push(open(&e)),
            Ok(Event::Empty(e)) => {
                let el = open(&e);
                stack.last_mut().expect("root").kids.push(el);
            }
            Ok(Event::End(_)) => {
                let el = stack.pop().expect("open");
                stack.last_mut().ok_or("unbalanced XML")?.kids.push(el);
            }
            Ok(Event::Text(t)) => {
                if let Some(top) = stack.last_mut() {
                    let raw: &str = t.as_ref();
                    top.text.push_str(&quick_xml::escape::unescape(raw).map(|c| c.into_owned()).unwrap_or_else(|_| raw.to_string()));
                }
            }
            Ok(Event::CData(t)) => {
                if let Some(top) = stack.last_mut() {
                    let raw: &str = t.as_ref();
                    top.text.push_str(raw);
                }
            }
            Ok(Event::GeneralRef(r)) => {
                if let Some(top) = stack.last_mut() {
                    let name: &str = r.as_ref();
                    top.text.push_str(&quick_xml::escape::unescape(&format!("&{};", name)).map(|c| c.into_owned()).unwrap_or_default());
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("The IDS is not XML that can be read: {}", e)),
            _ => {}
        }
    }
    stack.pop().ok_or_else(|| "empty".into())
}

fn ids_value(el: Option<&El>) -> Result<Option<IdsValue>, String> {
    let Some(el) = el else { return Ok(None) };
    if let Some(s) = el.kid("simpleValue") {
        return Ok(Some(IdsValue::Simple(s.text.clone())));
    }
    let Some(r) = el.kid("restriction") else {
        let t = el.text.trim();
        return Ok((!t.is_empty()).then(|| IdsValue::Simple(t.to_string())));
    };
    let vals = |n: &str| -> Vec<String> { r.all(n).map(|e| e.attr("value").map(|v| v.to_string()).unwrap_or_else(|| e.text.clone())).collect() };
    let mut out = Restriction { enumeration: vals("enumeration"), ..Default::default() };
    for p in vals("pattern") {
        out.patterns.push(regex::Regex::new(&format!("^(?:{})$", xsd_regex(&p))).map_err(|e| format!("The pattern {} of the IDS cannot be read: {}", p, e))?);
    }
    out.min = vals("minInclusive").first().map(|v| (v.clone(), true)).or(vals("minExclusive").first().map(|v| (v.clone(), false)));
    out.max = vals("maxInclusive").first().map(|v| (v.clone(), true)).or(vals("maxExclusive").first().map(|v| (v.clone(), false)));
    let int = |n: &str| vals(n).first().and_then(|v| v.trim().parse().ok());
    out.length = int("length");
    out.min_length = int("minLength");
    out.max_length = int("maxLength");
    Ok(Some(IdsValue::Restriction(out)))
}

/// XSD's patterns in the words of the regex crate: \i and \c, the letters of names.
fn xsd_regex(p: &str) -> String {
    p.replace("\\i", "[_:A-Za-z]").replace("\\c", "[-._:A-Za-z0-9]")
}

fn facets(group: Option<&El>, with_card: bool) -> Result<Vec<(Facet, Card)>, String> {
    let mut out = Vec::new();
    let Some(g) = group else { return Ok(out) };
    for f in &g.kids {
        let card = if !with_card {
            Card::Required
        } else {
            match f.attr("cardinality").unwrap_or("required") {
                "optional" => Card::Optional,
                "prohibited" => Card::Prohibited,
                _ => Card::Required,
            }
        };
        let need = |v: Option<IdsValue>, what: &str| v.ok_or_else(|| format!("A facet {} of the IDS has no {}.", f.name, what));
        let facet = match f.name.as_str() {
            "entity" => Facet::Entity { name: need(ids_value(f.kid("name"))?, "name")?, predefined: ids_value(f.kid("predefinedType"))? },
            "attribute" => Facet::Attribute { name: need(ids_value(f.kid("name"))?, "name")?, value: ids_value(f.kid("value"))? },
            "classification" => Facet::Classification { system: ids_value(f.kid("system"))?, value: ids_value(f.kid("value"))? },
            "property" => Facet::Property {
                set: need(ids_value(f.kid("propertySet"))?, "property set")?,
                name: need(ids_value(f.kid("baseName"))?, "base name")?,
                value: ids_value(f.kid("value"))?,
                data_type: f.attr("dataType").map(|d| d.to_ascii_uppercase()),
            },
            "material" => Facet::Material { value: ids_value(f.kid("value"))? },
            "partOf" => Facet::PartOf {
                relation: f.attr("relation").map(|r| r.to_ascii_uppercase()),
                entity: match f.kid("entity") {
                    Some(e) => Some((need(ids_value(e.kid("name"))?, "name")?, ids_value(e.kid("predefinedType"))?)),
                    None => None,
                },
            },
            _ => continue,
        };
        out.push((facet, card));
    }
    Ok(out)
}

/// The specifications of an IDS file.
pub fn read(text: &str) -> Result<Vec<Spec>, String> {
    let root = parse_xml(text)?;
    let ids = root.kid("ids").ok_or("This is not an IDS file: it has no <ids> element.")?;
    let mut out = Vec::new();
    for (k, s) in ids.kid("specifications").map(|x| x.all("specification").collect::<Vec<_>>()).unwrap_or_default().into_iter().enumerate() {
        let app = s.kid("applicability");
        let min = app.and_then(|a| a.attr("minOccurs")).and_then(|v| v.parse().ok()).unwrap_or(1);
        let max = match app.and_then(|a| a.attr("maxOccurs")) {
            None | Some("unbounded") => None,
            Some(v) => v.parse().ok(),
        };
        let requirements = facets(s.kid("requirements"), true)?;
        let invalid = (max == Some(0) && !requirements.is_empty()).then(|| "it is prohibited and still has requirements".to_string());
        out.push(Spec {
            name: s.attr("name").filter(|n| !n.is_empty()).map(|n| n.to_string()).unwrap_or_else(|| format!("Specification {}", k + 1)),
            min,
            max,
            applicability: facets(app, false)?.into_iter().map(|f| f.0).collect(),
            requirements,
            invalid,
        });
    }
    if out.is_empty() {
        return Err("The IDS file has no specifications.".into());
    }
    Ok(out)
}

/// The name of an entity as the schema writes it, such as IfcWall.
fn label_of(m: &Model, upper: &str) -> String {
    m.s.entities.get(upper).map_or_else(|| upper.to_string(), |e| e.label.clone())
}

// ---------- Values ----------

/// A value of the model, as IDS compares it.
#[derive(Debug, Clone, PartialEq)]
enum IV {
    Str(String),
    Int(i64),
    Real(f64),
    Bool(bool),
}

/// A number written as IDS allows it: digits, a point, an exponent; not 42,3.
fn ids_number(s: &str) -> Option<f64> {
    let s = s.trim();
    let ok = !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '-' | '+')) && s.chars().any(|c| c.is_ascii_digit());
    if ok {
        s.parse().ok()
    } else {
        None
    }
}

fn ids_integer(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.chars().all(|c| c.is_ascii_digit() || c == '-' || c == '+') {
        s.parse().ok()
    } else {
        None
    }
}

/// Equal as IDS has reals: within a millionth of one plus the value, either way.
fn near(expected: f64, v: f64) -> bool {
    let tol = 1e-6 * (1.0 + expected.abs()) * (1.0 + 1e-9);
    v >= expected - tol && v <= expected + tol
}

fn simple_matches(s: &str, v: &IV) -> bool {
    match v {
        IV::Str(x) => x == s,
        IV::Int(i) => ids_integer(s).is_some_and(|n| n == *i),
        IV::Real(r) => ids_number(s).is_some_and(|n| near(n, *r)),
        IV::Bool(b) => (s == "true" && *b) || (s == "false" && !*b),
    }
}

fn bound_ok(bound: &Option<(String, bool)>, v: f64, upper: bool) -> bool {
    let Some((b, inclusive)) = bound else { return true };
    let Some(b) = ids_number(b) else { return false };
    match (upper, inclusive) {
        (false, true) => v >= b,
        (false, false) => v > b,
        (true, true) => v <= b,
        (true, false) => v < b,
    }
}

fn matches(want: &IdsValue, v: &IV) -> bool {
    match want {
        IdsValue::Simple(s) => simple_matches(s, v),
        IdsValue::Restriction(r) => {
            if !r.enumeration.is_empty() && !r.enumeration.iter().any(|e| simple_matches(e, v)) {
                return false;
            }
            if !r.patterns.is_empty() {
                // Patterns are for text alone.
                let IV::Str(s) = v else { return false };
                if !r.patterns.iter().any(|p| p.is_match(s)) {
                    return false;
                }
            }
            if r.min.is_some() || r.max.is_some() {
                let n = match v {
                    IV::Int(i) => *i as f64,
                    IV::Real(x) => *x,
                    _ => return false,
                };
                if !bound_ok(&r.min, n, false) || !bound_ok(&r.max, n, true) {
                    return false;
                }
            }
            if r.length.is_some() || r.min_length.is_some() || r.max_length.is_some() {
                let IV::Str(s) = v else { return false };
                let n = s.chars().count();
                if r.length.is_some_and(|l| n != l) || r.min_length.is_some_and(|l| n < l) || r.max_length.is_some_and(|l| n > l) {
                    return false;
                }
            }
            true
        }
    }
}

/// Text of a name, an entity or a type, matched as IDS has it.
fn name_matches(want: &IdsValue, s: &str) -> bool {
    matches(want, &IV::Str(s.to_string()))
}

fn show(v: &IdsValue) -> String {
    match v {
        IdsValue::Simple(s) => format!("'{}'", s),
        IdsValue::Restriction(r) => {
            let mut parts = Vec::new();
            if !r.enumeration.is_empty() {
                parts.push(format!("one of {}", r.enumeration.join(", ")));
            }
            if !r.patterns.is_empty() {
                parts.push(format!(
                    "like {}",
                    r.patterns.iter().map(|p| p.as_str().trim_start_matches("^(?:").trim_end_matches(")$").to_string()).collect::<Vec<_>>().join(" or ")
                ));
            }
            if let Some((m, i)) = &r.min {
                parts.push(format!("{} {}", if *i { "at least" } else { "more than" }, m));
            }
            if let Some((m, i)) = &r.max {
                parts.push(format!("{} {}", if *i { "at most" } else { "less than" }, m));
            }
            if parts.is_empty() {
                "a value".into()
            } else {
                parts.join(", ")
            }
        }
    }
}

// ---------- The model ----------

/// A property by its name, with its values and their types; None when they cannot be compared.
type Props = (String, Option<Vec<(IV, String)>>);

struct Ctx<'m, 'a> {
    m: &'m Model<'a>,
    f: &'a File,
    /// What the units of the project are, to SI: by unit type, such as LENGTHUNIT.
    units: HashMap<String, f64>,
    ifc2x3: bool,
}

impl Ctx<'_, '_> {
    fn ty(&self, id: u64) -> &str {
        self.m.type_of(id).unwrap_or("")
    }
    fn args(&self, id: u64) -> &[SV] {
        self.f.get(id).and_then(|i| i.parts.first()).map_or(&[], |p| p.1.as_slice())
    }
    /// An explicit attribute by its name, with its declared type.
    fn attr(&self, id: u64, name: &str) -> Option<(&SV, &Ty)> {
        let info = self.m.info.get(self.ty(id))?;
        let k = info.explicit.iter().position(|a| a.0 == name.to_ascii_uppercase())?;
        Some((self.args(id).get(k)?, &info.explicit[k].2))
    }
    fn text(&self, id: u64, name: &str) -> Option<String> {
        match self.attr(id, name)?.0 {
            SV::Str(s) if !s.is_empty() => Some(s.clone()),
            SV::Enum(e) => Some(e.clone()),
            SV::Typed(_, v) => match v.as_ref() {
                SV::Str(s) if !s.is_empty() => Some(s.clone()),
                _ => None,
            },
            _ => None,
        }
    }
    fn reference(&self, id: u64, name: &str) -> Option<u64> {
        match self.attr(id, name)?.0 {
            SV::Ref(r) => Some(*r),
            _ => None,
        }
    }
    fn references(&self, id: u64, name: &str) -> Vec<u64> {
        match self.attr(id, name).map(|a| a.0) {
            Some(SV::List(l)) => l.iter().filter_map(|v| if let SV::Ref(r) = v { Some(*r) } else { None }).collect(),
            Some(SV::Ref(r)) => vec![*r],
            _ => Vec::new(),
        }
    }
    fn isa(&self, id: u64, ent: &str) -> bool {
        self.m.isa(id, ent)
    }
    /// The records that point to one through an attribute of an entity, as an inverse.
    fn back(&self, id: u64, ent: &str, attr: &str) -> Vec<u64> {
        Cx::new(self.m).inverse_ids(id, ent, &attr.to_ascii_uppercase())
    }
    /// The type object of an occurrence, if it has one.
    fn type_object(&self, id: u64) -> Option<u64> {
        if self.ifc2x3 {
            // IFC2X3: IfcRelDefinesByType among the IsDefinedBy relations.
            return self.back(id, "IFCRELDEFINESBYTYPE", "RelatedObjects").first().and_then(|r| self.reference(*r, "RelatingType"));
        }
        self.back(id, "IFCRELDEFINESBYTYPE", "RelatedObjects").first().and_then(|r| self.reference(*r, "RelatingType"))
    }
    fn is_type(&self, id: u64) -> bool {
        self.isa(id, "IFCTYPEOBJECT")
    }

    // ----- Entities -----

    /// The predefined type of an object: its own, or for USERDEFINED its object or element
    /// type, and otherwise that of its type object.
    fn predefined(&self, id: u64) -> Option<String> {
        let own = self.text(id, "PredefinedType");
        let user = |of: u64| -> Option<String> {
            for n in ["ObjectType", "ElementType", "ProcessType"] {
                if let Some(t) = self.text(of, n) {
                    return Some(t);
                }
            }
            None
        };
        match own.as_deref() {
            Some("USERDEFINED") => return user(id),
            Some("NOTDEFINED") | None => {}
            Some(_) => return own,
        }
        if let Some(t) = self.type_object(id) {
            return match self.text(t, "PredefinedType").as_deref() {
                Some("USERDEFINED") => user(t),
                Some("NOTDEFINED") | None => own,
                Some(p) => Some(p.to_string()),
            };
        }
        own
    }

    /// Whether an object is of the entity: by its class, or in IFC2X3 by the class its type
    /// object has, as an IfcFlowTerminal of an IfcAirTerminalType is an air terminal.
    fn entity_names(&self, id: u64) -> Vec<String> {
        let mut out = vec![self.ty(id).to_string()];
        if self.ifc2x3 {
            if let Some(t) = self.type_object(id) {
                if let Some(n) = self.ty(t).strip_suffix("TYPE") {
                    if !self.m.s.entities.contains_key(n) {
                        out.push(n.to_string());
                    }
                }
            }
        }
        out
    }

    fn entity_ok(&self, id: u64, name: &IdsValue, predefined: &Option<IdsValue>) -> bool {
        if !self.entity_names(id).iter().any(|n| name_matches(name, n)) {
            return false;
        }
        match predefined {
            None => true,
            Some(p) => {
                // USERDEFINED itself, or what the user defined it as.
                let raw = self.text(id, "PredefinedType").or_else(|| self.type_object(id).and_then(|t| self.text(t, "PredefinedType")));
                self.predefined(id).is_some_and(|v| name_matches(p, &v)) || raw.is_some_and(|v| v == "USERDEFINED" && name_matches(p, &v))
            }
        }
    }

    // ----- Values of attributes and properties -----

    /// The simple values of a value of the model: none for references and lists.
    fn values(&self, v: &SV, ty: Option<&Ty>) -> Option<IV> {
        let s = &self.m.s;
        // What the declared type comes down to, through defined types.
        let mut base = ty.cloned();
        while let Some(Ty::Named(n)) = &base {
            match s.types.get(n).map(|t| &t.kind) {
                Some(TypeKind::Alias(inner)) => base = Some(inner.clone()),
                _ => break,
            }
        }
        match v {
            SV::Null | SV::Derived | SV::Ref(_) | SV::List(_) | SV::Bin(_) => None,
            SV::Str(x) => (!x.is_empty()).then(|| IV::Str(x.clone())),
            SV::Int(i) => Some(match base {
                Some(Ty::Real) | Some(Ty::Number) => IV::Real(*i as f64),
                _ => IV::Int(*i),
            }),
            SV::Real(r) => Some(IV::Real(*r)),
            SV::Enum(e) => match (e.as_str(), &base) {
                ("T", Some(Ty::Boolean) | Some(Ty::Logical)) => Some(IV::Bool(true)),
                ("F", Some(Ty::Boolean) | Some(Ty::Logical)) => Some(IV::Bool(false)),
                ("U", Some(Ty::Logical)) => None,
                _ => Some(IV::Str(e.clone())),
            },
            SV::Typed(t, inner) => self.values(inner, Some(&Ty::Named(t.clone()))),
        }
    }

    /// A typed value of a property, in SI units, with its type.
    fn measure(&self, v: &SV) -> Option<(IV, String)> {
        let SV::Typed(t, _) = v else { return None };
        let iv = self.values(v, None)?;
        Some((self.to_si(iv, t), t.clone()))
    }

    fn to_si(&self, iv: IV, measure: &str) -> IV {
        let unit = match measure {
            "IFCLENGTHMEASURE" | "IFCPOSITIVELENGTHMEASURE" | "IFCNONNEGATIVELENGTHMEASURE" => "LENGTHUNIT",
            "IFCAREAMEASURE" => "AREAUNIT",
            "IFCVOLUMEMEASURE" => "VOLUMEUNIT",
            "IFCMASSMEASURE" => "MASSUNIT",
            "IFCTIMEMEASURE" => "TIMEUNIT",
            "IFCPLANEANGLEMEASURE" | "IFCPOSITIVEPLANEANGLEMEASURE" => "PLANEANGLEUNIT",
            "IFCTHERMODYNAMICTEMPERATUREMEASURE" => "THERMODYNAMICTEMPERATUREUNIT",
            _ => return iv,
        };
        match (self.units.get(unit), iv) {
            (Some(k), IV::Real(r)) => IV::Real(r * k),
            (Some(k), IV::Int(i)) => IV::Real(i as f64 * k),
            (_, iv) => iv,
        }
    }

    // ----- Properties -----

    /// The property sets of an object: its own, and those of its type that it does not have
    /// by the same name, and for a material those of the material.
    fn psets(&self, id: u64) -> Vec<(String, u64, bool)> {
        let mut out = Vec::new();
        let named = |p: u64| self.text(p, "Name").unwrap_or_default();
        if self.is_type(id) {
            for p in self.references(id, "HasPropertySets") {
                out.push((named(p), p, false));
            }
        } else {
            for r in self.back(id, "IFCRELDEFINESBYPROPERTIES", "RelatedObjects") {
                for p in self.references(r, "RelatingPropertyDefinition") {
                    out.push((named(p), p, false));
                }
            }
            if let Some(t) = self.type_object(id) {
                for p in self.references(t, "HasPropertySets") {
                    out.push((named(p), p, true));
                }
            }
        }
        // Material properties.
        if self.isa(id, "IFCMATERIAL") {
            for p in self.back(id, "IFCMATERIALPROPERTIES", "Material") {
                out.push((named(p), p, false));
            }
            if self.ifc2x3 {
                for p in self.back(id, "IFCEXTENDEDMATERIALPROPERTIES", "Material") {
                    out.push((named(p), p, false));
                }
            }
        }
        out
    }

    /// The properties of an object matching a set and a name: per matching set, the
    /// property with its values, or None for a set without it. The occurrence's own
    /// properties override those of its type, property by property.
    #[allow(clippy::type_complexity)]
    fn properties(&self, id: u64, set: &IdsValue, name: &IdsValue) -> Vec<(String, Option<String>, Option<Vec<(IV, String)>>)> {
        let sets: Vec<(String, u64, bool)> = self.psets(id).into_iter().filter(|(n, _, _)| name_matches(set, n)).collect();
        let mut own: Vec<(String, String, Option<Vec<(IV, String)>>)> = Vec::new();
        let mut from_type = Vec::new();
        let mut names: Vec<String> = Vec::new();
        for (pn, p, typed) in &sets {
            if !names.contains(pn) {
                names.push(pn.clone());
            }
            for (prop, vals) in self.props(*p).into_iter().filter(|(n, _)| name_matches(name, n)) {
                if *typed {
                    from_type.push((pn.clone(), prop, vals));
                } else {
                    own.push((pn.clone(), prop, vals));
                }
            }
        }
        for t in from_type {
            if !own.iter().any(|o| o.0 == t.0 && o.1 == t.1) {
                own.push(t);
            }
        }
        let mut out: Vec<(String, Option<String>, Option<Vec<(IV, String)>>)> = Vec::new();
        for n in names {
            let mine: Vec<_> = own.iter().filter(|o| o.0 == n).collect();
            if mine.is_empty() {
                out.push((n, None, None));
            }
            for o in mine {
                out.push((o.0.clone(), Some(o.1.clone()), o.2.clone()));
            }
        }
        out
    }

    /// The properties of a set, by name: their values in SI units with their types; None
    /// for a property whose value cannot be compared, such as a reference or a complex one.
    fn props(&self, pset: u64) -> Vec<Props> {
        let mut out = Vec::new();
        let ty = self.ty(pset).to_string();
        let items: Vec<u64> = if self.isa(pset, "IFCELEMENTQUANTITY") {
            self.references(pset, "Quantities")
        } else if ty == "IFCPROPERTYSET" || self.isa(pset, "IFCMATERIALPROPERTIES") || ty == "IFCEXTENDEDMATERIALPROPERTIES" {
            let key = if ty == "IFCEXTENDEDMATERIALPROPERTIES" {
                "ExtendedProperties"
            } else if ty == "IFCPROPERTYSET" {
                "HasProperties"
            } else {
                "Properties"
            };
            self.references(pset, key)
        } else {
            // A predefined property set: its own attributes are its properties.
            let info = &self.m.info[&ty];
            let root = self.m.info.get("IFCPROPERTYSETDEFINITION").map_or(0, |i| i.explicit.len());
            for (k, (_, label, aty, _, _)) in info.explicit.iter().enumerate().skip(root) {
                let v = self.args(pset).get(k);
                let tname = match aty {
                    Ty::Named(n) => n.clone(),
                    _ => String::new(),
                };
                let vals = v.and_then(|v| self.values(v, Some(aty))).map(|iv| vec![(iv, tname)]);
                out.push((label.clone(), Some(vals.unwrap_or_default())));
            }
            return out;
        };
        for p in items {
            let name = self.text(p, "Name").unwrap_or_default();
            let t = self.ty(p).to_string();
            let a = self.args(p);
            let vals: Option<Vec<(IV, String)>> = match t.as_str() {
                "IFCPROPERTYSINGLEVALUE" => Some(self.attr(p, "NominalValue").and_then(|(v, _)| self.measure(v)).into_iter().collect()),
                "IFCPROPERTYENUMERATEDVALUE" => Some(self.list(p, "EnumerationValues")),
                "IFCPROPERTYLISTVALUE" => Some(self.list(p, "ListValues")),
                "IFCPROPERTYBOUNDEDVALUE" => Some(
                    ["UpperBoundValue", "LowerBoundValue", "SetPointValue"].iter().filter_map(|n| self.attr(p, n).and_then(|(v, _)| self.measure(v))).collect(),
                ),
                "IFCPROPERTYTABLEVALUE" => {
                    let mut v = self.list(p, "DefiningValues");
                    v.extend(self.list(p, "DefinedValues"));
                    Some(v)
                }
                t if t.starts_with("IFCQUANTITY") => {
                    let measure = match t {
                        "IFCQUANTITYLENGTH" => "IFCLENGTHMEASURE",
                        "IFCQUANTITYAREA" => "IFCAREAMEASURE",
                        "IFCQUANTITYVOLUME" => "IFCVOLUMEMEASURE",
                        "IFCQUANTITYCOUNT" => "IFCCOUNTMEASURE",
                        "IFCQUANTITYWEIGHT" => "IFCMASSMEASURE",
                        "IFCQUANTITYTIME" => "IFCTIMEMEASURE",
                        "IFCQUANTITYNUMBER" => "IFCNUMERICMEASURE",
                        _ => "",
                    };
                    // The value is the fourth attribute of every quantity.
                    Some(a.get(3).and_then(|v| self.values(v, Some(&Ty::Real))).map(|iv| (self.to_si(iv, measure), measure.to_string())).into_iter().collect())
                }
                _ => None,
            };
            out.push((name, vals));
        }
        out
    }

    fn list(&self, p: u64, attr: &str) -> Vec<(IV, String)> {
        match self.attr(p, attr).map(|a| a.0) {
            Some(SV::List(l)) => l.iter().filter_map(|v| self.measure(v)).collect(),
            _ => Vec::new(),
        }
    }

    // ----- Materials -----

    /// The names and categories of what an object is made of: its own materials, or those
    /// of its type.
    fn materials(&self, id: u64) -> Option<Vec<String>> {
        let rel = |of: u64| -> Vec<u64> {
            self.back(of, "IFCRELASSOCIATESMATERIAL", "RelatedObjects").into_iter().filter_map(|r| self.reference(r, "RelatingMaterial")).collect()
        };
        let mut mats = rel(id);
        if mats.is_empty() {
            if let Some(t) = self.type_object(id) {
                mats = rel(t);
            }
        }
        if mats.is_empty() {
            return None;
        }
        let mut out = Vec::new();
        for m in mats {
            self.material_names(m, &mut out, 0);
        }
        Some(out)
    }

    fn material_names(&self, m: u64, out: &mut Vec<String>, depth: u32) {
        if depth > 6 {
            return;
        }
        for n in ["Name", "Category", "LayerSetName"] {
            if let Some(t) = self.text(m, n) {
                out.push(t);
            }
        }
        let ty = self.ty(m).to_string();
        let mut next = |r: u64| self.material_names(r, out, depth + 1);
        match ty.as_str() {
            "IFCMATERIALLAYERSET" => self.references(m, "MaterialLayers").into_iter().for_each(&mut next),
            "IFCMATERIALLAYER" | "IFCMATERIALLAYERWITHOFFSETS" | "IFCMATERIALPROFILE" | "IFCMATERIALPROFILEWITHOFFSETS" | "IFCMATERIALCONSTITUENT" => {
                if let Some(r) = self.reference(m, "Material") {
                    next(r)
                }
            }
            "IFCMATERIALPROFILESET" => self.references(m, "MaterialProfiles").into_iter().for_each(&mut next),
            "IFCMATERIALCONSTITUENTSET" => self.references(m, "MaterialConstituents").into_iter().for_each(&mut next),
            "IFCMATERIALLIST" => self.references(m, "Materials").into_iter().for_each(&mut next),
            "IFCMATERIALLAYERSETUSAGE" => {
                if let Some(r) = self.reference(m, "ForLayerSet") {
                    next(r)
                }
            }
            "IFCMATERIALPROFILESETUSAGE" | "IFCMATERIALPROFILESETUSAGETAPERING" => {
                if let Some(r) = self.reference(m, "ForProfileSet") {
                    next(r)
                }
            }
            _ => {}
        }
    }

    // ----- Classifications -----

    /// The classifications of an object: by system, the values of its references and of
    /// their parents. An occurrence's own reference in a system overrides its type's.
    fn classifications(&self, id: u64) -> Vec<(String, Vec<String>)> {
        let of = |o: u64| -> Vec<u64> {
            let mut r: Vec<u64> = self
                .back(o, "IFCRELASSOCIATESCLASSIFICATION", "RelatedObjects")
                .into_iter()
                .filter_map(|r| self.reference(r, "RelatingClassification"))
                .collect();
            if !self.ifc2x3 {
                for e in self.back(o, "IFCEXTERNALREFERENCERELATIONSHIP", "RelatedResourceObjects") {
                    if let Some(x) = self.reference(e, "RelatingReference") {
                        r.push(x);
                    }
                }
            }
            r
        };
        let mut own: Vec<(String, Vec<String>)> = of(id).into_iter().map(|r| self.classification(r)).collect();
        if let Some(t) = self.type_object(id) {
            for (system, values) in of(t).into_iter().map(|r| self.classification(r)) {
                if !own.iter().any(|(s, _)| *s == system) {
                    own.push((system, values));
                }
            }
        }
        own
    }

    /// The system of a reference, and its value and those of its parents.
    fn classification(&self, r: u64) -> (String, Vec<String>) {
        let mut values = Vec::new();
        let mut cur = r;
        for _ in 0..20 {
            if self.isa(cur, "IFCCLASSIFICATION") {
                return (self.text(cur, "Name").unwrap_or_default(), values);
            }
            for n in ["Identification", "ItemReference"] {
                if let Some(v) = self.text(cur, n) {
                    values.push(v);
                }
            }
            match self.reference(cur, "ReferencedSource") {
                Some(next) => cur = next,
                None => break,
            }
        }
        (String::new(), values)
    }

    // ----- What an object is part of -----

    /// The wholes an object is part of through a relation, also indirectly.
    fn wholes(&self, id: u64, relation: Option<&str>) -> Vec<u64> {
        let step = |o: u64, rel: &str| -> Vec<u64> {
            match rel {
                "IFCRELAGGREGATES" => {
                    self.back(o, "IFCRELAGGREGATES", "RelatedObjects").into_iter().filter_map(|r| self.reference(r, "RelatingObject")).collect()
                }
                "IFCRELASSIGNSTOGROUP" => {
                    self.back(o, "IFCRELASSIGNSTOGROUP", "RelatedObjects").into_iter().filter_map(|r| self.reference(r, "RelatingGroup")).collect()
                }
                "IFCRELCONTAINEDINSPATIALSTRUCTURE" => self
                    .back(o, "IFCRELCONTAINEDINSPATIALSTRUCTURE", "RelatedElements")
                    .into_iter()
                    .filter_map(|r| self.reference(r, "RelatingStructure"))
                    .collect(),
                "IFCRELNESTS" => self.back(o, "IFCRELNESTS", "RelatedObjects").into_iter().filter_map(|r| self.reference(r, "RelatingObject")).collect(),
                "IFCRELVOIDSELEMENT" => self
                    .back(o, "IFCRELVOIDSELEMENT", "RelatedOpeningElement")
                    .into_iter()
                    .filter_map(|r| self.reference(r, "RelatingBuildingElement"))
                    .collect(),
                "IFCRELFILLSELEMENT" => self
                    .back(o, "IFCRELFILLSELEMENT", "RelatedBuildingElement")
                    .into_iter()
                    .filter_map(|r| self.reference(r, "RelatingOpeningElement"))
                    .collect(),
                _ => Vec::new(),
            }
        };
        let mut out = Vec::new();
        match relation {
            Some("IFCRELCONTAINEDINSPATIALSTRUCTURE") => {
                // The container of the object or of a whole it is aggregated in, and the
                // wholes that container is part of.
                let mut seeds = vec![id];
                seeds.extend(self.chain(id, &|o| step(o, "IFCRELAGGREGATES")));
                for s in seeds {
                    for c in step(s, "IFCRELCONTAINEDINSPATIALSTRUCTURE") {
                        if !out.contains(&c) {
                            out.push(c);
                        }
                        for up in self.chain(c, &|o| step(o, "IFCRELAGGREGATES")) {
                            if !out.contains(&up) {
                                out.push(up);
                            }
                        }
                    }
                }
            }
            Some(rel) => out = self.chain(id, &|o| step(o, rel)),
            None => {
                let all = |o: u64| -> Vec<u64> {
                    ["IFCRELAGGREGATES", "IFCRELASSIGNSTOGROUP", "IFCRELCONTAINEDINSPATIALSTRUCTURE", "IFCRELNESTS", "IFCRELVOIDSELEMENT", "IFCRELFILLSELEMENT"]
                        .iter()
                        .flat_map(|r| step(o, r))
                        .collect()
                };
                out = self.chain(id, &all);
            }
        }
        out
    }

    /// Up a relation as far as it goes, each whole once.
    fn chain(&self, id: u64, step: &dyn Fn(u64) -> Vec<u64>) -> Vec<u64> {
        let mut out = Vec::new();
        let mut todo = step(id);
        while let Some(w) = todo.pop() {
            if w == id || out.contains(&w) || out.len() > 1000 {
                continue;
            }
            out.push(w);
            todo.extend(step(w));
        }
        out
    }

    // ----- Facets -----

    /// Whether an object meets a facet as required, and why not when it does not.
    fn facet(&self, id: u64, f: &Facet) -> Result<(), String> {
        match f {
            Facet::Entity { name, predefined } => {
                if self.entity_ok(id, name, predefined) {
                    Ok(())
                } else {
                    Err(format!("is not {}{}", show(name), predefined.as_ref().map_or(String::new(), |p| format!(" of the type {}", show(p)))))
                }
            }
            Facet::Attribute { name, value } => {
                let info = self.m.info.get(self.ty(id)).ok_or("is of no class of the schema")?;
                let mut found = false;
                for (k, (_, label, aty, _, _)) in info.explicit.iter().enumerate() {
                    if !name_matches(name, label) || info.derived_here.contains(&k) {
                        continue;
                    }
                    let Some(v) = self.args(id).get(k) else { continue };
                    let has = match v {
                        SV::Null | SV::Derived => false,
                        SV::Str(s) => !s.is_empty(),
                        SV::List(l) => !l.is_empty(),
                        SV::Enum(e) => e != "U" || !matches!(self.base(aty), Some(Ty::Logical)),
                        _ => true,
                    };
                    if !has {
                        continue;
                    }
                    match value {
                        None => found = true,
                        Some(want) => {
                            if self.values(v, Some(aty)).is_some_and(|iv| matches(want, &iv)) {
                                found = true;
                            }
                        }
                    }
                }
                if found {
                    Ok(())
                } else {
                    Err(match value {
                        Some(v) => format!("has no attribute {} that is {}", show(name), show(v)),
                        None => format!("has no value for the attribute {}", show(name)),
                    })
                }
            }
            Facet::Classification { system, value } => {
                let cls = self.classifications(id);
                let ok = cls.iter().any(|(s, values)| {
                    system.as_ref().is_none_or(|want| name_matches(want, s)) && value.as_ref().is_none_or(|want| values.iter().any(|v| name_matches(want, v)))
                });
                if ok {
                    Ok(())
                } else {
                    Err(format!(
                        "is not classified{}{}",
                        system.as_ref().map_or(String::new(), |s| format!(" in {}", show(s))),
                        value.as_ref().map_or(String::new(), |v| format!(" as {}", show(v)))
                    ))
                }
            }
            Facet::Material { value } => match (self.materials(id), value) {
                (None, _) => Err("has no material".into()),
                (Some(_), None) => Ok(()),
                (Some(names), Some(want)) => {
                    if names.iter().any(|n| name_matches(want, n)) {
                        Ok(())
                    } else {
                        Err(format!("is not of the material {}", show(want)))
                    }
                }
            },
            Facet::Property { set, name, value, data_type } => {
                let found = self.properties(id, set, name);
                if found.is_empty() {
                    return Err(format!("has no property {}.{}", show(set), show(name)));
                }
                for (pset_name, prop, vals) in found {
                    let Some(prop) = prop else {
                        return Err(format!("has {} without {}", pset_name, show(name)));
                    };
                    let Some(vals) = vals else {
                        return Err(format!("has {}.{}, which cannot be compared", pset_name, prop));
                    };
                    // A value: not empty, not unknown.
                    let vals: Vec<(IV, String)> = vals.into_iter().filter(|(v, _)| !matches!(v, IV::Str(s) if s.is_empty())).collect();
                    if vals.is_empty() {
                        return Err(format!("has {}.{} without a value", pset_name, prop));
                    }
                    if let Some(dt) = data_type {
                        if !vals.iter().any(|(_, t)| t == dt) {
                            return Err(format!("has {}.{} not as {}", pset_name, prop, dt));
                        }
                    }
                    if let Some(want) = value {
                        if !vals.iter().any(|(v, _)| matches(want, v)) {
                            return Err(format!("has {}.{} that is not {}", pset_name, prop, show(want)));
                        }
                    }
                }
                Ok(())
            }
            Facet::PartOf { relation, entity } => {
                let wholes = self.wholes(id, relation.as_deref());
                let ok = match entity {
                    None => !wholes.is_empty(),
                    Some((n, p)) => wholes.iter().any(|w| self.entity_ok(*w, n, p)),
                };
                if ok {
                    Ok(())
                } else {
                    Err(format!(
                        "is not part of {}{}",
                        entity.as_ref().map_or("anything".to_string(), |(n, _)| show(n)),
                        relation.as_ref().map_or(String::new(), |r| format!(" through {}", r))
                    ))
                }
            }
        }
    }

    /// No attribute of the name has anything at all, not even an empty text.
    fn attribute_absent(&self, id: u64, name: &IdsValue) -> bool {
        let Some(info) = self.m.info.get(self.ty(id)) else { return true };
        info.explicit.iter().enumerate().all(|(k, a)| !name_matches(name, &a.1) || matches!(self.args(id).get(k), None | Some(SV::Null) | Some(SV::Derived)))
    }

    fn base(&self, ty: &Ty) -> Option<Ty> {
        let mut base = ty.clone();
        while let Ty::Named(n) = &base {
            match self.m.s.types.get(n).map(|t| &t.kind) {
                Some(TypeKind::Alias(inner)) => base = inner.clone(),
                _ => return Some(base),
            }
        }
        Some(base)
    }

    /// A facet with its cardinality: required as above, optional when the object has
    /// nothing of it, prohibited as the opposite of required.
    fn requirement(&self, id: u64, f: &Facet, card: Card) -> Result<(), String> {
        let r = self.facet(id, f);
        match card {
            Card::Required => r,
            Card::Prohibited => match r {
                Ok(()) => Err(format!("must not: {}", describe(f))),
                Err(_) => Ok(()),
            },
            Card::Optional => {
                if r.is_ok() {
                    return Ok(());
                }
                // Optional: fine when the object has nothing of the kind at all.
                let absent = match f {
                    Facet::Attribute { name, .. } => self.attribute_absent(id, name),
                    Facet::Property { set, name, .. } => self.properties(id, set, name).iter().all(|p| p.1.is_none()),
                    Facet::Classification { .. } => self.classifications(id).is_empty(),
                    Facet::Material { .. } => self.materials(id).is_none(),
                    Facet::PartOf { relation, .. } => self.wholes(id, relation.as_deref()).is_empty(),
                    Facet::Entity { .. } => false,
                };
                if absent {
                    Ok(())
                } else {
                    r
                }
            }
        }
    }
}

fn describe(f: &Facet) -> String {
    match f {
        Facet::Entity { name, .. } => format!("be {}", show(name)),
        Facet::Attribute { name, value } => format!("have {}{}", show(name), value.as_ref().map_or(String::new(), |v| format!(" = {}", show(v)))),
        Facet::Classification { system, value } => format!(
            "be classified{}{}",
            system.as_ref().map_or(String::new(), |s| format!(" in {}", show(s))),
            value.as_ref().map_or(String::new(), |v| format!(" as {}", show(v)))
        ),
        Facet::Property { set, name, value, .. } => {
            format!("have {}.{}{}", show(set), show(name), value.as_ref().map_or(String::new(), |v| format!(" = {}", show(v))))
        }
        Facet::Material { value } => format!("be of the material {}", value.as_ref().map_or("any".into(), show)),
        Facet::PartOf { entity, .. } => format!("be part of {}", entity.as_ref().map_or("anything".to_string(), |(n, _)| show(n))),
    }
}

/// The units of the project, as factors to SI: millimetres as 0.001 and so on.
fn units(m: &Model, f: &File) -> HashMap<String, f64> {
    let mut out = HashMap::new();
    let cx = Cx::new(m);
    let _ = &cx;
    let prefix = |p: &str| match p {
        "EXA" => 1e18,
        "PETA" => 1e15,
        "TERA" => 1e12,
        "GIGA" => 1e9,
        "MEGA" => 1e6,
        "KILO" => 1e3,
        "HECTO" => 1e2,
        "DECA" => 1e1,
        "DECI" => 1e-1,
        "CENTI" => 1e-2,
        "MILLI" => 1e-3,
        "MICRO" => 1e-6,
        "NANO" => 1e-9,
        "PICO" => 1e-12,
        _ => 1.0,
    };
    for inst in &f.insts {
        let Some((ty, a)) = inst.parts.first() else { continue };
        if ty != "IFCUNITASSIGNMENT" {
            continue;
        }
        let Some(SV::List(us)) = a.first() else { continue };
        for u in us {
            let SV::Ref(r) = u else { continue };
            let Some(ui) = f.get(*r) else { continue };
            let Some((uty, ua)) = ui.parts.first() else { continue };
            let kind = |k: usize| match ua.get(k) {
                Some(SV::Enum(e)) => Some(e.clone()),
                _ => None,
            };
            match uty.as_str() {
                "IFCSIUNIT" => {
                    if let Some(k) = kind(1) {
                        let p = match ua.get(2) {
                            Some(SV::Enum(e)) => prefix(e),
                            _ => 1.0,
                        };
                        // Areas and volumes: the prefix squared or cubed.
                        let factor = match k.as_str() {
                            "AREAUNIT" => p * p,
                            "VOLUMEUNIT" => p * p * p,
                            "MASSUNIT" => {
                                // The SI unit of mass is the kilogram.
                                p / 1000.0
                            }
                            _ => p,
                        };
                        out.insert(k, factor);
                    }
                }
                "IFCCONVERSIONBASEDUNIT" => {
                    if let (Some(k), Some(SV::Ref(mwu))) = (kind(1), ua.get(3)) {
                        if let Some((_, ma)) = f.get(*mwu).and_then(|i| i.parts.first().cloned()) {
                            let value = match ma.first() {
                                Some(SV::Typed(_, v)) => match v.as_ref() {
                                    SV::Real(x) => Some(*x),
                                    SV::Int(i) => Some(*i as f64),
                                    _ => None,
                                },
                                _ => None,
                            };
                            let base = match ma.get(1) {
                                Some(SV::Ref(bu)) => f.get(*bu).and_then(|i| i.parts.first()).map_or(1.0, |(_, ba)| match ba.get(2) {
                                    Some(SV::Enum(e)) => prefix(e),
                                    _ => 1.0,
                                }),
                                _ => 1.0,
                            };
                            if let Some(v) = value {
                                out.insert(k, v * base);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// What came of one specification: the objects it applies to, those that fail with why,
/// and whether the specification is met as a whole.
#[derive(Debug, Clone)]
pub struct SpecResult {
    pub name: String,
    pub applicable: Vec<u64>,
    pub failures: Vec<Failure>,
    pub passed: bool,
    /// Why the specification fails as a whole, beyond its objects.
    pub why: Option<String>,
}

/// An object that fails a specification, and why.
#[derive(Debug, Clone)]
pub struct Failure {
    pub id: u64,
    pub line: u32,
    pub class: String,
    pub global_id: String,
    pub why: Vec<String>,
}

/// Checks a file against the specifications of an IDS.
pub fn check(specs: &[Spec], file: &File) -> Result<Vec<SpecResult>, String> {
    let s = super::schema_for(&file.schema).ok_or_else(|| format!("The schema {} is not IFC2X3, IFC4 or IFC4X3.", file.schema))?;
    let m = Model::new(s, file);
    let cx = Ctx { m: &m, f: file, units: units(&m, file), ifc2x3: s.name == "IFC2X3" };
    let mut out = Vec::new();
    for spec in specs {
        let applicable: Vec<u64> = file
            .insts
            .iter()
            .filter(|i| i.parts.len() == 1)
            .map(|i| i.id)
            .filter(|id| !spec.applicability.is_empty() && spec.applicability.iter().all(|f| cx.facet(*id, f).is_ok()))
            .collect();
        let mut failures = Vec::new();
        for &id in &applicable {
            let why: Vec<String> = spec.requirements.iter().filter_map(|(f, c)| cx.requirement(id, f, *c).err()).collect();
            if !why.is_empty() {
                let inst = file.get(id);
                let global_id = match inst.and_then(|i| i.parts.first()).and_then(|p| p.1.first()) {
                    Some(SV::Str(g)) if cx.isa(id, "IFCROOT") => g.clone(),
                    _ => String::new(),
                };
                failures.push(Failure {
                    id,
                    line: inst.map_or(0, |i| i.line),
                    class: cx.m.info.get(cx.ty(id)).map_or(String::new(), |_| label_of(&m, cx.ty(id))),
                    global_id,
                    why,
                });
            }
        }
        let n = applicable.len() as u32;
        let why = if let Some(w) = &spec.invalid {
            Some(format!("The specification cannot be met: {}", w))
        } else if n < spec.min {
            Some(format!("The model must have at least {} such objects, and has {}", spec.min, n))
        } else if spec.max.is_some_and(|mx| n > mx) {
            Some(if spec.max == Some(0) {
                format!("The model must have no such objects, and has {}", n)
            } else {
                format!("The model may have at most {} such objects, and has {}", spec.max.unwrap_or(0), n)
            })
        } else {
            None
        };
        out.push(SpecResult { name: spec.name.clone(), passed: why.is_none() && failures.is_empty(), applicable, failures, why });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    /// buildingSMART's test cases for IDS 1.0, where they are: each pair of an IDS and an IFC
    /// file must pass or fail as its name says. Set OG_IDS_TESTCASES to their folder.
    #[test]
    fn the_test_cases_of_buildingsmart() {
        let Ok(dir) = std::env::var("OG_IDS_TESTCASES") else { return };
        let mut wrong = Vec::new();
        let mut n = 0;
        let mut walk = vec![std::path::PathBuf::from(dir)];
        while let Some(d) = walk.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk.push(p);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "ids") {
                    continue;
                }
                let name = p.file_stem().unwrap().to_string_lossy().to_string();
                let want = name.starts_with("pass-");
                let ifc = p.with_extension("ifc");
                let got = (|| -> Result<bool, String> {
                    let specs = super::read(&std::fs::read_to_string(&p).map_err(|e| e.to_string())?)?;
                    let (file, _) = super::super::step::read(&std::fs::read(&ifc).map_err(|e| e.to_string())?);
                    Ok(super::check(&specs, &file)?.iter().all(|r| r.passed))
                })()
                .unwrap_or(false);
                n += 1;
                if got != want {
                    wrong.push(format!("{}/{}", d.file_name().unwrap().to_string_lossy(), name));
                }
            }
        }
        wrong.sort();
        assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), n, wrong.join("\n"));
    }
}

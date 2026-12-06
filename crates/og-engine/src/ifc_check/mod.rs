//! Checks an IFC file against the specification of its version: the syntax of STEP
//! (ISO 10303-21), the schema (classes, attributes and their types, how many may point back),
//! the rules of the schema as its EXPRESS has them, and a few things of good practice. The
//! schemas are those of buildingSMART: IFC2X3 TC1, IFC4 ADD2 TC1 and IFC4.3 ADD2.

pub mod eval;
pub mod express;
pub mod ids;
pub mod step;

use eval::{Cx, Ent, Model, Val};
use express::{Expr, Schema, Ty, TypeKind};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;
use step::SV;

/// How far a file is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// The syntax and the schema.
    Schema,
    /// Also the rules of the schema and good practice.
    All,
}

/// One thing a file does not keep.
#[derive(Debug, Clone, PartialEq)]
pub struct Remark {
    pub id: Option<u64>,
    pub line: u32,
    pub class: String,
    pub global_id: String,
    /// Such as IfcAxis2Placement3D.AxisAndRefDirProvision, or Syntax and Schema for those.
    pub rule: String,
    /// error, or warning for good practice.
    pub level: &'static str,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct Report {
    pub schema: String,
    pub records: usize,
    pub remarks: Vec<Remark>,
    /// Rules that could not be worked out: how many times, and why the first time.
    pub not_checked: BTreeMap<String, (usize, String)>,
}

static SCHEMAS: [OnceLock<Result<Schema, String>>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];

/// The schema of a version, read once.
pub fn schema_for(name: &str) -> Option<&'static Schema> {
    let n = name.to_ascii_uppercase();
    let (k, text) = if n == "IFC2X3" || n.starts_with("IFC2X3_") {
        (0, include_str!("schemas/IFC2X3_TC1.exp"))
    } else if n == "IFC4" || n.starts_with("IFC4_ADD") {
        (1, include_str!("schemas/IFC4_ADD2_TC1.exp"))
    } else if n.starts_with("IFC4X3") {
        (2, include_str!("schemas/IFC4X3_ADD2.exp"))
    } else {
        return None;
    };
    SCHEMAS[k].get_or_init(|| express::read(text)).as_ref().ok()
}

fn show(m: &Model, v: &SV) -> String {
    match v {
        SV::Null => "nothing ($)".into(),
        SV::Derived => "*".into(),
        SV::Ref(r) => format!("#{} {}", r, m.f.get(*r).and_then(|i| i.parts.first()).map_or("(not there)", |p| label_of(m.s, &p.0))),
        SV::Int(i) => format!("the integer {}", i),
        SV::Real(r) => format!("the number {}", r),
        SV::Str(s) => format!("the text '{}'", s.chars().take(40).collect::<String>()),
        SV::Bin(_) => "a binary".into(),
        SV::Enum(e) => format!(".{}.", e),
        SV::List(l) => format!("a list of {}", l.len()),
        SV::Typed(t, _) => format!("{}(...)", label_of(m.s, t)),
    }
}

fn label_of<'s>(s: &'s Schema, name: &'s str) -> &'s str {
    s.entities.get(name).map(|e| e.label.as_str()).or_else(|| s.types.get(name).map(|t| t.label.as_str())).unwrap_or(name)
}

fn ty_label(s: &Schema, ty: &Ty) -> String {
    match ty {
        Ty::Integer => "INTEGER".into(),
        Ty::Real => "REAL".into(),
        Ty::Number => "NUMBER".into(),
        Ty::Str => "STRING".into(),
        Ty::Binary => "BINARY".into(),
        Ty::Boolean => "BOOLEAN".into(),
        Ty::Logical => "LOGICAL".into(),
        Ty::Generic => "GENERIC".into(),
        Ty::Named(n) => label_of(s, n).to_string(),
        Ty::Agg { of, .. } => format!("a list of {}", ty_label(s, of)),
    }
}

/// What a select allows: entities and defined types, also through selects within it.
struct Selects {
    of: HashMap<String, (HashSet<String>, HashSet<String>)>,
}

impl Selects {
    fn new(s: &Schema) -> Selects {
        let mut of = HashMap::new();
        for (name, t) in &s.types {
            if let TypeKind::Select(_) = t.kind {
                let (mut ents, mut types) = (HashSet::new(), HashSet::new());
                let mut todo = vec![name.clone()];
                let mut seen = HashSet::new();
                while let Some(n) = todo.pop() {
                    if !seen.insert(n.clone()) {
                        continue;
                    }
                    match s.types.get(&n).map(|t| &t.kind) {
                        Some(TypeKind::Select(items)) => todo.extend(items.iter().cloned()),
                        Some(_) => {
                            types.insert(n);
                        }
                        None => {
                            ents.insert(n);
                        }
                    }
                }
                of.insert(name.clone(), (ents, types));
            }
        }
        Selects { of }
    }
}

fn bound(e: &Option<Box<Expr>>) -> Option<i64> {
    match e.as_deref() {
        Some(Expr::Int(i)) => Some(*i),
        _ => None,
    }
}

/// Whether a value of the file fits a type of the schema; what is wrong when not.
fn conform(m: &Model, sel: &Selects, v: &SV, ty: &Ty) -> Result<(), String> {
    let want = || ty_label(m.s, ty);
    let wrong = || Err(format!("should be {}, not {}", want(), show(m, v)));
    match ty {
        Ty::Integer => matches!(v, SV::Int(_)).then_some(()).ok_or(()).or_else(|_| wrong()),
        // A real is written with its point: 0 is an integer, 0. a real.
        Ty::Real => matches!(v, SV::Real(_)).then_some(()).ok_or(()).or_else(|_| wrong()),
        Ty::Number => matches!(v, SV::Int(_) | SV::Real(_)).then_some(()).ok_or(()).or_else(|_| wrong()),
        Ty::Str => matches!(v, SV::Str(_)).then_some(()).ok_or(()).or_else(|_| wrong()),
        Ty::Binary => matches!(v, SV::Bin(_)).then_some(()).ok_or(()).or_else(|_| wrong()),
        Ty::Boolean => matches!(v, SV::Enum(e) if e == "T" || e == "F").then_some(()).ok_or(()).or_else(|_| wrong()),
        Ty::Logical => matches!(v, SV::Enum(e) if e == "T" || e == "F" || e == "U").then_some(()).ok_or(()).or_else(|_| wrong()),
        Ty::Generic => Ok(()),
        Ty::Agg { lo, hi, optional, of, .. } => {
            let SV::List(items) = v else { return wrong() };
            let (lo, hi) = (bound(lo), bound(hi));
            if lo.is_some_and(|l| (items.len() as i64) < l) || hi.is_some_and(|h| items.len() as i64 > h) {
                let range = match (lo, hi) {
                    (Some(l), Some(h)) if l == h => format!("{}", l),
                    (Some(l), Some(h)) => format!("{} to {}", l, h),
                    (Some(l), None) => format!("at least {}", l),
                    _ => "fewer".into(),
                };
                return Err(format!("has {} items, where {} are allowed", items.len(), range));
            }
            for (k, it) in items.iter().enumerate() {
                if matches!(it, SV::Null) {
                    if !optional {
                        return Err(format!("item {} is empty ($), which is not allowed", k + 1));
                    }
                    continue;
                }
                conform(m, sel, it, of).map_err(|e| format!("item {} {}", k + 1, e))?;
            }
            Ok(())
        }
        Ty::Named(n) => {
            if m.s.entities.contains_key(n) {
                return match v {
                    SV::Ref(r) => {
                        if m.f.get(*r).is_none() || m.isa(*r, n) {
                            Ok(())
                        } else {
                            wrong()
                        }
                    }
                    _ => wrong(),
                };
            }
            let Some(t) = m.s.types.get(n) else { return Ok(()) };
            match &t.kind {
                TypeKind::Alias(inner) => match v {
                    // A type written out where it is the only one allowed: not as STEP wants it, but harmless.
                    SV::Typed(t2, x) if t2 == n => conform(m, sel, x, inner),
                    _ => conform(m, sel, v, inner),
                },
                TypeKind::Enum(items) => match v {
                    SV::Enum(e) if items.iter().any(|i| i == e) => Ok(()),
                    SV::Enum(e) => Err(format!(".{}. is not one of {}", e, want())),
                    _ => wrong(),
                },
                TypeKind::Select(_) => {
                    let (ents, types) = &sel.of[n];
                    match v {
                        SV::Ref(r) => {
                            if m.f.get(*r).is_none() || ents.iter().any(|e| m.isa(*r, e)) {
                                Ok(())
                            } else {
                                wrong()
                            }
                        }
                        SV::Typed(t2, x) => {
                            if types.contains(t2) {
                                conform(m, sel, x, &Ty::Named(t2.clone()))
                            } else {
                                Err(format!("{} is not one of the types of {}", label_of(m.s, t2), want()))
                            }
                        }
                        _ => Err(format!("should be one of {}, written with its type, not {}", want(), show(m, v))),
                    }
                }
            }
        }
    }
}

const GUID_CHARS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// The rules of defined types on the values of a record, such as a day of 1 to 31.
type Found = Vec<(String, Result<Option<bool>, String>, String)>;

fn type_rules(cx: &mut Cx, v: &SV, ty: &Ty, out: &mut Found) {
    match (v, ty) {
        (SV::Null | SV::Derived | SV::Ref(_), _) => {}
        (SV::List(items), Ty::Agg { of, .. }) => items.iter().for_each(|i| type_rules(cx, i, of, out)),
        (_, Ty::Named(n)) => {
            let s = cx.m.s;
            let Some(t) = s.types.get(n) else { return };
            match &t.kind {
                TypeKind::Alias(inner) => {
                    let inner_v = match v {
                        SV::Typed(t2, x) if t2 == n => x,
                        _ => v,
                    };
                    if n == "IFCGLOBALLYUNIQUEID" {
                        if let SV::Str(g) = inner_v {
                            let ok = g.len() == 22 && g.chars().all(|c| GUID_CHARS.contains(c)) && matches!(g.chars().next(), Some('0'..='3'));
                            out.push((
                                "IfcGloballyUniqueId.Format".into(),
                                Ok(Some(ok)),
                                format!("'{}' is not 22 characters of IFC's base 64 that make a 128-bit number", g),
                            ));
                        }
                    }
                    for (label, e) in &t.wheres {
                        let me = cx.m.convert(inner_v, inner);
                        let r = cx.rule(&me, e);
                        out.push((format!("{}.{}", t.label, label), r, format!("the value {} does not keep it", show(cx.m, inner_v))));
                    }
                    type_rules(cx, inner_v, inner, out);
                }
                TypeKind::Select(_) => {
                    if let SV::Typed(t2, x) = v {
                        type_rules(cx, &SV::Typed(t2.clone(), x.clone()), &Ty::Named(t2.clone()), out);
                    }
                }
                TypeKind::Enum(_) => {}
            }
        }
        _ => {}
    }
}

/// Checks a file. `going` is asked now and then, and stops the check when false.
pub fn check(bytes: &[u8], depth: Depth, going: &(dyn Fn() -> bool + Sync)) -> Report {
    // On all cores, with room for rules that go deep.
    match rayon::ThreadPoolBuilder::new().stack_size(32 << 20).build() {
        Ok(pool) => pool.install(|| check_in(bytes, depth, going)),
        Err(_) => check_in(bytes, depth, going),
    }
}

/// What came of a record: its remarks, and the rules that could not be worked out, with why.
type PerRecord = (Vec<Remark>, Vec<(String, String)>);

fn check_in(bytes: &[u8], depth: Depth, going: &(dyn Fn() -> bool + Sync)) -> Report {
    let (file, syntax) = step::read(bytes);
    let mut report = Report { schema: file.schema.clone(), records: file.insts.len(), ..Default::default() };
    for e in syntax {
        report.remarks.push(Remark {
            id: e.id,
            line: e.line,
            class: String::new(),
            global_id: String::new(),
            rule: "Syntax".into(),
            level: "error",
            message: e.message,
        });
    }
    let Some(s) = schema_for(&file.schema) else {
        report.remarks.push(Remark {
            id: None,
            line: 1,
            class: String::new(),
            global_id: String::new(),
            rule: "Schema".into(),
            level: "error",
            message: format!(
                "The schema {} is not IFC2X3, IFC4 or IFC4X3, so only the syntax was checked",
                if file.schema.is_empty() { "(none)" } else { &file.schema }
            ),
        });
        return report;
    };
    let m = Model::new(s, &file);
    let sel = Selects::new(s);
    let gid_of = |id: u64| -> String {
        let Some(inst) = file.get(id) else { return String::new() };
        match (inst.parts.len(), inst.parts[0].1.first()) {
            (1, Some(SV::Str(g))) if m.isa(id, "IFCROOT") => g.clone(),
            _ => String::new(),
        }
    };

    // Each record, on all cores.
    let per: Vec<PerRecord> = file
        .insts
        .par_iter()
        .map(|inst| {
            let mut out = Vec::new();
            let mut skipped = Vec::new();
            if !going() {
                return (out, skipped);
            }
            let id = inst.id;
            let mut say = |rule: &str, level: &'static str, class: &str, message: String| {
                out.push(Remark { id: Some(id), line: inst.line, class: class.to_string(), global_id: gid_of(id), rule: rule.into(), level, message })
            };
            for (ty, args) in &inst.parts {
                let Some(e) = s.entities.get(ty) else {
                    say("Schema", "error", ty, format!("{} is not a class of {}", ty, s.name));
                    continue;
                };
                let class = e.label.as_str();
                let info = &m.info[ty];
                if e.abstract_ {
                    say("Schema", "error", class, format!("{} is abstract: only its subtypes may be in a file", class));
                }
                if inst.parts.len() > 1 {
                    // The attributes of a complex record are spread over its parts: not checked one by one.
                    continue;
                }
                if args.len() != info.explicit.len() {
                    say("Schema", "error", class, format!("{} has {} attributes, not {}", class, info.explicit.len(), args.len()));
                }
                for (k, (_, label, aty, optional, _)) in info.explicit.iter().enumerate() {
                    let Some(v) = args.get(k) else { continue };
                    if info.derived_here.contains(&k) {
                        if *v != SV::Derived {
                            say("Schema", "error", class, format!("{} is worked out for {}, so it should be *, not {}", label, class, show(&m, v)));
                        }
                        continue;
                    }
                    match v {
                        SV::Derived => say("Schema", "error", class, format!("{} is *, but it is not worked out for {}", label, class)),
                        SV::Null if !optional => say("Schema", "error", class, format!("{} is required, but empty ($)", label)),
                        SV::Null => {}
                        _ => {
                            if let Err(why) = conform(&m, &sel, v, aty) {
                                say("Schema", "error", class, format!("{} {}", label, why));
                            }
                        }
                    }
                }
                // References to records that are not there.
                let mut refs = Vec::new();
                for v in args {
                    collect_refs(v, &mut refs);
                }
                if let Some(r) = refs.iter().find(|r| file.get(**r).is_none()) {
                    say("Schema", "error", class, format!("refers to #{}, which is not there", r));
                }
                // How many records point back, as the inverse attributes allow.
                let cx = Cx::new(&m);
                for (owner, j) in &info.inverses {
                    let inv = &s.entities[owner].inverse[*j];
                    let n = cx.inverse_ids(id, &inv.of, &inv.for_attr).len() as i64;
                    let (lo, hi) = match inv.agg {
                        Some((_, lo, hi)) => (lo, hi),
                        None => (1, Some(1)),
                    };
                    if n < lo || hi.is_some_and(|h| n > h) {
                        let allowed = match hi {
                            Some(h) if h == lo => format!("{}", h),
                            Some(h) => format!("{} to {}", lo, h),
                            None => format!("at least {}", lo),
                        };
                        say(
                            "Schema",
                            "error",
                            class,
                            format!(
                                "{}: {} {} point to it through {}, where {} are allowed",
                                inv.label,
                                n,
                                label_of(s, &inv.of),
                                label_of(s, &inv.for_attr),
                                allowed
                            ),
                        );
                    }
                }
                if depth == Depth::All {
                    let mut cx = Cx::new(&m);
                    let me = Val::Ent(Ent::File(id));
                    for (owner, j) in &info.wheres {
                        let (label, e) = &s.entities[owner].wheres[*j];
                        let rule = format!("{}.{}", s.entities[owner].label, label);
                        match cx.rule(&me, e) {
                            Ok(Some(false)) => say(&rule, "error", class, format!("{} does not keep the rule {}", class, rule)),
                            Ok(_) => {}
                            Err(why) => skipped.push((rule, why)),
                        }
                    }
                    let mut found = Vec::new();
                    for (k, (_, _, aty, _, _)) in info.explicit.iter().enumerate() {
                        if let Some(v) = args.get(k) {
                            type_rules(&mut cx, v, aty, &mut found);
                        }
                    }
                    for (rule, r, why) in found {
                        match r {
                            Ok(Some(false)) => say(&rule, "error", class, why),
                            Ok(_) => {}
                            Err(why) => skipped.push((rule, why)),
                        }
                    }
                }
            }
            (out, skipped)
        })
        .collect();
    for (r, skipped) in per {
        // A record that breaks the schema cannot be held to its rules: what fails to work out
        // there is not told as not checked.
        let broken = r.iter().any(|x| x.rule == "Schema");
        report.remarks.extend(r);
        if broken {
            continue;
        }
        for (k, why) in skipped {
            report.not_checked.entry(k).or_insert((0, why)).0 += 1;
        }
    }

    if depth == Depth::All && going() {
        // UNIQUE: a value, such as a GlobalId, on one record only.
        for e in s.entities.values() {
            for (label, attrs) in &e.unique {
                let info = &m.info[&e.name];
                let slots: Vec<usize> = attrs
                    .iter()
                    .filter_map(|a| match info.slots.get(a) {
                        Some(eval::Slot::Explicit(k)) => Some(*k),
                        _ => None,
                    })
                    .collect();
                if slots.len() != attrs.len() {
                    report.not_checked.entry(format!("{}.{}", e.label, label)).or_insert((0, "an attribute that is not explicit".into())).0 += 1;
                    continue;
                }
                let mut first: HashMap<String, u64> = HashMap::new();
                for id in m.population(&e.name) {
                    let Some(inst) = file.get(id) else { continue };
                    if inst.parts.len() != 1 {
                        continue;
                    }
                    let vals: Vec<&SV> = slots.iter().filter_map(|k| inst.parts[0].1.get(*k)).collect();
                    if vals.iter().any(|v| matches!(v, SV::Null)) {
                        continue;
                    }
                    let key = format!("{:?}", vals);
                    match first.get(&key) {
                        Some(f) => report.remarks.push(Remark {
                            id: Some(id),
                            line: inst.line,
                            class: label_of(s, &inst.parts[0].0).to_string(),
                            global_id: gid_of(id),
                            rule: format!("{}.{}", e.label, label),
                            level: "error",
                            message: format!(
                                "{} is the same as on #{}, and must be on one {} only",
                                attrs
                                    .iter()
                                    .map(|a| s
                                        .entities
                                        .get(&e.name)
                                        .and_then(|x| x.attrs.iter().find(|y| &y.name == a))
                                        .map_or(a.as_str(), |y| y.label.as_str()))
                                    .collect::<Vec<_>>()
                                    .join(", "),
                                f,
                                e.label
                            ),
                        }),
                        None => {
                            first.insert(key, id);
                        }
                    }
                }
            }
        }
        // The rules over the whole file.
        for r in &s.rules {
            let mut cx = Cx::new(&m);
            match cx.global_rule(r) {
                Ok(results) => {
                    for (label, ok) in results {
                        if ok == Some(false) {
                            report.remarks.push(Remark {
                                id: None,
                                line: 0,
                                class: String::new(),
                                global_id: String::new(),
                                rule: format!("{}.{}", r.label, label),
                                level: "error",
                                message: format!("The file does not keep the rule {}", r.label),
                            });
                        }
                    }
                }
                Err(why) => report.not_checked.entry(r.label.clone()).or_insert((0, why)).0 += 1,
            }
        }
        practice(&m, &mut report);
    }
    report.remarks.sort_by(|a, b| (a.id.unwrap_or(0), &a.rule).cmp(&(b.id.unwrap_or(0), &b.rule)));
    report
}

fn collect_refs(v: &SV, out: &mut Vec<u64>) {
    match v {
        SV::Ref(r) => out.push(*r),
        SV::List(l) => l.iter().for_each(|v| collect_refs(v, out)),
        SV::Typed(_, v) => collect_refs(v, out),
        _ => {}
    }
}

/// Good practice beyond the schema: units and a place on the map.
fn practice(m: &Model, report: &mut Report) {
    let mut warn = |rule: &str, message: String| {
        report.remarks.push(Remark { id: None, line: 0, class: String::new(), global_id: String::new(), rule: rule.into(), level: "warning", message })
    };
    let projects = m.population("IFCPROJECT");
    let units = projects.iter().any(|p| Cx::new(m).attr(&Val::Ent(Ent::File(*p)), "UNITSINCONTEXT").is_ok_and(|v| !matches!(v, Val::Indet)));
    if !units {
        warn("Practice.Units", "The project says nothing of its units, so a reader has to guess them: metres, or millimetres".into());
    }
    if m.s.name != "IFC2X3" && m.population("IFCMAPCONVERSION").is_empty() {
        warn("Practice.Georeference", "The model has no map conversion (IfcMapConversion), so it cannot be placed on a map by itself".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(data: &str, schema: &str) -> String {
        format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('t.ifc','2026-12-03',(''),(''),'','','');\nFILE_SCHEMA(('{}'));\nENDSEC;\nDATA;\n{}\nENDSEC;\nEND-ISO-10303-21;\n", schema, data)
    }

    fn rules(r: &Report) -> Vec<String> {
        r.remarks.iter().map(|x| format!("{} {}", x.id.map_or("-".into(), |i| format!("#{}", i)), x.rule)).collect()
    }

    #[test]
    fn the_examples_keep_every_rule() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for f in ["hospital/hospital.ifc", "house/villa.ifc"] {
            let r = check(&std::fs::read(dir.join(f)).unwrap(), Depth::All, &|| true);
            let errors: Vec<&Remark> = r.remarks.iter().filter(|x| x.level == "error").collect();
            assert!(errors.is_empty(), "{}: {:?}", f, &errors[..errors.len().min(8)]);
            assert!(r.not_checked.is_empty(), "{}: not checked {:?}", f, r.not_checked);
        }
    }

    #[test]
    fn what_breaks_the_schema_and_its_rules_is_found() {
        let data = "#1=IFCCARTESIANPOINT((0.,0.,0.));
#2=IFCDIRECTION((1.,0.,0.));
#3=IFCAXIS2PLACEMENT3D(#1,$,#2);
#4=IFCDIRECTION((0.,0.,0.,1.));
#5=IFCCARTESIANPOINT((0.,'a'));
#6=IFCWALL('2O2Fr$t4X7Zf8NOew3FLOH',$,$,$,$,$,$,$,.NOTAKIND.);
#7=IFCWALL('2O2Fr$t4X7Zf8NOew3FLOH',$,$,$,$,$,$,$,$);
#8=IFCELEMENT('3O2Fr$t4X7Zf8NOew3FLOH',$,$,$,$,$,$,$);
#9=IFCAXIS2PLACEMENT3D(#2,$,$);
#10=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#11=IFCSIUNIT(#1,.LENGTHUNIT.,$,.METRE.);
#12=IFCPERSON($,$,$,$,$,$,$,$);
#13=IFCCARTESIANPOINT((0.,0.,0.),5);
#14=IFCWALL('ZZZ',$,$,$,$,#99,$,$,$);";
        let r = check(file(data, "IFC4").as_bytes(), Depth::All, &|| true);
        let got = rules(&r);
        for want in [
            "#3 IfcAxis2Placement3D.AxisAndRefDirProvision",
            "#4 Schema",
            "#5 Schema",
            "#6 Schema",
            "#7 IfcRoot.UR1",
            "#8 Schema",
            "#9 Schema",
            "#11 Schema",
            "#12 IfcPerson.IdentifiablePerson",
            "#13 Schema",
            "#14 IfcGloballyUniqueId.Format",
        ] {
            assert!(got.iter().any(|g| g == want), "{} not in {:#?}", want, r.remarks);
        }
        // The derived dimensions of the unit, as * in the file, are fine.
        assert!(!got.iter().any(|g| g.starts_with("#10 ")), "{:#?}", r.remarks.iter().filter(|x| x.id == Some(10)).collect::<Vec<_>>());
        assert!(r.remarks.iter().any(|x| x.id == Some(14) && x.message.contains("#99")));
    }

    #[test]
    fn syntax_is_told_by_line() {
        let r = check(
            file("#1=IFCCARTESIANPOINT((0.,0.,0.));\n#1=IFCCARTESIANPOINT((1.,0.,0.));\n#2=IFCDIRECTION((1.,0.,0.)\n#3=IFCDIRECTION((1.,0.,0.));", "IFC4")
                .as_bytes(),
            Depth::Schema,
            &|| true,
        );
        let syntax: Vec<&Remark> = r.remarks.iter().filter(|x| x.rule == "Syntax").collect();
        assert!(syntax.iter().any(|x| x.message.contains("#1 is there twice") && x.line == 9), "{:#?}", syntax);
        assert!(syntax.iter().any(|x| x.id == Some(2)), "{:#?}", syntax);
    }
}

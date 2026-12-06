//! Runs EXPRESS on the records of a file: the values of attributes, those worked out (DERIVE)
//! and those of the records that point back (INVERSE), the functions of the schema, and the
//! rules. A rule that cannot be worked out gives an error, so that it is told as not checked
//! rather than as kept.

use super::express::{AggKind, EntityDecl, Expr, Function, Schema, Stmt, Ty, TypeKind};
use super::step::{File, SV};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// A value while EXPRESS runs.
#[derive(Debug, Clone)]
pub enum Val {
    Indet,
    Log(Option<bool>),
    Int(i64),
    Real(f64),
    Str(Rc<str>),
    Bin(Rc<str>),
    Enum(Rc<str>),
    Ent(Ent),
    /// The items, and the index of the first.
    Agg(Rc<Vec<Val>>, i64),
    /// A value of a defined type, such as IfcLabel('Wall').
    Typed(Rc<str>, Rc<Val>),
}

#[derive(Debug, Clone)]
pub enum Ent {
    File(u64),
    /// Made while EXPRESS runs, as IfcRepresentationItem() || IfcDirection([0.,0.,1.]).
    Made(Rc<Made>),
}

#[derive(Debug)]
pub struct Made {
    pub types: Vec<String>,
    pub attrs: HashMap<String, Val>,
}

impl Val {
    fn plain(&self) -> &Val {
        match self {
            Val::Typed(_, v) => v.plain(),
            v => v,
        }
    }
    fn num(&self) -> Option<f64> {
        match self.plain() {
            Val::Int(i) => Some(*i as f64),
            Val::Real(r) => Some(*r),
            _ => None,
        }
    }
    fn is_indet(&self) -> bool {
        matches!(self.plain(), Val::Indet)
    }
    pub fn logical(&self) -> Option<Option<bool>> {
        match self.plain() {
            Val::Log(l) => Some(*l),
            Val::Indet => Some(None),
            _ => None,
        }
    }
}

pub type E<T> = Result<T, String>;

/// How an attribute of an entity is had.
#[derive(Debug, Clone)]
pub enum Slot {
    Explicit(usize),
    Derived(String, usize),
    Inverse(String, usize),
}

/// An entity with all it inherits worked out once.
#[derive(Debug, Default)]
pub struct EntInfo {
    /// Itself and every supertype, in capitals.
    pub supers: HashSet<String>,
    /// The attributes in the order of the file: name, label, type, optional, declared in.
    pub explicit: Vec<(String, String, Ty, bool, String)>,
    /// Explicit attributes of supertypes worked out here, that the file has as *.
    pub derived_here: HashSet<usize>,
    pub slots: HashMap<String, Slot>,
    /// The rules, with the entity that declares each.
    pub wheres: Vec<(String, usize)>,
    /// The inverse attributes: declared in, index.
    pub inverses: Vec<(String, usize)>,
}

pub struct Model<'a> {
    pub s: &'a Schema,
    pub f: &'a File,
    pub info: HashMap<String, EntInfo>,
    /// 'IFC4.' and so on, as TYPEOF gives names.
    pub prefix: String,
    /// The records that point to each, and from which attribute.
    pub used: HashMap<u64, Vec<(u64, usize)>>,
    /// The enumerations each item is in.
    enum_items: HashSet<String>,
}

fn walk_refs(v: &SV, out: &mut Vec<u64>) {
    match v {
        SV::Ref(r) => out.push(*r),
        SV::List(l) => l.iter().for_each(|v| walk_refs(v, out)),
        SV::Typed(_, v) => walk_refs(v, out),
        _ => {}
    }
}

impl<'a> Model<'a> {
    pub fn new(s: &'a Schema, f: &'a File) -> Model<'a> {
        let mut info = HashMap::new();
        for name in s.entities.keys() {
            let mut i = EntInfo::default();
            fill(s, name, &mut i, &mut HashSet::new());
            info.insert(name.clone(), i);
        }
        let mut used: HashMap<u64, Vec<(u64, usize)>> = HashMap::new();
        for inst in &f.insts {
            if inst.parts.len() != 1 {
                continue;
            }
            for (k, v) in inst.parts[0].1.iter().enumerate() {
                let mut to = Vec::new();
                walk_refs(v, &mut to);
                for t in to {
                    used.entry(t).or_default().push((inst.id, k));
                }
            }
        }
        for v in used.values_mut() {
            v.shrink_to_fit();
        }
        let enum_items = s
            .types
            .values()
            .filter_map(|t| match &t.kind {
                TypeKind::Enum(items) => Some(items.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        Model { s, f, info, prefix: format!("{}.", s.name.to_ascii_uppercase()), used, enum_items }
    }

    pub fn type_of(&self, id: u64) -> Option<&str> {
        let i = self.f.get(id)?;
        (i.parts.len() == 1).then(|| i.parts[0].0.as_str())
    }

    pub fn isa(&self, id: u64, ent: &str) -> bool {
        match self.f.get(id) {
            Some(i) => i.parts.iter().any(|(t, _)| self.info.get(t).is_some_and(|x| x.supers.contains(ent))),
            None => false,
        }
    }

    /// Every record that is the entity or one of its subtypes.
    pub fn population(&self, ent: &str) -> Vec<u64> {
        self.f.insts.iter().filter(|i| i.parts.iter().any(|(t, _)| self.info.get(t).is_some_and(|x| x.supers.contains(ent)))).map(|i| i.id).collect()
    }

    /// A value of the file as EXPRESS has it, for a declared type.
    pub fn convert(&self, v: &SV, ty: &Ty) -> Val {
        match v {
            SV::Null | SV::Derived => return Val::Indet,
            SV::Ref(r) => return self.reference(*r),
            _ => {}
        }
        match ty {
            Ty::Named(n) => match self.s.types.get(n) {
                Some(t) => match &t.kind {
                    TypeKind::Alias(inner) => Val::Typed(Rc::from(n.as_str()), Rc::new(self.convert(v, inner))),
                    TypeKind::Enum(_) => self.raw(v),
                    TypeKind::Select(_) => match v {
                        SV::Typed(t, inner) => self.convert(inner, &Ty::Named(t.clone())),
                        other => self.raw(other),
                    },
                },
                None => self.raw(v),
            },
            Ty::Boolean | Ty::Logical => match v {
                SV::Enum(e) => Val::Log(match e.as_str() {
                    "T" => Some(true),
                    "F" => Some(false),
                    _ => None,
                }),
                other => self.raw(other),
            },
            Ty::Agg { kind, lo, of, .. } => match v {
                SV::List(items) => {
                    let lo = if *kind == AggKind::Array {
                        match lo.as_deref() {
                            Some(Expr::Int(i)) => *i,
                            _ => 1,
                        }
                    } else {
                        1
                    };
                    Val::Agg(Rc::new(items.iter().map(|x| self.convert(x, of)).collect()), lo)
                }
                other => self.raw(other),
            },
            _ => self.raw(v),
        }
    }

    /// A reference: to a record, or nothing when the record is not there.
    fn reference(&self, r: u64) -> Val {
        if self.f.get(r).is_some() {
            Val::Ent(Ent::File(r))
        } else {
            Val::Indet
        }
    }

    fn raw(&self, v: &SV) -> Val {
        match v {
            SV::Null | SV::Derived => Val::Indet,
            SV::Ref(r) => self.reference(*r),
            SV::Int(i) => Val::Int(*i),
            SV::Real(r) => Val::Real(*r),
            SV::Str(s) => Val::Str(Rc::from(s.as_str())),
            SV::Bin(b) => Val::Bin(Rc::from(b.as_str())),
            SV::Enum(e) => match e.as_str() {
                "T" => Val::Log(Some(true)),
                "F" => Val::Log(Some(false)),
                "U" => Val::Log(None),
                _ => Val::Enum(Rc::from(e.as_str())),
            },
            SV::List(l) => Val::Agg(Rc::new(l.iter().map(|x| self.raw(x)).collect()), 1),
            SV::Typed(t, inner) => self.convert(inner, &Ty::Named(t.clone())),
        }
    }
}

/// Fills in what an entity inherits, supertypes first.
fn fill(s: &Schema, name: &str, i: &mut EntInfo, seen: &mut HashSet<String>) {
    if !seen.insert(name.to_string()) {
        return;
    }
    let Some(e) = s.entities.get(name) else { return };
    for sup in &e.supers {
        fill(s, sup, i, seen);
    }
    i.supers.insert(name.to_string());
    for a in &e.attrs {
        if a.redeclares {
            // A new type for an inherited attribute: the slot stays, the type is narrower.
            if let Some(Slot::Explicit(k)) = i.slots.get(&a.name).cloned() {
                i.explicit[k].2 = a.ty.clone();
            }
            continue;
        }
        i.slots.insert(a.name.clone(), Slot::Explicit(i.explicit.len()));
        i.explicit.push((a.name.clone(), a.label.clone(), a.ty.clone(), a.optional, name.to_string()));
    }
    for (k, d) in e.derived.iter().enumerate() {
        if d.redeclares {
            if let Some(Slot::Explicit(x)) = i.slots.get(&d.name) {
                i.derived_here.insert(*x);
            }
        }
        i.slots.insert(d.name.clone(), Slot::Derived(name.to_string(), k));
    }
    for (k, inv) in e.inverse.iter().enumerate() {
        i.slots.insert(inv.name.clone(), Slot::Inverse(name.to_string(), k));
        i.inverses.retain(|(owner, j)| s.entities[owner].inverse[*j].name != inv.name);
        i.inverses.push((name.to_string(), k));
    }
    for k in 0..e.wheres.len() {
        i.wheres.push((name.to_string(), k));
    }
}

// ---------- Running ----------

enum Flow {
    Next,
    Return(Val),
    Escape,
    Skip,
}

pub struct Cx<'m, 'a> {
    pub m: &'m Model<'a>,
    depth: u32,
    steps: u64,
    /// How deep expressions are within each other now, as through attributes worked out
    /// from attributes: records that point to each other in a ring would never end.
    nest: u32,
}

type Vars = HashMap<String, Val>;

const MOST_STEPS: u64 = 5_000_000;

impl<'m, 'a> Cx<'m, 'a> {
    pub fn new(m: &'m Model<'a>) -> Self {
        Cx { m, depth: 0, steps: 0, nest: 0 }
    }

    fn s(&self) -> &'a Schema {
        self.m.s
    }

    /// A rule of an entity on a record: true, false or unknown.
    pub fn rule(&mut self, me: &Val, e: &Expr) -> E<Option<bool>> {
        self.steps = 0;
        self.nest = 0;
        let v = self.eval(e, &mut Vars::new(), Some(me))?;
        v.logical().ok_or_else(|| "the rule gives no true or false".into())
    }

    /// An attribute of an entity, by its name.
    pub fn attr(&mut self, v: &Val, name: &str) -> E<Val> {
        match v.plain() {
            Val::Indet => Ok(Val::Indet),
            Val::Ent(Ent::File(id)) => {
                let id = *id;
                // A record that is not there is told on its own; here it gives no value.
                let Some(inst) = self.m.f.get(id) else { return Ok(Val::Indet) };
                if inst.parts.len() != 1 {
                    return Err("a complex record".into());
                }
                let ty = &inst.parts[0].0;
                let info = self.m.info.get(ty).ok_or_else(|| format!("{} is not in the schema", ty))?;
                match info.slots.get(name).cloned() {
                    Some(Slot::Explicit(k)) => {
                        if info.derived_here.contains(&k) {
                            // Worked out here: the derived declaration wins over the explicit.
                            if let Some(Slot::Derived(owner, j)) = self.derived_slot(ty, name) {
                                return self.derive(v, &owner, j);
                            }
                        }
                        Ok(inst.parts[0].1.get(k).map_or(Val::Indet, |sv| self.m.convert(sv, &info.explicit[k].2)))
                    }
                    Some(Slot::Derived(owner, j)) => self.derive(v, &owner, j),
                    Some(Slot::Inverse(owner, j)) => Ok(self.inverse(id, &owner, j)),
                    // A record of the wrong type where another was wanted: the file breaks the
                    // schema there, which is told on its own. Here it gives no value.
                    None => Ok(Val::Indet),
                }
            }
            Val::Ent(Ent::Made(m)) => {
                if let Some(x) = m.attrs.get(name) {
                    return Ok(x.clone());
                }
                for t in &m.types {
                    if let Some(info) = self.m.info.get(t) {
                        match info.slots.get(name).cloned() {
                            Some(Slot::Derived(owner, j)) => return self.derive(v, &owner, j),
                            Some(Slot::Inverse(..)) => return Ok(Val::Agg(Rc::new(Vec::new()), 1)),
                            Some(Slot::Explicit(_)) => return Ok(Val::Indet),
                            None => {}
                        }
                    }
                }
                Err(format!("no attribute {}", name))
            }
            other => Err(format!("{} of a value that is no entity: {:?}", name, other)),
        }
    }

    fn has_attr(&self, v: &Val, name: &str) -> bool {
        match v.plain() {
            Val::Ent(Ent::File(id)) => self.m.type_of(*id).and_then(|t| self.m.info.get(t)).is_some_and(|i| i.slots.contains_key(name)),
            Val::Ent(Ent::Made(m)) => m.attrs.contains_key(name) || m.types.iter().any(|t| self.m.info.get(t).is_some_and(|i| i.slots.contains_key(name))),
            _ => false,
        }
    }

    fn derived_slot(&self, ty: &str, name: &str) -> Option<Slot> {
        // The most specific declaration: walk from the type up.
        let mut todo = vec![ty.to_string()];
        while let Some(t) = todo.pop() {
            let e = self.s().entities.get(&t)?;
            if let Some(j) = e.derived.iter().position(|d| d.name == name) {
                return Some(Slot::Derived(t, j));
            }
            todo.extend(e.supers.iter().cloned());
        }
        None
    }

    fn derive(&mut self, me: &Val, owner: &str, j: usize) -> E<Val> {
        let e = &self.s().entities[owner].derived[j].expr;
        self.eval(e, &mut Vars::new(), Some(me))
    }

    /// The records that point to one through an attribute, as an inverse attribute has them.
    pub fn inverse(&self, id: u64, owner: &str, j: usize) -> Val {
        let inv = &self.s().entities[owner].inverse[j];
        let ids = self.inverse_ids(id, &inv.of, &inv.for_attr);
        // Without SET or BAG, the one record that points back, if there is one.
        if inv.agg.is_none() {
            return ids.first().map_or(Val::Indet, |r| Val::Ent(Ent::File(*r)));
        }
        Val::Agg(Rc::new(ids.into_iter().map(|r| Val::Ent(Ent::File(r))).collect()), 1)
    }

    pub fn inverse_ids(&self, id: u64, of: &str, attr: &str) -> Vec<u64> {
        let mut out = Vec::new();
        for &(r, k) in self.m.used.get(&id).map(|v| v.as_slice()).unwrap_or(&[]) {
            let Some(t) = self.m.type_of(r) else { continue };
            let Some(info) = self.m.info.get(t) else { continue };
            if info.supers.contains(of) && info.explicit.get(k).is_some_and(|a| a.0 == attr) && !out.contains(&r) {
                out.push(r);
            }
        }
        out
    }

    fn step(&mut self) -> E<()> {
        self.steps += 1;
        if self.steps > MOST_STEPS {
            return Err("the rule takes too long".into());
        }
        Ok(())
    }

    pub fn eval(&mut self, e: &Expr, vars: &mut Vars, me: Option<&Val>) -> E<Val> {
        if self.nest > 160 {
            return Err("records point to each other in a ring, or too deep".into());
        }
        self.nest += 1;
        let r = self.eval_in(e, vars, me);
        self.nest -= 1;
        r
    }

    fn eval_in(&mut self, e: &Expr, vars: &mut Vars, me: Option<&Val>) -> E<Val> {
        self.step()?;
        Ok(match e {
            Expr::Int(i) => Val::Int(*i),
            Expr::Real(r) => Val::Real(*r),
            Expr::Str(s) => Val::Str(Rc::from(s.as_str())),
            Expr::Bin(b) => Val::Bin(Rc::from(b.as_str())),
            Expr::Logical(l) => Val::Log(*l),
            Expr::Indet => Val::Indet,
            Expr::SelfRef => me.cloned().ok_or("SELF outside an entity")?,
            Expr::Name(n) => self.name(n, vars, me)?,
            Expr::Attr(base, a) => {
                // An item of an enumeration: IfcWallTypeEnum.SHEAR.
                if let Expr::Name(t) = base.as_ref() {
                    if !vars.contains_key(t) && matches!(self.s().types.get(t).map(|x| &x.kind), Some(TypeKind::Enum(_))) {
                        return Ok(Val::Enum(Rc::from(a.as_str())));
                    }
                }
                let b = self.eval(base, vars, me)?;
                self.attr(&b, a)?
            }
            Expr::Group(base, _) => self.eval(base, vars, me)?,
            Expr::Index(base, i, j) => {
                let b = self.eval(base, vars, me)?;
                let i = self.eval(i, vars, me)?;
                if j.is_some() {
                    return Err("an index range".into());
                }
                match (b.plain(), i.num()) {
                    (Val::Agg(items, lo), Some(k)) => {
                        let at = k as i64 - lo;
                        if at < 0 || at as usize >= items.len() {
                            Val::Indet
                        } else {
                            items[at as usize].clone()
                        }
                    }
                    (Val::Indet, _) | (_, None) => Val::Indet,
                    (other, _) => return Err(format!("an index into {:?}", other)),
                }
            }
            Expr::Unary(op, x) => {
                let v = self.eval(x, vars, me)?;
                match *op {
                    "NOT" => match v.logical() {
                        Some(l) => Val::Log(l.map(|b| !b)),
                        None => return Err("NOT of a value that is no logical".into()),
                    },
                    _ => match v.plain() {
                        Val::Int(i) => Val::Int(-i),
                        Val::Real(r) => Val::Real(-r),
                        Val::Indet => Val::Indet,
                        o => return Err(format!("minus of {:?}", o)),
                    },
                }
            }
            Expr::Binary(op, a, b) => {
                let x = self.eval(a, vars, me)?;
                // A false before AND, or a true before OR, settles it: the other side is left,
                // which can only be unknown or fail on what the first rules out.
                match (*op, x.logical()) {
                    ("AND", Some(Some(false))) => return Ok(Val::Log(Some(false))),
                    ("OR", Some(Some(true))) => return Ok(Val::Log(Some(true))),
                    _ => {}
                }
                let y = self.eval(b, vars, me)?;
                self.binary(op, &x, &y)?
            }
            Expr::Interval(lo, op1, mid, op2, hi) => {
                let (l, m, h) = (self.eval(lo, vars, me)?, self.eval(mid, vars, me)?, self.eval(hi, vars, me)?);
                let r = |id| self.copy_of(id).ok();
                let a = cmp(op1, &l, &m, &r);
                let b = cmp(op2, &m, &h, &r);
                Val::Log(and(a, b))
            }
            Expr::Query(var, agg, cond) => {
                let a = self.eval(agg, vars, me)?;
                let items = match a.plain() {
                    Val::Agg(items, _) => items.clone(),
                    Val::Indet => return Ok(Val::Indet),
                    o => return Err(format!("QUERY over {:?}", o)),
                };
                let old = vars.remove(var);
                let mut out = Vec::new();
                for it in items.iter() {
                    vars.insert(var.clone(), it.clone());
                    if self.eval(cond, vars, me)?.logical() == Some(Some(true)) {
                        out.push(it.clone());
                    }
                }
                vars.remove(var);
                if let Some(o) = old {
                    vars.insert(var.clone(), o);
                }
                Val::Agg(Rc::new(out), 1)
            }
            Expr::AggInit(items) => {
                let mut out = Vec::new();
                for (x, rep) in items {
                    let v = self.eval(x, vars, me)?;
                    let n = match rep {
                        Some(r) => self.eval(r, vars, me)?.num().unwrap_or(0.0).max(0.0) as usize,
                        None => 1,
                    };
                    for _ in 0..n {
                        out.push(v.clone());
                    }
                }
                Val::Agg(Rc::new(out), 1)
            }
            Expr::Call(f, args) => self.call(f, args, vars, me)?,
        })
    }

    fn name(&mut self, n: &str, vars: &Vars, me: Option<&Val>) -> E<Val> {
        if let Some(v) = vars.get(n) {
            return Ok(v.clone());
        }
        if let Some(me) = me {
            if self.has_attr(me, n) {
                return self.attr(me, n);
            }
        }
        if self.m.enum_items.contains(n) {
            return Ok(Val::Enum(Rc::from(n)));
        }
        Err(format!("the name {} is not known here", n))
    }

    fn binary(&mut self, op: &str, x: &Val, y: &Val) -> E<Val> {
        let r = |id| self.copy_of(id).ok();
        let equal = |a: &Val, b: &Val| equal(a, b, &r);
        Ok(match op {
            "AND" | "OR" | "XOR" => {
                let (a, b) = (x.logical().ok_or("AND of a value that is no logical")?, y.logical().ok_or("AND of a value that is no logical")?);
                Val::Log(match op {
                    "AND" => and(a, b),
                    "OR" => or(a, b),
                    _ => a.zip(b).map(|(a, b)| a != b),
                })
            }
            "=" | "<>" | "<" | ">" | "<=" | ">=" => Val::Log(cmp(op, x, y, &r)),
            ":=:" => Val::Log(same(x, y, &r)),
            ":<>:" => Val::Log(same(x, y, &r).map(|b| !b)),
            "IN" => match y.plain() {
                Val::Agg(items, _) => {
                    if x.is_indet() {
                        Val::Log(None)
                    } else {
                        Val::Log(Some(items.iter().any(|i| equal(x, i) == Some(true))))
                    }
                }
                Val::Indet => Val::Log(None),
                o => return Err(format!("IN {:?}", o)),
            },
            "LIKE" => return Err("LIKE".into()),
            "||" => match (x.plain(), y.plain()) {
                (Val::Ent(Ent::Made(a)), Val::Ent(Ent::Made(b))) => {
                    let mut types = a.types.clone();
                    types.extend(b.types.iter().cloned());
                    let mut attrs = a.attrs.clone();
                    attrs.extend(b.attrs.iter().map(|(k, v)| (k.clone(), v.clone())));
                    Val::Ent(Ent::Made(Rc::new(Made { types, attrs })))
                }
                (Val::Indet, _) | (_, Val::Indet) => Val::Indet,
                _ => return Err("|| of what is not made here".into()),
            },
            _ => {
                if x.is_indet() || y.is_indet() {
                    return Ok(Val::Indet);
                }
                match (x.plain(), y.plain()) {
                    (Val::Agg(a, lo), Val::Agg(b, _)) => match op {
                        "+" => Val::Agg(Rc::new(a.iter().chain(b.iter()).cloned().collect()), *lo),
                        "-" => Val::Agg(Rc::new(a.iter().filter(|i| !b.iter().any(|j| equal(i, j) == Some(true))).cloned().collect()), 1),
                        "*" => Val::Agg(Rc::new(a.iter().filter(|i| b.iter().any(|j| equal(i, j) == Some(true))).cloned().collect()), 1),
                        _ => return Err(format!("{} of lists", op)),
                    },
                    (Val::Agg(a, lo), _) if op == "+" => {
                        let mut v = (**a).clone();
                        v.push(y.clone());
                        Val::Agg(Rc::new(v), *lo)
                    }
                    (Val::Agg(a, _), _) if op == "-" => Val::Agg(Rc::new(a.iter().filter(|i| equal(i, y) != Some(true)).cloned().collect()), 1),
                    (_, Val::Agg(b, _)) if op == "+" => {
                        let mut v = vec![x.clone()];
                        v.extend(b.iter().cloned());
                        Val::Agg(Rc::new(v), 1)
                    }
                    (Val::Str(a), Val::Str(b)) if op == "+" => Val::Str(Rc::from(format!("{}{}", a, b))),
                    (Val::Int(a), Val::Int(b)) => match op {
                        "+" => Val::Int(a.wrapping_add(*b)),
                        "-" => Val::Int(a.wrapping_sub(*b)),
                        "*" => Val::Int(a.wrapping_mul(*b)),
                        "/" => Val::Real(*a as f64 / *b as f64),
                        "DIV" => {
                            if *b == 0 {
                                return Ok(Val::Indet);
                            }
                            Val::Int(a.div_euclid(*b))
                        }
                        "MOD" => {
                            if *b == 0 {
                                return Ok(Val::Indet);
                            }
                            Val::Int(a.rem_euclid(*b))
                        }
                        "**" => Val::Real((*a as f64).powf(*b as f64)),
                        _ => return Err(op.to_string()),
                    },
                    _ => match (x.num(), y.num()) {
                        (Some(a), Some(b)) => Val::Real(match op {
                            "+" => a + b,
                            "-" => a - b,
                            "*" => a * b,
                            "/" => {
                                if b == 0.0 {
                                    return Ok(Val::Indet);
                                }
                                a / b
                            }
                            "**" => a.powf(b),
                            "DIV" => (a / b).floor(),
                            "MOD" => a.rem_euclid(b),
                            _ => return Err(op.to_string()),
                        }),
                        _ => return Err(format!("{} of {:?} and {:?}", op, x, y)),
                    },
                }
            }
        })
    }

    fn call(&mut self, f: &str, args: &[Expr], vars: &mut Vars, me: Option<&Val>) -> E<Val> {
        let mut a = Vec::with_capacity(args.len());
        for x in args {
            a.push(self.eval(x, vars, me)?);
        }
        let one = |a: &[Val]| a.first().cloned().unwrap_or(Val::Indet);
        let math = |a: &[Val], g: fn(f64) -> f64| -> Val {
            match a.first().and_then(|v| v.num()) {
                Some(x) => {
                    let r = g(x);
                    if r.is_finite() {
                        Val::Real(r)
                    } else {
                        Val::Indet
                    }
                }
                None => Val::Indet,
            }
        };
        Ok(match f {
            "EXISTS" => Val::Log(Some(!one(&a).is_indet())),
            "NVL" => {
                if one(&a).is_indet() {
                    a.get(1).cloned().unwrap_or(Val::Indet)
                } else {
                    one(&a)
                }
            }
            "SIZEOF" => match one(&a).plain() {
                Val::Agg(items, _) => Val::Int(items.len() as i64),
                Val::Indet => Val::Indet,
                o => return Err(format!("SIZEOF of {:?}", o)),
            },
            "HIINDEX" | "HIBOUND" => match one(&a).plain() {
                Val::Agg(items, lo) => Val::Int(lo + items.len() as i64 - 1),
                Val::Indet => Val::Indet,
                o => return Err(format!("HIINDEX of {:?}", o)),
            },
            "LOINDEX" | "LOBOUND" => match one(&a).plain() {
                Val::Agg(_, lo) => Val::Int(*lo),
                Val::Indet => Val::Indet,
                o => return Err(format!("LOINDEX of {:?}", o)),
            },
            // Of nothing, an empty set, as ISO 10303-11 has it.
            "TYPEOF" => Val::Agg(Rc::new(self.typeof_(&one(&a)).unwrap_or_default().into_iter().map(|n| Val::Str(Rc::from(n))).collect()), 1),
            "USEDIN" => {
                let Val::Ent(Ent::File(id)) = one(&a).plain().clone() else {
                    return Ok(Val::Agg(Rc::new(Vec::new()), 1));
                };
                let role = match a.get(1).map(|v| v.plain().clone()) {
                    Some(Val::Str(s)) => s.to_ascii_uppercase(),
                    _ => String::new(),
                };
                let ids: Vec<u64> = if role.is_empty() {
                    let mut v: Vec<u64> = self.m.used.get(&id).map(|u| u.iter().map(|x| x.0).collect()).unwrap_or_default();
                    v.dedup();
                    v
                } else {
                    let mut parts = role.split('.');
                    let (_, ent, attr) = (parts.next(), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                    self.inverse_ids(id, ent, attr)
                };
                Val::Agg(Rc::new(ids.into_iter().map(|r| Val::Ent(Ent::File(r))).collect()), 1)
            }
            "ABS" => match one(&a).plain() {
                Val::Int(i) => Val::Int(i.abs()),
                v => v.num().map_or(Val::Indet, |x| Val::Real(x.abs())),
            },
            "SQRT" => math(&a, f64::sqrt),
            "SIN" => math(&a, f64::sin),
            "COS" => math(&a, f64::cos),
            "TAN" => math(&a, f64::tan),
            "ASIN" => math(&a, f64::asin),
            "ACOS" => math(&a, f64::acos),
            "EXP" => math(&a, f64::exp),
            "LOG" => math(&a, f64::ln),
            "LOG2" => math(&a, f64::log2),
            "LOG10" => math(&a, f64::log10),
            "ATAN" => match (a.first().and_then(|v| v.num()), a.get(1).and_then(|v| v.num())) {
                (Some(y), Some(x)) => Val::Real(y.atan2(x)),
                _ => Val::Indet,
            },
            "ODD" => match one(&a).plain() {
                Val::Int(i) => Val::Log(Some(i % 2 != 0)),
                _ => Val::Indet,
            },
            "LENGTH" => match one(&a).plain() {
                Val::Str(s) => Val::Int(s.chars().count() as i64),
                _ => Val::Indet,
            },
            "BLENGTH" => match one(&a).plain() {
                // Hexadecimal in the file: four bits each.
                Val::Bin(b) => Val::Int(b.len().saturating_sub(1) as i64 * 4),
                _ => Val::Indet,
            },
            "VALUE" => match one(&a).plain() {
                Val::Str(s) => s.trim().parse::<i64>().map(Val::Int).or_else(|_| s.trim().parse::<f64>().map(Val::Real)).unwrap_or(Val::Indet),
                _ => Val::Indet,
            },
            "VALUE_IN" => match a.get(1).map(|v| v.plain().clone()) {
                Some(Val::Agg(items, _)) => Val::Log(Some(items.iter().any(|i| equal(i, &a[0], &|id| self.copy_of(id).ok()) == Some(true)))),
                _ => Val::Indet,
            },
            "VALUE_UNIQUE" => match one(&a).plain() {
                Val::Agg(items, _) => {
                    let mut ok = true;
                    for (i, x) in items.iter().enumerate() {
                        if items[..i].iter().any(|y| equal(x, y, &|id| self.copy_of(id).ok()) == Some(true)) {
                            ok = false;
                            break;
                        }
                    }
                    Val::Log(Some(ok))
                }
                _ => Val::Indet,
            },
            _ => {
                if let Some(func) = self.s().functions.get(f) {
                    return self.run_function(func, a);
                }
                if let Some(e) = self.s().entities.get(f) {
                    return Ok(made(e, a));
                }
                if self.s().types.contains_key(f) {
                    return Ok(Val::Typed(Rc::from(f), Rc::new(one(&a))));
                }
                return Err(format!("the function {} is not known", f));
            }
        })
    }

    fn run_function(&mut self, func: &Function, args: Vec<Val>) -> E<Val> {
        if self.depth > 64 {
            return Err("functions call each other too deep".into());
        }
        self.depth += 1;
        let mut vars = Vars::new();
        for (k, (name, _)) in func.params.iter().enumerate() {
            vars.insert(name.clone(), args.get(k).cloned().unwrap_or(Val::Indet));
        }
        let r = (|| {
            for (name, ty, init) in &func.locals {
                let v = match init {
                    Some(e) => self.eval(e, &mut vars, None)?,
                    None => empty_of(ty),
                };
                vars.insert(name.clone(), v);
            }
            match self.block(&func.body, &mut vars)? {
                Flow::Return(v) => Ok(v),
                _ => Ok(Val::Indet),
            }
        })();
        self.depth -= 1;
        r
    }

    /// The statements of a global rule, then its WHERE rules.
    pub fn global_rule(&mut self, r: &super::express::GlobalRule) -> E<Vec<(String, Option<bool>)>> {
        self.steps = 0;
        let mut vars = Vars::new();
        for ent in &r.for_ {
            let pop = self.m.population(ent);
            vars.insert(ent.clone(), Val::Agg(Rc::new(pop.into_iter().map(|i| Val::Ent(Ent::File(i))).collect()), 1));
        }
        for (name, ty, init) in &r.locals {
            let v = match init {
                Some(e) => self.eval(e, &mut vars, None)?,
                None => empty_of(ty),
            };
            vars.insert(name.clone(), v);
        }
        self.block(&r.body, &mut vars)?;
        let mut out = Vec::new();
        for (label, e) in &r.wheres {
            let v = self.eval(e, &mut vars, None)?;
            out.push((label.clone(), v.logical().ok_or("the rule gives no true or false")?));
        }
        Ok(out)
    }

    fn block(&mut self, body: &[Stmt], vars: &mut Vars) -> E<Flow> {
        for s in body {
            match self.stmt(s, vars)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    fn stmt(&mut self, s: &Stmt, vars: &mut Vars) -> E<Flow> {
        self.step()?;
        match s {
            Stmt::Assign(target, e) => {
                let v = self.eval(e, vars, None)?;
                self.assign(target, v, vars)?;
                Ok(Flow::Next)
            }
            Stmt::If(c, then, els) => {
                let v = self.eval(c, vars, None)?;
                if v.logical() == Some(Some(true)) {
                    self.block(then, vars)
                } else {
                    self.block(els, vars)
                }
            }
            Stmt::Case(sel, arms, other) => {
                let v = self.eval(sel, vars, None)?;
                for (labels, body) in arms {
                    for l in labels {
                        let x = self.eval(l, vars, None)?;
                        if equal(&v, &x, &|id| self.copy_of(id).ok()) == Some(true) {
                            return self.block(body, vars);
                        }
                    }
                }
                self.block(other, vars)
            }
            Stmt::Repeat(rep) => {
                let super::express::Repeat { var, while_, until, body } = rep.as_ref();
                let (name, from, to, by) = match var {
                    Some((n, f, t, b)) => {
                        let from = self.eval(f, vars, None)?.num();
                        let to = self.eval(t, vars, None)?.num();
                        let by = match b {
                            Some(b) => self.eval(b, vars, None)?.num().unwrap_or(1.0),
                            None => 1.0,
                        };
                        match (from, to) {
                            (Some(f), Some(t)) => (Some(n.clone()), f as i64, t as i64, by as i64),
                            // An indeterminate bound: the loop does not run.
                            _ => return Ok(Flow::Next),
                        }
                    }
                    None => (None, 0, i64::MAX, 1),
                };
                if by == 0 {
                    return Err("REPEAT BY 0".into());
                }
                let mut i = from;
                loop {
                    if name.is_some() && ((by > 0 && i > to) || (by < 0 && i < to)) {
                        break;
                    }
                    if let Some(n) = &name {
                        vars.insert(n.clone(), Val::Int(i));
                    }
                    if let Some(w) = while_ {
                        if self.eval(w, vars, None)?.logical() != Some(Some(true)) {
                            break;
                        }
                    }
                    match self.block(body, vars)? {
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        Flow::Escape => break,
                        Flow::Skip | Flow::Next => {}
                    }
                    if let Some(u) = until {
                        if self.eval(u, vars, None)?.logical() == Some(Some(true)) {
                            break;
                        }
                    }
                    i += by;
                    self.step()?;
                }
                if let Some(n) = &name {
                    vars.remove(n);
                }
                Ok(Flow::Next)
            }
            Stmt::Return(e) => Ok(Flow::Return(match e {
                Some(e) => self.eval(e, vars, None)?,
                None => Val::Indet,
            })),
            Stmt::Escape => Ok(Flow::Escape),
            Stmt::Skip => Ok(Flow::Skip),
            Stmt::Block(b) => self.block(b, vars),
            Stmt::Call(n, _) => Err(format!("the procedure {} is not run", n)),
        }
    }

    /// x := v, also x[i] := v and x[i].a[j] := v, on copies.
    fn assign(&mut self, target: &Expr, v: Val, vars: &mut Vars) -> E<()> {
        match target {
            Expr::Name(n) => {
                vars.insert(n.clone(), v);
                Ok(())
            }
            Expr::Index(base, i, None) => {
                let old = self.eval(base, vars, None)?;
                let k = self.eval(i, vars, None)?.num().ok_or("an index that is no number")? as i64;
                let new = match old.plain() {
                    Val::Agg(items, lo) => {
                        let mut items = (**items).clone();
                        let at = (k - lo) as usize;
                        if at >= items.len() {
                            items.resize(at + 1, Val::Indet);
                        }
                        items[at] = v;
                        Val::Agg(Rc::new(items), *lo)
                    }
                    Val::Indet => {
                        let mut items = vec![Val::Indet; k.max(1) as usize];
                        items[(k.max(1) - 1) as usize] = v;
                        Val::Agg(Rc::new(items), 1)
                    }
                    o => return Err(format!("an index into {:?}", o)),
                };
                self.assign(base, new, vars)
            }
            Expr::Attr(base, a) => {
                let old = self.eval(base, vars, None)?;
                let new = match old.plain() {
                    Val::Ent(Ent::Made(m)) => {
                        let mut attrs = m.attrs.clone();
                        attrs.insert(a.clone(), v);
                        Val::Ent(Ent::Made(Rc::new(Made { types: m.types.clone(), attrs })))
                    }
                    Val::Ent(Ent::File(id)) => {
                        // A record of the file is not changed: a copy is.
                        let mut copy = self.copy_of(*id)?;
                        copy.attrs.insert(a.clone(), v);
                        Val::Ent(Ent::Made(Rc::new(copy)))
                    }
                    o => return Err(format!("an attribute of {:?}", o)),
                };
                self.assign(base, new, vars)
            }
            _ => Err("an assignment to what cannot be assigned".into()),
        }
    }

    fn copy_of(&self, id: u64) -> E<Made> {
        let inst = self.m.f.get(id).ok_or("not there")?;
        let (ty, args) = inst.parts.first().ok_or("empty")?;
        let info = self.m.info.get(ty).ok_or("not in the schema")?;
        let attrs =
            info.explicit.iter().enumerate().map(|(k, (n, _, t, _, _))| (n.clone(), args.get(k).map_or(Val::Indet, |sv| self.m.convert(sv, t)))).collect();
        Ok(Made { types: info.supers.iter().cloned().collect(), attrs })
    }

    /// The names TYPEOF gives a value, in capitals.
    pub fn typeof_(&self, v: &Val) -> Option<Vec<String>> {
        let p = &self.m.prefix;
        Some(match v {
            Val::Indet => return None,
            Val::Ent(Ent::File(id)) => {
                let inst = self.m.f.get(*id)?;
                let mut out: Vec<String> = Vec::new();
                for (t, _) in &inst.parts {
                    if let Some(info) = self.m.info.get(t) {
                        out.extend(info.supers.iter().map(|s| format!("{}{}", p, s)));
                    }
                }
                out
            }
            Val::Ent(Ent::Made(m)) => {
                let mut out: Vec<String> = Vec::new();
                for t in &m.types {
                    if let Some(info) = self.m.info.get(t) {
                        out.extend(info.supers.iter().map(|s| format!("{}{}", p, s)));
                    }
                }
                out.sort();
                out.dedup();
                out
            }
            Val::Typed(t, inner) => {
                let mut out = vec![format!("{}{}", p, t)];
                // The types it is based on, as IfcPositiveLengthMeasure on IfcLengthMeasure.
                let mut cur = self.s().types.get(t.as_ref());
                while let Some(TypeKind::Alias(Ty::Named(n))) = cur.map(|c| &c.kind) {
                    out.push(format!("{}{}", p, n));
                    cur = self.s().types.get(n);
                }
                out.extend(self.typeof_(inner).unwrap_or_default());
                out
            }
            Val::Int(_) => vec!["INTEGER".into(), "NUMBER".into()],
            Val::Real(_) => vec!["REAL".into(), "NUMBER".into()],
            Val::Str(_) => vec!["STRING".into()],
            Val::Bin(_) => vec!["BINARY".into()],
            Val::Log(Some(_)) => vec!["BOOLEAN".into(), "LOGICAL".into()],
            Val::Log(None) => vec!["LOGICAL".into()],
            Val::Enum(_) => Vec::new(),
            Val::Agg(..) => vec!["AGGREGATE".into()],
        })
    }
}

/// A partial entity made by its constructor: the attributes it declares itself, in order.
fn made(e: &EntityDecl, args: Vec<Val>) -> Val {
    let attrs = e.attrs.iter().filter(|a| !a.redeclares).zip(args).map(|(a, v)| (a.name.clone(), v)).collect();
    Val::Ent(Ent::Made(Rc::new(Made { types: vec![e.name.clone()], attrs })))
}

fn empty_of(ty: &Ty) -> Val {
    match ty {
        Ty::Agg { .. } => Val::Agg(Rc::new(Vec::new()), 1),
        _ => Val::Indet,
    }
}

fn and(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    match (a, b) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}

fn or(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    match (a, b) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}

/// Instance equality: the same record, or what was made here compared by its values.
fn same(x: &Val, y: &Val, r: &dyn Fn(u64) -> Option<Made>) -> Option<bool> {
    match (x.plain(), y.plain()) {
        (Val::Ent(Ent::File(a)), Val::Ent(Ent::File(b))) => Some(a == b),
        (Val::Ent(Ent::Made(a)), Val::Ent(Ent::Made(b))) => Some(Rc::ptr_eq(a, b)),
        (Val::Indet, _) | (_, Val::Indet) => None,
        _ => equal(x, y, r),
    }
}

/// Value equality. Records of the file are compared with what was made here by their
/// attributes, which `r` gives.
pub fn equal(x: &Val, y: &Val, r: &dyn Fn(u64) -> Option<Made>) -> Option<bool> {
    let (a, b) = (x.plain(), y.plain());
    match (a, b) {
        (Val::Ent(Ent::File(p)), Val::Ent(Ent::Made(_))) => {
            let made = Val::Ent(Ent::Made(Rc::new(r(*p)?)));
            equal(&made, b, r)
        }
        (Val::Ent(Ent::Made(_)), Val::Ent(Ent::File(_))) => equal(b, a, r),
        (Val::Indet, _) | (_, Val::Indet) => None,
        (Val::Str(p), Val::Str(q)) => Some(p == q),
        (Val::Bin(p), Val::Bin(q)) => Some(p == q),
        (Val::Enum(p), Val::Enum(q)) => Some(p.eq_ignore_ascii_case(q)),
        (Val::Log(p), Val::Log(q)) => Some(p == q),
        (Val::Ent(Ent::File(p)), Val::Ent(Ent::File(q))) => Some(p == q),
        (Val::Ent(Ent::Made(p)), Val::Ent(Ent::Made(q))) => {
            // An attribute on one side only counts when it has a value.
            let mut all = Some(true);
            for (k, v) in &p.attrs {
                match q.attrs.get(k) {
                    Some(w) => all = and(all, equal(v, w, r)),
                    None if v.is_indet() => {}
                    None => return Some(false),
                }
            }
            for (k, w) in &q.attrs {
                if !p.attrs.contains_key(k) && !w.is_indet() {
                    return Some(false);
                }
            }
            all
        }
        (Val::Agg(p, _), Val::Agg(q, _)) => {
            if p.len() != q.len() {
                return Some(false);
            }
            let mut all = Some(true);
            for (v, w) in p.iter().zip(q.iter()) {
                all = and(all, equal(v, w, r));
            }
            all
        }
        _ => match (a.num(), b.num()) {
            (Some(p), Some(q)) => Some(p == q),
            _ => Some(false),
        },
    }
}

fn cmp(op: &str, x: &Val, y: &Val, r: &dyn Fn(u64) -> Option<Made>) -> Option<bool> {
    match op {
        "=" => equal(x, y, r),
        "<>" => equal(x, y, r).map(|b| !b),
        _ => {
            let o = match (x.plain(), y.plain()) {
                (Val::Str(a), Val::Str(b)) => a.partial_cmp(b),
                _ => match (x.num(), y.num()) {
                    (Some(a), Some(b)) => a.partial_cmp(&b),
                    _ => None,
                },
            }?;
            Some(match op {
                "<" => o.is_lt(),
                ">" => o.is_gt(),
                "<=" => o.is_le(),
                _ => o.is_ge(),
            })
        }
    }
}

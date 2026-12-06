//! EXPRESS (ISO 10303-11), the language the IFC schemas are written in: as much of it as the
//! schemas of IFC2X3, IFC4 and IFC4.3 use, read into a tree that the checker walks. Names are
//! kept in capitals, as EXPRESS does not tell case apart, and as written for messages.

use std::collections::HashMap;

// ---------- Words ----------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    /// A name or a keyword, in capitals.
    Word(String),
    Int(i64),
    Real(f64),
    Str(String),
    Bin(String),
    Sym(&'static str),
}

const SYMS: &[&str] = &[
    ":=:", ":<>:", "<*", "**", "||", ":=", "<>", "<=", ">=", "(", ")", "[", "]", "{", "}", ",", ";", ":", ".", "\\", "+", "-", "*", "/", "=", "<", ">", "|",
    "?",
];

fn words(text: &str) -> Result<Vec<Tok>, String> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if b[i..].starts_with(b"(*") {
            // Comments may hold comments.
            let mut depth = 0;
            while i < b.len() {
                if b[i..].starts_with(b"(*") {
                    depth += 1;
                    i += 2;
                } else if b[i..].starts_with(b"*)") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if b[i..].starts_with(b"--") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Tok::Word(text[s..i].to_ascii_uppercase()));
        } else if c.is_ascii_digit() {
            let s = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            let mut real = false;
            // A point after digits makes a real, unless it is a qualifier as in [1].Dim: then a letter follows.
            if i < b.len() && b[i] == b'.' && !(i + 1 < b.len() && b[i + 1].is_ascii_alphabetic() && b[i + 1] != b'E' && b[i + 1] != b'e') {
                real = true;
                i += 1;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i < b.len() && (b[i] == b'E' || b[i] == b'e') && (real || i + 1 < b.len() && (b[i + 1].is_ascii_digit() || b[i + 1] == b'-' || b[i + 1] == b'+'))
            {
                real = true;
                i += 1;
                if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
                    i += 1;
                }
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let t = &text[s..i];
            out.push(if real {
                Tok::Real(t.parse().map_err(|_| format!("Not a number: {}", t))?)
            } else {
                Tok::Int(t.parse().map_err(|_| format!("Not a number: {}", t))?)
            });
        } else if c == b'\'' {
            let mut s = String::new();
            i += 1;
            while i < b.len() {
                if b[i] == b'\'' {
                    if i + 1 < b.len() && b[i + 1] == b'\'' {
                        s.push('\'');
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                let ch = text[i..].chars().next().unwrap_or(' ');
                s.push(ch);
                i += ch.len_utf8();
            }
            out.push(Tok::Str(s));
        } else if c == b'%' {
            let s = i + 1;
            i += 1;
            while i < b.len() && (b[i] == b'0' || b[i] == b'1') {
                i += 1;
            }
            out.push(Tok::Bin(text[s..i].to_string()));
        } else {
            match SYMS.iter().find(|s| b[i..].starts_with(s.as_bytes())) {
                Some(s) => {
                    out.push(Tok::Sym(s));
                    i += s.len();
                }
                None => return Err(format!("Cannot read EXPRESS at {:?}", &text[i..(i + 20).min(text.len())])),
            }
        }
    }
    Ok(out)
}

// ---------- The tree ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggKind {
    List,
    Set,
    Bag,
    Array,
}

#[derive(Debug, Clone)]
pub enum Ty {
    Integer,
    Real,
    Number,
    Str,
    Binary,
    Boolean,
    Logical,
    Generic,
    /// A type or an entity, by its name in capitals.
    Named(String),
    Agg {
        kind: AggKind,
        lo: Option<Box<Expr>>,
        hi: Option<Box<Expr>>,
        unique: bool,
        optional: bool,
        of: Box<Ty>,
    },
}

#[derive(Debug, Clone)]
pub enum TypeKind {
    Alias(Ty),
    Enum(Vec<String>),
    Select(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct TypeDecl {
    pub name: String,
    pub label: String,
    pub kind: TypeKind,
    pub wheres: Vec<(String, Expr)>,
}

#[derive(Debug, Clone)]
pub struct Attr {
    pub name: String,
    /// As written, for messages.
    pub label: String,
    pub optional: bool,
    pub ty: Ty,
    /// Written as SELF\Entity.Name: a new type for an attribute of a supertype, no new slot.
    pub redeclares: bool,
}

#[derive(Debug, Clone)]
pub struct Derived {
    pub name: String,
    pub expr: Expr,
    /// Written as SELF\Entity.Name: an explicit attribute of a supertype, now worked out.
    pub redeclares: bool,
}

#[derive(Debug, Clone)]
pub struct Inverse {
    pub name: String,
    pub label: String,
    pub agg: Option<(AggKind, i64, Option<i64>)>,
    pub of: String,
    pub for_attr: String,
}

#[derive(Debug, Clone)]
pub struct EntityDecl {
    pub name: String,
    pub label: String,
    pub abstract_: bool,
    pub supers: Vec<String>,
    pub attrs: Vec<Attr>,
    pub derived: Vec<Derived>,
    pub inverse: Vec<Inverse>,
    pub unique: Vec<(String, Vec<String>)>,
    pub wheres: Vec<(String, Expr)>,
}

#[derive(Debug, Clone)]
pub struct Function {
    pub name: String,
    pub params: Vec<(String, Ty)>,
    pub locals: Vec<(String, Ty, Option<Expr>)>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub struct GlobalRule {
    pub name: String,
    pub label: String,
    pub for_: Vec<String>,
    pub locals: Vec<(String, Ty, Option<Expr>)>,
    pub body: Vec<Stmt>,
    pub wheres: Vec<(String, Expr)>,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i64),
    Real(f64),
    Str(String),
    Bin(String),
    Logical(Option<bool>),
    Indet,
    SelfRef,
    Name(String),
    Call(String, Vec<Expr>),
    Attr(Box<Expr>, String),
    Group(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>, Option<Box<Expr>>),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// {lo op mid op hi}
    Interval(Box<Expr>, &'static str, Box<Expr>, &'static str, Box<Expr>),
    Query(String, Box<Expr>, Box<Expr>),
    /// [a, b : count, ...]
    AggInit(Vec<(Expr, Option<Expr>)>),
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Assign(Expr, Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    Case(Expr, Vec<(Vec<Expr>, Vec<Stmt>)>, Vec<Stmt>),
    Repeat(Box<Repeat>),
    Return(Option<Expr>),
    Escape,
    Skip,
    Block(Vec<Stmt>),
    Call(String, Vec<Expr>),
}

/// REPEAT i := a TO b BY c WHILE x UNTIL y; ... END_REPEAT;
#[derive(Debug, Clone)]
pub struct Repeat {
    pub var: Option<(String, Expr, Expr, Option<Expr>)>,
    pub while_: Option<Expr>,
    pub until: Option<Expr>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Default)]
pub struct Schema {
    /// As in the file, such as IFC4.
    pub name: String,
    pub types: HashMap<String, TypeDecl>,
    pub entities: HashMap<String, EntityDecl>,
    pub functions: HashMap<String, Function>,
    pub rules: Vec<GlobalRule>,
}

// ---------- Reading ----------

struct P {
    t: Vec<Tok>,
    i: usize,
    /// The names as written, by their capitals, from the source.
    labels: HashMap<String, String>,
}

type R<T> = Result<T, String>;

impl P {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn at(&self, k: usize) -> Option<&Tok> {
        self.t.get(self.i + k)
    }
    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Tok::Word(x)) if x == w)
    }
    fn is_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Some(Tok::Sym(x)) if *x == s)
    }
    fn eat_word(&mut self, w: &str) -> bool {
        if self.is_word(w) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn eat_sym(&mut self, s: &str) -> bool {
        if self.is_sym(s) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn word(&mut self, w: &str) -> R<()> {
        if self.eat_word(w) {
            Ok(())
        } else {
            Err(self.wrong(w))
        }
    }
    fn sym(&mut self, s: &str) -> R<()> {
        if self.eat_sym(s) {
            Ok(())
        } else {
            Err(self.wrong(s))
        }
    }
    fn wrong(&self, want: &str) -> String {
        let near: Vec<String> = self.t[self.i.saturating_sub(3)..(self.i + 4).min(self.t.len())].iter().map(|t| format!("{:?}", t)).collect();
        format!("EXPRESS: expected {} near {}", want, near.join(" "))
    }
    fn name(&mut self) -> R<String> {
        match self.peek().cloned() {
            Some(Tok::Word(w)) => {
                self.i += 1;
                Ok(w)
            }
            _ => Err(self.wrong("a name")),
        }
    }
    fn label(&self, name: &str) -> String {
        self.labels.get(name).cloned().unwrap_or_else(|| name.to_string())
    }
    fn skip_to(&mut self, w: &str) {
        while self.i < self.t.len() && !self.is_word(w) {
            self.i += 1;
        }
    }

    // ----- Types -----

    fn bound(&mut self) -> R<Option<Box<Expr>>> {
        if self.eat_sym("?") {
            Ok(None)
        } else {
            Ok(Some(Box::new(self.expr()?)))
        }
    }

    fn ty(&mut self) -> R<Ty> {
        let w = self.name()?;
        Ok(match w.as_str() {
            "INTEGER" => Ty::Integer,
            "REAL" => {
                if self.eat_sym("(") {
                    self.expr()?;
                    self.sym(")")?;
                }
                Ty::Real
            }
            "NUMBER" => Ty::Number,
            "STRING" | "BINARY" => {
                if self.eat_sym("(") {
                    self.expr()?;
                    self.sym(")")?;
                    self.eat_word("FIXED");
                }
                if w == "STRING" {
                    Ty::Str
                } else {
                    Ty::Binary
                }
            }
            "BOOLEAN" => Ty::Boolean,
            "LOGICAL" => Ty::Logical,
            "GENERIC" | "GENERIC_ENTITY" => {
                if self.eat_sym(":") {
                    self.name()?;
                }
                Ty::Generic
            }
            "LIST" | "SET" | "BAG" | "ARRAY" | "AGGREGATE" => {
                let kind = match w.as_str() {
                    "LIST" => AggKind::List,
                    "SET" => AggKind::Set,
                    "BAG" | "AGGREGATE" => AggKind::Bag,
                    _ => AggKind::Array,
                };
                if w == "AGGREGATE" && self.eat_sym(":") {
                    self.name()?;
                }
                let (mut lo, mut hi) = (None, None);
                if self.eat_sym("[") {
                    lo = self.bound()?;
                    self.sym(":")?;
                    hi = self.bound()?;
                    self.sym("]")?;
                }
                self.word("OF")?;
                let optional = self.eat_word("OPTIONAL");
                let unique = self.eat_word("UNIQUE");
                let of = self.ty()?;
                Ty::Agg { kind, lo, hi, unique: unique || kind == AggKind::Set, optional, of: Box::new(of) }
            }
            _ => Ty::Named(w),
        })
    }

    fn type_decl(&mut self) -> R<TypeDecl> {
        let name = self.name()?;
        self.sym("=")?;
        let kind = if self.eat_word("ENUMERATION") {
            self.word("OF")?;
            self.sym("(")?;
            let mut items = vec![self.name()?];
            while self.eat_sym(",") {
                items.push(self.name()?);
            }
            self.sym(")")?;
            TypeKind::Enum(items)
        } else if self.eat_word("SELECT") {
            self.sym("(")?;
            let mut items = vec![self.name()?];
            while self.eat_sym(",") {
                items.push(self.name()?);
            }
            self.sym(")")?;
            TypeKind::Select(items)
        } else {
            TypeKind::Alias(self.ty()?)
        };
        self.sym(";")?;
        let wheres = self.wheres()?;
        self.word("END_TYPE")?;
        self.sym(";")?;
        Ok(TypeDecl { label: self.label(&name), name, kind, wheres })
    }

    fn wheres(&mut self) -> R<Vec<(String, Expr)>> {
        let mut out = Vec::new();
        if self.eat_word("WHERE") {
            let mut n = 0;
            while !self.is_word("END_TYPE") && !self.is_word("END_ENTITY") && !self.is_word("END_RULE") {
                n += 1;
                let label = if matches!(self.at(1), Some(Tok::Sym(":"))) {
                    let l = self.name()?;
                    self.sym(":")?;
                    self.label(&l)
                } else {
                    format!("WR{}", n)
                };
                let e = self.expr()?;
                self.sym(";")?;
                out.push((label, e));
            }
        }
        Ok(out)
    }

    // ----- Entities -----

    fn entity(&mut self) -> R<EntityDecl> {
        let name = self.name()?;
        let label = self.label(&name);
        let mut abstract_ = false;
        let mut supers = Vec::new();
        loop {
            if self.eat_word("ABSTRACT") {
                abstract_ = true;
                if self.eat_word("SUPERTYPE") && self.is_word("OF") {
                    self.supertype_of()?;
                }
            } else if self.eat_word("SUPERTYPE") {
                self.supertype_of()?;
            } else if self.eat_word("SUBTYPE") {
                self.word("OF")?;
                self.sym("(")?;
                supers.push(self.name()?);
                while self.eat_sym(",") {
                    supers.push(self.name()?);
                }
                self.sym(")")?;
            } else {
                break;
            }
        }
        self.sym(";")?;
        let mut attrs = Vec::new();
        let mut derived = Vec::new();
        let mut inverse = Vec::new();
        let mut unique = Vec::new();
        // Explicit attributes, a, b : type; or SELF\Super.a : type;
        while !self.is_word("DERIVE") && !self.is_word("INVERSE") && !self.is_word("UNIQUE") && !self.is_word("WHERE") && !self.is_word("END_ENTITY") {
            let mut names = vec![];
            loop {
                let redeclares = self.self_qualified()?;
                let n = self.name()?;
                names.push((n, redeclares));
                if !self.eat_sym(",") {
                    break;
                }
            }
            self.sym(":")?;
            let optional = self.eat_word("OPTIONAL");
            let ty = self.ty()?;
            self.sym(";")?;
            for (n, redeclares) in names {
                attrs.push(Attr { label: self.label(&n), name: n, optional, ty: ty.clone(), redeclares });
            }
        }
        if self.eat_word("DERIVE") {
            while !self.is_word("INVERSE") && !self.is_word("UNIQUE") && !self.is_word("WHERE") && !self.is_word("END_ENTITY") {
                let redeclares = self.self_qualified()?;
                let n = self.name()?;
                self.sym(":")?;
                self.ty()?;
                self.sym(":=")?;
                let expr = self.expr()?;
                self.sym(";")?;
                derived.push(Derived { name: n, expr, redeclares });
            }
        }
        if self.eat_word("INVERSE") {
            while !self.is_word("UNIQUE") && !self.is_word("WHERE") && !self.is_word("END_ENTITY") {
                self.self_qualified()?;
                let n = self.name()?;
                self.sym(":")?;
                let agg = if self.is_word("SET") || self.is_word("BAG") {
                    let kind = if self.eat_word("SET") {
                        AggKind::Set
                    } else {
                        self.word("BAG")?;
                        AggKind::Bag
                    };
                    let (mut lo, mut hi) = (0, None);
                    if self.eat_sym("[") {
                        lo = match self.peek() {
                            Some(Tok::Int(i)) => *i,
                            _ => 0,
                        };
                        self.i += 1;
                        self.sym(":")?;
                        hi = match self.peek() {
                            Some(Tok::Int(i)) => Some(*i),
                            _ => None,
                        };
                        self.i += 1;
                        self.sym("]")?;
                    }
                    self.word("OF")?;
                    Some((kind, lo, hi))
                } else {
                    None
                };
                let of = self.name()?;
                self.word("FOR")?;
                // FOR Entity.Attr is allowed too.
                let mut for_attr = self.name()?;
                if self.eat_sym(".") {
                    for_attr = self.name()?;
                }
                self.sym(";")?;
                inverse.push(Inverse { label: self.label(&n), name: n, agg, of, for_attr });
            }
        }
        if self.eat_word("UNIQUE") {
            let mut k = 0;
            while !self.is_word("WHERE") && !self.is_word("END_ENTITY") {
                k += 1;
                let label = if matches!(self.at(1), Some(Tok::Sym(":"))) {
                    let l = self.name()?;
                    self.sym(":")?;
                    self.label(&l)
                } else {
                    format!("UR{}", k)
                };
                let mut names = Vec::new();
                loop {
                    self.self_qualified()?;
                    names.push(self.name()?);
                    if !self.eat_sym(",") {
                        break;
                    }
                }
                self.sym(";")?;
                unique.push((label, names));
            }
        }
        let wheres = self.wheres()?;
        self.word("END_ENTITY")?;
        self.sym(";")?;
        Ok(EntityDecl { name, label, abstract_, supers, attrs, derived, inverse, unique, wheres })
    }

    /// SELF\Entity. before a name: whether it is there.
    fn self_qualified(&mut self) -> R<bool> {
        if self.is_word("SELF") && matches!(self.at(1), Some(Tok::Sym("\\"))) {
            self.i += 2;
            self.name()?;
            self.sym(".")?;
            return Ok(true);
        }
        Ok(false)
    }

    /// The list after SUPERTYPE OF, which the checker does not need: skipped by its brackets.
    fn supertype_of(&mut self) -> R<()> {
        self.word("OF")?;
        self.sym("(")?;
        let mut depth = 1;
        while depth > 0 {
            match self.peek() {
                Some(Tok::Sym("(")) => depth += 1,
                Some(Tok::Sym(")")) => depth -= 1,
                None => return Err(self.wrong(")")),
                _ => {}
            }
            self.i += 1;
        }
        Ok(())
    }

    // ----- Functions and rules -----

    fn locals(&mut self) -> R<Vec<(String, Ty, Option<Expr>)>> {
        let mut out = Vec::new();
        if self.eat_word("LOCAL") {
            while !self.eat_word("END_LOCAL") {
                let mut names = vec![self.name()?];
                while self.eat_sym(",") {
                    names.push(self.name()?);
                }
                self.sym(":")?;
                let ty = self.ty()?;
                let init = if self.eat_sym(":=") { Some(self.expr()?) } else { None };
                self.sym(";")?;
                for n in names {
                    out.push((n, ty.clone(), init.clone()));
                }
            }
            self.sym(";")?;
        }
        Ok(out)
    }

    fn function(&mut self) -> R<Function> {
        let name = self.name()?;
        let mut params = Vec::new();
        if self.eat_sym("(") {
            loop {
                let mut names = vec![self.name()?];
                while self.eat_sym(",") {
                    names.push(self.name()?);
                }
                self.sym(":")?;
                let ty = self.ty()?;
                for n in names {
                    params.push((n, ty.clone()));
                }
                if !self.eat_sym(";") {
                    break;
                }
            }
            self.sym(")")?;
        }
        self.sym(":")?;
        self.ty()?;
        self.sym(";")?;
        let locals = self.locals()?;
        let mut body = Vec::new();
        while !self.is_word("END_FUNCTION") {
            body.push(self.stmt()?);
        }
        self.word("END_FUNCTION")?;
        self.sym(";")?;
        Ok(Function { name, params, locals, body })
    }

    fn rule(&mut self) -> R<GlobalRule> {
        let name = self.name()?;
        self.word("FOR")?;
        self.sym("(")?;
        let mut for_ = vec![self.name()?];
        while self.eat_sym(",") {
            for_.push(self.name()?);
        }
        self.sym(")")?;
        self.sym(";")?;
        let locals = self.locals()?;
        let mut body = Vec::new();
        while !self.is_word("WHERE") {
            body.push(self.stmt()?);
        }
        let wheres = self.wheres()?;
        self.word("END_RULE")?;
        self.sym(";")?;
        Ok(GlobalRule { label: self.label(&name), name, for_, locals, body, wheres })
    }

    fn block_until(&mut self, ends: &[&str]) -> R<Vec<Stmt>> {
        let mut out = Vec::new();
        while !ends.iter().any(|e| self.is_word(e)) {
            if self.peek().is_none() {
                return Err(self.wrong(ends[0]));
            }
            out.push(self.stmt()?);
        }
        Ok(out)
    }

    fn stmt(&mut self) -> R<Stmt> {
        if self.eat_sym(";") {
            return Ok(Stmt::Block(Vec::new()));
        }
        if self.eat_word("IF") {
            let c = self.expr()?;
            self.word("THEN")?;
            let then = self.block_until(&["ELSE", "END_IF"])?;
            let els = if self.eat_word("ELSE") { self.block_until(&["END_IF"])? } else { Vec::new() };
            self.word("END_IF")?;
            self.sym(";")?;
            return Ok(Stmt::If(c, then, els));
        }
        if self.eat_word("CASE") {
            let sel = self.expr()?;
            self.word("OF")?;
            let mut arms = Vec::new();
            let mut other = Vec::new();
            while !self.is_word("END_CASE") {
                if self.eat_word("OTHERWISE") {
                    self.sym(":")?;
                    other = vec![self.stmt()?];
                    continue;
                }
                let mut labels = vec![self.expr()?];
                while self.eat_sym(",") {
                    labels.push(self.expr()?);
                }
                self.sym(":")?;
                arms.push((labels, vec![self.stmt()?]));
            }
            self.word("END_CASE")?;
            self.sym(";")?;
            return Ok(Stmt::Case(sel, arms, other));
        }
        if self.eat_word("REPEAT") {
            let mut var = None;
            if matches!(self.at(1), Some(Tok::Sym(":="))) {
                let v = self.name()?;
                self.sym(":=")?;
                let from = self.expr()?;
                self.word("TO")?;
                let to = self.expr()?;
                let by = if self.eat_word("BY") { Some(self.expr()?) } else { None };
                var = Some((v, from, to, by));
            }
            let while_ = if self.eat_word("WHILE") { Some(self.expr()?) } else { None };
            let until = if self.eat_word("UNTIL") { Some(self.expr()?) } else { None };
            self.sym(";")?;
            let body = self.block_until(&["END_REPEAT"])?;
            self.word("END_REPEAT")?;
            self.sym(";")?;
            return Ok(Stmt::Repeat(Box::new(Repeat { var, while_, until, body })));
        }
        if self.eat_word("RETURN") {
            let e = if self.eat_sym("(") {
                let e = self.expr()?;
                self.sym(")")?;
                // RETURN (a) OR b: rare, the brackets are then part of the expression.
                Some(e)
            } else if self.is_sym(";") {
                None
            } else {
                Some(self.expr()?)
            };
            self.sym(";")?;
            return Ok(Stmt::Return(e));
        }
        if self.eat_word("ESCAPE") {
            self.sym(";")?;
            return Ok(Stmt::Escape);
        }
        if self.eat_word("SKIP") {
            self.sym(";")?;
            return Ok(Stmt::Skip);
        }
        if self.eat_word("BEGIN") {
            let b = self.block_until(&["END"])?;
            self.word("END")?;
            self.sym(";")?;
            return Ok(Stmt::Block(b));
        }
        if self.eat_word("ALIAS") {
            return Err("EXPRESS: ALIAS is not read".into());
        }
        // An assignment or a call of a procedure.
        let target = self.postfix()?;
        if self.eat_sym(":=") {
            let e = self.expr()?;
            self.sym(";")?;
            return Ok(Stmt::Assign(target, e));
        }
        self.sym(";")?;
        match target {
            Expr::Call(n, a) => Ok(Stmt::Call(n, a)),
            Expr::Name(n) => Ok(Stmt::Call(n, Vec::new())),
            _ => Err(self.wrong(":=")),
        }
    }

    // ----- Expressions -----

    fn expr(&mut self) -> R<Expr> {
        let a = self.simple()?;
        const REL: &[&str] = &[":=:", ":<>:", "<=", ">=", "<>", "=", "<", ">"];
        for op in REL {
            if self.is_sym(op) {
                self.i += 1;
                let b = self.simple()?;
                return Ok(Expr::Binary(op, Box::new(a), Box::new(b)));
            }
        }
        if self.eat_word("IN") {
            let b = self.simple()?;
            return Ok(Expr::Binary("IN", Box::new(a), Box::new(b)));
        }
        if self.eat_word("LIKE") {
            let b = self.simple()?;
            return Ok(Expr::Binary("LIKE", Box::new(a), Box::new(b)));
        }
        Ok(a)
    }

    fn simple(&mut self) -> R<Expr> {
        let mut a = self.term()?;
        loop {
            let op = if self.eat_sym("+") {
                "+"
            } else if self.eat_sym("-") {
                "-"
            } else if self.eat_word("OR") {
                "OR"
            } else if self.eat_word("XOR") {
                "XOR"
            } else {
                return Ok(a);
            };
            let b = self.term()?;
            a = Expr::Binary(op, Box::new(a), Box::new(b));
        }
    }

    fn term(&mut self) -> R<Expr> {
        let mut a = self.factor()?;
        loop {
            let op = if self.eat_sym("*") {
                "*"
            } else if self.eat_sym("/") {
                "/"
            } else if self.eat_word("DIV") {
                "DIV"
            } else if self.eat_word("MOD") {
                "MOD"
            } else if self.eat_word("AND") {
                "AND"
            } else if self.eat_sym("||") {
                "||"
            } else {
                return Ok(a);
            };
            let b = self.factor()?;
            a = Expr::Binary(op, Box::new(a), Box::new(b));
        }
    }

    fn factor(&mut self) -> R<Expr> {
        let a = self.unary()?;
        if self.eat_sym("**") {
            let b = self.unary()?;
            return Ok(Expr::Binary("**", Box::new(a), Box::new(b)));
        }
        Ok(a)
    }

    fn unary(&mut self) -> R<Expr> {
        if self.eat_word("NOT") {
            return Ok(Expr::Unary("NOT", Box::new(self.unary()?)));
        }
        if self.eat_sym("-") {
            return Ok(Expr::Unary("-", Box::new(self.unary()?)));
        }
        if self.eat_sym("+") {
            return self.unary();
        }
        self.postfix()
    }

    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.eat_sym(".") {
                e = Expr::Attr(Box::new(e), self.name()?);
            } else if self.is_sym("\\") {
                self.i += 1;
                e = Expr::Group(Box::new(e), self.name()?);
            } else if self.eat_sym("[") {
                let i = self.expr()?;
                let j = if self.eat_sym(":") { Some(Box::new(self.expr()?)) } else { None };
                self.sym("]")?;
                e = Expr::Index(Box::new(e), Box::new(i), j);
            } else {
                return Ok(e);
            }
        }
    }

    fn primary(&mut self) -> R<Expr> {
        let t = self.peek().cloned().ok_or_else(|| self.wrong("an expression"))?;
        self.i += 1;
        Ok(match t {
            Tok::Int(i) => Expr::Int(i),
            Tok::Real(r) => Expr::Real(r),
            Tok::Str(s) => Expr::Str(s),
            Tok::Bin(b) => Expr::Bin(b),
            Tok::Sym("?") => Expr::Indet,
            Tok::Sym("(") => {
                let e = self.expr()?;
                self.sym(")")?;
                e
            }
            Tok::Sym("[") => {
                let mut items = Vec::new();
                if !self.eat_sym("]") {
                    loop {
                        let e = self.expr()?;
                        let rep = if self.eat_sym(":") { Some(self.expr()?) } else { None };
                        items.push((e, rep));
                        if !self.eat_sym(",") {
                            break;
                        }
                    }
                    self.sym("]")?;
                }
                Expr::AggInit(items)
            }
            Tok::Sym("{") => {
                let lo = self.simple()?;
                let op1 = if self.eat_sym("<=") {
                    "<="
                } else {
                    self.sym("<")?;
                    "<"
                };
                let mid = self.simple()?;
                let op2 = if self.eat_sym("<=") {
                    "<="
                } else {
                    self.sym("<")?;
                    "<"
                };
                let hi = self.simple()?;
                self.sym("}")?;
                Expr::Interval(Box::new(lo), op1, Box::new(mid), op2, Box::new(hi))
            }
            Tok::Word(w) => match w.as_str() {
                "SELF" => Expr::SelfRef,
                "TRUE" => Expr::Logical(Some(true)),
                "FALSE" => Expr::Logical(Some(false)),
                "UNKNOWN" => Expr::Logical(None),
                "PI" => Expr::Real(std::f64::consts::PI),
                "CONST_E" => Expr::Real(std::f64::consts::E),
                "QUERY" => {
                    self.sym("(")?;
                    let v = self.name()?;
                    self.sym("<*")?;
                    let agg = self.expr()?;
                    self.sym("|")?;
                    let cond = self.expr()?;
                    self.sym(")")?;
                    Expr::Query(v, Box::new(agg), Box::new(cond))
                }
                _ => {
                    if self.eat_sym("(") {
                        let mut args = Vec::new();
                        if !self.eat_sym(")") {
                            loop {
                                args.push(self.expr()?);
                                if !self.eat_sym(",") {
                                    break;
                                }
                            }
                            self.sym(")")?;
                        }
                        Expr::Call(w, args)
                    } else {
                        Expr::Name(w)
                    }
                }
            },
            other => return Err(format!("EXPRESS: unexpected {:?}", other)),
        })
    }
}

/// Reads a schema.
pub fn read(text: &str) -> Result<Schema, String> {
    // The names as written, for messages: the first way each is written.
    let mut labels = HashMap::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\'' {
            // Names in strings, such as 'IFC4.IFCWALL', are in capitals: left out.
            i += 1;
            while i < b.len() && b[i] != b'\'' {
                i += 1;
            }
            i += 1;
        } else if b[i].is_ascii_alphabetic() {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let w = &text[s..i];
            let e = labels.entry(w.to_ascii_uppercase()).or_insert_with(|| w.to_string());
            // As written with small letters, where it is.
            if !e.chars().any(|c| c.is_ascii_lowercase()) && w.chars().any(|c| c.is_ascii_lowercase()) {
                *e = w.to_string();
            }
        } else {
            i += 1;
        }
    }
    let mut p = P { t: words(text)?, i: 0, labels };
    let mut s = Schema::default();
    p.word("SCHEMA")?;
    s.name = p.name()?;
    p.sym(";")?;
    while !p.is_word("END_SCHEMA") {
        if p.peek().is_none() {
            return Err("EXPRESS: no END_SCHEMA".into());
        }
        if p.eat_word("TYPE") {
            let t = p.type_decl()?;
            s.types.insert(t.name.clone(), t);
        } else if p.eat_word("ENTITY") {
            let e = p.entity()?;
            s.entities.insert(e.name.clone(), e);
        } else if p.eat_word("FUNCTION") {
            let f = p.function()?;
            s.functions.insert(f.name.clone(), f);
        } else if p.eat_word("RULE") {
            s.rules.push(p.rule()?);
        } else if p.eat_word("CONSTANT") {
            p.skip_to("END_CONSTANT");
            p.word("END_CONSTANT")?;
            p.sym(";")?;
        } else if p.eat_word("PROCEDURE") {
            p.skip_to("END_PROCEDURE");
            p.word("END_PROCEDURE")?;
            p.sym(";")?;
        } else if p.eat_word("SUBTYPE_CONSTRAINT") {
            p.skip_to("END_SUBTYPE_CONSTRAINT");
            p.word("END_SUBTYPE_CONSTRAINT")?;
            p.sym(";")?;
        } else {
            return Err(p.wrong("TYPE, ENTITY, FUNCTION or RULE"));
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_three_schemas_are_read_whole() {
        for (text, name, entities, rules) in [
            (include_str!("schemas/IFC2X3_TC1.exp"), "IFC2X3", 653, 2),
            (include_str!("schemas/IFC4_ADD2_TC1.exp"), "IFC4", 776, 2),
            (include_str!("schemas/IFC4X3_ADD2.exp"), "IFC4X3_ADD2", 876, 2),
        ] {
            let s = super::read(text).unwrap_or_else(|e| panic!("{}: {}", name, e));
            assert_eq!(s.name, name);
            assert_eq!(s.entities.len(), entities, "{}", name);
            assert_eq!(s.rules.len(), rules);
            assert!(s.functions.len() > 30, "{}", s.functions.len());
            let p = &s.entities["IFCAXIS2PLACEMENT3D"];
            assert!(p.wheres.iter().any(|(l, _)| l == "AxisAndRefDirProvision" || l == "WR5"), "{:?}", p.wheres.iter().map(|w| &w.0).collect::<Vec<_>>());
        }
    }
}

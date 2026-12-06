//! STEP files (ISO 10303-21) read strictly, for the checker: each record with its line, the
//! parts of complex records, and every place where the file does not follow the syntax.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum SV {
    Null,
    Derived,
    Ref(u64),
    Int(i64),
    Real(f64),
    Str(String),
    Bin(String),
    Enum(String),
    List(Vec<SV>),
    Typed(String, Box<SV>),
}

#[derive(Debug, Clone)]
pub struct Inst {
    pub id: u64,
    pub line: u32,
    /// The type and the values: one part, or several for a complex record (A() B()).
    pub parts: Vec<(String, Vec<SV>)>,
}

#[derive(Debug, Default)]
pub struct File {
    /// As FILE_SCHEMA says, in capitals.
    pub schema: String,
    pub insts: Vec<Inst>,
    /// Where each record is in insts, by its number.
    pub index: HashMap<u64, usize>,
}

impl File {
    pub fn get(&self, id: u64) -> Option<&Inst> {
        self.index.get(&id).map(|&i| &self.insts[i])
    }
}

/// A place where the syntax is not followed: the line, the record if known, and what.
#[derive(Debug, Clone)]
pub struct SyntaxError {
    pub line: u32,
    pub id: Option<u64>,
    pub message: String,
}

struct Rd<'a> {
    b: &'a [u8],
    i: usize,
    line: u32,
}

impl Rd<'_> {
    fn skip(&mut self) {
        loop {
            while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
                if self.b[self.i] == b'\n' {
                    self.line += 1;
                }
                self.i += 1;
            }
            if self.b[self.i..].starts_with(b"/*") {
                let end = self.b[self.i + 2..].windows(2).position(|w| w == b"*/").map_or(self.b.len(), |p| self.i + 2 + p + 2);
                self.line += self.b[self.i..end].iter().filter(|&&c| c == b'\n').count() as u32;
                self.i = end;
            } else {
                return;
            }
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.b.get(self.i).copied()
    }
    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn keyword(&mut self) -> String {
        self.skip();
        let s = self.i;
        while self.i < self.b.len() && (self.b[self.i].is_ascii_alphanumeric() || self.b[self.i] == b'_' || self.b[self.i] == b'-') {
            self.i += 1;
        }
        String::from_utf8_lossy(&self.b[s..self.i]).to_ascii_uppercase()
    }
    fn number(&mut self) -> Result<SV, String> {
        let s = self.i;
        if matches!(self.b.get(self.i), Some(b'-') | Some(b'+')) {
            self.i += 1;
        }
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
        }
        let mut real = false;
        if self.b.get(self.i) == Some(&b'.') {
            real = true;
            self.i += 1;
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        if matches!(self.b.get(self.i), Some(b'E') | Some(b'e')) {
            real = true;
            self.i += 1;
            if matches!(self.b.get(self.i), Some(b'-') | Some(b'+')) {
                self.i += 1;
            }
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        let t = std::str::from_utf8(&self.b[s..self.i]).unwrap_or("");
        if real {
            // A real needs its point: 1E5 is not one.
            if !t.contains('.') {
                return Err(format!("the real {} has no decimal point", t));
            }
            t.parse().map(SV::Real).map_err(|_| format!("{} is not a number", t))
        } else {
            t.parse().map(SV::Int).map_err(|_| format!("{} is not a number", t))
        }
    }
    fn value(&mut self) -> Result<SV, String> {
        match self.peek() {
            Some(b'$') => {
                self.i += 1;
                Ok(SV::Null)
            }
            Some(b'*') => {
                self.i += 1;
                Ok(SV::Derived)
            }
            Some(b'#') => {
                self.i += 1;
                let s = self.i;
                while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                    self.i += 1;
                }
                std::str::from_utf8(&self.b[s..self.i]).ok().and_then(|t| t.parse().ok()).map(SV::Ref).ok_or_else(|| "a # without a number".to_string())
            }
            Some(b'\'') => {
                self.i += 1;
                let mut raw = Vec::new();
                loop {
                    match self.b.get(self.i) {
                        None => return Err("a string that never ends".into()),
                        Some(b'\'') if self.b.get(self.i + 1) == Some(&b'\'') => {
                            raw.push(b'\'');
                            self.i += 2;
                        }
                        Some(b'\'') => {
                            self.i += 1;
                            break;
                        }
                        Some(&c) => {
                            if c == b'\n' {
                                self.line += 1;
                            }
                            raw.push(c);
                            self.i += 1;
                        }
                    }
                }
                Ok(SV::Str(crate::ifc_io::decode(&raw)))
            }
            Some(b'"') => {
                self.i += 1;
                let s = self.i;
                while self.i < self.b.len() && self.b[self.i] != b'"' {
                    self.i += 1;
                }
                let t = String::from_utf8_lossy(&self.b[s..self.i]).to_string();
                self.i += 1;
                if !t.chars().all(|c| c.is_ascii_hexdigit()) || t.is_empty() {
                    return Err(format!("the binary \"{}\" is not hexadecimal", t));
                }
                Ok(SV::Bin(t))
            }
            Some(b'.') => {
                self.i += 1;
                let s = self.i;
                while self.i < self.b.len() && (self.b[self.i].is_ascii_alphanumeric() || self.b[self.i] == b'_') {
                    self.i += 1;
                }
                let e = String::from_utf8_lossy(&self.b[s..self.i]).to_ascii_uppercase();
                if !self.eat(b'.') {
                    return Err(format!("the enumeration .{} has no closing point", e));
                }
                Ok(SV::Enum(e))
            }
            Some(b'(') => {
                self.i += 1;
                let mut items = Vec::new();
                if self.eat(b')') {
                    return Ok(SV::List(items));
                }
                loop {
                    items.push(self.value()?);
                    if self.eat(b',') {
                        continue;
                    }
                    if self.eat(b')') {
                        // Exactly as long as it is: large files have millions of lists.
                        items.shrink_to_fit();
                        return Ok(SV::List(items));
                    }
                    return Err("a list without a closing bracket or a comma".into());
                }
            }
            Some(c) if c.is_ascii_digit() || c == b'-' || c == b'+' => self.number(),
            Some(c) if c.is_ascii_alphabetic() => {
                let t = self.keyword();
                if !self.eat(b'(') {
                    return Err(format!("{} without its value in brackets", t));
                }
                let v = self.value()?;
                if !self.eat(b')') {
                    return Err(format!("{}( without a closing bracket", t));
                }
                Ok(SV::Typed(t, Box::new(v)))
            }
            Some(c) => Err(format!("cannot read a value at '{}'", c as char)),
            None => Err("the file ends in a value".into()),
        }
    }
    /// The arguments of a type, its values in brackets.
    fn args(&mut self) -> Result<Vec<SV>, String> {
        match self.value()? {
            SV::List(a) => Ok(a),
            _ => Err("values without brackets".into()),
        }
    }
    /// On to after the next ; outside strings, after an error.
    fn recover(&mut self) {
        while self.i < self.b.len() {
            match self.b[self.i] {
                b'\'' => {
                    self.i += 1;
                    while self.i < self.b.len() && self.b[self.i] != b'\'' {
                        if self.b[self.i] == b'\n' {
                            self.line += 1;
                        }
                        self.i += 1;
                    }
                }
                b'\n' => self.line += 1,
                b';' => {
                    self.i += 1;
                    return;
                }
                _ => {}
            }
            self.i += 1;
        }
    }
}

/// Reads a file, with every place where it does not follow ISO 10303-21.
pub fn read(bytes: &[u8]) -> (File, Vec<SyntaxError>) {
    let mut f = File::default();
    let mut errors = Vec::new();
    let mut r = Rd { b: bytes, i: 0, line: 1 };
    let mut fail = |line: u32, id: Option<u64>, m: String| errors.push(SyntaxError { line, id, message: m });
    if r.keyword() != "ISO-10303-21" || !r.eat(b';') {
        fail(1, None, "The file does not start with ISO-10303-21;".into());
        return (f, errors);
    }
    if r.keyword() != "HEADER" || !r.eat(b';') {
        fail(r.line, None, "There is no HEADER; after ISO-10303-21;".into());
    }
    // The header: FILE_DESCRIPTION, FILE_NAME and FILE_SCHEMA, each once.
    let mut seen = Vec::new();
    loop {
        r.skip();
        let line = r.line;
        let k = r.keyword();
        if k == "ENDSEC" {
            r.eat(b';');
            break;
        }
        if k.is_empty() {
            fail(line, None, "The header has no ENDSEC;".into());
            break;
        }
        match r.args() {
            Ok(a) => {
                if k == "FILE_SCHEMA" {
                    if let Some(SV::List(l)) = a.first() {
                        if let Some(SV::Str(s)) = l.first() {
                            f.schema = s.to_ascii_uppercase();
                        }
                        if l.len() != 1 {
                            fail(line, None, format!("FILE_SCHEMA names {} schemas; IFC wants one", l.len()));
                        }
                    }
                }
                let want = match k.as_str() {
                    "FILE_DESCRIPTION" => Some(2),
                    "FILE_NAME" => Some(7),
                    "FILE_SCHEMA" => Some(1),
                    _ => None,
                };
                if let Some(n) = want {
                    if a.len() != n {
                        fail(line, None, format!("{} has {} values, not {}", k, a.len(), n));
                    }
                }
                r.eat(b';');
            }
            Err(e) => {
                fail(line, None, format!("{} cannot be read: {}", k, e));
                r.recover();
            }
        }
        seen.push(k);
    }
    for need in ["FILE_DESCRIPTION", "FILE_NAME", "FILE_SCHEMA"] {
        if !seen.iter().any(|s| s == need) {
            fail(1, None, format!("The header has no {}", need));
        }
    }
    if f.schema.is_empty() {
        fail(1, None, "The file does not say which schema it follows".into());
    }
    if r.keyword() != "DATA" || !r.eat(b';') {
        fail(r.line, None, "There is no DATA; after the header".into());
        return (f, errors);
    }
    loop {
        r.skip();
        let line = r.line;
        match r.peek() {
            Some(b'#') => {}
            Some(_) => {
                let k = r.keyword();
                if k == "ENDSEC" {
                    r.eat(b';');
                } else {
                    fail(line, None, format!("{} where a record should start", if k.is_empty() { "something" } else { &k }));
                    r.recover();
                    continue;
                }
                break;
            }
            None => {
                fail(line, None, "The data has no ENDSEC;".into());
                break;
            }
        }
        r.i += 1;
        let s = r.i;
        while r.i < r.b.len() && r.b[r.i].is_ascii_digit() {
            r.i += 1;
        }
        let id: Option<u64> = std::str::from_utf8(&r.b[s..r.i]).ok().and_then(|t| t.parse().ok());
        let Some(id) = id else {
            fail(line, None, "A record without a number after #".into());
            r.recover();
            continue;
        };
        if !r.eat(b'=') {
            fail(line, Some(id), format!("#{} has no = after its number", id));
            r.recover();
            continue;
        }
        let mut parts = Vec::new();
        let result: Result<(), String> = (|| {
            if r.eat(b'(') {
                // A complex record: types one after the other, in brackets.
                while !r.eat(b')') {
                    let t = r.keyword();
                    if t.is_empty() {
                        return Err("a complex record that cannot be read".into());
                    }
                    parts.push((t, r.args()?));
                }
            } else {
                let t = r.keyword();
                if t.is_empty() {
                    return Err("no type".into());
                }
                parts.push((t, r.args()?));
            }
            if !r.eat(b';') {
                return Err("no ; at its end".into());
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                if f.index.contains_key(&id) {
                    fail(line, Some(id), format!("#{} is there twice", id));
                    continue;
                }
                f.index.insert(id, f.insts.len());
                parts.shrink_to_fit();
                f.insts.push(Inst { id, line, parts });
            }
            Err(e) => {
                fail(line, Some(id), format!("#{} cannot be read: {}", id, e));
                r.recover();
            }
        }
    }
    if r.keyword() != "END-ISO-10303-21" {
        fail(r.line, None, "The file does not end with END-ISO-10303-21;".into());
    }
    (f, errors)
}

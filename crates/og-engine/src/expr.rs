//! The expression language. The syntax follows QGIS: fields are written by name or in
//! "double quotes", text in 'single quotes'. Examples:
//!
//! ```text
//! population >= 10000 AND municipality <> 'Mark'
//! round("area m2" / 10000, 1)
//! lpad(to_string(code), 4, '0') || '-' || upper(name)
//! ```

use crate::geom;
use crate::model::{err, Feature, GbError, Result, Value};

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64, bool),
    Str(String),
    Ident(String),
    QIdent(String),
    Var(String),
    Op(&'static str),
    LParen,
    RParen,
    Comma,
}

fn lex(src: &str) -> Result<Vec<(Tok, usize)>> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let start = i;
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let mut is_int = true;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < chars.len() && chars[i] == '.' {
                is_int = false;
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    is_int = false;
                    i = j;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            let text: String = chars[start..i].iter().collect();
            let v: f64 = text.parse().map_err(|_| GbError(format!("\"{}\" is not a number.", text)))?;
            out.push((Tok::Num(v, is_int && text.parse::<i64>().is_ok()), start));
            continue;
        }
        if c == '\'' || c == '"' {
            let mut s = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    None => return err(format!("The quote at character {} is never closed.", start + 1)),
                    Some(&d) if d == c => {
                        if chars.get(i + 1) == Some(&c) {
                            s.push(c);
                            i += 2;
                        } else {
                            i += 1;
                            break;
                        }
                    }
                    Some(&d) => {
                        s.push(d);
                        i += 1;
                    }
                }
            }
            out.push((if c == '\'' { Tok::Str(s) } else { Tok::QIdent(s) }, start));
            continue;
        }
        if c.is_alphabetic() || c == '_' || c == '$' {
            i += 1;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            out.push((if c == '$' { Tok::Var(text[1..].to_lowercase()) } else { Tok::Ident(text) }, start));
            continue;
        }
        let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        let op2 = ["||", "<=", ">=", "<>", "!=", "==", "//"].iter().find(|o| **o == two);
        if let Some(o) = op2 {
            out.push((Tok::Op(o), start));
            i += 2;
            continue;
        }
        let tok = match c {
            '(' => Tok::LParen,
            ')' => Tok::RParen,
            ',' => Tok::Comma,
            '+' => Tok::Op("+"),
            '-' => Tok::Op("-"),
            '*' => Tok::Op("*"),
            '/' => Tok::Op("/"),
            '%' => Tok::Op("%"),
            '^' => Tok::Op("^"),
            '=' => Tok::Op("="),
            '<' => Tok::Op("<"),
            '>' => Tok::Op(">"),
            _ => return err(format!("Unexpected character \"{}\" at character {}.", c, start + 1)),
        };
        out.push((tok, start));
        i += 1;
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    IntDiv,
    Mod,
    Pow,
    Concat,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Func {
    Newline,
    FormatNumber,
    Round,
    Abs,
    Sqrt,
    Floor,
    Ceil,
    Min,
    Max,
    Upper,
    Lower,
    UrlEncode,
    Length,
    Trim,
    Substr,
    Replace,
    Left,
    Right,
    Lpad,
    Rpad,
    Concat,
    Coalesce,
    If,
    ToInt,
    ToReal,
    ToString,
    Now,
    Initcap,
    FormatTime,
    Epoch,
    Power,
    Exp,
    Ln,
    Log10,
    Log,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Pi,
    Radians,
    Degrees,
    Clamp,
    Strpos,
    StartsWith,
    EndsWith,
    NullIf,
    RegexpReplace,
    RegexpMatch,
    RegexpSubstr,
    Year,
    Month,
    Day,
    Hour,
    Minute,
    Second,
    DayOfWeek,
    Week,
    DateAdd,
    DateDiff,
    ListCount,
    ListSort,
    ListContains,
    ListGet,
    ListUnique,
    ListJoin,
    ToDms,
    FromDms,
}

/// (name, function, fewest arguments, most arguments, description)
const FUNCS: &[(&str, Func, usize, usize, &str)] = &[
    ("round", Func::Round, 1, 2, "round(number, decimals) rounds"),
    ("abs", Func::Abs, 1, 1, "abs(number) gives the absolute value"),
    ("sqrt", Func::Sqrt, 1, 1, "sqrt(number) gives the square root"),
    ("floor", Func::Floor, 1, 1, "floor(number) rounds down"),
    ("ceil", Func::Ceil, 1, 1, "ceil(number) rounds up"),
    ("min", Func::Min, 1, 99, "min(a, b, …) gives the smallest number"),
    ("max", Func::Max, 1, 99, "max(a, b, …) gives the largest number"),
    ("upper", Func::Upper, 1, 1, "upper(text) gives upper case"),
    (
        "format_number",
        Func::FormatNumber,
        1,
        3,
        "format_number(number, decimals, 'en') writes a number to be read: format_number(7936.7) gives 7 937, format_number(1234.5, 1) 1 234,5, and with 'en' 1,234.5",
    ),
    ("newline", Func::Newline, 0, 0, "newline() breaks the line, as in name || newline() || area for a label of two lines"),
    ("lower", Func::Lower, 1, 1, "lower(text) gives lower case"),
    (
        "url_encode",
        Func::UrlEncode,
        1,
        1,
        "url_encode(text) makes text safe to put in a web address, such as a value after ?q=: url_encode('Rock & Roll') gives Rock%20%26%20Roll",
    ),
    ("initcap", Func::Initcap, 1, 1, "initcap(text) makes every word begin with a capital: Lilla Edet"),
    ("length", Func::Length, 1, 1, "length(text) gives the number of characters"),
    ("trim", Func::Trim, 1, 1, "trim(text) removes whitespace at both ends"),
    ("substr", Func::Substr, 2, 3, "substr(text, start, length) gives part of the text, start counts from 1"),
    ("replace", Func::Replace, 3, 3, "replace(text, search, replacement)"),
    ("left", Func::Left, 2, 2, "left(text, n) gives the first n characters"),
    ("right", Func::Right, 2, 2, "right(text, n) gives the last n characters"),
    ("lpad", Func::Lpad, 3, 3, "lpad(text, width, fill) pads on the left"),
    ("rpad", Func::Rpad, 3, 3, "rpad(text, width, fill) pads on the right"),
    ("concat", Func::Concat, 1, 99, "concat(a, b, …) joins text, null counts as empty"),
    ("coalesce", Func::Coalesce, 1, 99, "coalesce(a, b, …) gives the first value that is not null"),
    ("if", Func::If, 3, 3, "if(condition, if_true, if_false)"),
    ("to_int", Func::ToInt, 1, 1, "to_int(value) converts to an integer"),
    ("to_real", Func::ToReal, 1, 1, "to_real(value) converts to a decimal number"),
    ("to_string", Func::ToString, 1, 1, "to_string(value) converts to text"),
    ("now", Func::Now, 0, 1, "now(format) gives the date and time of the run, such as now('%Y-%m-%d') for 2026-10-15"),
    ("format_time", Func::FormatTime, 1, 3, "format_time(time, format, zone) writes a time from an API in Swedish time, or 'utc': ISO 8601 such as 2026-10-17T06:00:00Z, or seconds or milliseconds since 1970 as ArcGIS gives them. format_time(Changed, '%Y-%m-%d %H:%M')"),
    (
        "to_dms",
        Func::ToDms,
        2,
        4,
        "to_dms(degrees, 'lat' or 'lon', decimals, style) writes decimal degrees as degrees, minutes and seconds: to_dms(57.70867, 'lat') gives 57°42'31.2\"N. The decimals are of the seconds, 1 if none are given. The style is words: dm for degrees and decimal minutes, sv for Ö and V, sign for a minus sign, first for the letter first, primes for ′ and ″, comma for a decimal comma, pad for zeros before the degrees: to_dms(lat, 'lat', 3, 'dm first') gives N 57°42.520'",
    ),
    (
        "from_dms",
        Func::FromDms,
        1,
        2,
        "from_dms(text, 'lat' or 'lon') reads degrees as people write them and gives decimal degrees: from_dms('57°42''31\"N') gives 57.70861, and so do N 57° 42.517', 57 42 31 and 57:42:31. With 'lat' or 'lon', the one of two in a text such as 57°42'31\"N 11°58'25\"E. Null for text that cannot be read",
    ),
    ("epoch", Func::Epoch, 1, 1, "epoch(time) gives seconds since 1970 for a time in ISO 8601, to count with: (epoch(end) - epoch(start)) / 60 is minutes"),
    ("power", Func::Power, 2, 2, "power(number, exponent), the same as number ^ exponent"),
    ("exp", Func::Exp, 1, 1, "exp(number) gives e raised to the number"),
    ("ln", Func::Ln, 1, 1, "ln(number) gives the natural logarithm"),
    ("log10", Func::Log10, 1, 1, "log10(number) gives the logarithm with base 10"),
    ("log", Func::Log, 2, 2, "log(base, number) gives the logarithm with that base"),
    ("sin", Func::Sin, 1, 1, "sin(angle) of an angle in radians; sin(radians(30)) for degrees"),
    ("cos", Func::Cos, 1, 1, "cos(angle) of an angle in radians"),
    ("tan", Func::Tan, 1, 1, "tan(angle) of an angle in radians"),
    ("asin", Func::Asin, 1, 1, "asin(number) gives the angle in radians"),
    ("acos", Func::Acos, 1, 1, "acos(number) gives the angle in radians"),
    ("atan", Func::Atan, 1, 1, "atan(number) gives the angle in radians"),
    ("atan2", Func::Atan2, 2, 2, "atan2(dy, dx) gives the angle in radians of a direction"),
    ("pi", Func::Pi, 0, 0, "pi() gives 3.14159…"),
    ("radians", Func::Radians, 1, 1, "radians(degrees) converts degrees to radians"),
    ("degrees", Func::Degrees, 1, 1, "degrees(radians) converts radians to degrees"),
    ("clamp", Func::Clamp, 3, 3, "clamp(minimum, number, maximum) keeps the number within the two"),
    (
        "list_count",
        Func::ListCount,
        1,
        2,
        "list_count(list, separator) gives how many items a list holds: a list in JSON, such as [\"a\", \"b\"], or text with a separator between the items, a comma if none is given; 0 when it is empty",
    ),
    (
        "list_sort",
        Func::ListSort,
        1,
        3,
        "list_sort(list, separator, order) sorts the items of a list, numbers by their value and text as Sort does, with Väg 2 before Väg 10; 'desc' as the order puts the largest first. A list in JSON stays JSON",
    ),
    (
        "list_contains",
        Func::ListContains,
        2,
        3,
        "list_contains(list, value, separator) is true when one of the items is the value, whole: list_contains(tags, 'skola') is not true of förskola",
    ),
    (
        "list_get",
        Func::ListGet,
        2,
        3,
        "list_get(list, n, separator) gives the item at n, 1 for the first and -1 for the last, or null when there is none",
    ),
    ("list_unique", Func::ListUnique, 1, 2, "list_unique(list, separator) leaves out the items that came before, in the order they come"),
    (
        "list_join",
        Func::ListJoin,
        1,
        3,
        "list_join(list, separator, its separator) writes the items as text with the separator between them, ', ' if none is given: [\"a\", \"b\"] becomes a, b. A text list is read at its own separator, a comma if none is given",
    ),
    ("strpos", Func::Strpos, 2, 2, "strpos(text, search) gives where the search begins, counted from 1, or 0"),
    ("starts_with", Func::StartsWith, 2, 2, "starts_with(text, beginning) is true when the text begins so"),
    ("ends_with", Func::EndsWith, 2, 2, "ends_with(text, end) is true when the text ends so"),
    ("nullif", Func::NullIf, 2, 2, "nullif(value, other) gives null when the two are equal, else the value: nullif(code, '-')"),
    ("regexp_replace", Func::RegexpReplace, 3, 3, "regexp_replace(text, pattern, replacement) replaces what a regular expression finds; \\1 in the replacement is the first group"),
    ("regexp_match", Func::RegexpMatch, 2, 2, "regexp_match(text, pattern) gives where the regular expression is first found, counted from 1, or 0"),
    ("regexp_substr", Func::RegexpSubstr, 2, 2, "regexp_substr(text, pattern) gives what the regular expression finds, or its first group: regexp_substr(address, '(\\d{3} ?\\d{2})')"),
    ("year", Func::Year, 1, 1, "year(time) of a date or time, in Swedish time when the zone is given"),
    ("month", Func::Month, 1, 1, "month(time), 1 to 12"),
    ("day", Func::Day, 1, 1, "day(time), the day of the month"),
    ("hour", Func::Hour, 1, 1, "hour(time), 0 to 23"),
    ("minute", Func::Minute, 1, 1, "minute(time), 0 to 59"),
    ("second", Func::Second, 1, 1, "second(time), 0 to 59"),
    ("day_of_week", Func::DayOfWeek, 1, 1, "day_of_week(time), 1 for Monday to 7 for Sunday"),
    ("week", Func::Week, 1, 1, "week(time) gives the week number as in Sweden (ISO 8601)"),
    ("date_add", Func::DateAdd, 3, 3, "date_add(time, amount, unit) adds 'seconds', 'minutes', 'hours', 'days' or 'weeks': date_add('2026-10-21T08:00', 15, 'minutes')"),
    ("date_diff", Func::DateDiff, 2, 3, "date_diff(end, start, unit) gives the time between, in 'seconds', 'minutes', 'hours' or 'days' (the default)"),
];

/// Every word with a capital first letter and the rest small. A letter after anything that
/// is not a letter or a digit begins a word, so Dals-ed becomes Dals-Ed. An apostrophe does
/// not, so o'neill becomes O'neill.
pub fn initcap(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for c in s.chars() {
        if c.is_alphanumeric() {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start = false;
        } else {
            out.push(c);
            start = c != '\'' && c != '’';
        }
    }
    out
}

thread_local! {
    // The patterns of the regular expressions, made ready once: the same pattern is used on
    // every feature, and making it ready costs far more than using it.
    static REGEXES: std::cell::RefCell<std::collections::HashMap<String, regex::Regex>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// A regular expression ready to use, made the first time its pattern is seen.
fn regex_of(pattern: &str) -> std::result::Result<regex::Regex, regex::Error> {
    REGEXES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(re) = cache.get(pattern) {
            return Ok(re.clone());
        }
        let re = regex::Regex::new(pattern)?;
        // Patterns made from the attributes of each feature would fill it without end.
        if cache.len() >= 256 {
            cache.clear();
        }
        cache.insert(pattern.to_string(), re.clone());
        Ok(re)
    })
}

/// The functions with one line of help each, for the user interface and the documentation.
/// The functions of expressions: name, fewest and most arguments, and help.
pub fn functions() -> Vec<(&'static str, usize, usize, &'static str)> {
    FUNCS.iter().map(|f| (f.0, f.2, f.3, f.4)).collect()
}

pub fn function_help() -> Vec<&'static str> {
    FUNCS.iter().map(|f| f.4).collect()
}

#[derive(Debug, Clone)]
enum Expr {
    Lit(Value),
    Field(usize),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    IsNull(Box<Expr>, bool),
    In(Box<Expr>, Vec<Expr>, bool),
    Like(Box<Expr>, Box<Expr>, bool, bool),
    Call(Func, Vec<Expr>),
    /// CASE WHEN … THEN … ELSE … END
    Case(Vec<(Expr, Expr)>, Option<Box<Expr>>),
    Area,
    Length,
    Perimeter,
    X,
    Y,
    Z,
    Id,
    NumPoints,
    Bound(usize),
}

/// The variables, with one line of help each.
const VARS: &[(&str, &str)] = &[
    ("$area", "$area is the area in square metres"),
    ("$length", "$length is the length of a line in metres, or the perimeter of an area"),
    ("$perimeter", "$perimeter is the perimeter of an area in metres, null for what is not an area"),
    ("$x", "$x is the x coordinate of a point; of anything else, null"),
    ("$y", "$y is the y coordinate of a point"),
    ("$z", "$z is the height of a point, when it has one"),
    ("$xmin", "$xmin, $ymin, $xmax and $ymax are the sides of the bounding box"),
    ("$num_points", "$num_points is the number of corners"),
    ("$id", "$id is the number of the feature in the stream, from 1"),
];

/// The variables with one line of help each, for the user interface.
pub fn variable_help() -> Vec<&'static str> {
    VARS.iter().map(|v| v.1).collect()
}

/// The names of the functions, for the user interface.
pub fn function_names() -> Vec<&'static str> {
    FUNCS.iter().map(|f| f.0).collect()
}

struct Parser<'a> {
    toks: Vec<(Tok, usize)>,
    pos: usize,
    fields: &'a [String],
    src_len: usize,
    /// Any name is taken as an attribute, to check how an expression is written before the
    /// attributes of the stream are known.
    any_field: bool,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos).map(|t| &t.0)
    }
    fn at(&self) -> usize {
        self.toks.get(self.pos).map(|t| t.1 + 1).unwrap_or(self.src_len + 1)
    }
    fn kw(&self, word: &str) -> bool {
        self.kw_at(self.pos, word)
    }
    fn kw_at(&self, pos: usize, word: &str) -> bool {
        matches!(self.toks.get(pos), Some((Tok::Ident(s), _)) if s.eq_ignore_ascii_case(word))
    }
    fn op(&mut self, ops: &[&'static str]) -> Option<&'static str> {
        if let Some(Tok::Op(o)) = self.peek() {
            if let Some(found) = ops.iter().find(|x| *x == o) {
                self.pos += 1;
                return Some(found);
            }
        }
        None
    }
    fn expect_rparen(&mut self) -> Result<()> {
        if self.peek() == Some(&Tok::RParen) {
            self.pos += 1;
            Ok(())
        } else {
            err(format!("A closing parenthesis is missing at character {}.", self.at()))
        }
    }
    fn field(&self, name: &str) -> Result<Expr> {
        match self.fields.iter().position(|f| f == name) {
            Some(i) => Ok(Expr::Field(i)),
            None if self.any_field => Ok(Expr::Lit(Value::Null)),
            None => err(format!(
                "There is no attribute \"{}\". Available: {}.",
                name,
                if self.fields.is_empty() { "no attributes".to_string() } else { self.fields.join(", ") }
            )),
        }
    }

    fn or(&mut self) -> Result<Expr> {
        let mut left = self.and()?;
        while self.kw("or") {
            self.pos += 1;
            left = Expr::Bin(BinOp::Or, Box::new(left), Box::new(self.and()?));
        }
        Ok(left)
    }
    fn and(&mut self) -> Result<Expr> {
        let mut left = self.not()?;
        while self.kw("and") {
            self.pos += 1;
            left = Expr::Bin(BinOp::And, Box::new(left), Box::new(self.not()?));
        }
        Ok(left)
    }
    fn not(&mut self) -> Result<Expr> {
        if self.kw("not") {
            self.pos += 1;
            return Ok(Expr::Not(Box::new(self.not()?)));
        }
        self.cmp()
    }
    fn cmp(&mut self) -> Result<Expr> {
        let mut left = self.concat()?;
        loop {
            if let Some(o) = self.op(&["=", "==", "!=", "<>", "<=", ">=", "<", ">"]) {
                let op = match o {
                    "=" | "==" => BinOp::Eq,
                    "!=" | "<>" => BinOp::Ne,
                    "<" => BinOp::Lt,
                    "<=" => BinOp::Le,
                    ">" => BinOp::Gt,
                    _ => BinOp::Ge,
                };
                left = Expr::Bin(op, Box::new(left), Box::new(self.concat()?));
                continue;
            }
            if self.kw("is") {
                self.pos += 1;
                let neg = self.kw("not");
                if neg {
                    self.pos += 1;
                }
                if !self.kw("null") {
                    return err(format!("IS must be followed by NULL or NOT NULL (character {}).", self.at()));
                }
                self.pos += 1;
                left = Expr::IsNull(Box::new(left), neg);
                continue;
            }
            let neg = self.kw("not") && (self.kw_at(self.pos + 1, "in") || self.kw_at(self.pos + 1, "like") || self.kw_at(self.pos + 1, "ilike"));
            let p = self.pos + neg as usize;
            if self.kw_at(p, "in") {
                self.pos = p + 1;
                if self.peek() != Some(&Tok::LParen) {
                    return err(format!("IN must be followed by a list in parentheses (character {}).", self.at()));
                }
                self.pos += 1;
                let mut items = Vec::new();
                loop {
                    items.push(self.or()?);
                    if self.peek() == Some(&Tok::Comma) {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                self.expect_rparen()?;
                left = Expr::In(Box::new(left), items, neg);
                continue;
            }
            if self.kw_at(p, "like") || self.kw_at(p, "ilike") {
                let insensitive = self.kw_at(p, "ilike");
                self.pos = p + 1;
                left = Expr::Like(Box::new(left), Box::new(self.concat()?), neg, insensitive);
                continue;
            }
            return Ok(left);
        }
    }
    fn concat(&mut self) -> Result<Expr> {
        let mut left = self.add()?;
        while self.op(&["||"]).is_some() {
            left = Expr::Bin(BinOp::Concat, Box::new(left), Box::new(self.add()?));
        }
        Ok(left)
    }
    fn add(&mut self) -> Result<Expr> {
        let mut left = self.mul()?;
        while let Some(o) = self.op(&["+", "-"]) {
            let op = if o == "+" { BinOp::Add } else { BinOp::Sub };
            left = Expr::Bin(op, Box::new(left), Box::new(self.mul()?));
        }
        Ok(left)
    }
    fn mul(&mut self) -> Result<Expr> {
        let mut left = self.unary()?;
        while let Some(o) = self.op(&["*", "/", "//", "%"]) {
            let op = match o {
                "*" => BinOp::Mul,
                "/" => BinOp::Div,
                "//" => BinOp::IntDiv,
                _ => BinOp::Mod,
            };
            left = Expr::Bin(op, Box::new(left), Box::new(self.unary()?));
        }
        Ok(left)
    }
    fn unary(&mut self) -> Result<Expr> {
        if self.op(&["-"]).is_some() {
            return Ok(Expr::Neg(Box::new(self.unary()?)));
        }
        if self.op(&["+"]).is_some() {
            return self.unary();
        }
        self.power()
    }
    /// a ^ b binds harder than the minus in front, as in QGIS: -2 ^ 2 is -4. 2 ^ 3 ^ 2 is 2 ^ 9.
    fn power(&mut self) -> Result<Expr> {
        let base = self.primary()?;
        if self.op(&["^"]).is_some() {
            return Ok(Expr::Bin(BinOp::Pow, Box::new(base), Box::new(self.unary()?)));
        }
        Ok(base)
    }
    fn case(&mut self) -> Result<Expr> {
        let mut arms = Vec::new();
        while self.kw("when") {
            self.pos += 1;
            let cond = self.or()?;
            if !self.kw("then") {
                return err(format!("WHEN must be followed by THEN (character {}).", self.at()));
            }
            self.pos += 1;
            arms.push((cond, self.or()?));
        }
        if arms.is_empty() {
            return err(format!("CASE must be followed by WHEN (character {}).", self.at()));
        }
        let otherwise = if self.kw("else") {
            self.pos += 1;
            Some(Box::new(self.or()?))
        } else {
            None
        };
        if !self.kw("end") {
            return err(format!("CASE must end with END (character {}).", self.at()));
        }
        self.pos += 1;
        Ok(Expr::Case(arms, otherwise))
    }
    fn primary(&mut self) -> Result<Expr> {
        let at = self.at();
        let tok = match self.toks.get(self.pos) {
            Some(t) => t.0.clone(),
            None => return err("The expression ends too early."),
        };
        self.pos += 1;
        match tok {
            Tok::Num(v, true) => Ok(Expr::Lit(Value::Int(v as i64))),
            Tok::Num(v, false) => Ok(Expr::Lit(Value::Real(v))),
            Tok::Str(s) => Ok(Expr::Lit(Value::Text(s))),
            Tok::QIdent(s) => self.field(&s),
            Tok::Var(v) => match v.as_str() {
                "area" => Ok(Expr::Area),
                "length" => Ok(Expr::Length),
                "perimeter" => Ok(Expr::Perimeter),
                "x" => Ok(Expr::X),
                "y" => Ok(Expr::Y),
                "z" => Ok(Expr::Z),
                "id" => Ok(Expr::Id),
                "num_points" => Ok(Expr::NumPoints),
                "xmin" => Ok(Expr::Bound(0)),
                "ymin" => Ok(Expr::Bound(1)),
                "xmax" => Ok(Expr::Bound(2)),
                "ymax" => Ok(Expr::Bound(3)),
                _ => err(format!(
                    "Unknown variable ${}. Available: {}.",
                    v,
                    VARS.iter()
                        .map(|v| v.0)
                        .chain(["$xmin", "$ymin", "$xmax", "$ymax"])
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            },
            Tok::LParen => {
                let e = self.or()?;
                self.expect_rparen()?;
                Ok(e)
            }
            Tok::Ident(name) => {
                if self.peek() == Some(&Tok::LParen) {
                    let lname = name.to_lowercase();
                    let f = FUNCS.iter().find(|f| f.0 == lname).ok_or_else(|| {
                        GbError(format!("Unknown function {}(). Available: {}.", name, FUNCS.iter().map(|f| f.0).collect::<Vec<_>>().join(", ")))
                    })?;
                    self.pos += 1;
                    let mut args = Vec::new();
                    if self.peek() != Some(&Tok::RParen) {
                        loop {
                            args.push(self.or()?);
                            if self.peek() == Some(&Tok::Comma) {
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect_rparen()?;
                    if args.len() < f.2 || args.len() > f.3 {
                        return err(format!("{}() has the wrong number of arguments. {}.", f.0, capitalize(f.4)));
                    }
                    return Ok(Expr::Call(f.1, args));
                }
                match name.to_lowercase().as_str() {
                    "case" => self.case(),
                    "null" => Ok(Expr::Lit(Value::Null)),
                    "true" => Ok(Expr::Lit(Value::Bool(true))),
                    "false" => Ok(Expr::Lit(Value::Bool(false))),
                    "and" | "or" | "not" | "is" | "in" | "like" | "ilike" | "when" | "then" | "else" | "end" => {
                        err(format!("The word {} is in the wrong place (character {}).", name.to_uppercase(), at))
                    }
                    _ => self.field(&name),
                }
            }
            Tok::RParen => err(format!("Unexpected closing parenthesis at character {}.", at)),
            Tok::Comma => err(format!("Unexpected comma at character {}.", at)),
            Tok::Op(o) => err(format!("Unexpected \"{}\" at character {}.", o, at)),
        }
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// A parsed expression, bound to a particular schema.
#[derive(Debug, Clone)]
pub struct Compiled {
    expr: Expr,
}

pub fn compile(src: &str, fields: &[String]) -> Result<Compiled> {
    if src.trim().is_empty() {
        return err("The expression is empty.");
    }
    let toks = lex(src)?;
    let mut p = Parser { toks, pos: 0, fields, src_len: src.chars().count(), any_field: false };
    let expr = p.or()?;
    if p.pos < p.toks.len() {
        return err(format!("The expression cannot be read from character {} on.", p.at()));
    }
    Ok(Compiled { expr })
}

/// Checks how an expression is written, without the attributes of a stream: parentheses,
/// operators, quotes and the functions with their number of arguments. Any name is taken
/// as an attribute.
pub fn check_syntax(src: &str) -> Result<()> {
    if src.trim().is_empty() {
        return err("The expression is empty.");
    }
    let toks = lex(src)?;
    let mut p = Parser { toks, pos: 0, fields: &[], src_len: src.chars().count(), any_field: true };
    p.or()?;
    if p.pos < p.toks.len() {
        return err(format!("The expression cannot be read from character {} on.", p.at()));
    }
    Ok(())
}

/// What an expression gets to know about the feature it is evaluated on.
pub struct Row<'a> {
    pub feature: &'a Feature,
    /// Where the feature is in its stream, from 0. $id is this plus one.
    pub index: usize,
    /// Whether the coordinate system of the stream is in degrees. `None` if unknown.
    pub geographic: Option<bool>,
}

impl Compiled {
    pub fn eval(&self, row: &Row) -> Result<Value> {
        eval(&self.expr, row)
    }
    /// True or false. Null counts as false.
    pub fn test(&self, row: &Row) -> Result<bool> {
        Ok(truth(&eval(&self.expr, row)?).unwrap_or(false))
    }
}

#[derive(Clone, Copy)]
enum Num {
    I(i64),
    R(f64),
}
impl Num {
    fn f(self) -> f64 {
        match self {
            Num::I(i) => i as f64,
            Num::R(r) => r,
        }
    }
}

fn num(v: &Value) -> Result<Option<Num>> {
    Ok(Some(match v {
        Value::Null => return Ok(None),
        Value::Int(i) => Num::I(*i),
        Value::Bool(b) => Num::I(*b as i64),
        Value::Real(r) => Num::R(*r),
        Value::Text(s) => {
            let t = s.trim();
            if let Ok(i) = t.parse::<i64>() {
                Num::I(i)
            } else if let Some(r) = crate::model::parse_number(t) {
                Num::R(r)
            } else {
                return err(format!("Cannot calculate with the text '{}'.", s));
            }
        }
    }))
}

fn truth(v: &Value) -> Option<bool> {
    match v {
        Value::Null => None,
        Value::Bool(b) => Some(*b),
        Value::Int(i) => Some(*i != 0),
        Value::Real(r) => Some(*r != 0.0),
        Value::Text(s) => Some(!s.is_empty()),
    }
}

fn is_numeric(v: &Value) -> bool {
    matches!(v, Value::Int(_) | Value::Real(_) | Value::Bool(_))
}

/// Compares two values that are not null. Numbers compare as numbers, also against text that is a number.
fn compare(a: &Value, b: &Value) -> std::cmp::Ordering {
    let both_text = matches!((a, b), (Value::Text(_), Value::Text(_)));
    if !both_text && (is_numeric(a) || is_numeric(b)) {
        if let (Some(x), Some(y)) = (a.as_f64(), b.as_f64()) {
            return x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal);
        }
    }
    a.to_text().cmp(&b.to_text())
}

fn like(text: &[char], pat: &[char]) -> bool {
    match pat.first() {
        None => text.is_empty(),
        Some('%') => (0..=text.len()).any(|i| like(&text[i..], &pat[1..])),
        Some('_') => !text.is_empty() && like(&text[1..], &pat[1..]),
        Some(c) => text.first() == Some(c) && like(&text[1..], &pat[1..]),
    }
}

fn eval(e: &Expr, row: &Row) -> Result<Value> {
    Ok(match e {
        Expr::Lit(v) => v.clone(),
        Expr::Field(i) => row.feature.attrs.get(*i).cloned().unwrap_or(Value::Null),
        Expr::Neg(a) => match num(&eval(a, row)?)? {
            None => Value::Null,
            Some(Num::I(i)) => Value::Int(-i),
            Some(Num::R(r)) => Value::Real(-r),
        },
        Expr::Not(a) => truth(&eval(a, row)?).map_or(Value::Null, |b| Value::Bool(!b)),
        Expr::IsNull(a, neg) => Value::Bool(eval(a, row)?.is_null() != *neg),
        Expr::In(a, items, neg) => {
            let v = eval(a, row)?;
            if v.is_null() {
                return Ok(Value::Null);
            }
            let mut found = false;
            for it in items {
                let w = eval(it, row)?;
                if !w.is_null() && compare(&v, &w) == std::cmp::Ordering::Equal {
                    found = true;
                    break;
                }
            }
            Value::Bool(found != *neg)
        }
        Expr::Like(a, p, neg, insensitive) => {
            let (v, pat) = (eval(a, row)?, eval(p, row)?);
            if v.is_null() || pat.is_null() {
                return Ok(Value::Null);
            }
            let (mut t, mut q) = (v.to_text(), pat.to_text());
            if *insensitive {
                t = t.to_lowercase();
                q = q.to_lowercase();
            }
            let (t, q): (Vec<char>, Vec<char>) = (t.chars().collect(), q.chars().collect());
            Value::Bool(like(&t, &q) != *neg)
        }
        Expr::Area => match row.feature.geom.as_ref() {
            None => Value::Null,
            Some(g) => Value::Real(geom::area(g, need_geographic(row)?)),
        },
        Expr::Length => match row.feature.geom.as_ref() {
            None => Value::Null,
            Some(g) => Value::Real(geom::length(g, need_geographic(row)?)),
        },
        Expr::Perimeter => match row.feature.geom.as_ref() {
            Some(g) if geom::family(g) == geom::Family::Area => Value::Real(geom::length(g, need_geographic(row)?)),
            _ => Value::Null,
        },
        Expr::X | Expr::Y | Expr::Z => {
            let pt = match &row.feature.geom {
                Some(geo::Geometry::Point(p)) => Some(p.0),
                Some(geo::Geometry::MultiPoint(m)) if m.0.len() == 1 => Some(m.0[0].0),
                _ => None,
            };
            match (e, pt) {
                (_, None) => Value::Null,
                (Expr::X, Some(c)) => Value::Real(c.x),
                (Expr::Y, Some(c)) => Value::Real(c.y),
                _ => row.feature.z.as_ref().and_then(|z| z.first().copied()).filter(|z| z.is_finite()).map_or(Value::Null, Value::Real),
            }
        }
        Expr::Id => Value::Int(row.index as i64 + 1),
        Expr::NumPoints => match &row.feature.geom {
            None => Value::Null,
            Some(g) => {
                use geo::CoordsIter;
                Value::Int(g.coords_count() as i64)
            }
        },
        Expr::Bound(k) => {
            use geo::BoundingRect;
            match row.feature.geom.as_ref().and_then(|g| g.bounding_rect()) {
                None => Value::Null,
                Some(r) => Value::Real([r.min().x, r.min().y, r.max().x, r.max().y][*k]),
            }
        }
        Expr::Case(arms, otherwise) => {
            for (cond, then) in arms {
                if truth(&eval(cond, row)?) == Some(true) {
                    return eval(then, row);
                }
            }
            match otherwise {
                Some(o) => eval(o, row)?,
                None => Value::Null,
            }
        }
        Expr::Bin(op, a, b) => {
            // AND and OR follow three-valued logic and do not evaluate the right side needlessly.
            if matches!(op, BinOp::And | BinOp::Or) {
                let l = truth(&eval(a, row)?);
                let short = *op == BinOp::Or;
                if l == Some(short) {
                    return Ok(Value::Bool(short));
                }
                let r = truth(&eval(b, row)?);
                return Ok(match (l, r) {
                    (_, Some(x)) if x == short => Value::Bool(short),
                    (Some(_), Some(_)) => Value::Bool(!short),
                    _ => Value::Null,
                });
            }
            let (l, r) = (eval(a, row)?, eval(b, row)?);
            if l.is_null() || r.is_null() {
                return Ok(Value::Null);
            }
            match op {
                BinOp::Concat => Value::Text(l.to_text() + &r.to_text()),
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    use std::cmp::Ordering::*;
                    let o = compare(&l, &r);
                    Value::Bool(match op {
                        BinOp::Eq => o == Equal,
                        BinOp::Ne => o != Equal,
                        BinOp::Lt => o == Less,
                        BinOp::Le => o != Greater,
                        BinOp::Gt => o == Greater,
                        _ => o != Less,
                    })
                }
                _ => {
                    let (x, y) = match (num(&l)?, num(&r)?) {
                        (Some(x), Some(y)) => (x, y),
                        _ => return Ok(Value::Null),
                    };
                    arith(*op, x, y)
                }
            }
        }
        Expr::Call(f, args) => call(*f, args, row)?,
    })
}

fn need_geographic(row: &Row) -> Result<bool> {
    row.geographic
        .ok_or_else(|| GbError("It is not known whether the coordinate system is in metres or degrees, so area and length cannot be calculated.".into()))
}

fn arith(op: BinOp, x: Num, y: Num) -> Value {
    if let (Num::I(a), Num::I(b)) = (x, y) {
        let r = match op {
            BinOp::Add => a.checked_add(b),
            BinOp::Sub => a.checked_sub(b),
            BinOp::Mul => a.checked_mul(b),
            BinOp::IntDiv => {
                if b == 0 {
                    return Value::Null;
                }
                Some(a.div_euclid(b))
            }
            BinOp::Mod => {
                if b == 0 {
                    return Value::Null;
                }
                Some(a.rem_euclid(b))
            }
            BinOp::Pow if (0..=62).contains(&b) => a.checked_pow(b as u32),
            _ => None,
        };
        if let Some(v) = r {
            return Value::Int(v);
        }
    }
    let (a, b) = (x.f(), y.f());
    let v = match op {
        BinOp::Add => a + b,
        BinOp::Sub => a - b,
        BinOp::Mul => a * b,
        BinOp::Div => {
            if b == 0.0 {
                return Value::Null;
            }
            a / b
        }
        BinOp::IntDiv => {
            if b == 0.0 {
                return Value::Null;
            }
            (a / b).floor()
        }
        BinOp::Pow => a.powf(b),
        _ => {
            if b == 0.0 {
                return Value::Null;
            }
            a.rem_euclid(b)
        }
    };
    if v.is_finite() {
        Value::Real(v)
    } else {
        Value::Null
    }
}

/// The items of a list: a list in JSON, or text with a separator between the items, each
/// without the spaces around it and the empty ones left out, with what joins them again.
enum List {
    Json(Vec<serde_json::Value>),
    Text(Vec<String>, String),
}

impl List {
    fn of(text: &str, sep: &str) -> Result<List> {
        let t = text.trim();
        if t.starts_with('[') {
            if let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(t) {
                return Ok(List::Json(items));
            }
        }
        if sep.is_empty() {
            return Err(GbError("The separator of a list cannot be empty.".into()));
        }
        let items: Vec<String> = t.split(sep).map(|i| i.trim().to_string()).filter(|i| !i.is_empty()).collect();
        // Joined as they were: "a, b" again with a space after the separator.
        let spaced = !sep.trim().is_empty() && t.contains(&format!("{} ", sep));
        let joiner = if spaced { format!("{} ", sep) } else { sep.to_string() };
        Ok(List::Text(items, joiner))
    }
}

/// An item of a list in JSON as text: a text as it is, without quotes; the rest as JSON.
fn json_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// An item of a list in JSON as a value: text, a whole number, a number, true or false, or
/// null; an object or a list as JSON text.
fn json_value(v: &serde_json::Value) -> Value {
    use serde_json::Value as J;
    match v {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => n.as_i64().map_or_else(|| Value::Real(n.as_f64().unwrap_or(f64::NAN)), Value::Int),
        J::String(s) => Value::Text(s.clone()),
        other => Value::Text(other.to_string()),
    }
}

/// Values of JSON in order: numbers by their value before text, text as Sort has it, the
/// rest by their JSON.
fn json_cmp(a: &serde_json::Value, b: &serde_json::Value) -> std::cmp::Ordering {
    use serde_json::Value as J;
    use std::cmp::Ordering;
    match (a, b) {
        (J::Number(x), J::Number(y)) => x.as_f64().unwrap_or(0.0).total_cmp(&y.as_f64().unwrap_or(0.0)),
        (J::Number(_), _) => Ordering::Less,
        (_, J::Number(_)) => Ordering::Greater,
        (J::String(x), J::String(y)) => crate::nodes::natural_cmp(x, y),
        (J::String(_), _) => Ordering::Less,
        (_, J::String(_)) => Ordering::Greater,
        _ => a.to_string().cmp(&b.to_string()),
    }
}

fn call(f: Func, args: &[Expr], row: &Row) -> Result<Value> {
    // Functions that must not evaluate all their arguments up front.
    match f {
        Func::Coalesce => {
            for a in args {
                let v = eval(a, row)?;
                if !v.is_null() {
                    return Ok(v);
                }
            }
            return Ok(Value::Null);
        }
        Func::If => {
            let c = truth(&eval(&args[0], row)?).unwrap_or(false);
            return eval(&args[if c { 1 } else { 2 }], row);
        }
        _ => {}
    }
    let v: Vec<Value> = args.iter().map(|a| eval(a, row)).collect::<Result<_>>()?;
    if f == Func::Concat {
        return Ok(Value::Text(v.iter().map(|x| x.to_text()).collect()));
    }
    // An empty list holds nothing, rather than an unknown number of items.
    if f == Func::ListCount && v[0].is_null() {
        return Ok(Value::Int(0));
    }
    if f == Func::ListContains && v[0].is_null() {
        return Ok(Value::Bool(false));
    }
    if v.iter().any(|x| x.is_null()) {
        return Ok(Value::Null);
    }
    let n = |i: usize| -> Result<f64> { Ok(num(&v[i])?.map(|x| x.f()).unwrap_or(0.0)) };
    let int = |i: usize| -> Result<i64> { Ok(n(i)?.round() as i64) };
    let real = |x: f64| if x.is_finite() { Value::Real(x) } else { Value::Null };
    let text = |i: usize| v[i].to_text();
    Ok(match f {
        Func::Round => {
            let d = if v.len() > 1 { int(1)? } else { 0 };
            if d <= 0 && v.len() == 1 {
                if let Value::Int(i) = v[0] {
                    return Ok(Value::Int(i));
                }
                let r = n(0)?.round();
                return Ok(if r.abs() < 9e15 { Value::Int(r as i64) } else { real(r) });
            }
            let k = 10f64.powi(d.clamp(-15, 15) as i32);
            real((n(0)? * k).round() / k)
        }
        Func::Abs => match num(&v[0])? {
            Some(Num::I(i)) => Value::Int(i.abs()),
            Some(Num::R(r)) => Value::Real(r.abs()),
            None => Value::Null,
        },
        Func::Sqrt => {
            let x = n(0)?;
            if x < 0.0 {
                Value::Null
            } else {
                real(x.sqrt())
            }
        }
        Func::Floor => Value::Int(n(0)?.floor() as i64),
        Func::Ceil => Value::Int(n(0)?.ceil() as i64),
        Func::Min | Func::Max => {
            let mut best = num(&v[0])?.unwrap();
            for x in &v[1..] {
                let c = num(x)?.unwrap();
                if (f == Func::Min && c.f() < best.f()) || (f == Func::Max && c.f() > best.f()) {
                    best = c;
                }
            }
            match best {
                Num::I(i) => Value::Int(i),
                Num::R(r) => Value::Real(r),
            }
        }
        Func::Upper => Value::Text(text(0).to_uppercase()),
        Func::Newline => Value::Text("\n".into()),
        Func::FormatNumber => {
            if v[0].is_null() {
                return Ok(Value::Null);
            }
            let x = n(0)?;
            let d = if v.len() > 1 { int(1)?.clamp(0, 12) as usize } else { 0 };
            let swedish = v.get(2).is_none_or(|l| !l.to_text().trim().eq_ignore_ascii_case("en"));
            Value::Text(crate::chart::number(x, d, swedish).replace('\u{a0}', " "))
        }
        Func::Lower => Value::Text(text(0).to_lowercase()),
        Func::UrlEncode => Value::Text(url_encode(&text(0))),
        Func::Length => Value::Int(text(0).chars().count() as i64),
        Func::Trim => Value::Text(text(0).trim().to_string()),
        Func::Substr => {
            let chars: Vec<char> = text(0).chars().collect();
            let start = (int(1)?.max(1) - 1) as usize;
            let len = if v.len() > 2 { int(2)?.max(0) as usize } else { usize::MAX };
            Value::Text(chars.iter().skip(start).take(len).collect())
        }
        Func::Replace => Value::Text(text(0).replace(&text(1), &text(2))),
        Func::Left => Value::Text(text(0).chars().take(int(1)?.max(0) as usize).collect()),
        Func::Right => {
            let chars: Vec<char> = text(0).chars().collect();
            let k = (int(1)?.max(0) as usize).min(chars.len());
            Value::Text(chars[chars.len() - k..].iter().collect())
        }
        Func::Lpad | Func::Rpad => {
            let s = text(0);
            let width = int(1)?.clamp(0, 10_000) as usize;
            let fill: Vec<char> = text(2).chars().collect();
            let have = s.chars().count();
            if fill.is_empty() || have >= width {
                Value::Text(s.chars().take(width).collect())
            } else {
                let pad: String = fill.iter().cycle().take(width - have).collect();
                Value::Text(if f == Func::Lpad { pad + &s } else { s + &pad })
            }
        }
        Func::ToInt => match num(&v[0])? {
            Some(Num::I(i)) => Value::Int(i),
            Some(Num::R(r)) => Value::Int(r.round() as i64),
            None => Value::Null,
        },
        Func::ToReal => real(n(0)?),
        Func::ToString => Value::Text(text(0)),
        Func::Initcap => Value::Text(initcap(&text(0))),
        Func::Now => {
            let format = if v.is_empty() { "%Y-%m-%d %H:%M".to_string() } else { text(0) };
            let now = chrono::Local::now();
            // A format chrono does not understand gives an error, not a panic.
            let mut out = String::new();
            use std::fmt::Write;
            if write!(out, "{}", now.format(&format)).is_err() {
                return err(format!("now: \"{}\" is not a date format. Use %Y for the year, %m the month, %d the day, %H:%M the time.", format));
            }
            Value::Text(out)
        }
        Func::FormatTime => {
            let format = if v.len() > 1 && v[1] != Value::Null { text(1) } else { "%Y-%m-%d %H:%M".to_string() };
            let zone = if v.len() > 2 { text(2).to_lowercase() } else { "swedish".to_string() };
            let Some(t) = moment(&v[0]) else { return Ok(Value::Null) };
            let shown = match t {
                Moment::At(utc) if zone == "utc" => utc,
                Moment::At(utc) => utc + chrono::Duration::hours(crate::sun::swedish_offset(utc)),
                // A time without a zone is written as it is.
                Moment::Local(t) => t,
            };
            let mut out = String::new();
            use std::fmt::Write;
            if write!(out, "{}", shown.format(&format)).is_err() {
                return err(format!("format_time: \"{}\" is not a date format. Use %Y for the year, %m the month, %d the day, %H:%M the time.", format));
            }
            Value::Text(out)
        }
        Func::ToDms | Func::FromDms => {
            let axis_at = |i: usize| -> Result<Option<crate::dms::Axis>> {
                if v.len() <= i || v[i] == Value::Null {
                    return Ok(None);
                }
                match text(i).trim().to_lowercase().as_str() {
                    "lat" | "latitude" | "y" | "n" => Ok(Some(crate::dms::Axis::North)),
                    "lon" | "long" | "longitude" | "x" | "e" => Ok(Some(crate::dms::Axis::East)),
                    other => err(format!("'{}' is not 'lat' or 'lon'.", other)),
                }
            };
            if f == Func::FromDms {
                if v[0] == Value::Null {
                    return Ok(Value::Null);
                }
                match crate::dms::read_one(&text(0), axis_at(1)?) {
                    Some(d) => real(d),
                    None => Value::Null,
                }
            } else {
                let Some(degrees) = num(&v[0])?.map(|x| x.f()) else { return Ok(Value::Null) };
                let axis = axis_at(1)?.ok_or_else(|| GbError("to_dms needs 'lat' or 'lon' as its second argument, for the letter.".into()))?;
                let decimals = if v.len() > 2 && v[2] != Value::Null { Some(n(2)?.round().clamp(0.0, 9.0) as usize) } else { None };
                let words = if v.len() > 3 && v[3] != Value::Null { text(3) } else { String::new() };
                let style = crate::dms::Style::from_words(&words, decimals).map_err(|e| GbError(format!("to_dms: {}", e)))?;
                Value::Text(crate::dms::format(degrees, axis, &style).map_err(|e| GbError(format!("to_dms: {}", e)))?)
            }
        }
        Func::Epoch => match moment(&v[0]) {
            Some(Moment::At(t)) | Some(Moment::Local(t)) => Value::Int(t.and_utc().timestamp()),
            None => Value::Null,
        },
        Func::Power => real(n(0)?.powf(n(1)?)),
        Func::Exp => real(n(0)?.exp()),
        Func::Ln => {
            let x = n(0)?;
            if x <= 0.0 {
                Value::Null
            } else {
                real(x.ln())
            }
        }
        Func::Log10 => {
            let x = n(0)?;
            if x <= 0.0 {
                Value::Null
            } else {
                real(x.log10())
            }
        }
        Func::Log => {
            let (b, x) = (n(0)?, n(1)?);
            if b <= 0.0 || b == 1.0 || x <= 0.0 {
                Value::Null
            } else {
                real(x.ln() / b.ln())
            }
        }
        Func::Sin => real(n(0)?.sin()),
        Func::Cos => real(n(0)?.cos()),
        Func::Tan => real(n(0)?.tan()),
        Func::Asin => real(n(0)?.asin()),
        Func::Acos => real(n(0)?.acos()),
        Func::Atan => real(n(0)?.atan()),
        Func::Atan2 => real(n(0)?.atan2(n(1)?)),
        Func::Pi => Value::Real(std::f64::consts::PI),
        Func::Radians => real(n(0)?.to_radians()),
        Func::Degrees => real(n(0)?.to_degrees()),
        Func::Clamp => {
            let (lo, x, hi) = (num(&v[0])?.unwrap(), num(&v[1])?.unwrap(), num(&v[2])?.unwrap());
            let pick = if x.f() < lo.f() {
                lo
            } else if x.f() > hi.f() {
                hi
            } else {
                x
            };
            match pick {
                Num::I(i) => Value::Int(i),
                Num::R(r) => Value::Real(r),
            }
        }
        Func::ListCount => {
            let sep = if v.len() > 1 { text(1) } else { ",".into() };
            Value::Int(match List::of(&text(0), &sep)? {
                List::Json(items) => items.len(),
                List::Text(items, _) => items.len(),
            } as i64)
        }
        Func::ListSort => {
            let sep = if v.len() > 1 { text(1) } else { ",".into() };
            let descending = match v.get(2).map(|o| o.to_text().trim().to_lowercase()) {
                None => false,
                Some(o) if o.is_empty() || o == "asc" => false,
                Some(o) if o == "desc" => true,
                Some(o) => return Err(GbError(format!("list_sort: the order is 'asc' or 'desc', not '{}'", o))),
            };
            let order = |o: std::cmp::Ordering| if descending { o.reverse() } else { o };
            match List::of(&text(0), &sep)? {
                List::Json(mut items) => {
                    items.sort_by(|a, b| order(json_cmp(a, b)));
                    Value::Text(serde_json::to_string(&items).unwrap_or_default())
                }
                List::Text(mut items, joiner) => {
                    let numbers: Option<Vec<f64>> = items.iter().map(|i| crate::model::parse_number(i)).collect();
                    match numbers {
                        Some(_) => items.sort_by(|a, b| {
                            let (x, y) = (crate::model::parse_number(a).unwrap_or(0.0), crate::model::parse_number(b).unwrap_or(0.0));
                            order(x.total_cmp(&y))
                        }),
                        None => items.sort_by(|a, b| order(crate::nodes::natural_cmp(a, b))),
                    }
                    Value::Text(items.join(&joiner))
                }
            }
        }
        Func::ListContains => {
            let sep = if v.len() > 2 { text(2) } else { ",".into() };
            let wanted = text(1);
            let wanted = wanted.trim();
            let number = crate::model::parse_number(wanted);
            let same = |item: &str| item == wanted || matches!((number, crate::model::parse_number(item)), (Some(a), Some(b)) if a == b);
            Value::Bool(match List::of(&text(0), &sep)? {
                List::Json(items) => items.iter().any(|i| same(&json_text(i))),
                List::Text(items, _) => items.iter().any(|i| same(i)),
            })
        }
        Func::ListGet => {
            let sep = if v.len() > 2 { text(2) } else { ",".into() };
            let n = int(1)?;
            let at = |len: usize| -> Option<usize> {
                match n {
                    n if n > 0 && (n as usize) <= len => Some(n as usize - 1),
                    n if n < 0 && n.unsigned_abs() as usize <= len => Some(len - n.unsigned_abs() as usize),
                    _ => None,
                }
            };
            match List::of(&text(0), &sep)? {
                List::Json(items) => at(items.len()).map_or(Value::Null, |i| json_value(&items[i])),
                List::Text(items, _) => at(items.len()).map_or(Value::Null, |i| Value::Text(items[i].clone())),
            }
        }
        Func::ListUnique => {
            let sep = if v.len() > 1 { text(1) } else { ",".into() };
            let mut seen = std::collections::HashSet::new();
            match List::of(&text(0), &sep)? {
                List::Json(items) => {
                    let kept: Vec<serde_json::Value> = items.into_iter().filter(|i| seen.insert(i.to_string())).collect();
                    Value::Text(serde_json::to_string(&kept).unwrap_or_default())
                }
                List::Text(items, joiner) => {
                    let kept: Vec<String> = items.into_iter().filter(|i| seen.insert(i.clone())).collect();
                    Value::Text(kept.join(&joiner))
                }
            }
        }
        Func::ListJoin => {
            let joiner = if v.len() > 1 { text(1) } else { ", ".into() };
            let sep = if v.len() > 2 { text(2) } else { ",".into() };
            Value::Text(match List::of(&text(0), &sep)? {
                List::Json(items) => items.iter().map(json_text).collect::<Vec<_>>().join(&joiner),
                List::Text(items, _) => items.join(&joiner),
            })
        }
        Func::Strpos => {
            let (t, s) = (text(0), text(1));
            Value::Int(t.find(&s).map_or(0, |b| t[..b].chars().count() as i64 + 1))
        }
        Func::StartsWith => Value::Bool(text(0).starts_with(&text(1))),
        Func::EndsWith => Value::Bool(text(0).ends_with(&text(1))),
        Func::NullIf => {
            if compare(&v[0], &v[1]) == std::cmp::Ordering::Equal {
                Value::Null
            } else {
                v[0].clone()
            }
        }
        Func::RegexpReplace | Func::RegexpMatch | Func::RegexpSubstr => {
            let name = FUNCS.iter().find(|x| x.1 == f).map(|x| x.0).unwrap_or("regexp");
            let re = regex_of(&text(1)).map_err(|e| GbError(format!("{}: the pattern '{}' cannot be read: {}", name, text(1), e)))?;
            let t = text(0);
            match f {
                // \1 as in QGIS, and $1 as the regex crate writes it.
                Func::RegexpReplace => Value::Text(re.replace_all(&t, backslash_groups(&text(2)).as_str()).into_owned()),
                Func::RegexpMatch => Value::Int(re.find(&t).map_or(0, |m| t[..m.start()].chars().count() as i64 + 1)),
                _ => match re.captures(&t) {
                    None => Value::Null,
                    Some(c) => Value::Text(c.get(1).or_else(|| c.get(0)).map(|m| m.as_str().to_string()).unwrap_or_default()),
                },
            }
        }
        Func::Year | Func::Month | Func::Day | Func::Hour | Func::Minute | Func::Second | Func::DayOfWeek | Func::Week => {
            use chrono::{Datelike, Timelike};
            let Some(t) = moment(&v[0]).map(swedish) else { return Ok(Value::Null) };
            Value::Int(match f {
                Func::Year => t.year() as i64,
                Func::Month => t.month() as i64,
                Func::Day => t.day() as i64,
                Func::Hour => t.hour() as i64,
                Func::Minute => t.minute() as i64,
                Func::Second => t.second() as i64,
                Func::DayOfWeek => t.weekday().number_from_monday() as i64,
                _ => t.iso_week().week() as i64,
            })
        }
        Func::DateAdd => {
            let Some(t) = moment(&v[0]) else { return Ok(Value::Null) };
            let secs = (n(1)? * unit_seconds("date_add", &text(2))?).round() as i64;
            let d = chrono::Duration::seconds(secs);
            Value::Text(match t {
                Moment::At(u) => (u + d).format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                Moment::Local(l) => (l + d).format("%Y-%m-%dT%H:%M:%S").to_string(),
            })
        }
        Func::DateDiff => {
            let (Some(a), Some(b)) = (moment(&v[0]), moment(&v[1])) else { return Ok(Value::Null) };
            let unit = if v.len() > 2 { text(2) } else { "days".to_string() };
            let secs = (instant(a) - instant(b)).num_milliseconds() as f64 / 1000.0;
            real(secs / unit_seconds("date_diff", &unit)?)
        }
        Func::Concat | Func::Coalesce | Func::If => unreachable!(),
    })
}

/// \1 for a group in a replacement, as QGIS writes it, made into ${1} for the regex crate.
fn backslash_groups(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some(d)) if d.is_ascii_digit() => {
                out.push_str(&format!("${{{}}}", d));
                chars.next();
            }
            ('$', _) => out.push_str("$$"),
            _ => out.push(c),
        }
    }
    out
}

/// How many seconds a unit of time is.
fn unit_seconds(func: &str, unit: &str) -> Result<f64> {
    Ok(match unit.trim().to_lowercase().trim_end_matches('s') {
        "second" | "sec" | "s" => 1.0,
        "minute" | "min" => 60.0,
        "hour" | "h" => 3600.0,
        "day" | "d" => 86_400.0,
        "week" => 604_800.0,
        _ => return err(format!("{}: '{}' is not a unit of time. Use 'seconds', 'minutes', 'hours', 'days' or 'weeks'.", func, unit)),
    })
}

/// A moment as a point on one time line, to count between: a time without a zone is
/// taken as it is.
fn instant(m: Moment) -> chrono::NaiveDateTime {
    match m {
        Moment::At(t) | Moment::Local(t) => t,
    }
}

/// A moment as it is in Sweden: a time with a zone is moved to Swedish time, one without is
/// taken as it is written.
fn swedish(m: Moment) -> chrono::NaiveDateTime {
    match m {
        Moment::At(utc) => utc + chrono::Duration::hours(crate::sun::swedish_offset(utc)),
        Moment::Local(t) => t,
    }
}

/// A time as seconds since 1970, from ISO 8601 with or without a zone, a date alone, or a
/// number of seconds. A time without a zone is counted as it is written, so that times of one
/// kind can be compared and subtracted.
pub fn seconds_of(v: &Value) -> Option<f64> {
    let t = match moment(v)? {
        Moment::At(t) | Moment::Local(t) => t,
    };
    Some(t.and_utc().timestamp() as f64 + t.and_utc().timestamp_subsec_nanos() as f64 / 1e9)
}

/// A time of seconds since 1970 as ISO 8601, without a zone, to the second.
pub fn iso_of(seconds: f64) -> String {
    chrono::DateTime::from_timestamp(seconds.floor() as i64, 0).map(|d| d.naive_utc().format("%Y-%m-%dT%H:%M:%S").to_string()).unwrap_or_default()
}

/// A moment read from an API: in UTC when its zone is known, or as it is written.
enum Moment {
    At(chrono::NaiveDateTime),
    Local(chrono::NaiveDateTime),
}

/// Reads ISO 8601 with or without a zone, a date alone, or a number of seconds since 1970
/// (milliseconds when it is that large, as ArcGIS gives them).
fn moment(v: &Value) -> Option<Moment> {
    let from_number = |x: f64| {
        let secs = if x.abs() > 1e11 { x / 1000.0 } else { x };
        chrono::DateTime::from_timestamp(secs.floor() as i64, ((secs - secs.floor()) * 1e9) as u32).map(|d| Moment::At(d.naive_utc()))
    };
    match v {
        Value::Null => None,
        Value::Int(i) => from_number(*i as f64),
        Value::Real(x) => from_number(*x),
        other => {
            let t = other.to_text();
            let t = t.trim();
            if let Ok(x) = t.parse::<f64>() {
                return from_number(x);
            }
            if let Ok(d) = chrono::DateTime::parse_from_rfc3339(t) {
                return Some(Moment::At(d.naive_utc()));
            }
            // 2026-10-17T08:00:00+0200, and with a space instead of the T.
            for f in ["%Y-%m-%dT%H:%M:%S%.f%z", "%Y-%m-%d %H:%M:%S%.f%z", "%Y-%m-%dT%H:%M%z"] {
                if let Ok(d) = chrono::DateTime::parse_from_str(t, f) {
                    return Some(Moment::At(d.naive_utc()));
                }
            }
            for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
                if let Ok(d) = chrono::NaiveDateTime::parse_from_str(t, f) {
                    return Some(Moment::Local(d));
                }
            }
            chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)).map(Moment::Local)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: &str, fields: &[&str], attrs: Vec<Value>) -> Result<Value> {
        let names: Vec<String> = fields.iter().map(|s| s.to_string()).collect();
        let f = Feature { z: None, attrs, geom: None };
        compile(src, &names)?.eval(&Row { feature: &f, index: 0, geographic: Some(false) })
    }
    fn t(s: &str) -> Value {
        Value::Text(s.to_string())
    }

    #[test]
    fn arithmetic() {
        assert_eq!(run("1 + 2 * 3", &[], vec![]).unwrap(), Value::Int(7));
        assert_eq!(run("(1 + 2) * 3", &[], vec![]).unwrap(), Value::Int(9));
        assert_eq!(run("7 / 2", &[], vec![]).unwrap(), Value::Real(3.5));
        assert_eq!(run("7 // 2", &[], vec![]).unwrap(), Value::Int(3));
        assert_eq!(run("7 % 4", &[], vec![]).unwrap(), Value::Int(3));
        assert_eq!(run("-x + 1", &["x"], vec![Value::Int(5)]).unwrap(), Value::Int(-4));
        assert_eq!(run("1 / 0", &[], vec![]).unwrap(), Value::Null);
        assert_eq!(run("x + 1", &["x"], vec![Value::Null]).unwrap(), Value::Null);
        assert_eq!(run("x * 2", &["x"], vec![t("2,5")]).unwrap(), Value::Real(5.0));
        assert_eq!(run("round(population / 1000, 1)", &["population"], vec![Value::Int(28340)]).unwrap(), Value::Real(28.3));
        assert_eq!(run("round(2.5)", &[], vec![]).unwrap(), Value::Int(3));
        assert_eq!(run("max(1, 2.5, 2)", &[], vec![]).unwrap(), Value::Real(2.5));
        assert!(run("x + 1", &["x"], vec![t("abc")]).is_err());
    }

    #[test]
    fn comparisons_and_logic() {
        let f = ["population", "municipality"];
        let row = || vec![Value::Int(16000), t("Mark")];
        assert_eq!(run("population >= 10000 AND municipality <> 'Mark'", &f, row()).unwrap(), Value::Bool(false));
        assert_eq!(run("population >= 10000 or municipality = 'X'", &f, row()).unwrap(), Value::Bool(true));
        assert_eq!(run("not population < 10000", &f, row()).unwrap(), Value::Bool(true));
        assert_eq!(run("municipality IN ('Mark', 'Borås')", &f, row()).unwrap(), Value::Bool(true));
        assert_eq!(run("municipality NOT IN ('Borås')", &f, row()).unwrap(), Value::Bool(true));
        assert_eq!(run("municipality LIKE 'Ma%'", &f, row()).unwrap(), Value::Bool(true));
        assert_eq!(run("municipality LIKE 'ma_k'", &f, row()).unwrap(), Value::Bool(false));
        assert_eq!(run("municipality ILIKE 'ma_k'", &f, row()).unwrap(), Value::Bool(true));
        assert_eq!(run("municipality IS NOT NULL", &f, row()).unwrap(), Value::Bool(true));
        // A number against text that is a number compares as numbers, text against text as text.
        assert_eq!(run("x = 1480", &["x"], vec![t("1480")]).unwrap(), Value::Bool(true));
        assert_eq!(run("x < '9'", &["x"], vec![t("10")]).unwrap(), Value::Bool(true));
        // Null propagates, but AND/OR can still be decided.
        assert_eq!(run("x > 1", &["x"], vec![Value::Null]).unwrap(), Value::Null);
        assert_eq!(run("x > 1 OR true", &["x"], vec![Value::Null]).unwrap(), Value::Bool(true));
        assert_eq!(run("x > 1 AND false", &["x"], vec![Value::Null]).unwrap(), Value::Bool(false));
        assert_eq!(run("x IS NULL", &["x"], vec![Value::Null]).unwrap(), Value::Bool(true));
    }

    #[test]
    fn text_functions() {
        // The third field has a space and a non-ASCII letter in its name on purpose.
        let f = ["code", "name", "långt namn"];
        let row = || vec![Value::Int(114), t("Upplands Väsby"), t("x")];
        assert_eq!(run("lpad(to_string(code), 4, '0')", &f, row()).unwrap(), t("0114"));
        assert_eq!(run("upper(left(name, 3)) || '-' || code", &f, row()).unwrap(), t("UPP-114"));
        assert_eq!(run("\"långt namn\" || 'y'", &f, row()).unwrap(), t("xy"));
        assert_eq!(run("substr(name, 10, 3)", &f, row()).unwrap(), t("Väs"));
        assert_eq!(run("length(name)", &f, row()).unwrap(), Value::Int(14));
        assert_eq!(run("replace(name, 'Väsby', 'V')", &f, row()).unwrap(), t("Upplands V"));
        assert_eq!(run("coalesce(null, name)", &f, row()).unwrap(), t("Upplands Väsby"));
        assert_eq!(run("if(code < 1000, 'low', 'high')", &f, row()).unwrap(), t("low"));
        assert_eq!(run("concat(name, null, 1)", &f, row()).unwrap(), t("Upplands Väsby1"));
        assert_eq!(run("'it''s'", &f, row()).unwrap(), t("it's"));
        assert_eq!(run("right(name, 5)", &f, row()).unwrap(), t("Väsby"));
        // A line break, for labels of two lines.
        assert_eq!(run("name || newline() || code", &f, row()).unwrap(), t("Upplands Väsby\n114"));
        assert_eq!(run("format_number(7936.7) || ' km²'", &f, row()).unwrap(), t("7 937 km²"));
        assert_eq!(run("format_number(1234.5, 1)", &f, row()).unwrap(), t("1 234,5"));
        assert_eq!(run("format_number(1234.5, 1, 'en')", &f, row()).unwrap(), t("1,234.5"));
    }

    #[test]
    fn case_power_and_mathematics() {
        let f = ["h"];
        let case = "CASE WHEN h > 20 THEN 'high' WHEN h > 10 THEN 'middle' ELSE 'low' END";
        assert_eq!(run(case, &f, vec![Value::Int(25)]).unwrap(), t("high"));
        assert_eq!(run(case, &f, vec![Value::Int(15)]).unwrap(), t("middle"));
        assert_eq!(run(case, &f, vec![Value::Null]).unwrap(), t("low"));
        assert_eq!(run("case when h = 1 then 'one' end", &f, vec![Value::Int(2)]).unwrap(), Value::Null);
        assert_eq!(run("2 ^ 10", &[], vec![]).unwrap(), Value::Int(1024));
        assert_eq!(run("-2 ^ 2", &[], vec![]).unwrap(), Value::Int(-4));
        assert_eq!(run("2 ^ 3 ^ 2", &[], vec![]).unwrap(), Value::Int(512));
        assert_eq!(run("2 ^ -1", &[], vec![]).unwrap(), Value::Real(0.5));
        assert_eq!(run("power(9, 0.5)", &[], vec![]).unwrap(), Value::Real(3.0));
        assert_eq!(run("log10(1000)", &[], vec![]).unwrap(), Value::Real(3.0));
        assert_eq!(run("round(log(2, 8), 6)", &[], vec![]).unwrap(), Value::Real(3.0));
        assert_eq!(run("ln(0)", &[], vec![]).unwrap(), Value::Null);
        assert_eq!(run("round(sin(radians(30)), 6)", &[], vec![]).unwrap(), Value::Real(0.5));
        assert_eq!(run("round(degrees(atan2(1, 1)))", &[], vec![]).unwrap(), Value::Int(45));
        assert_eq!(run("clamp(0, 12, 10)", &[], vec![]).unwrap(), Value::Int(10));
        assert!(run("case h > 1 then 2 end", &f, vec![Value::Int(1)]).unwrap_err().0.contains("WHEN"));
        assert!(run("case when h > 1 then 2", &f, vec![Value::Int(1)]).unwrap_err().0.contains("END"));
    }

    #[test]
    fn text_search_and_regular_expressions() {
        let f = ["a"];
        let row = || vec![t("Storgatan 12, 411 38 Göteborg")];
        assert_eq!(run("regexp_substr(a, '(\\d{3} ?\\d{2})')", &f, row()).unwrap(), t("411 38"));
        assert_eq!(run("regexp_replace(a, '(\\d+) (\\d+)', '\\1\\2')", &f, row()).unwrap(), t("Storgatan 12, 41138 Göteborg"));
        // A $ in the replacement is a $, not a group.
        assert_eq!(run("regexp_replace('a-b', '-', '$$')", &[], vec![]).unwrap(), t("a$$b"));
        assert_eq!(run("regexp_match(a, 'Göte')", &f, row()).unwrap(), Value::Int(22));
        assert_eq!(run("regexp_match(a, 'Malmö')", &f, row()).unwrap(), Value::Int(0));
        // Text made safe for a web address.
        assert_eq!(run("url_encode('Rock & Roll #1')", &[], vec![]).unwrap(), t("Rock%20%26%20Roll%20%231"));
        assert_eq!(run("url_encode('Göteborg;Borås')", &[], vec![]).unwrap(), t("G%C3%B6teborg%3BBor%C3%A5s"));
        assert_eq!(run("url_encode('a-b_c.d~e')", &[], vec![]).unwrap(), t("a-b_c.d~e"));
        assert_eq!(run("strpos(a, 'Göteborg')", &f, row()).unwrap(), Value::Int(22));
        assert_eq!(run("starts_with(a, 'Stor')", &f, row()).unwrap(), Value::Bool(true));
        assert_eq!(run("nullif('-', '-')", &[], vec![]).unwrap(), Value::Null);
        assert!(run("regexp_match(a, '(')", &f, row()).unwrap_err().0.contains("pattern"));
    }

    #[test]
    fn items_of_a_list_are_counted_and_sorted() {
        let one = |src: &str, v: &str| run(src, &["l"], vec![t(v)]).unwrap();
        // Text with a separator, a comma when none is given; empty items are left out.
        assert_eq!(one("list_count(l)", "Borås, Alingsås,, Ulricehamn"), Value::Int(3));
        assert_eq!(one("list_count(l, ';')", "a;b"), Value::Int(2));
        assert_eq!(one("list_count(l)", ""), Value::Int(0));
        assert_eq!(run("list_count(l)", &["l"], vec![Value::Null]).unwrap(), Value::Int(0));
        // A list in JSON, as Input and Call a web address give them.
        assert_eq!(one("list_count(l)", r#"["a", "b, c", {"x": 1}]"#), Value::Int(3));
        assert_eq!(one("list_count(l)", "[]"), Value::Int(0));
        // Sorted as Sort does: numbers by value, Väg 2 before Väg 10, joined as they were.
        assert_eq!(one("list_sort(l)", "Väg 10, väg 2, Allé 1"), t("Allé 1, väg 2, Väg 10"));
        assert_eq!(one("list_sort(l, ';', 'desc')", "3;20;100"), t("100;20;3"));
        assert_eq!(one("list_sort(l, '|')", "b|a"), t("a|b"));
        assert_eq!(one("list_sort(l)", r#"["b", 10, "a", 2]"#), t(r#"[2,10,"a","b"]"#));
        assert_eq!(run("list_sort(l)", &["l"], vec![Value::Null]).unwrap(), Value::Null);
        assert!(run("list_sort(l, ',', 'up')", &["l"], vec![t("a")]).unwrap_err().0.contains("'asc' or 'desc'"));
        assert!(run("list_count(l, '')", &["l"], vec![t("a")]).unwrap_err().0.contains("separator"));
        // Whole items only: skola is not förskola. Numbers by their value.
        assert_eq!(one("list_contains(l, 'skola')", "förskola, skola"), Value::Bool(true));
        assert_eq!(one("list_contains(l, 'skola')", "förskola, gymnasium"), Value::Bool(false));
        assert_eq!(one("list_contains(l, 2)", "[1, 2.0, 3]"), Value::Bool(true));
        assert_eq!(one("list_contains(l, 'b c', ';')", "a;b c"), Value::Bool(true));
        assert_eq!(run("list_contains(l, 'a')", &["l"], vec![Value::Null]).unwrap(), Value::Bool(false));
        // From the start and from the end; none beyond.
        assert_eq!(one("list_get(l, 1)", "Borås, Alingsås, Ulricehamn"), t("Borås"));
        assert_eq!(one("list_get(l, -1)", "Borås, Alingsås, Ulricehamn"), t("Ulricehamn"));
        assert_eq!(one("list_get(l, 4)", "Borås, Alingsås, Ulricehamn"), Value::Null);
        assert_eq!(one("list_get(l, 0)", "Borås"), Value::Null);
        assert_eq!(one("list_get(l, 2)", r#"["a", 7, {"x": 1}]"#), Value::Int(7));
        assert_eq!(one("list_get(l, 3)", r#"["a", 7, {"x": 1}]"#), t(r#"{"x":1}"#));
        // The first of each kept, in the order they come.
        assert_eq!(one("list_unique(l)", "Borås, Alingsås, Borås"), t("Borås, Alingsås"));
        assert_eq!(one("list_unique(l)", r#"["b", "a", "b", 1, 1]"#), t(r#"["b","a",1]"#));
        // As text for a label or a sheet.
        assert_eq!(one("list_join(l)", r#"["a", "b", 3]"#), t("a, b, 3"));
        assert_eq!(one("list_join(l, ' / ')", "a,b"), t("a / b"));
        assert_eq!(one("list_join(l, ', ', ';')", "a;b"), t("a, b"));
    }

    #[test]
    fn variables_of_the_geometry() {
        use geo::{point, polygon};
        let names: Vec<String> = vec![];
        let ev = |src: &str, g: geo::Geometry<f64>, z: Option<Vec<f64>>| {
            let f = Feature { z: z.map(|v| v.into()), attrs: vec![], geom: Some(g) };
            compile(src, &names).unwrap().eval(&Row { feature: &f, index: 4, geographic: Some(false) }).unwrap()
        };
        let p: geo::Geometry<f64> = point!(x: 319000.0, y: 6400000.0).into();
        assert_eq!(ev("$x", p.clone(), None), Value::Real(319000.0));
        assert_eq!(ev("$y", p.clone(), None), Value::Real(6400000.0));
        assert_eq!(ev("$z", p.clone(), Some(vec![42.5])), Value::Real(42.5));
        assert_eq!(ev("$id", p.clone(), None), Value::Int(5));
        let sq: geo::Geometry<f64> = polygon![(x: 0.0, y: 0.0), (x: 10.0, y: 0.0), (x: 10.0, y: 5.0), (x: 0.0, y: 5.0)].into();
        assert_eq!(ev("$perimeter", sq.clone(), None), Value::Real(30.0));
        assert_eq!(ev("$x", sq.clone(), None), Value::Null);
        assert_eq!(ev("$xmax - $xmin", sq.clone(), None), Value::Real(10.0));
        assert_eq!(ev("$num_points", sq, None), Value::Int(5));
        assert!(compile("$foo", &names).unwrap_err().0.contains("$perimeter"));
    }

    #[test]
    fn errors_are_readable() {
        let e = run("popul > 1", &["population", "name"], vec![Value::Int(1), t("a")]).unwrap_err();
        assert!(e.0.contains("popul") && e.0.contains("population, name"), "{}", e.0);
        assert!(run("1 +", &[], vec![]).is_err());
        assert!(run("(1 + 2", &[], vec![]).unwrap_err().0.contains("closing parenthesis"));
        assert!(run("foo(1)", &[], vec![]).unwrap_err().0.contains("Unknown function"));
        assert!(run("round()", &[], vec![]).unwrap_err().0.contains("wrong number"));
        assert!(run("1 2", &[], vec![]).is_err());
        assert!(run("'abc", &[], vec![]).is_err());
        assert!(run("", &[], vec![]).is_err());
    }
}

#[cfg(test)]
mod case_tests {
    #[test]
    fn words_get_capitals() {
        assert_eq!(super::initcap("LILLA EDET"), "Lilla Edet");
        assert_eq!(super::initcap("dals-ed"), "Dals-Ed");
        assert_eq!(super::initcap("öckerö kommun"), "Öckerö Kommun");
        assert_eq!(super::initcap("o'neill"), "O'neill");
        assert_eq!(crate::nodes::change_case("ÅMÅL STAD", "first"), "Åmål stad");
        assert_eq!(crate::nodes::change_case("Åmål", "upper"), "ÅMÅL");
        assert_eq!(crate::nodes::change_case("Åmål", "lower"), "åmål");
    }
}

#[cfg(test)]
mod time_tests {
    use super::*;

    fn run(src: &str) -> Value {
        let c = compile(src, &[]).unwrap();
        let f = crate::model::Feature { attrs: vec![], geom: None, z: None };
        c.eval(&Row { feature: &f, index: 0, geographic: Some(false) }).unwrap()
    }

    #[test]
    fn times_from_apis_in_swedish_time() {
        // Summer: two hours ahead of UTC; winter: one.
        assert_eq!(run("format_time('2026-06-01T10:00:00Z')"), Value::Text("2026-06-01 12:00".into()));
        assert_eq!(run("format_time('2026-12-01T10:00:00Z')"), Value::Text("2026-12-01 11:00".into()));
        assert_eq!(run("format_time('2026-10-17T08:30:00+02:00', '%H:%M', 'utc')"), Value::Text("06:30".into()));
        // Milliseconds since 1970, as ArcGIS: 2026-01-01 00:00 UTC.
        assert_eq!(run("format_time(1767225600000, '%Y-%m-%d %H:%M')"), Value::Text("2026-01-01 01:00".into()));
        assert_eq!(run("format_time(1767225600, '%Y-%m-%d', 'utc')"), Value::Text("2026-01-01".into()));
        // Without a zone, as it is written.
        assert_eq!(run("format_time('2026-10-17T08:00:00', '%H:%M')"), Value::Text("08:00".into()));
        assert_eq!(run("(epoch('2026-10-17T09:30:00Z') - epoch('2026-10-17T09:00:00Z')) / 60"), Value::Real(30.0));
        assert_eq!(run("format_time('not a time')"), Value::Null);
        // Parts of a time, in Swedish time when the zone is given.
        assert_eq!(run("hour('2026-06-01T22:30:00Z')"), Value::Int(0));
        assert_eq!(run("day('2026-06-01T22:30:00Z')"), Value::Int(2));
        assert_eq!(run("year('2026-10-21')"), Value::Int(2026));
        assert_eq!(run("day_of_week('2026-10-21')"), Value::Int(3));
        assert_eq!(run("week('2026-10-21')"), Value::Int(43));
        assert_eq!(run("date_add('2026-10-21T08:00', 15, 'minutes')"), Value::Text("2026-10-21T08:15:00".into()));
        assert_eq!(run("date_add('2026-10-21T23:00:00Z', 2, 'hours')"), Value::Text("2026-10-22T01:00:00Z".into()));
        assert_eq!(run("date_diff('2026-10-21T09:30', '2026-10-21T08:00', 'minutes')"), Value::Real(90.0));
        assert_eq!(run("date_diff('2026-10-31', '2026-10-21')"), Value::Real(10.0));
    }
}

/// Text made safe for a web address: every byte but letters, digits and - _ . ~ as %XX, with
/// UTF-8 for å, ä and ö.
pub fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

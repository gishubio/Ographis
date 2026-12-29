//! Tools that ask web services: HTTP request and STAC search.

use super::*;
use crate::json;
use crate::model::{err, fmt_count, Feature, Field, FieldType, GbError, Result, Table, Value};
use crate::web::{encode, Client, Paging};

// ---------- HTTP request (HttpCaller) ----------

pub(super) const HTTP_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "url",
        label: "Address",
        kind: ParamKind::Expression("Input"),
        default: "",
        hint: "A web address, or an expression that builds one from the attributes: 'https://api.example.org/item?id=' || id",
    },
    ParamSpec {
        key: "method",
        label: "Method",
        kind: ParamKind::Choice(HTTP_METHODS),
        default: "GET",
        hint: "GET asks for something; POST and PUT send something along",
    },
    ParamSpec {
        key: "body",
        label: "Body",
        kind: ParamKind::Expression("Input"),
        default: "",
        hint: "What is sent with POST, PUT or PATCH: an attribute such as json from Build JSON, or an expression. Empty sends nothing",
    },
    ParamSpec {
        key: "content_type",
        label: "Content type",
        kind: ParamKind::Text,
        default: "application/json",
        hint: "What the body is, sent as the header Content-Type",
    },
    ParamSpec {
        key: "headers",
        label: "Headers",
        kind: ParamKind::Text,
        default: "",
        hint: "For example Accept: application/json. Several are separated by ;",
    },
    ParamSpec { key: "response", label: "Response attribute", kind: ParamKind::Text, default: "_response", hint: "The answer, as text" },
    ParamSpec {
        key: "status",
        label: "Status attribute",
        kind: ParamKind::Text,
        default: "_status",
        hint: "The status code of the answer, such as 200 or 404",
    },
    ParamSpec {
        key: "connection",
        label: "API connection",
        kind: ParamKind::ApiConnection,
        default: "",
        hint: "The key, user or OAuth2 client, kept in the settings and not in the model. Where the key goes in the address or the body, write {{key}}",
    },
    ParamSpec {
        key: "paging",
        label: "Pages",
        kind: ParamKind::Choice(PAGINGS),
        default: "none",
        hint: "For an answer that comes in pages: each page becomes a feature, with its number in _page",
    },
    ParamSpec {
        key: "next_path",
        label: "Next page at",
        kind: ParamKind::Text,
        default: "",
        hint: "The path to the address of the next page, such as next_page, links[rel=next].href or @odata.nextLink. Empty uses the Link header",
    },
    ParamSpec {
        key: "cursor_path",
        label: "Cursor at",
        kind: ParamKind::Text,
        default: "",
        hint: "The path to the value in the answer that asks for the next page, such as nextCursorId or meta.next_cursor. The pages stop when it is missing or empty",
    },
    ParamSpec {
        key: "page_param",
        label: "Parameter of the page",
        kind: ParamKind::Text,
        default: "",
        hint: "Such as offset, skip, start or page; for a cursor the parameter it is sent as, such as cursorId (cursor if empty). Sent in the address, or in the body where {{skip}} is written there with its name",
    },
    ParamSpec {
        key: "size_param",
        label: "Parameter of the page size",
        kind: ParamKind::Text,
        default: "",
        hint: "Such as limit, per_page or pageSize. Empty sends no size. Sent in the address, or in the body where {{limit}} is written there with its name",
    },
    ParamSpec { key: "page_size", label: "Page size", kind: ParamKind::Text, default: "100", hint: "How many items a page holds" },
    ParamSpec {
        key: "start",
        label: "First value",
        kind: ParamKind::Text,
        default: "",
        hint: "Where counting starts: 0 for an offset, 1 for a page number, if empty",
    },
    ParamSpec {
        key: "items_path",
        label: "Items at",
        kind: ParamKind::Text,
        default: "",
        hint: "The path to the list of items in a page, such as values or features, to know when the pages end, and where the places are when they are made into features. Empty takes the first list",
    },
    ParamSpec { key: "max_pages", label: "At most pages", kind: ParamKind::Text, default: "1000", hint: "A stop, should the pages never end" },
    ParamSpec {
        key: "per_second",
        label: "At most requests a second",
        kind: ParamKind::Text,
        default: "",
        hint: "As a service asks, such as 1 for Nominatim. Empty sends them as fast as the answers come",
    },
    ParamSpec {
        key: "answer_as",
        label: "The answer",
        kind: ParamKind::Choice(&[("text", "As text in an attribute"), ("file", "As a file, its path in _file")]),
        default: "text",
        hint: "A file for answers that are not text, such as a GeoTIFF of travel times. Read the files with an Input, with this stream connected to its Paths",
    },
    ParamSpec {
        key: "as_features",
        label: "Places in the answer",
        kind: ParamKind::Choice(&[("no", "Kept as text"), ("yes", "Made into features")]),
        default: "no",
        hint: "An answer of GeoJSON, a list of objects with lat and lon, or a list of coordinates, becomes a feature for each place, with its values as attributes, in WGS 84. Others go to Failed",
    },
    ParamSpec {
        key: "folder",
        label: "Folder for the files",
        kind: ParamKind::Text,
        default: "answers",
        hint: "Beside the model, or a whole path. Each file is named by its request, so the same request gives the same file",
    },
    ParamSpec {
        key: "parallel",
        label: "Requests at once",
        kind: ParamKind::Text,
        default: "1",
        hint: "Sends this many at the same time, such as 8 to a service of your own, such as OpenTripPlanner. A public service wants 1",
    },
    ParamSpec {
        key: "cache",
        label: "Keep the answers",
        kind: ParamKind::Choice(&[("none", "No"), ("disk", "Yes, in a folder beside the model")]),
        default: "none",
        hint: "Good answers are kept in the folder http-cache beside the model, and the same request is not sent again in later runs. Delete the folder to ask anew",
    },
    ParamSpec {
        key: "log",
        label: "Write every request to",
        kind: ParamKind::FileSave,
        default: "",
        hint: "A text file, such as requests.log, with a line for each request: when, the method, the address, the status, the size and time of the answer, and the body sent. Added to in each run. Secrets of the API connection are hidden. Empty: none",
    },
    crate::web::P_TIMEOUT,
    crate::web::P_RETRIES,
    crate::web::P_RETRY_WAIT,
    crate::web::P_RETRY_500,
    crate::web::P_GIVE_UP,
];

pub(crate) const PAGINGS: &[(&str, &str)] = &[
    ("none", "One answer"),
    ("next", "A link to the next page"),
    ("offset", "An offset: 0, 100, 200…"),
    ("page", "A page number: 1, 2, 3…"),
    ("cursor", "A cursor from the answer, such as nextCursorId"),
];

pub(super) const HTTP_METHODS: &[(&str, &str)] = &[("GET", "GET"), ("POST", "POST"), ("PUT", "PUT"), ("PATCH", "PATCH"), ("DELETE", "DELETE")];

/// The address of a request: an expression, or an address written without quotes.
pub(super) enum Address {
    Fixed(String),
    Built(expr::Compiled),
}

/// The headers written in the node: Name: value, separated by ;
fn headers_of(p: &P) -> Vec<(String, String)> {
    p.get("headers")
        .unwrap_or_default()
        .split(';')
        .filter_map(|h| h.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// What one request sent from the form of HTTP request gave.
#[derive(Debug, Clone)]
pub struct Tried {
    pub method: String,
    /// The address as it was sent, with the secrets of the connection hidden.
    pub url: String,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub took: std::time::Duration,
}

/// Sends the first request of an HTTP request, as a run would send it, with its connection
/// and headers, but only that one: no pages, no cache and no tries again. The address and the
/// body are worked out already, from the first feature or as they are written.
pub fn try_request(b: &dyn Backend, params: &Params, url: &str, body: Option<&str>) -> Result<Tried> {
    let p = P::new(params, HTTP_PARAMS);
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return err(format!("The address is not a web address: {}", if url.is_empty() { "it is empty" } else { url }));
    }
    let method = p.get("method").unwrap_or_else(|| "GET".into()).to_uppercase();
    let sends = matches!(method.as_str(), "POST" | "PUT" | "PATCH");
    let mut headers = headers_of(&p);
    if sends && !headers.iter().any(|h| h.0.eq_ignore_ascii_case("content-type")) {
        headers.push(("Content-Type".into(), p.get("content_type").unwrap_or_else(|| "application/json".into())));
    }
    let auth = match p.get("connection").filter(|c| !c.trim().is_empty()) {
        Some(name) => Some(crate::web::connection(&name)?),
        None => None,
    };
    let timeout = p.get("timeout").and_then(|t| t.trim().parse::<u64>().ok()).unwrap_or(30).max(1);
    let stopped = || false;
    let mut client = Client::new(b, auth, &stopped);
    client.retries = 0;
    client.timeout_s = timeout;
    let body = body.filter(|t| sends && !t.trim().is_empty());
    let began = std::time::Instant::now();
    let a = client.send(&method, url, &headers, body)?;
    let took = began.elapsed();
    // The address as it went, with a key in it hidden.
    let sent = client.prepared(url).map_or_else(|_| url.to_string(), |(u, _)| u);
    Ok(Tried { method, url: client.hide(&sent), status: a.status, headers: a.headers, body: a.body, took })
}

/// What an expression gives with no feature at all, such as an address in quotes: None when it
/// needs attributes or does not compile.
pub fn constant_text(text: &str) -> Option<String> {
    let e = expr::compile(text, &[]).ok()?;
    let f = Feature { z: None, attrs: Vec::new(), geom: None };
    e.eval(&Row { feature: &f, index: 0, geographic: None }).ok().filter(|v| !v.is_null()).map(|v| v.to_text())
}

pub(super) fn run_http(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    if p.get("answer_as").as_deref() == Some("file") {
        return run_http_files(p, inp, ctx);
    }
    let b = ctx.backend("Web requests")?;
    let text = p.need("url", "Write the address to send the request to.")?;
    // With nothing connected, one request is sent, to the address as it is written.
    let alone;
    let table = if ctx.open_ports.contains(&"Input") {
        alone = Table { features: vec![Feature { z: None, attrs: Vec::new(), geom: None }], ..Table::default() };
        &alone
    } else {
        let t = input(inp, "Input");
        if t.is_empty() {
            ctx.notes.warn("Nothing came in on Input, so no request was sent. Disconnect Input to send one request to the address.");
        }
        t
    };
    let names = table.field_names();
    let address = match expr::compile(&text, &names) {
        Ok(e) => Address::Built(e),
        // An address written as it is, without quotes, is taken as it is.
        Err(_) if text.trim().starts_with("http://") || text.trim().starts_with("https://") => Address::Fixed(text.trim().to_string()),
        Err(e) => return Err(GbError(format!("The address: {} Write a fixed address in single quotes, as 'https://…'.", e.0))),
    };
    let headers = headers_of(p);
    let whole = |k: &str, d: u64, what: &str| -> Result<u64> {
        match p.get(k).filter(|t| !t.trim().is_empty()) {
            None => Ok(d),
            Some(t) => t.trim().parse::<u64>().map_err(|_| GbError(format!("{} must be a whole number, not \"{}\".", what, t))),
        }
    };
    // The settings of patience are read once here, so that a wrong one is said before any
    // request is sent.
    {
        let never = || false;
        crate::web::patience(p, &mut crate::web::Client::new(b, None, &never))?;
    }
    let method = p.get("method").unwrap_or_else(|| "GET".into()).to_uppercase();
    let sends = matches!(method.as_str(), "POST" | "PUT" | "PATCH");
    let body = match p.get("body").filter(|b| sends && !b.trim().is_empty()) {
        Some(b) => Some(expr::compile(&b, &names).map_err(|e| GbError(format!("The body: {}", e.0)))?),
        None => None,
    };
    let mut headers = headers;
    if sends && !headers.iter().any(|h| h.0.eq_ignore_ascii_case("content-type")) {
        headers.push(("Content-Type".into(), p.get("content_type").unwrap_or_else(|| "application/json".into())));
    }
    let paging = crate::web::paging_of(&|k| p.get(k))?;
    let paged = paging != crate::web::Paging::None;
    let most = whole("max_pages", 1000, "At most pages")?.max(1) as usize;
    let auth = match p.get("connection").filter(|c| !c.trim().is_empty()) {
        Some(name) => Some(crate::web::connection(&name)?),
        None => None,
    };
    let per_second = match p.get("per_second").filter(|t| !t.trim().is_empty()) {
        None => 0.0,
        Some(t) => t.trim().replace(',', ".").parse::<f64>().map_err(|_| GbError(format!("At most requests a second must be a number, not \"{}\".", t)))?,
    };
    let gate = ctx.gate;
    let stopped = move || !gate.going();
    let response_name = p.get("response").unwrap_or_else(|| "_response".into());
    let status_name = p.get("status").unwrap_or_else(|| "_status".into());
    let geographic = ctx.geographic(table.crs);
    let parallel = whole("parallel", 1, "Requests at once")?.clamp(1, 64) as usize;
    let cache_dir = (p.get("cache").as_deref() == Some("disk")).then(|| ctx.base_dir.join("http-cache"));
    // Each feature's request, worked out first: the address and the body.
    let mut requests: Vec<(String, Option<String>)> = Vec::with_capacity(table.len());
    for (i, f) in table.features.iter().enumerate() {
        let url = match &address {
            Address::Fixed(u) => u.clone(),
            Address::Built(e) => e.eval(&Row { feature: f, index: i, geographic }).map_err(|e| at_row(e, i))?.to_text(),
        };
        let sent = match &body {
            Some(e) => Some(e.eval(&Row { feature: f, index: i, geographic }).map_err(|e| at_row(e, i))?.to_text()),
            None => None,
        };
        requests.push((url, sent));
    }
    // The same request is only sent once in a run, unless it changes something.
    let key_of = |(url, sent): &(String, Option<String>)| format!("{} {}\n{}", method, url, sent.as_deref().unwrap_or(""));
    let mut order: Vec<String> = Vec::new();
    let mut unique: HashMap<String, (String, Option<String>)> = HashMap::new();
    for (k, r) in requests.iter().enumerate() {
        let key = if method == "GET" { key_of(r) } else { format!("{}#{}", key_of(r), k) };
        if let std::collections::hash_map::Entry::Vacant(slot) = unique.entry(key.clone()) {
            order.push(key);
            slot.insert(r.clone());
        }
    }
    type Got = std::result::Result<Vec<crate::io::HttpAnswer>, String>;
    let mut answers: HashMap<String, Got> = HashMap::new();
    let mut from_cache = 0usize;
    // An answer kept with its pages holds the pages as they were followed then: other
    // settings for the pages ask anew.
    let cache_key = |r: &(String, Option<String>)| match &paging {
        crate::web::Paging::None => key_of(r),
        other => format!("{}\npages {:?} at most {}", key_of(r), other, most),
    };
    if let Some(dir) = &cache_dir {
        for key in &order {
            if let Some(pages) = cache_read(dir, &cache_key(&unique[key]), &headers) {
                answers.insert(key.clone(), Ok(pages));
                from_cache += 1;
            }
        }
    }
    let todo: Vec<&String> = order.iter().filter(|k| !answers.contains_key(*k)).collect();
    let total = todo.len() as u64;
    let progress = ctx.progress;
    let resent = std::sync::atomic::AtomicU32::new(0);
    let pages_stopped = std::sync::Mutex::new(Vec::<String>::new());
    // One request, with its pages, by a client of its own.
    let fetch = |client: &mut crate::web::Client, key: &str, on_page: &dyn Fn(u64)| -> std::result::Result<Got, GbError> {
        let (url, sent) = &unique[key];
        let mut pages = Vec::new();
        let r = client.pages(&method, url, &headers, sent.as_deref(), &paging, most, &mut |_, _, a| {
            pages.push(a.clone());
            on_page(pages.len() as u64);
            true
        });
        Ok(match r {
            Ok(_) => Ok(pages),
            Err(e) if e.0 == crate::model::STOPPED => return Err(e),
            // Pages that came before a failure are kept, and the failure after them.
            Err(e) if !pages.is_empty() => {
                pages_stopped.lock().expect("not poisoned").push(format!("The pages stopped after page {}: {}", pages.len(), e.0));
                Ok(pages)
            }
            Err(e) => Err(e.0),
        })
    };
    let log = request_log(p, ctx)?;
    if let (Some(log), Some(_)) = (&log, &cache_dir) {
        for key in answers.keys() {
            log.write(&crate::web::Logged {
                method: &method,
                url: &unique[key].0,
                note: "from http-cache",
                body: unique[key].1.as_deref(),
                ..Default::default()
            });
        }
    }
    let new_client = |workers: usize| {
        let mut c = crate::web::Client::new(b, auth.clone(), &stopped).per_second(if per_second > 0.0 { per_second / workers as f64 } else { 0.0 });
        let _ = crate::web::patience(p, &mut c);
        c.log = log.as_ref();
        c
    };
    if parallel <= 1 || todo.len() <= 1 {
        let mut client = new_client(1);
        for (n, key) in todo.iter().enumerate() {
            progress("sent requests for", n as u64, Some(total));
            if stopped() {
                return err(crate::model::STOPPED);
            }
            // The pages of a request say how far they have come.
            let got = fetch(&mut client, key, &|page| progress("pages", page, None))?;
            answers.insert((*key).clone(), got);
        }
        resent.fetch_add(client.resent, std::sync::atomic::Ordering::Relaxed);
    } else {
        // Several workers take the next request until there are none left. This thread
        // tells how far they have come.
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        let next = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let halted = AtomicBool::new(false);
        let results = std::sync::Mutex::new(Vec::<(String, Got)>::new());
        let workers = parallel.min(todo.len());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    let mut client = new_client(workers);
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        if k >= todo.len() || halted.load(Ordering::Relaxed) {
                            break;
                        }
                        match fetch(&mut client, todo[k], &|_| {}) {
                            Ok(got) => results.lock().expect("not poisoned").push((todo[k].clone(), got)),
                            Err(_) => halted.store(true, Ordering::Relaxed),
                        }
                        done.fetch_add(1, Ordering::Relaxed);
                    }
                    resent.fetch_add(client.resent, Ordering::Relaxed);
                });
            }
            while done.load(Ordering::Relaxed) < todo.len() && !halted.load(Ordering::Relaxed) {
                progress("sent requests for", done.load(Ordering::Relaxed) as u64, Some(total));
                if stopped() {
                    halted.store(true, Ordering::Relaxed);
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        });
        if halted.load(Ordering::Relaxed) {
            return err(crate::model::STOPPED);
        }
        answers.extend(results.into_inner().expect("not poisoned"));
    }
    for w in pages_stopped.into_inner().expect("not poisoned") {
        ctx.notes.warn(w);
    }
    if let Some(dir) = &cache_dir {
        for key in &todo {
            if let Some(Ok(pages)) = answers.get(*key) {
                if pages.iter().all(|a| a.status < 400) {
                    cache_write(dir, &cache_key(&unique[*key]), &headers, pages);
                }
            }
        }
        if from_cache > 0 {
            ctx.notes.info(format!("{} answers were taken from http-cache", fmt_count(from_cache as u64)));
        }
    }
    // Each answer, or page of an answer: the feature it is for, and what came.
    let mut rows: Vec<(usize, usize, std::result::Result<crate::io::HttpAnswer, String>)> = Vec::new();
    for (i, r) in requests.iter().enumerate() {
        let key = if method == "GET" { key_of(r) } else { format!("{}#{}", key_of(r), i) };
        match answers.get(&key).cloned().unwrap_or_else(|| Err("No answer".into())) {
            Ok(pages) => {
                for (n, a) in pages.into_iter().enumerate() {
                    rows.push((i, n + 1, Ok(a)));
                }
            }
            Err(e) => rows.push((i, 1, Err(e))),
        }
    }
    let client = new_client(1);
    let client_resent = resent.load(std::sync::atomic::Ordering::Relaxed);
    progress("sent requests for", total, Some(total));
    let page_count: usize = answers.values().map(|a| a.as_ref().map_or(1, |p| p.len())).sum();
    if paged {
        let asked = if answers.len() == 1 { "1 request".to_string() } else { format!("{} requests", fmt_count(answers.len() as u64)) };
        ctx.notes.info(format!("{} pages from {}", fmt_count(page_count as u64), asked));
    } else if answers.len() < table.len() {
        ctx.notes.info(format!("{} requests to {} addresses", fmt_count(table.len() as u64), fmt_count(answers.len() as u64)));
    }
    if client_resent > 0 {
        ctx.notes.info(format!("{} requests were sent again, as the service was busy or away", fmt_count(client_resent as u64)));
    }
    // A feature for each answer, or for each page. An attribute with the name of the
    // response or the status, as when the answer of one request is asked again, is
    // written over rather than had twice.
    let mut fields = table.fields.clone();
    let slot = |fields: &mut Vec<Field>, name: &str, kind: FieldType| match fields.iter().position(|f| f.name == name) {
        Some(at) => {
            fields[at].ty = kind;
            at
        }
        None => {
            fields.push(Field::new(name, kind));
            fields.len() - 1
        }
    };
    let at_response = slot(&mut fields, &response_name, FieldType::Text);
    let at_status = slot(&mut fields, &status_name, FieldType::Int);
    let at_page = paged.then(|| slot(&mut fields, "_page", FieldType::Int));
    let good_fields = fields.clone();
    let at_error = slot(&mut fields, "_error", FieldType::Text);
    let mut good = Table { fields: good_fields.clone(), features: Vec::new(), ..table.like() };
    let mut bad = Table { fields, features: Vec::new(), ..table.like() };
    for (i, n, a) in rows {
        let mut f = table.features[i].clone();
        f.attrs.resize(good_fields.len(), Value::Null);
        let (fine, error) = match &a {
            Ok(a) if a.status < 400 => (true, Value::Null),
            Ok(a) => (false, Value::Text(format!("The server answered {}", a.status))),
            Err(e) => (false, Value::Text(client.hide(e))),
        };
        match a {
            Ok(a) => {
                f.attrs[at_response] = Value::Text(a.body);
                f.attrs[at_status] = Value::Int(a.status as i64);
            }
            Err(_) => {
                f.attrs[at_response] = Value::Null;
                f.attrs[at_status] = Value::Null;
            }
        }
        if let Some(at) = at_page {
            f.attrs[at] = Value::Int(n as i64);
        }
        if fine {
            good.features.push(f);
        } else {
            f.attrs.resize(bad.fields.len(), Value::Null);
            f.attrs[at_error] = error;
            bad.features.push(f);
        }
    }
    if p.get("as_features").as_deref() == Some("yes") {
        good = places_in_answers(good, at_response, &mut bad, at_error, p.get("items_path").as_deref(), ctx);
    }
    if !bad.is_empty() {
        let what = if bad.len() == 1 { "1 request got".to_string() } else { format!("{} requests got", fmt_count(bad.len() as u64)) };
        ctx.notes.warn(format!("{} no good answer and went to Failed. The reason is in the attribute _error.", what));
    }
    Ok(vec![("Output".into(), good), ("Failed".into(), bad)])
}

/// The answers made into a feature for each place in them, with the values of the request's
/// feature and those of the place; the answer text itself is left out. An answer without
/// places goes to Failed.
fn places_in_answers(good: Table, at_response: usize, bad: &mut Table, at_error: usize, items: Option<&str>, ctx: &mut NodeCtx) -> Table {
    let mut base: Vec<Field> = good.fields.clone();
    base.remove(at_response);
    let mut rows: Vec<(Vec<Value>, crate::json::Placed)> = Vec::new();
    let mut kinds: Vec<&'static str> = Vec::new();
    for f in good.features {
        let text = f.attrs[at_response].to_text();
        match crate::json::parse(&text).ok().and_then(|j| crate::json::places_of(&j, items)) {
            Some((places, kind)) => {
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
                let mut attrs = f.attrs.clone();
                attrs.remove(at_response);
                for (values, geom) in places {
                    rows.push((attrs.clone(), (values, geom)));
                }
            }
            None => {
                let mut f = f;
                f.attrs.resize(bad.fields.len(), Value::Null);
                f.attrs[at_error] =
                    Value::Text("The answer holds no places: it is not GeoJSON, a list of objects with lat and lon, or a list of coordinates".into());
                bad.features.push(f);
            }
        }
    }
    // The attributes of the places after those of the request; one of the same name as the
    // request's takes its place.
    let mut names: Vec<String> = Vec::new();
    for (_, (values, _)) in &rows {
        for (k, _) in values {
            if !names.contains(k) && !base.iter().any(|b| b.name == *k) {
                names.push(k.clone());
            }
        }
    }
    let width = base.len() + names.len();
    let mut features = Vec::with_capacity(rows.len());
    for (attrs, (values, geom)) in rows {
        let mut a = attrs;
        a.resize(width, Value::Null);
        for (k, v) in values {
            let at = base.iter().position(|b| b.name == k).unwrap_or_else(|| base.len() + names.iter().position(|n| *n == k).unwrap_or(0));
            a[at] = v;
        }
        features.push(Feature { attrs: a, geom, z: None });
    }
    let mut fields = base.clone();
    for (i, n) in names.iter().enumerate() {
        fields.push(Field::new(n.clone(), crate::model::infer_type(features.iter().map(|f| &f.attrs[base.len() + i]))));
    }
    for (i, b) in base.iter().enumerate() {
        if b.ty == FieldType::Text && features.iter().any(|f| !matches!(f.attrs[i], Value::Text(_) | Value::Null)) {
            fields[i].ty = crate::model::infer_type(features.iter().map(|f| &f.attrs[i]));
        }
    }
    if !kinds.is_empty() {
        ctx.notes.info(format!("{} places from {} in the answers", fmt_count(features.len() as u64), kinds.join(" and ")));
    }
    Table { fields, features, crs: Some(4326), ..Table::default() }
}

/// The kind of file the bytes are, by how they begin.
fn extension_of(bytes: &[u8]) -> &'static str {
    let t = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).trim_start().to_string();
    if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") || bytes.starts_with(b"II+\0") {
        "tif"
    } else if bytes.starts_with(b"\x89PNG") {
        "png"
    } else if bytes.starts_with(b"\xff\xd8") {
        "jpg"
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        "webp"
    } else if bytes.starts_with(b"ARROW1") {
        "arrow"
    } else if bytes.len() >= 12 && &bytes[8..12] == b"DUCK" {
        "duckdb"
    } else if bytes.starts_with(b"PK") {
        "zip"
    } else if bytes.starts_with(b"%PDF") {
        "pdf"
    } else if t.starts_with('{') && t.contains("\"type\"") && (t.contains("Feature") || t.contains("coordinates")) {
        "geojson"
    } else if t.starts_with('{') || t.starts_with('[') {
        "json"
    } else if t.starts_with('<') {
        "xml"
    } else {
        "txt"
    }
}

/// HTTP request with the answers kept as files: each fetched with GET, as bytes.
/// A file fetched, and a line about it in the log of requests when there is one.
fn fetch_logged(b: &dyn Backend, url: &str, headers: &[(String, String)], log: Option<&crate::web::RequestLog>) -> Result<Vec<u8>> {
    let began = std::time::Instant::now();
    let got = b.fetch_bytes(url, headers);
    if let Some(log) = log {
        let line = crate::web::Logged { method: "GET", url, took: Some(began.elapsed()), body: None, ..Default::default() };
        match &got {
            Ok(bytes) => log.write(&crate::web::Logged { status: "200", bytes: Some(bytes.len()), ..line }),
            Err(e) => log.write(&crate::web::Logged { status: "failed", note: &e.0, ..line }),
        }
    }
    got
}

/// The log of requests, when one is asked for: the file, beside the model or a whole path.
fn request_log(p: &P, ctx: &NodeCtx) -> Result<Option<crate::web::RequestLog>> {
    match p.get("log").filter(|l| !l.trim().is_empty()) {
        Some(path) => {
            let path = ctx.resolve(path.trim());
            let log = crate::web::RequestLog::open(&path)?;
            Ok(Some(log))
        }
        None => Ok(None),
    }
}

fn run_http_files(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let b = ctx.backend("Web requests")?;
    let method = p.get("method").unwrap_or_else(|| "GET".into()).to_uppercase();
    if method != "GET" {
        return err("Answers as files are fetched with GET. Choose GET, or take the answer as text.");
    }
    let text = p.need("url", "Write the address to send the request to.")?;
    let alone;
    let table = if ctx.open_ports.contains(&"Input") {
        alone = Table { features: vec![Feature { z: None, attrs: Vec::new(), geom: None }], ..Table::default() };
        &alone
    } else {
        input(inp, "Input")
    };
    let names = table.field_names();
    let address = match expr::compile(&text, &names) {
        Ok(e) => Address::Built(e),
        Err(_) if text.trim().starts_with("http://") || text.trim().starts_with("https://") => Address::Fixed(text.trim().to_string()),
        Err(e) => return Err(GbError(format!("The address: {} Write a fixed address in single quotes, as 'https://…'.", e.0))),
    };
    let headers = headers_of(p);
    let folder = ctx.resolve(&p.get("folder").filter(|f| !f.trim().is_empty()).unwrap_or_else(|| "answers".into()));
    std::fs::create_dir_all(&folder).map_err(|e| GbError(format!("Cannot create the folder {}: {}", folder.display(), e)))?;
    let keep = p.get("cache").as_deref() == Some("disk");
    let log = request_log(p, ctx)?;
    let geographic = ctx.geographic(table.crs);
    let mut out = Table { fields: table.fields.clone(), features: Vec::new(), ..table.like() };
    out.fields.push(Field::new("_file", FieldType::Text));
    let mut failed = Table { fields: table.fields.clone(), features: Vec::new(), ..table.like() };
    failed.fields.push(Field::new("_error", FieldType::Text));
    let mut done: HashMap<String, std::result::Result<String, String>> = HashMap::new();
    let (mut fetched, mut kept) = (0usize, 0usize);
    let total = table.len() as u64;
    for (i, f) in table.features.iter().enumerate() {
        (ctx.progress)("fetched files for", i as u64, Some(total));
        if ctx.stopped() {
            return err(crate::model::STOPPED);
        }
        let url = match &address {
            Address::Fixed(u) => u.clone(),
            Address::Built(e) => e.eval(&Row { feature: f, index: i, geographic }).map_err(|e| at_row(e, i))?.to_text(),
        };
        let got = match done.get(&url) {
            Some(g) => g.clone(),
            None => {
                let stem = cache_file(&folder, &format!("GET {}", url), &headers);
                let stem = stem.with_extension("");
                // A file from an earlier run, when the answers are kept.
                let earlier = keep
                    .then(|| std::fs::read_dir(&folder).ok())
                    .flatten()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path())
                    .find(|path| path.with_extension("") == stem);
                let g = match earlier {
                    Some(path) => {
                        kept += 1;
                        if let Some(log) = &log {
                            log.write(&crate::web::Logged { method: "GET", url: &url, note: "kept from before", ..Default::default() });
                        }
                        Ok(path.to_string_lossy().into_owned())
                    }
                    None => match fetch_logged(b, &url, &headers, log.as_ref()) {
                        Ok(bytes) => {
                            fetched += 1;
                            let path = stem.with_extension(extension_of(&bytes));
                            std::fs::write(&path, &bytes).map_err(|e| GbError(format!("Cannot write {}: {}", path.display(), e)))?;
                            ctx.files.push(path.clone());
                            Ok(path.to_string_lossy().into_owned())
                        }
                        Err(e) => Err(e.0),
                    },
                };
                done.insert(url, g.clone());
                g
            }
        };
        let mut attrs = f.attrs.clone();
        match got {
            Ok(path) => {
                attrs.push(Value::Text(path));
                out.features.push(Feature { z: f.z.clone(), attrs, geom: f.geom.clone() });
            }
            Err(e) => {
                attrs.push(Value::Text(e));
                failed.features.push(Feature { z: f.z.clone(), attrs, geom: f.geom.clone() });
            }
        }
    }
    ctx.notes.info(format!(
        "{} files fetched{}",
        fmt_count(fetched as u64),
        if kept > 0 { format!(", {} kept from before", fmt_count(kept as u64)) } else { String::new() }
    ));
    if !failed.is_empty() {
        ctx.notes.warn(format!("{} requests got no file and went to Failed. The reason is in the attribute _error.", fmt_count(failed.len() as u64)));
    }
    Ok(vec![("Output".into(), out), ("Failed".into(), failed)])
}

/// The file of a request in the cache: a number made from the request, the same from run
/// to run and between computers (FNV-1a).
fn cache_file(dir: &std::path::Path, key: &str, headers: &[(String, String)]) -> std::path::PathBuf {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes().chain(headers.iter().flat_map(|(k, v)| k.bytes().chain(v.bytes()))) {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    dir.join(format!("{:016x}.json", h))
}

fn cache_read(dir: &std::path::Path, key: &str, headers: &[(String, String)]) -> Option<Vec<crate::io::HttpAnswer>> {
    let text = std::fs::read_to_string(cache_file(dir, key, headers)).ok()?;
    let j: serde_json::Value = serde_json::from_str(&text).ok()?;
    // The request is kept too, so that two that happen to share a number are told apart.
    if j.get("request").and_then(|r| r.as_str()) != Some(key) {
        return None;
    }
    j.get("pages")?
        .as_array()?
        .iter()
        .map(|p| Some(crate::io::HttpAnswer { status: p.get("status")?.as_u64()? as u16, body: p.get("body")?.as_str()?.to_string(), headers: Vec::new() }))
        .collect()
}

fn cache_write(dir: &std::path::Path, key: &str, headers: &[(String, String)], pages: &[crate::io::HttpAnswer]) {
    let _ = std::fs::create_dir_all(dir);
    let j = serde_json::json!({
        "request": key,
        "pages": pages.iter().map(|a| serde_json::json!({"status": a.status, "body": a.body})).collect::<Vec<_>>(),
    });
    let _ = std::fs::write(cache_file(dir, key, headers), j.to_string());
}

pub(super) const STAC_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "url",
        label: "STAC API",
        kind: ParamKind::Text,
        default: "",
        hint: "The address of the catalogue, such as https://earth-search.aws.element84.com/v1 or https://planetarycomputer.microsoft.com/api/stac/v1. /search is added",
    },
    ParamSpec {
        key: "collections",
        label: "Collections",
        kind: ParamKind::Text,
        default: "",
        hint: "Such as sentinel-2-l2a. Several are separated by commas. Empty searches all",
    },
    ParamSpec {
        key: "datetime",
        label: "Time",
        kind: ParamKind::Text,
        default: "",
        hint: "A date, month or year, or from and to: 2026-06-01/2026-08-31 or 2026-06/2026-08. Empty: any time",
    },
    ParamSpec {
        key: "bbox",
        label: "Area, in WGS 84",
        kind: ParamKind::Text,
        default: "",
        hint: "west, south, east, north in degrees, such as 11.8, 57.6, 12.1, 57.8. A stream on Area is used instead, if one is connected",
    },
    ParamSpec {
        key: "query",
        label: "Filter",
        kind: ParamKind::Text,
        default: "",
        hint: "A CQL2 filter the catalogue understands, such as eo:cloud_cover < 20",
    },
    ParamSpec { key: "max_items", label: "At most items", kind: ParamKind::Text, default: "100", hint: "" },
    ParamSpec {
        key: "connection",
        label: "API connection",
        kind: ParamKind::ApiConnection,
        default: "",
        hint: "For a catalogue that needs a login, such as Lantmäteriet's",
    },
    crate::web::P_TIMEOUT,
    crate::web::P_RETRIES,
    crate::web::P_RETRY_WAIT,
    crate::web::P_RETRY_500,
    crate::web::P_GIVE_UP,
];

pub(super) fn run_stac(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let b = ctx.backend("STAC search")?;
    let base = p.need("url", "Write the address of the STAC API.")?;
    let base = base.trim().trim_end_matches('/').trim_end_matches("/search").to_string();
    let most = p.get("max_items").and_then(|m| m.trim().parse::<usize>().ok()).unwrap_or(100).max(1);
    // The area: the stream on Area, in degrees, or the four numbers.
    let bbox: Option<[f64; 4]> = if ctx.open_ports.contains(&"Area") {
        match p.get("bbox").filter(|t| !t.trim().is_empty()) {
            Some(t) => {
                let n: Vec<f64> = t
                    .split([',', ' ', ';'])
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.trim().parse::<f64>())
                    .collect::<std::result::Result<_, _>>()
                    .map_err(|_| GbError(format!("The area must be four numbers, not \"{}\".", t)))?;
                if n.len() != 4 {
                    return err("The area must be four numbers: west, south, east and north.");
                }
                Some([n[0], n[1], n[2], n[3]])
            }
            None => None,
        }
    } else {
        let area = input(inp, "Area");
        let area = match area.crs {
            Some(4326) => area.clone(),
            Some(_) => reproject(area, 4326, Some(b))?,
            None if area.has_geometry() => return err("The stream on Area has no coordinate system, so where it lies is not known."),
            None => area.clone(),
        };
        use geo::BoundingRect;
        let mut r: Option<[f64; 4]> = None;
        for g in area.features.iter().filter_map(|f| f.geom.as_ref()) {
            if let Some(b) = g.bounding_rect() {
                r = Some(match r {
                    None => [b.min().x, b.min().y, b.max().x, b.max().y],
                    Some(o) => [o[0].min(b.min().x), o[1].min(b.min().y), o[2].max(b.max().x), o[3].max(b.max().y)],
                });
            }
        }
        r
    };
    let mut url = format!("{}/search?limit={}", base, most.min(250));
    if let Some(r) = bbox {
        url.push_str(&format!("&bbox={},{},{},{}", r[0], r[1], r[2], r[3]));
    }
    if let Some(c) = p.get("collections").filter(|c| !c.trim().is_empty()) {
        let list: Vec<String> = c.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        url.push_str(&format!("&collections={}", encode(&list.join(","))));
    }
    if let Some(d) = p.get("datetime").filter(|d| !d.trim().is_empty()) {
        url.push_str(&format!("&datetime={}", encode(&stac_datetime(&d)?)));
    }
    if let Some(q) = p.get("query").filter(|q| !q.trim().is_empty()) {
        url.push_str(&format!("&filter-lang=cql2-text&filter={}", encode(q.trim())));
    }
    let auth = match p.get("connection").filter(|c| !c.trim().is_empty()) {
        Some(name) => Some(crate::web::connection(&name)?),
        None => None,
    };
    let gate = ctx.gate;
    let stopped = move || !gate.going();
    let mut client = Client::new(b, auth, &stopped);
    crate::web::patience(p, &mut client)?;
    let headers = vec![("Accept".to_string(), "application/geo+json, application/json".to_string())];
    let mut items: Vec<serde_json::Value> = Vec::new();
    let mut failure = None;
    let paging = Paging::Next { path: Some(json::parse_path("links[rel=next].href")?) };
    client.pages("GET", &url, &headers, None, &paging, 1000, &mut |_, _, a| {
        if a.status >= 400 {
            failure = Some(format!("The catalogue answered {}: {}", a.status, a.body.chars().take(300).collect::<String>()));
            return false;
        }
        match json::parse(&a.body) {
            Ok(v) => {
                for f in v.get("features").and_then(|f| f.as_array()).into_iter().flatten() {
                    if items.len() < most {
                        items.push(f.clone());
                    }
                }
                items.len() < most
            }
            Err(_) => {
                failure = Some("The catalogue did not answer with JSON. Is the address that of a STAC API?".into());
                false
            }
        }
    })?;
    if let Some(f) = failure {
        return err(client.hide(&f));
    }
    // An attribute for each kind of file the items have, with its address.
    let mut asset_names: Vec<String> = Vec::new();
    for it in &items {
        for k in it.get("assets").and_then(|a| a.as_object()).into_iter().flat_map(|a| a.keys()) {
            if !asset_names.contains(k) {
                asset_names.push(k.clone());
            }
        }
    }
    let mut fields = vec![
        Field::new("id", FieldType::Text),
        Field::new("collection", FieldType::Text),
        Field::new("datetime", FieldType::Text),
        Field::new("cloud_cover", FieldType::Real),
    ];
    fields.extend(asset_names.iter().map(|a| Field::new(format!("asset_{}", a), FieldType::Text)));
    // Planetary Computer keeps its files in storage that is read with a token: one for each
    // collection, asked for once and added to each address.
    let in_azure = |it: &serde_json::Value| {
        it.get("assets")
            .and_then(|a| a.as_object())
            .is_some_and(|a| a.values().any(|x| x.get("href").and_then(|h| h.as_str()).is_some_and(|h| h.contains(".blob.core.windows.net/"))))
    };
    let planetary = base.ends_with("/api/stac/v1") && items.iter().any(in_azure);
    let mut tokens: HashMap<String, String> = HashMap::new();
    if planetary {
        for it in &items {
            let Some(c) = it.get("collection").and_then(|c| c.as_str()) else { continue };
            if tokens.contains_key(c) {
                continue;
            }
            let token_url = format!("{}/sas/v1/token/{}", base.trim_end_matches("/stac/v1"), encode(c));
            let a = client.send("GET", &token_url, &[], None)?;
            let token = (a.status < 400).then(|| json::parse(&a.body).ok()).flatten().and_then(|v| v.get("token").and_then(|t| t.as_str()).map(str::to_string));
            match token {
                Some(t) => {
                    tokens.insert(c.to_string(), t);
                }
                None => return err(format!("Planetary Computer gave no token to read the files of {}: it answered {}.", c, a.status)),
            }
        }
        if !tokens.is_empty() {
            ctx.notes.info("the addresses of Planetary Computer signed for reading, for about an hour");
        }
    }
    let sign = |href: &str, collection: Option<&str>| -> String {
        match collection.and_then(|c| tokens.get(c)) {
            Some(t) if href.contains(".blob.core.windows.net/") && !href.contains("sig=") => {
                format!("{}{}{}", href, if href.contains('?') { "&" } else { "?" }, t)
            }
            _ => href.to_string(),
        }
    };
    let mut out = Table { fields, crs: Some(4326), ..Table::default() };
    for it in &items {
        let props = it.get("properties");
        let s = |v: Option<&serde_json::Value>| v.and_then(|x| x.as_str()).map_or(Value::Null, |x| Value::Text(x.to_string()));
        let mut attrs = vec![
            s(it.get("id")),
            s(it.get("collection")),
            s(props.and_then(|p| p.get("datetime").filter(|d| !d.is_null()).or_else(|| p.get("start_datetime")))),
            props.and_then(|p| p.get("eo:cloud_cover")).and_then(|c| c.as_f64()).map_or(Value::Null, Value::Real),
        ];
        let collection = it.get("collection").and_then(|c| c.as_str());
        for a in &asset_names {
            let href = it.get("assets").and_then(|x| x.get(a)).and_then(|x| x.get("href")).and_then(|h| h.as_str());
            attrs.push(href.map_or(Value::Null, |h| Value::Text(sign(h, collection))));
        }
        let geom = it
            .get("geometry")
            .filter(|g| !g.is_null())
            .and_then(|g| crate::geomtext::parse(&g.to_string(), Some(crate::geomtext::Kind::GeoJson)).ok())
            .map(|g| g.0);
        out.features.push(Feature { attrs, geom, z: None });
    }
    ctx.notes.info(format!("{} items", fmt_count(out.len() as u64)));
    if out.len() >= most {
        ctx.notes.info(format!("stopped at {} items; raise At most items for more", most));
    }
    Ok(vec![("Items".into(), out)])
}

/// The tools of this module, for the registry in mod.rs.
pub(super) const TYPES: &[NodeType] = &[
    NodeType {
        name: "StacSearch",
        title: "STAC search",
        hidden: false,
        group: Group::Transformer,
        category: "Web",
        desc: "Finds satellite images, aerial photos and height models in a STAC catalogue, such as those of Lantmäteriet, Copernicus, Element 84 or Microsoft Planetary Computer: in an area, at a time, in chosen collections. Each item becomes its outline, with its date, its cloud cover and the address of each of its files, which Input can read. The addresses of Planetary Computer are signed with a token of its own, which lets them be read for about an hour.",
        inputs: &["Area"],
        outputs: &["Items"],
        ports: None,
        params: STAC_PARAMS,
        run: run_stac,
        summary: |p| p.get("collections").filter(|c| !c.is_empty()).unwrap_or_else(|| "all collections".into()),
    },
    NodeType {
        name: "HttpCaller",
        title: "HTTP request",
        hidden: false,
        group: Group::Transformer,
        category: "Web",
        desc: "Sends a request for each feature that comes in, or one request when nothing is connected to Input, and puts the answer in an attribute, for example JSON from an API or a web page. GET, or POST, PUT, PATCH and DELETE with a body. Those that get no good answer go to Failed.",
        inputs: &["Input"],
        outputs: &["Output", "Failed"],
        ports: None,
        params: HTTP_PARAMS,
        run: run_http,
        summary: |p| p.get("url").unwrap_or_default(),
    },
];

/// The time of a STAC search as RFC 3339, which catalogues such as Earth Search insist on.
/// A year, a month or a date is the whole of it: 2025-06 is from the first of June to the
/// end of the 30th. From and to are written with a slash, and an open end as .. or nothing.
pub(super) fn stac_datetime(text: &str) -> Result<String> {
    use chrono::{Datelike, NaiveDate};
    fn bound(s: &str, end: bool) -> Result<String> {
        let s = s.trim();
        if s.is_empty() || s == ".." {
            return Ok("..".to_string());
        }
        if s.contains('T') || s.contains('t') {
            return Ok(s.to_string());
        }
        let bad = || GbError(format!("The time {} is not a date such as 2025-06-01, a month such as 2025-06 or a year", s));
        let parts: Vec<&str> = s.split('-').collect();
        let num = |i: usize| parts.get(i).and_then(|x| x.parse::<u32>().ok());
        let (first, last) = match parts.len() {
            1 => {
                let y = num(0).ok_or_else(bad)? as i32;
                (NaiveDate::from_ymd_opt(y, 1, 1), NaiveDate::from_ymd_opt(y, 12, 31))
            }
            2 => {
                let (y, m) = (num(0).ok_or_else(bad)? as i32, num(1).ok_or_else(bad)?);
                let first = NaiveDate::from_ymd_opt(y, m, 1);
                let next = if m == 12 { NaiveDate::from_ymd_opt(y + 1, 1, 1) } else { NaiveDate::from_ymd_opt(y, m + 1, 1) };
                (first, next.and_then(|n| n.pred_opt()))
            }
            3 => {
                let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
                (d, d)
            }
            _ => (None, None),
        };
        let day = if end { last } else { first }.ok_or_else(bad)?;
        let clock = if end { "23:59:59" } else { "00:00:00" };
        Ok(format!("{:04}-{:02}-{:02}T{}Z", day.year(), day.month(), day.day(), clock))
    }
    let text = text.trim();
    Ok(match text.split_once('/') {
        Some((from, to)) => format!("{}/{}", bound(from, false)?, bound(to, true)?),
        None if text.contains('T') || text.contains('t') => text.to_string(),
        None => format!("{}/{}", bound(text, false)?, bound(text, true)?),
    })
}

#[cfg(test)]
mod stac_time_tests {
    use super::stac_datetime;

    #[test]
    fn times_are_written_as_rfc3339() {
        let t = |s: &str| stac_datetime(s).unwrap();
        assert_eq!(t("2025-06-01/2025-08-31"), "2025-06-01T00:00:00Z/2025-08-31T23:59:59Z");
        assert_eq!(t("2025-06-01"), "2025-06-01T00:00:00Z/2025-06-01T23:59:59Z");
        assert_eq!(t("2025-06"), "2025-06-01T00:00:00Z/2025-06-30T23:59:59Z");
        assert_eq!(t("2024-02/2024-12"), "2024-02-01T00:00:00Z/2024-12-31T23:59:59Z");
        assert_eq!(t("2025"), "2025-01-01T00:00:00Z/2025-12-31T23:59:59Z");
        assert_eq!(t("2025-06-01/.."), "2025-06-01T00:00:00Z/..");
        assert_eq!(t("/2025-06-01"), "../2025-06-01T23:59:59Z");
        assert_eq!(t("2025-06-01T10:00:00Z"), "2025-06-01T10:00:00Z");
        assert_eq!(t("2025-06-01T00:00:00Z/2025-08-31T23:59:59Z"), "2025-06-01T00:00:00Z/2025-08-31T23:59:59Z");
        assert!(stac_datetime("summer").is_err());
        assert!(stac_datetime("2025-02-30").is_err());
    }
}

#[cfg(test)]
mod kind_tests {
    use super::extension_of;

    #[test]
    fn a_download_is_named_by_how_it_begins() {
        assert_eq!(extension_of(b"RIFF\x10\0\0\0WEBPVP8L"), "webp");
        assert_ne!(extension_of(b"RIFF\x10\0\0\0WAVEfmt "), "webp", "a sound is no picture");
        assert_eq!(extension_of(b"\x89PNG\r\n"), "png");
        assert_eq!(extension_of(b"\xff\xd8\xff"), "jpg");
    }
}

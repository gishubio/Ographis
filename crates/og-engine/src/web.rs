//! Talking to web APIs: what HTTP request and the inputs share. A request is sent with the
//! credentials of an API connection, at the pace a service allows, sent again when the
//! service is busy or briefly away, and followed page by page when the answer comes in
//! pages.
//!
//! API connections are kept among the settings of the user, like database connections, so
//! that keys and secrets stay out of model files. A model names a connection; where a key
//! goes in an address or a body, it is written {{key}}.

use crate::io::{Backend, HttpAnswer};
use crate::json::{self, Step};
use crate::model::{err, GbError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A request with the connection put in: the address, the headers and the body.
type Prepared = (String, Vec<(String, String)>, Option<String>);

/// How a service wants to know who asks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ApiConnection {
    pub name: String,
    /// "key_header": the key in a header, such as X-Api-Key; "key_query": the key as a
    /// parameter of the address, such as ?key=; "key_text": only where {{key}} is written;
    /// "bearer": Authorization: Bearer and the key; "basic": a user and a password;
    /// "oauth2": a token fetched with a client id and a secret (client credentials).
    #[serde(default)]
    pub auth: String,
    /// The name of the header or of the parameter of the address.
    #[serde(default)]
    pub param: String,
    /// The key, the password or the client secret.
    #[serde(default)]
    pub secret: String,
    /// The user, or the client id.
    #[serde(default)]
    pub user: String,
    /// Where an OAuth2 token is fetched.
    #[serde(default)]
    pub token_url: String,
    #[serde(default)]
    pub scope: String,
    /// The addresses the connection is for, so that it is not sent elsewhere by mistake.
    /// Empty sends it to any address.
    #[serde(default)]
    pub base_url: String,
    /// An address that Test the connection asks, such as one that lists something small.
    /// Empty asks the address the connection is for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub test_url: String,
    /// Where the browser goes to log in, for "oauth2_browser".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub authorize_url: String,
    /// What the service gave at the login in the browser, to fetch new tokens with until it
    /// runs out or is taken back.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub refresh: String,
    /// A client certificate for services that ask for one (mTLS): a .pem with the
    /// certificate and its key, or a .pfx or .p12 with its password.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub certificate: String,
    /// The password of a .pfx or .p12 certificate.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub certificate_password: String,
}

pub const AUTH_KINDS: &[(&str, &str)] = &[
    ("key_header", "A key in a header, such as X-Api-Key"),
    ("key_query", "A key in the address, such as ?key="),
    ("key_text", "A key only where {{key}} is written"),
    ("bearer", "A token: Authorization: Bearer"),
    ("basic", "A user and a password"),
    ("oauth2", "OAuth2: a client id and a secret"),
    ("oauth2_browser", "OAuth2: log in in the browser"),
    ("google", "A Google service account: its key, as JSON"),
];

impl ApiConnection {
    /// The key that {{key}} stands for: the key, or the token for a connection that fetches one.
    fn key(&self) -> &str {
        &self.secret
    }
}

/// An API connection by its name, or an error that says where they are made.
pub fn connection(name: &str) -> Result<ApiConnection> {
    let s = crate::settings::current()?;
    let name = name.trim();
    s.apis.iter().find(|c| c.name.trim() == name).or_else(|| s.apis.iter().find(|c| c.name.trim().eq_ignore_ascii_case(name))).cloned().ok_or_else(|| {
        let known: Vec<&str> = s.apis.iter().map(|c| c.name.as_str()).collect();
        let list = if known.is_empty() { "There are none yet.".to_string() } else { format!("There are: {}.", known.join(", ")) };
        GbError(format!("There is no API connection called {} on this computer. {} Add it under Edit → Settings → API connections.", name, list))
    })
}

/// How the pages of an answer are followed.
#[derive(Debug, Clone, PartialEq)]
pub enum Paging {
    None,
    /// The address of the next page is in the answer, at a path such as next_page or
    /// links[rel=next].href, or else in the Link header.
    Next {
        path: Option<Vec<Step>>,
    },
    /// An offset that grows by the size of a page: ?offset=0&limit=100, then 100, 200…
    Offset {
        offset_param: String,
        limit_param: String,
        size: u64,
        start: u64,
        items: Option<Vec<Step>>,
    },
    /// A value in the answer, such as nextCursorId, sent as a parameter of the next request:
    /// ?cursor=… Pages stop when the answer has no value there. With a size parameter, every
    /// request asks for pages of that size.
    Cursor {
        path: Vec<Step>,
        param: String,
        size_param: String,
        size: u64,
    },
    /// A page number: ?page=1, 2, 3…, with the size of a page if the service takes one.
    Page {
        page_param: String,
        size_param: String,
        size: u64,
        start: u64,
        items: Option<Vec<Step>>,
    },
}

/// Sends requests for one node: with its connection, its pace and its patience.
pub struct Client<'a> {
    backend: &'a dyn Backend,
    auth: Option<ApiConnection>,
    pub timeout_s: u64,
    /// How many times a request is sent again when the service is busy or away.
    pub retries: u32,
    /// The wait before the first try again; it is doubled for each try after it, unless the
    /// service says how long to wait.
    pub first_wait: Duration,
    /// Also sent again when the service fails within itself, 500 and the other errors of
    /// 5xx, as some do now and then; not only when it is busy or briefly away.
    pub on_server_error: bool,
    /// At most this long for a request with all its tries: then the last answer or error
    /// stands. None: as long as the tries take.
    pub give_up: Option<Duration>,
    /// The least time between two requests.
    pub gap: Duration,
    last: Option<Instant>,
    stopped: &'a dyn Fn() -> bool,
    /// How many requests were sent again, for the log.
    pub resent: u32,
    /// A file each request is written to, when asked for.
    pub log: Option<&'a RequestLog>,
}

/// What the log of requests says of one request.
#[derive(Debug, Clone, Copy, Default)]
pub struct Logged<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub status: &'a str,
    pub bytes: Option<usize>,
    pub took: Option<Duration>,
    pub note: &'a str,
    pub body: Option<&'a str>,
}

/// A text file with a line for each request: when, how, where, what came back and how
/// long it took. For documentation, and to see afterwards what was asked of a service.
pub struct RequestLog {
    file: Mutex<std::fs::File>,
}

impl RequestLog {
    /// Opens the file to add to, with a heading when it is new.
    pub fn open(path: &std::path::Path) -> Result<RequestLog> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| GbError(format!("Cannot create the folder {}: {}", dir.display(), e)))?;
        }
        let new = !path.exists();
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| GbError(format!("Cannot write the log of requests {}: {}", path.display(), e)))?;
        if new {
            use std::io::Write;
            let _ = writeln!(file, "time\tmethod\taddress\tstatus\tbytes\tmilliseconds\tnote\tbody");
        }
        Ok(RequestLog { file: Mutex::new(file) })
    }

    /// A line for one request. Tabs and line breaks in the body are written as \t and \n,
    /// so that each request stays one line. Keys and passwords in the address or the body,
    /// such as ?api_key=…, are taken out: the log lies beside the model, where others may see it.
    pub fn write(&self, l: &Logged) {
        use std::io::Write;
        let Logged { method, url, status, bytes, took, note, body } = *l;
        let one = |s: &str| crate::bugreport::scrub(s).replace('\\', "\\\\").replace('\t', "\\t").replace('\r', "").replace('\n', "\\n");
        let line = format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
            method,
            one(url),
            status,
            bytes.map(|b| b.to_string()).unwrap_or_default(),
            took.map(|t| t.as_millis().to_string()).unwrap_or_default(),
            note,
            body.map(one).unwrap_or_default()
        );
        if let Ok(mut f) = self.file.lock() {
            let _ = writeln!(f, "{}", line);
        }
    }
}

static TOKENS: Mutex<Option<HashMap<String, (String, Instant)>>> = Mutex::new(None);

// ---------- Logging in in the browser (OAuth2 with PKCE) ----------

/// Known services to log in to, with where the browser goes and where tokens are fetched,
/// and the scope that gives a token to fetch new ones with.
pub const LOGIN_SERVICES: &[(&str, &str, &str, &str)] = &[
    ("ArcGIS Online", "https://www.arcgis.com/sharing/rest/oauth2/authorize", "https://www.arcgis.com/sharing/rest/oauth2/token", ""),
    (
        "Microsoft",
        "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        "https://login.microsoftonline.com/common/oauth2/v2.0/token",
        "offline_access",
    ),
    ("Google", "https://accounts.google.com/o/oauth2/v2/auth", "https://oauth2.googleapis.com/token", ""),
];

/// Keeps the access token of a token answer for the connection, and gives it and the
/// token to fetch new ones with, if the service gave one.
fn keep_token(c: &ApiConnection, body: &str) -> Result<(String, Option<String>)> {
    let v = json::parse(body).map_err(|_| GbError(format!("The answer with the token for {} is not JSON.", c.name)))?;
    let token = v.get("access_token").and_then(|t| t.as_str()).ok_or_else(|| GbError(format!("The answer for {} has no access_token.", c.name)))?.to_string();
    let life = v.get("expires_in").and_then(|e| e.as_f64().or_else(|| e.as_str().and_then(|s| s.parse().ok()))).unwrap_or(3600.0);
    if let Ok(mut g) = TOKENS.lock() {
        g.get_or_insert_with(HashMap::new).insert(c.name.clone(), (token.clone(), Instant::now() + Duration::from_secs_f64(life.max(1.0))));
    }
    let refresh = v.get("refresh_token").and_then(|t| t.as_str()).map(str::to_string);
    Ok((token, refresh))
}

/// Random letters and digits, as a verifier or a state.
fn random_text(n: usize) -> String {
    use ring::rand::SecureRandom;
    let mut bytes = vec![0u8; n];
    let _ = ring::rand::SystemRandom::new().fill(&mut bytes);
    const SET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    bytes.iter().map(|b| SET[*b as usize % SET.len()] as char).collect()
}

/// The challenge of PKCE for a verifier: its SHA-256, in base64 for addresses.
fn challenge(verifier: &str) -> String {
    use base64::Engine;
    let d = ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(d.as_ref())
}

/// Logs in to the service of a connection in the browser: `open` opens the address where
/// the user logs in, and the service sends the browser back to a port on this computer,
/// where Ographis waits at most `wait`. Gives the token to fetch new tokens with, to keep in
/// the connection, or nothing if the service gives none.
pub fn login_in_browser(
    backend: &dyn Backend,
    c: &ApiConnection,
    open: &dyn Fn(&str) -> std::result::Result<(), String>,
    wait: Duration,
) -> Result<Option<String>> {
    if c.authorize_url.trim().is_empty() || c.token_url.trim().is_empty() {
        return err("Write where the browser logs in and where tokens are fetched, or choose a known service.");
    }
    if c.user.trim().is_empty() {
        return err("Write the client id that the service gave when the application was registered.");
    }
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| GbError(format!("Cannot wait for the answer of the login: {}", e)))?;
    let port = listener.local_addr().map_err(|e| GbError(e.to_string()))?.port();
    let redirect = format!("http://127.0.0.1:{}/", port);
    let (verifier, state) = (random_text(64), random_text(24));
    let mut url = c.authorize_url.trim().to_string();
    for (k, v) in [
        ("response_type", "code".to_string()),
        ("client_id", c.user.trim().to_string()),
        ("redirect_uri", redirect.clone()),
        ("state", state.clone()),
        ("code_challenge", challenge(&verifier)),
        ("code_challenge_method", "S256".to_string()),
    ] {
        url = set_query(&url, k, &v);
    }
    if !c.scope.trim().is_empty() {
        url = set_query(&url, "scope", c.scope.trim());
    }
    if url.contains("accounts.google.com") {
        // Google gives a token to fetch new ones with only when asked so.
        url = set_query(&set_query(&url, "access_type", "offline"), "prompt", "consent");
    }
    open(&url).map_err(|e| GbError(format!("Cannot open the browser: {}", e)))?;
    // The browser comes back with the code, or with an error.
    listener.set_nonblocking(true).map_err(|e| GbError(e.to_string()))?;
    let until = Instant::now() + wait;
    let (mut stream, line) = loop {
        match listener.accept() {
            Ok((stream, _)) => {
                use std::io::BufRead;
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut reader = std::io::BufReader::new(stream.try_clone().map_err(|e| GbError(e.to_string()))?);
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                // A browser may ask for an icon first.
                if first.contains("favicon") {
                    continue;
                }
                break (stream, first);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() > until {
                    return err("No login came back from the browser in time. Try again.");
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return err(format!("The answer of the login could not be read: {}", e)),
        }
    };
    let query = line.split_whitespace().nth(1).and_then(|p| p.split_once('?')).map(|x| x.1.to_string()).unwrap_or_default();
    let value = |k: &str| -> Option<String> {
        query.split('&').find_map(|kv| {
            let (a, b) = kv.split_once('=')?;
            (a == k).then(|| decode(b))
        })
    };
    let ok = value("code").is_some() && value("state").as_deref() == Some(state.as_str());
    let page = if ok {
        "<html><body style='font-family:sans-serif'><h2>Logged in</h2><p>Ographis has the login. This page can be closed.</p></body></html>"
    } else {
        "<html><body style='font-family:sans-serif'><h2>Not logged in</h2><p>Go back to Ographis and try again.</p></body></html>"
    };
    {
        use std::io::Write;
        let _ =
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", page.len(), page);
    }
    if let Some(e) = value("error") {
        return err(format!("The service did not log in: {} {}", e, value("error_description").unwrap_or_default()));
    }
    if value("state").as_deref() != Some(state.as_str()) {
        return err("The answer of the login was not the one asked for, so it is not used.");
    }
    let code = value("code").ok_or_else(|| GbError("The service sent no code back.".into()))?;
    let mut form = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&code_verifier={}",
        encode(&code),
        encode(&redirect),
        encode(c.user.trim()),
        encode(&verifier)
    );
    if !c.secret.trim().is_empty() {
        form.push_str(&format!("&client_secret={}", encode(c.secret.trim())));
    }
    let headers = vec![("Content-Type".to_string(), "application/x-www-form-urlencoded".to_string()), ("Accept".to_string(), "application/json".to_string())];
    check_offline(c.token_url.trim())?;
    let a = backend.http_send("POST", c.token_url.trim(), &headers, Some(&form), 30)?;
    if a.status >= 400 {
        return err(format!(
            "The token could not be fetched after the login: the service answered {}. {}",
            a.status,
            a.body.chars().take(200).collect::<String>()
        ));
    }
    let (_, refresh) = keep_token(c, &a.body)?;
    Ok(refresh)
}

/// A part of an address with %xx and + turned back into what they stand for.
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => match u8::from_str_radix(&s[i + 1..i + 3], 16) {
                Ok(b) => {
                    out.push(b);
                    i += 3;
                    continue;
                }
                Err(_) => out.push(b'%'),
            },
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------- Running offline ----------

static OFFLINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Runs from now on with no request leaving the computer, or as usual again.
pub fn set_offline(on: bool) {
    OFFLINE.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// Whether runs are offline: no request leaves the computer.
pub fn offline() -> bool {
    OFFLINE.load(std::sync::atomic::Ordering::SeqCst)
}

/// The host a path, address or connection reaches beyond this computer, if it does: a web
/// address, a file on the web as GDAL reads it (/vsicurl/, /vsis3/ and the like), a web
/// service (WMS:, WFS:) or a database on another computer (PG:, MSSQL:).
pub fn leaves_computer(source: &str) -> Option<String> {
    let s = source.trim();
    let lower = s.to_lowercase();
    let local = |h: &str| {
        let h = h.trim().trim_matches(|c| c == '\'' || c == '"' || c == '[' || c == ']').to_lowercase();
        h.is_empty() || h == "localhost" || h == "::1" || h.starts_with("127.") || h == "." || h == "(local)" || h.starts_with("/")
    };
    if let Some(at) = lower.find("://").filter(|_| lower.contains("http://") || lower.contains("https://")) {
        let rest = &s[at + 3..];
        let host = rest.split(['/', '?', '#', ' ', '\'', '"']).next().unwrap_or("");
        let host = host.rsplit('@').next().unwrap_or(host);
        let host = host.split(':').next().unwrap_or(host);
        return (!local(host)).then(|| host.to_lowercase());
    }
    for (prefix, host) in [
        ("/vsis3/", "s3.amazonaws.com"),
        ("/vsigs/", "storage.googleapis.com"),
        ("/vsiaz/", "blob.core.windows.net"),
        ("/vsiadls/", "dfs.core.windows.net"),
        ("/vsioss/", "aliyuncs.com"),
        ("/vsiswift/", "swift"),
    ] {
        if lower.contains(prefix) {
            return Some(host.to_string());
        }
    }
    let value = |key: &str| -> Option<String> {
        let at = lower.find(key)? + key.len();
        let rest = &s[at..];
        let v: String = if let Some(stripped) = rest.strip_prefix('\'') {
            stripped.split('\'').next().unwrap_or("").to_string()
        } else {
            rest.split([' ', ';']).next().unwrap_or("").to_string()
        };
        Some(v)
    };
    if lower.starts_with("pg:") || lower.starts_with("postgresql:") {
        let host = value("host=").unwrap_or_default();
        return (!local(&host)).then(|| host.to_lowercase());
    }
    if lower.starts_with("mssql:") {
        let server = value("server=").unwrap_or_default();
        let host = server.split([',', '\\']).next().unwrap_or("").to_string();
        return (!local(&host)).then(|| host.to_lowercase());
    }
    None
}

/// Refuses what would leave the computer while running offline.
pub fn check_offline(source: &str) -> Result<()> {
    if offline() {
        if let Some(host) = leaves_computer(source) {
            return err(format!("Running offline: nothing is sent to {}. Turn off Run offline in the Model menu to reach it.", host));
        }
    }
    Ok(())
}

impl<'a> Client<'a> {
    pub fn new(backend: &'a dyn Backend, auth: Option<ApiConnection>, stopped: &'a dyn Fn() -> bool) -> Self {
        Client {
            backend,
            auth,
            timeout_s: 30,
            retries: 3,
            first_wait: Duration::from_secs(1),
            on_server_error: true,
            give_up: None,
            gap: Duration::ZERO,
            last: None,
            stopped,
            resent: 0,
            log: None,
        }
    }

    /// At most this many requests a second. 0 or less is as fast as the service answers.
    pub fn per_second(mut self, n: f64) -> Self {
        self.gap = if n > 0.0 { Duration::from_secs_f64(1.0 / n) } else { Duration::ZERO };
        self
    }

    /// Hides the secrets of the connection in a text, such as an error with the address.
    pub fn hide(&self, text: &str) -> String {
        match &self.auth {
            Some(a) if a.secret.len() >= 4 => text.replace(&a.secret, "•••"),
            _ => text.to_string(),
        }
    }

    /// Sends a request, with the connection, and sends it again when the service is busy.
    /// An answer with any status is Ok; an error is when no answer came at all.
    pub fn send(&mut self, method: &str, url: &str, headers: &[(String, String)], body: Option<&str>) -> Result<HttpAnswer> {
        let mut tried_token = false;
        let mut attempt = 0u32;
        let began_all = Instant::now();
        // Whether there is time for a wait and another try, within the time given.
        let give_up = self.give_up;
        let in_time = |wait: Duration| give_up.is_none_or(|g| began_all.elapsed() + wait <= g);
        loop {
            let (u, h, b) = self.prepare(url, headers, body)?;
            check_offline(&u)?;
            self.wait_turn();
            let began = Instant::now();
            let answer = match self.auth.as_ref().filter(|c| !c.certificate.trim().is_empty()) {
                Some(c) => {
                    self.backend.http_send_with_certificate(method, &u, &h, b.as_deref(), self.timeout_s, (c.certificate.trim(), &c.certificate_password))
                }
                None => self.backend.http_send(method, &u, &h, b.as_deref(), self.timeout_s),
            };
            if let Some(log) = self.log {
                // As sent, with the secrets of the connection hidden.
                let note = if attempt > 0 { format!("sent again, try {}", attempt + 1) } else { String::new() };
                let body = b.as_deref().map(|b| self.hide(b));
                let (url, took) = (self.hide(&u), Some(began.elapsed()));
                let line = Logged { method, url: &url, took, note: &note, body: body.as_deref(), ..Default::default() };
                match &answer {
                    Ok(a) => {
                        let status = a.status.to_string();
                        log.write(&Logged { status: &status, bytes: Some(a.body.len()), ..line });
                    }
                    Err(e) => {
                        let why = self.hide(&e.0);
                        log.write(&Logged { status: "no answer", note: &why, ..line });
                    }
                }
            }
            match answer {
                // A token that has run out is fetched again, once.
                Ok(a)
                    if a.status == 401
                        && !tried_token
                        && self.auth.as_ref().is_some_and(|c| matches!(c.auth.as_str(), "oauth2" | "oauth2_browser" | "google")) =>
                {
                    tried_token = true;
                    forget_token(self.auth.as_ref().expect("checked"));
                }
                Ok(a)
                    if (matches!(a.status, 429 | 502 | 503 | 504) || (self.on_server_error && (500..600).contains(&a.status)))
                        && attempt < self.retries
                        && in_time(retry_after(&a).unwrap_or_else(|| backoff(self.first_wait, attempt + 1))) =>
                {
                    attempt += 1;
                    self.resent += 1;
                    let wait = retry_after(&a).unwrap_or_else(|| backoff(self.first_wait, attempt));
                    self.sleep(wait)?;
                }
                Ok(a) => return Ok(a),
                Err(e)
                    if attempt < self.retries
                        && !(self.stopped)()
                        && (e.0.starts_with("Cannot reach") || e.0.starts_with("No answer"))
                        && in_time(backoff(self.first_wait, attempt + 1)) =>
                {
                    attempt += 1;
                    self.resent += 1;
                    self.sleep(backoff(self.first_wait, attempt))?;
                }
                Err(e) => return Err(GbError(self.hide(&e.0))),
            }
        }
    }

    /// The address and the headers with the connection put in, for those who send the
    /// request themselves, such as GDAL reading a web service.
    pub fn prepared(&mut self, url: &str) -> Result<(String, Vec<(String, String)>)> {
        let (u, h, _) = self.prepare(url, &[], None)?;
        Ok((u, h))
    }

    /// The address, headers and body with the connection put in.
    fn prepare(&mut self, url: &str, headers: &[(String, String)], body: Option<&str>) -> Result<Prepared> {
        let mut h: Vec<(String, String)> = headers.to_vec();
        let Some(c) = self.auth.clone() else {
            if url.contains("{{key}}") || body.is_some_and(|b| b.contains("{{key}}")) {
                return err("{{key}} is written, but no API connection is chosen. Choose the connection with the key.");
            }
            return Ok((url.to_string(), h, body.map(|b| b.to_string())));
        };
        let base = c.base_url.trim();
        if !base.is_empty() && !url.trim().starts_with(base) {
            return err(format!("The API connection {} is for addresses that begin with {}, so it is not sent to {}.", c.name, base, self.hide(url)));
        }
        let key = match c.auth.as_str() {
            "oauth2" => self.token(&c)?,
            "oauth2_browser" => self.refreshed_token(&c)?,
            "google" => self.google_token(&c)?,
            _ => c.key().to_string(),
        };
        let mut u = url.replace("{{key}}", &encode(&key));
        let b = body.map(|b| b.replace("{{key}}", &key));
        let param = c.param.trim();
        match c.auth.as_str() {
            "key_header" => h.push((if param.is_empty() { "X-Api-Key".into() } else { param.to_string() }, key)),
            "key_query" => u = set_query(&u, if param.is_empty() { "key" } else { param }, &key),
            "bearer" | "oauth2" | "oauth2_browser" | "google" => h.push(("Authorization".into(), format!("Bearer {}", key))),
            "basic" => h.push(("Authorization".into(), format!("Basic {}", base64(&format!("{}:{}", c.user, c.secret))))),
            _ => {}
        }
        Ok((u, h, b))
    }

    /// A token for a connection logged in in the browser: kept while it lasts, then fetched
    /// again with what the login gave.
    fn refreshed_token(&mut self, c: &ApiConnection) -> Result<String> {
        if let Some((t, until)) = TOKENS.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&c.name).cloned())) {
            if Instant::now() + Duration::from_secs(60) < until {
                return Ok(t);
            }
        }
        if c.refresh.trim().is_empty() {
            return err(format!("The API connection {} is not logged in. Log in under Edit → Settings → API connections.", c.name));
        }
        let mut form = format!("grant_type=refresh_token&refresh_token={}&client_id={}", encode(c.refresh.trim()), encode(c.user.trim()));
        if !c.secret.trim().is_empty() {
            form.push_str(&format!("&client_secret={}", encode(c.secret.trim())));
        }
        self.wait_turn();
        let headers =
            vec![("Content-Type".to_string(), "application/x-www-form-urlencoded".to_string()), ("Accept".to_string(), "application/json".to_string())];
        let a = self.backend.http_send("POST", c.token_url.trim(), &headers, Some(&form), self.timeout_s).map_err(|e| GbError(self.hide(&e.0)))?;
        if a.status >= 400 {
            return err(format!(
                "The login of {} has run out or was taken back: the service answered {}. Log in again under Edit → Settings → API connections.",
                c.name, a.status
            ));
        }
        let (token, _) = keep_token(c, &a.body)?;
        Ok(token)
    }

    /// A token for an OAuth2 connection, fetched again a minute before it runs out.
    fn token(&mut self, c: &ApiConnection) -> Result<String> {
        if let Some((t, until)) = TOKENS.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&c.name).cloned())) {
            if Instant::now() + Duration::from_secs(60) < until {
                return Ok(t);
            }
        }
        if c.token_url.trim().is_empty() {
            return err(format!("The API connection {} has no address to fetch a token from.", c.name));
        }
        let mut form = String::from("grant_type=client_credentials");
        if !c.scope.trim().is_empty() {
            form.push_str(&format!("&scope={}", encode(c.scope.trim())));
        }
        // The client id and the secret as Basic, as OAuth2 says first; services that do not
        // take them so get them in the form instead. Both at once some refuse, as Västtrafik.
        let basic = vec![
            ("Content-Type".to_string(), "application/x-www-form-urlencoded".to_string()),
            ("Authorization".to_string(), format!("Basic {}", base64(&format!("{}:{}", c.user, c.secret)))),
            ("Accept".to_string(), "application/json".to_string()),
        ];
        self.wait_turn();
        let mut a = self.backend.http_send("POST", c.token_url.trim(), &basic, Some(&form), self.timeout_s).map_err(|e| GbError(self.hide(&e.0)))?;
        if matches!(a.status, 400 | 401) {
            let in_form = format!("{}&client_id={}&client_secret={}", form, encode(&c.user), encode(&c.secret));
            let plain = vec![basic[0].clone(), basic[2].clone()];
            self.wait_turn();
            a = self.backend.http_send("POST", c.token_url.trim(), &plain, Some(&in_form), self.timeout_s).map_err(|e| GbError(self.hide(&e.0)))?;
        }
        if a.status >= 400 {
            return err(format!(
                "The token for {} could not be fetched: the server answered {}. Check the client id and the secret. {}",
                c.name,
                a.status,
                self.hide(&a.body.chars().take(200).collect::<String>())
            ));
        }
        let v = json::parse(&a.body).map_err(|_| GbError(format!("The answer with the token for {} is not JSON.", c.name)))?;
        let token =
            v.get("access_token").and_then(|t| t.as_str()).ok_or_else(|| GbError(format!("The answer for {} has no access_token.", c.name)))?.to_string();
        let life = v.get("expires_in").and_then(|e| e.as_f64().or_else(|| e.as_str().and_then(|s| s.parse().ok()))).unwrap_or(3600.0);
        if let Ok(mut g) = TOKENS.lock() {
            g.get_or_insert_with(HashMap::new).insert(c.name.clone(), (token.clone(), Instant::now() + Duration::from_secs_f64(life.max(1.0))));
        }
        Ok(token)
    }

    /// A token for a Google service account: a claim signed with its private key (RS256),
    /// exchanged for a token at Google, and kept until a minute before it runs out.
    fn google_token(&mut self, c: &ApiConnection) -> Result<String> {
        if let Some((t, until)) = TOKENS.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&c.name).cloned())) {
            if Instant::now() + Duration::from_secs(60) < until {
                return Ok(t);
            }
        }
        let key: serde_json::Value = serde_json::from_str(c.secret.trim()).map_err(|_| {
            GbError(format!("The API connection {} is to hold the key of a Google service account: the JSON file Google gives, pasted whole.", c.name))
        })?;
        let email = key["client_email"].as_str().ok_or_else(|| GbError(format!("The key of {} has no client_email.", c.name)))?;
        let pem = key["private_key"].as_str().ok_or_else(|| GbError(format!("The key of {} has no private_key.", c.name)))?;
        let token_uri = key["token_uri"].as_str().filter(|u| !u.is_empty()).unwrap_or("https://oauth2.googleapis.com/token").to_string();
        let scope = if c.scope.trim().is_empty() { "https://www.googleapis.com/auth/spreadsheets" } else { c.scope.trim() };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let claims = serde_json::json!({"iss": email, "scope": scope, "aud": token_uri, "iat": now, "exp": now + 3600});
        let jwt = sign_rs256(&claims, pem).map_err(|e| GbError(format!("The key of {} could not sign: {}", c.name, e)))?;
        let form = format!("grant_type={}&assertion={}", encode("urn:ietf:params:oauth:grant-type:jwt-bearer"), jwt);
        let headers = vec![("Content-Type".to_string(), "application/x-www-form-urlencoded".to_string())];
        self.wait_turn();
        let a = self.backend.http_send("POST", &token_uri, &headers, Some(&form), self.timeout_s).map_err(|e| GbError(self.hide(&e.0)))?;
        if a.status >= 400 {
            return err(format!(
                "The token for {} could not be fetched: Google answered {}. Check that the key is that of the service account, and not taken back. {}",
                c.name,
                a.status,
                a.body.chars().take(200).collect::<String>()
            ));
        }
        let v = json::parse(&a.body).map_err(|_| GbError(format!("The answer with the token for {} is not JSON.", c.name)))?;
        let token =
            v.get("access_token").and_then(|t| t.as_str()).ok_or_else(|| GbError(format!("The answer for {} has no access_token.", c.name)))?.to_string();
        let life = v.get("expires_in").and_then(|e| e.as_f64()).unwrap_or(3600.0);
        if let Ok(mut g) = TOKENS.lock() {
            g.get_or_insert_with(HashMap::new).insert(c.name.clone(), (token.clone(), Instant::now() + Duration::from_secs_f64(life.max(1.0))));
        }
        Ok(token)
    }

    fn wait_turn(&mut self) {
        if let Some(last) = self.last {
            let since = last.elapsed();
            if since < self.gap {
                std::thread::sleep(self.gap - since);
            }
        }
        self.last = Some(Instant::now());
    }

    fn sleep(&self, d: Duration) -> Result<()> {
        let until = Instant::now() + d.min(Duration::from_secs(120));
        while Instant::now() < until {
            if (self.stopped)() {
                return err(crate::model::STOPPED);
            }
            std::thread::sleep(Duration::from_millis(50).min(until.saturating_duration_since(Instant::now())));
        }
        Ok(())
    }

    /// Sends a request and follows its pages. `each` gets every page as it comes, with its
    /// number from 1, and says whether to go on. Pages stop when there is no next one, a
    /// page has no items or fewer than a full page, an answer is not a success, or at
    /// `most` pages.
    #[allow(clippy::too_many_arguments)]
    pub fn pages(
        &mut self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<&str>,
        paging: &Paging,
        most: usize,
        each: &mut dyn FnMut(usize, &str, &HttpAnswer) -> bool,
    ) -> Result<usize> {
        // A parameter of the page goes where it is written as {{name}} in the body, such as
        // skip="{{skip}}" in the XML that Trafikverket takes; otherwise in the address.
        let in_body = |name: &str| !name.is_empty() && body.is_some_and(|b| b.contains(&format!("{{{{{}}}}}", name)));
        let put = |address: &str, sent: &Option<String>, name: &str, value: &str| -> (String, Option<String>) {
            if in_body(name) {
                (address.to_string(), sent.as_ref().map(|b| b.replace(&format!("{{{{{}}}}}", name), value)))
            } else {
                (set_query(address, name, value), sent.clone())
            }
        };
        let template = body.map(str::to_string);
        let (mut address, mut sent) = match paging {
            Paging::Offset { offset_param, limit_param, size, start, .. } => {
                let (u, b) = put(url, &template, offset_param, &start.to_string());
                if limit_param.is_empty() {
                    (u, b)
                } else {
                    put(&u, &b, limit_param, &size.to_string())
                }
            }
            Paging::Page { page_param, size_param, size, start, .. } => {
                let (u, b) = put(url, &template, page_param, &start.to_string());
                if size_param.is_empty() {
                    (u, b)
                } else {
                    put(&u, &b, size_param, &size.to_string())
                }
            }
            Paging::Cursor { size_param, size, .. } if !size_param.is_empty() => put(url, &template, size_param, &size.to_string()),
            _ => (url.to_string(), template.clone()),
        };
        // The next page from the address and body of the first, with the parameter of the
        // page set anew: the body is filled in again from the template each time.
        let again = |name: &str, value: &str, size_name: &str, size: u64, address: &str| -> (String, Option<String>) {
            let (u, b) = put(address, &template, name, value);
            if size_name.is_empty() || !in_body(size_name) {
                (u, b)
            } else {
                put(&u, &b, size_name, &size.to_string())
            }
        };
        let mut seen = std::collections::HashSet::new();
        let mut n = 0usize;
        loop {
            if (self.stopped)() {
                return err(crate::model::STOPPED);
            }
            n += 1;
            seen.insert((address.clone(), sent.clone()));
            let a = self.send(method, &address, headers, sent.as_deref())?;
            let fine = a.status < 400;
            if !each(n, &address, &a) || !fine || matches!(paging, Paging::None) || n >= most {
                return Ok(n);
            }
            let parsed = json::parse(&a.body).ok();
            let count = |items: &Option<Vec<Step>>| -> Option<usize> {
                let v = parsed.as_ref()?;
                let list = match items {
                    Some(p) => json::get(v, p)?,
                    None => v,
                };
                list.as_array().map(|l| l.len()).or_else(|| first_list(list).map(|l| l.len()))
            };
            let next = match paging {
                Paging::None => None,
                Paging::Next { path } => {
                    let from_body = match (path, &parsed) {
                        (Some(p), Some(v)) => json::get(v, p).and_then(|x| x.as_str()).map(|s| s.to_string()),
                        _ => None,
                    };
                    from_body.or_else(|| link_next(&a)).filter(|s| !s.trim().is_empty()).map(|s| (resolve(&address, s.trim()), sent.clone()))
                }
                Paging::Offset { offset_param, limit_param, size, start, items } => match count(items) {
                    Some(k) if k > 0 && (k as u64) >= *size => Some(again(offset_param, &(start + size * n as u64).to_string(), limit_param, *size, &address)),
                    _ => None,
                },
                Paging::Cursor { path, param, .. } => {
                    let value = parsed.as_ref().and_then(|v| json::get(v, path)).and_then(|x| match x {
                        serde_json::Value::String(s) => Some(s.trim().to_string()),
                        serde_json::Value::Number(n) => Some(n.to_string()),
                        _ => None,
                    });
                    value.filter(|s| !s.is_empty()).map(|s| (set_query(&address, param, &s), sent.clone()))
                }
                Paging::Page { page_param, size, size_param, start, items } => match count(items) {
                    Some(k) if k > 0 && (size_param.is_empty() || (k as u64) >= *size) => {
                        Some(again(page_param, &(start + n as u64).to_string(), size_param, *size, &address))
                    }
                    _ => None,
                },
            };
            match next {
                Some(next) if !seen.contains(&next) => (address, sent) = next,
                _ => return Ok(n),
            }
        }
    }
}

/// Tries a connection, as Test in the settings does: a connection that fetches a token fetches
/// a new one, and a request goes to its test address, or else to the address it is for. Ok
/// says what worked; Err says what went wrong, in words to show.
pub fn try_connection(backend: &dyn Backend, c: &ApiConnection) -> std::result::Result<String, String> {
    if c.auth.trim().is_empty() {
        return Err("Choose the kind of connection first.".into());
    }
    let stopped = || false;
    let mut client = Client::new(backend, Some(c.clone()), &stopped);
    client.retries = 0;
    client.timeout_s = 20;
    let mut said = Vec::new();
    if matches!(c.auth.as_str(), "oauth2" | "oauth2_browser" | "google") {
        forget_token(c);
        match c.auth.as_str() {
            "oauth2" => client.token(c).map_err(|e| e.0)?,
            "oauth2_browser" => client.refreshed_token(c).map_err(|e| e.0)?,
            _ => client.google_token(c).map_err(|e| e.0)?,
        };
        said.push("A token was fetched.".to_string());
    }
    let address = if c.test_url.trim().is_empty() { c.base_url.trim() } else { c.test_url.trim() };
    if !(address.starts_with("http://") || address.starts_with("https://")) {
        if said.is_empty() {
            return Err("Write a test address: an address of the service that answers when the key is right, such as one that lists something small.".into());
        }
        said.push("Write a test address to try a request too.".into());
        return Ok(said.join(" "));
    }
    let shown = client.hide(address);
    let a = client.send("GET", address, &[], None).map_err(|e| e.0)?;
    let text: String = a.body.chars().take(160).collect();
    let text = client.hide(text.trim());
    match a.status {
        200..=299 => {
            said.push(format!("{} answered {}.", shown, a.status));
            Ok(said.join(" "))
        }
        401 | 403 => Err(format!(
            "{} answered {}: the {} was not accepted, or does not give access to this address. {}",
            shown,
            a.status,
            match c.auth.as_str() {
                "basic" => "user or password",
                "oauth2" | "oauth2_browser" | "google" => "token",
                _ => "key",
            },
            text
        )
        .trim()
        .to_string()),
        404 => Err(format!("{} answered 404: there is nothing at that address. The connection may still be right; try another test address.", shown)),
        s => Err(format!("{} answered {}. {}", shown, s, text).trim().to_string()),
    }
}

fn forget_token(c: &ApiConnection) {
    if let Ok(mut g) = TOKENS.lock() {
        if let Some(m) = g.as_mut() {
            m.remove(&c.name);
        }
    }
}

/// The first list in an object, for a page whose items are not pointed out.
fn first_list(v: &serde_json::Value) -> Option<&Vec<serde_json::Value>> {
    v.as_object()?.values().find_map(|x| x.as_array())
}

/// How long to wait after a busy answer: Retry-After in seconds, if the service says.
fn retry_after(a: &HttpAnswer) -> Option<Duration> {
    let v = a.header("retry-after")?;
    v.trim().parse::<f64>().ok().map(|s| Duration::from_secs_f64(s.clamp(0.0, 120.0)))
}

/// 1, 2, 4, 8 … seconds, at most 30.
/// The wait before a try again: the first wait, doubled for each try after the first, at
/// most two minutes.
fn backoff(first: Duration, attempt: u32) -> Duration {
    (first * (1u32 << attempt.saturating_sub(1).min(10))).min(Duration::from_secs(120))
}

/// The settings of patience that tools calling the web have alike, for their lists of
/// settings: how long to wait for an answer, and when and how often to try again. Each
/// list names all five, in this order.
pub const P_TIMEOUT: crate::nodes::ParamSpec = crate::nodes::ParamSpec {
    key: "timeout",
    label: "Timeout in seconds",
    kind: crate::nodes::ParamKind::Text,
    default: "30",
    hint: "How long to wait for each answer",
};
pub const P_RETRIES: crate::nodes::ParamSpec = crate::nodes::ParamSpec {
    key: "retries",
    label: "Tries again",
    kind: crate::nodes::ParamKind::Text,
    default: "3",
    hint: "When the service is busy (429), briefly away (502, 503, 504), fails within itself (500, if chosen below) or cannot be reached. 0 tries once",
};
pub const P_RETRY_WAIT: crate::nodes::ParamSpec = crate::nodes::ParamSpec {
    key: "retry_wait",
    label: "First wait in seconds",
    kind: crate::nodes::ParamKind::Text,
    default: "1",
    hint: "Before the first try again, doubled for each try after it: 1, 2, 4… A service that says how long to wait (Retry-After) is waited for as it says",
};
pub const P_RETRY_500: crate::nodes::ParamSpec = crate::nodes::ParamSpec {
    key: "retry_500",
    label: "Also when the service fails (500)",
    kind: crate::nodes::ParamKind::Choice(crate::nodes::YES_NO),
    default: "true",
    hint: "Tries again also on 500 and the other server errors, which some services give now and then, such as SCB's",
};
pub const P_GIVE_UP: crate::nodes::ParamSpec = crate::nodes::ParamSpec {
    key: "give_up",
    label: "Give up after seconds",
    kind: crate::nodes::ParamKind::Text,
    default: "",
    hint: "At most this long for a request with all its tries: then the last answer or error stands. Empty: as long as the tries take",
};

/// The patience of a tool's settings, given to its client.
pub fn patience(p: &crate::nodes::P, c: &mut Client) -> Result<()> {
    let number = |key: &str, label: &str| -> Result<Option<f64>> {
        match p.get(key).filter(|t| !t.trim().is_empty()) {
            None => Ok(None),
            Some(t) => match t.trim().replace(',', ".").parse::<f64>() {
                Ok(v) if v >= 0.0 && v.is_finite() => Ok(Some(v)),
                _ => err(format!("{}: a number of 0 or more, not \"{}\".", label, t)),
            },
        }
    };
    if let Some(t) = number("timeout", "Timeout in seconds")? {
        c.timeout_s = (t.round() as u64).max(1);
    }
    if let Some(n) = number("retries", "Tries again")? {
        c.retries = (n.round() as u32).min(10);
    }
    if let Some(w) = number("retry_wait", "First wait in seconds")? {
        c.first_wait = Duration::from_secs_f64(w.min(120.0));
    }
    c.on_server_error = p.get("retry_500").is_none_or(|v| v == "true");
    c.give_up = number("give_up", "Give up after seconds")?.filter(|g| *g > 0.0).map(Duration::from_secs_f64);
    Ok(())
}

/// The address of the next page in a Link header: <https://…>; rel="next".
fn link_next(a: &HttpAnswer) -> Option<String> {
    let v = a.header("link")?;
    v.split(',').find(|part| part.split(';').skip(1).any(|p| p.trim().trim_start_matches("rel=").trim_matches('"') == "next")).and_then(|part| {
        let u = part.split(';').next()?.trim();
        Some(u.trim_start_matches('<').trim_end_matches('>').to_string())
    })
}

/// An address relative to another, as a next link may be.
pub fn resolve(base: &str, next: &str) -> String {
    if next.starts_with("http://") || next.starts_with("https://") {
        return next.to_string();
    }
    let scheme_end = base.find("://").map_or(0, |i| i + 3);
    if next.starts_with("//") {
        return format!("{}{}", &base[..scheme_end.saturating_sub(2)], next);
    }
    let host_end = base[scheme_end..].find('/').map_or(base.len(), |i| scheme_end + i);
    if next.starts_with('/') {
        return format!("{}{}", &base[..host_end], next);
    }
    if next.starts_with('?') {
        return format!("{}{}", base.split('?').next().unwrap_or(base), next);
    }
    let path = base.split('?').next().unwrap_or(base);
    let dir = path.rfind('/').filter(|i| *i >= host_end).map_or(path.len(), |i| i + 1);
    format!("{}{}", &path[..dir.max(host_end)], if dir <= host_end { format!("/{}", next) } else { next.to_string() })
}

/// The address with a parameter set, replaced if it is there.
pub fn set_query(url: &str, name: &str, value: &str) -> String {
    let (path, frag) = match url.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (url, None),
    };
    let (base, query) = path.split_once('?').unwrap_or((path, ""));
    let mut parts: Vec<String> = query.split('&').filter(|q| !q.is_empty()).map(|q| q.to_string()).collect();
    let pair = format!("{}={}", name, encode(value));
    match parts.iter().position(|q| q.split('=').next() == Some(name)) {
        Some(i) => parts[i] = pair,
        None => parts.push(pair),
    }
    let mut out = format!("{}?{}", base, parts.join("&"));
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    out
}

/// Text made safe for an address: letters, digits and -_.~ stay, the rest is %XX.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn base64(s: &str) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let b = s.as_bytes();
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                out.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Reads the paging settings of a node: paging, next_path, items_path, page_param,
/// size_param, page_size and start.
pub fn paging_of(get: &dyn Fn(&str) -> Option<String>) -> Result<Paging> {
    let path = |k: &str| -> Result<Option<Vec<Step>>> {
        match get(k).filter(|s| !s.trim().is_empty()) {
            Some(p) => Ok(Some(json::parse_path(&p)?)),
            None => Ok(None),
        }
    };
    let num = |k: &str, d: u64| -> Result<u64> {
        match get(k).filter(|s| !s.trim().is_empty()) {
            None => Ok(d),
            Some(s) => s.trim().parse().map_err(|_| GbError(format!("\"{}\" is not a whole number.", s))),
        }
    };
    let text = |k: &str, d: &str| get(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| d.to_string());
    Ok(match get("paging").as_deref() {
        Some("next") => Paging::Next { path: path("next_path")? },
        Some("offset") => Paging::Offset {
            offset_param: text("page_param", "offset"),
            limit_param: get("size_param").map(|s| s.trim().to_string()).unwrap_or_else(|| "limit".into()),
            size: num("page_size", 100)?.max(1),
            start: num("start", 0)?,
            items: path("items_path")?,
        },
        Some("cursor") => Paging::Cursor {
            path: path("cursor_path")?.ok_or_else(|| GbError("Write where the cursor is in the answer, such as nextCursorId, under Cursor at.".into()))?,
            param: text("page_param", "cursor"),
            size_param: get("size_param").map(|s| s.trim().to_string()).unwrap_or_default(),
            size: num("page_size", 100)?.max(1),
        },
        Some("page") => Paging::Page {
            page_param: text("page_param", "page"),
            size_param: get("size_param").map(|s| s.trim().to_string()).unwrap_or_default(),
            size: num("page_size", 100)?.max(1),
            start: num("start", 1)?,
            items: path("items_path")?,
        },
        _ => Paging::None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_taken_out_of_the_log_of_requests() {
        let path = std::env::temp_dir().join(format!("og-requests-{}.log", std::process::id()));
        let log = RequestLog::open(&path).unwrap();
        log.write(&Logged {
            method: "GET",
            url: "https://api.example.se/v1/data?q=a&api_key=abc123secret&page=2",
            status: "200",
            body: Some("token=xyz789secret"),
            ..Default::default()
        });
        drop(log);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("abc123secret") && !text.contains("xyz789secret"), "{}", text);
        assert!(text.contains("api_key=(taken out)&page=2"), "{}", text);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn addresses_are_built_and_followed() {
        assert_eq!(set_query("https://a.se/x?offset=0&limit=10", "offset", "20"), "https://a.se/x?offset=20&limit=10");
        assert_eq!(set_query("https://a.se/x", "q", "Borås kommun"), "https://a.se/x?q=Bor%C3%A5s%20kommun");
        assert_eq!(resolve("https://a.se/v2/kpi?page=1", "https://b.se/n"), "https://b.se/n");
        assert_eq!(resolve("https://a.se/v2/kpi?page=1", "/v2/kpi?page=2"), "https://a.se/v2/kpi?page=2");
        assert_eq!(resolve("https://a.se/v2/kpi?page=1", "?page=2"), "https://a.se/v2/kpi?page=2");
        assert_eq!(resolve("https://a.se/v2/kpi", "items?p=2"), "https://a.se/v2/items?p=2");
        assert_eq!(base64("Aladdin:open sesame"), "QWxhZGRpbjpvcGVuIHNlc2FtZQ==");
        assert_eq!(base64("ab"), "YWI=");
        let a = HttpAnswer {
            status: 200,
            body: String::new(),
            headers: vec![("Link".into(), r#"<https://a.se/p?page=1>; rel="prev", <https://a.se/p?page=3>; rel="next""#.into())],
        };
        assert_eq!(link_next(&a).as_deref(), Some("https://a.se/p?page=3"));
        assert_eq!(backoff(Duration::from_secs(1), 1), Duration::from_secs(1));
        assert_eq!(backoff(Duration::from_secs(1), 3), Duration::from_secs(4));
        assert_eq!(backoff(Duration::from_millis(500), 2), Duration::from_secs(1));
        assert_eq!(backoff(Duration::from_secs(10), 9), Duration::from_secs(120));
    }

    #[test]
    fn what_leaves_the_computer_is_told() {
        assert_eq!(leaves_computer("https://api.lantmateriet.se/x?y=1").as_deref(), Some("api.lantmateriet.se"));
        assert_eq!(leaves_computer("/vsicurl/https://data.example.org:8080/a.tif").as_deref(), Some("data.example.org"));
        assert_eq!(leaves_computer("WFS:https://user@karta.se/wfs").as_deref(), Some("karta.se"));
        assert_eq!(leaves_computer("/vsis3/bucket/a.laz").as_deref(), Some("s3.amazonaws.com"));
        assert_eq!(leaves_computer("PG:host='db.vgr.se' port='5432' dbname='gis'").as_deref(), Some("db.vgr.se"));
        assert_eq!(leaves_computer("PG:host=localhost dbname=gis"), None);
        assert_eq!(leaves_computer("PG:dbname=gis"), None, "a local socket");
        assert_eq!(leaves_computer("MSSQL:server=sql01,14330;database=GIS").as_deref(), Some("sql01"));
        assert_eq!(leaves_computer("MSSQL:server=.\\SQLEXPRESS;database=GIS"), None);
        assert_eq!(leaves_computer("http://127.0.0.1:8000/a"), None);
        assert_eq!(leaves_computer("C:\\Dev\\data.gpkg"), None);
        assert_eq!(leaves_computer("data/roads.shp"), None);
    }
}

#[cfg(test)]
mod service_tests {
    use crate::nodes::service_name;

    #[test]
    fn addresses_tell_what_service_they_are() {
        let s = |u: &str| service_name(u, None).map(|n| n.split(':').next().unwrap().to_string());
        assert_eq!(s("https://api.lantmateriet.se/ogc-features/v1/collections/byggnad/items").as_deref(), Some("OAPIF"));
        assert_eq!(s("https://geodata.skogsstyrelsen.se/arcgis/rest/services/Publikt/Nyckelbiotoper/MapServer/0").as_deref(), Some("ARCGIS"));
        assert_eq!(
            s("https://ext-geodata.lansstyrelsen.se/arcgis/services/x/MapServer/WFSServer?service=WFS").as_deref(),
            Some("ARCGIS"),
            "the ArcGIS path decides"
        );
        assert_eq!(s("https://karta.example.se/geoserver/wfs?service=WFS&request=GetCapabilities").as_deref(), Some("WFS"));
        assert_eq!(s("https://karta.example.se/geoserver/wfs?service=WFS&request=GetFeature&outputFormat=application/json"), None);
        assert_eq!(s("https://example.se/data/kommuner.geojson"), None);
        assert_eq!(service_name("https://example.se/x/collections/a/items", Some("file")), None);
    }
}

/// A JSON Web Token of these claims, signed with RS256 by a private key in PEM (PKCS #8), as
/// Google gives the key of a service account.
pub fn sign_rs256(claims: &serde_json::Value, pem: &str) -> std::result::Result<String, String> {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let body: String = pem.lines().filter(|l| !l.starts_with("-----")).map(str::trim).collect();
    let der = base64::engine::general_purpose::STANDARD.decode(body.as_bytes()).map_err(|_| "the private key is not PEM".to_string())?;
    let pair = ring::signature::RsaKeyPair::from_pkcs8(&der).map_err(|e| format!("the private key is not an RSA key in PKCS #8 ({})", e))?;
    let input = format!("{}.{}", b64.encode(br#"{"alg":"RS256","typ":"JWT"}"#), b64.encode(claims.to_string()));
    let mut sig = vec![0u8; pair.public().modulus_len()];
    pair.sign(&ring::signature::RSA_PKCS1_SHA256, &ring::rand::SystemRandom::new(), input.as_bytes(), &mut sig).map_err(|_| "it could not sign".to_string())?;
    Ok(format!("{}.{}", input, b64.encode(sig)))
}

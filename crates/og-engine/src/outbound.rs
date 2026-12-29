//! What leaves the computer when a model runs: the hosts each node sends requests to or
//! reads from, found in its settings before anything is sent. Addresses built from the data
//! are named as such, as their hosts are known only when the model runs.

use crate::nodes::{node_type, ParamKind};
use crate::run::Workspace;
use crate::web::leaves_computer;

/// One place a node reaches beyond the computer.
#[derive(Debug, Clone, PartialEq)]
pub struct Destination {
    /// The id of the node.
    pub node: String,
    /// Its name as shown on the canvas.
    pub name: String,
    /// The host, such as api.lantmateriet.se, or what the address is built from.
    pub host: String,
    /// Why, such as "the address" or "the API connection Lantmäteriet".
    pub what: String,
}

/// Settings that hold a web address without anything being sent there: the address the
/// folder of AR on the table will have, which goes into its QR code.
const ONLY_NAMED: &[&str] = &["ar_address"];

/// Hosts a tool reaches by itself, whatever its settings say.
fn built_in(kind: &str, p: &dyn Fn(&str) -> Option<String>) -> Vec<(&'static str, &'static str)> {
    match kind {
        "PlaceFetcher" => vec![("copernicus-dem-30m.s3.amazonaws.com", "the heights"), ("earth-search.aws.element84.com", "the pictures from above")],
        "GeodataFetcher" => vec![("api.lantmateriet.se", "the catalogue and the files"), ("apimanager.lantmateriet.se", "the login")],
        "OvertureDownloader" => vec![("stac.overturemaps.org", "the catalogue"), ("overturemaps-us-west-2.s3.amazonaws.com", "the files")],
        "MapRenderer" if p("background").as_deref() == Some("map") => match p("basemap").as_deref() {
            Some("own") => Vec::new(),
            Some("openfreemap") => vec![("tiles.openfreemap.org", "the background map")],
            _ => vec![("tile.openstreetmap.org", "the background map")],
        },
        _ => Vec::new(),
    }
}

/// The places beyond the computer that a model reaches, node by node, in the order of the
/// nodes. Disabled nodes are left out, as they do not run.
pub fn of(ws: &Workspace) -> Vec<Destination> {
    let settings = crate::settings::current().ok();
    ws.nodes.iter().flat_map(|n| of_node(n, settings.as_ref())).collect()
}

/// The places beyond the computer that one node reaches; none for a disabled node. The
/// settings name the hosts of database and API connections.
pub fn of_node(n: &crate::run::Node, settings: Option<&crate::settings::Settings>) -> Vec<Destination> {
    let mut out: Vec<Destination> = Vec::new();
    {
        if n.disabled {
            return out;
        }
        let Some(t) = node_type(&n.kind) else { return out };
        let mut add = |host: String, what: String| {
            if !out.iter().any(|d| d.node == n.id && d.host == host) {
                out.push(Destination { node: n.id.clone(), name: n.label().to_string(), host, what });
            }
        };
        let value = |key: &str| -> Option<String> {
            match n.params.get(key) {
                Some(serde_json::Value::String(s)) => Some(s.clone()),
                Some(serde_json::Value::Null) | None => t.params.iter().find(|s| s.key == key).map(|s| s.default.to_string()).filter(|d| !d.is_empty()),
                Some(other) => Some(other.to_string()),
            }
        };
        for spec in t.params {
            let Some(v) = value(spec.key) else { continue };
            if v.trim().is_empty() || ONLY_NAMED.contains(&spec.key) {
                continue;
            }
            match spec.kind {
                ParamKind::ApiConnection => {
                    if let Some(c) = settings.and_then(|s| s.apis.iter().find(|c| c.name.trim() == v.trim())) {
                        for (url, why) in [(&c.token_url, "the token of"), (&c.base_url, "the key of")] {
                            if let Some(h) = leaves_computer(url) {
                                add(h, format!("{} the API connection {}", why, c.name));
                            }
                        }
                    }
                }
                ParamKind::Connection => {
                    if let Some(c) = settings.and_then(|s| s.connections.iter().find(|c| c.name.trim() == v.trim())) {
                        let local = matches!(c.host.trim().to_lowercase().as_str(), "" | "localhost" | "127.0.0.1" | "::1" | "." | "(local)");
                        if !local {
                            add(c.host.trim().to_lowercase(), format!("the database of the connection {}", c.name));
                        }
                    }
                }
                _ => {
                    // Every web address in the setting, also inside an expression or a list.
                    let mut rest = v.as_str();
                    let mut found = false;
                    while let Some(at) = rest.find("http").or_else(|| rest.find("/vsi")) {
                        let piece = &rest[at..];
                        if let Some(h) = leaves_computer(piece) {
                            add(h, spec.label.to_lowercase());
                            found = true;
                        }
                        rest = &rest[at + 4..];
                    }
                    if !found {
                        if let Some(h) = leaves_computer(&v) {
                            add(h, spec.label.to_lowercase());
                            found = true;
                        }
                    }
                    // An address that comes from the data: an expression without one written.
                    if !found && spec.key == "url" && matches!(spec.kind, ParamKind::Expression(_)) {
                        add(format!("addresses from {}", v.trim()), "the address, built from the data as the model runs".into());
                    }
                }
            }
        }
        for (host, what) in built_in(&n.kind, &value) {
            add(host.to_string(), what.to_string());
        }
    }
    out
}

/// The hosts alone, each once, in the order they are first reached.
pub fn hosts(list: &[Destination]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for d in list {
        if !out.contains(&d.host) {
            out.push(d.host.clone());
        }
    }
    out
}

/// What a model has kept of what went to and came from the web, and of its runs, that can
/// be cleared: the answers kept in http-cache beside it, the files every request was written
/// to, and the history of its runs. Only what is there, with its size in bytes.
pub fn kept(model: &std::path::Path, ws: &Workspace) -> Vec<(std::path::PathBuf, &'static str, u64)> {
    let base = model.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
    let mut out: Vec<(std::path::PathBuf, &'static str, u64)> = Vec::new();
    let mut add = |path: std::path::PathBuf, what: &'static str| {
        if path.exists() && !out.iter().any(|o| o.0 == path) {
            let size = size_of(&path);
            out.push((path, what, size));
        }
    };
    add(base.join("http-cache"), "answers kept from the web");
    for n in &ws.nodes {
        if let Some(serde_json::Value::String(log)) = n.params.get("log") {
            if !log.trim().is_empty() {
                let p = std::path::Path::new(log.trim());
                add(if p.is_absolute() { p.to_path_buf() } else { base.join(p) }, "the log of requests");
            }
        }
    }
    add(crate::history::runs_dir(model), "the history of runs");
    out
}

/// The size of a file, or of all in a folder, in bytes.
fn size_of(path: &std::path::Path) -> u64 {
    match std::fs::metadata(path) {
        Ok(m) if m.is_file() => m.len(),
        Ok(m) if m.is_dir() => std::fs::read_dir(path).map_or(0, |d| d.flatten().map(|e| size_of(&e.path())).sum()),
        _ => 0,
    }
}

/// Clears what kept() found: files and folders are deleted. Gives what could not be.
pub fn clear(paths: &[std::path::PathBuf]) -> Vec<String> {
    let mut failed = Vec::new();
    for p in paths {
        let done = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
        if let Err(e) = done {
            failed.push(format!("{}: {}", p.display(), e));
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hosts_of_a_model_are_found_in_its_settings() {
        let ws = Workspace::from_json(
            r#"{"nodes": [
            {"id": "local", "type": "Reader", "params": {"path": "data/roads.gpkg"}},
            {"id": "web", "type": "Reader", "params": {"path": "https://data.example.org/roads.fgb"}},
            {"id": "api", "type": "HttpCaller", "params": {"url": "'https://api.scb.se/x?y=' || code"}},
            {"id": "from_data", "type": "HttpCaller", "params": {"url": "link"}},
            {"id": "place", "type": "PlaceFetcher", "params": {"place": "Kinnekulle"}},
            {"id": "off", "type": "Reader", "disabled": true, "params": {"path": "https://hidden.example.org/a.fgb"}},
            {"id": "map", "type": "MapRenderer", "params": {"background": "map"}},
            {"id": "ar", "type": "Writer", "params": {"path": "out/house", "format": "ar", "ar_address": "https://name.github.io/house/"}}
        ]}"#,
        )
        .unwrap();
        let d = of(&ws);
        let at = |node: &str| d.iter().filter(|x| x.node == node).map(|x| x.host.as_str()).collect::<Vec<_>>();
        assert!(at("local").is_empty());
        assert_eq!(at("web"), ["data.example.org"]);
        assert_eq!(at("api"), ["api.scb.se"]);
        assert_eq!(at("from_data"), ["addresses from link"]);
        assert!(at("place").contains(&"nominatim.openstreetmap.org"), "the default finder of places: {:?}", at("place"));
        assert!(at("place").contains(&"copernicus-dem-30m.s3.amazonaws.com"));
        assert!(at("off").is_empty(), "a disabled node does not run");
        assert_eq!(at("map"), ["tile.openstreetmap.org"]);
        assert!(at("ar").is_empty(), "the address of AR on the table goes into a QR code, and nothing is sent there");
        assert!(hosts(&d).len() >= 6);
    }

    #[test]
    fn what_is_kept_of_the_web_and_the_runs_is_found_and_cleared() {
        let dir = std::env::temp_dir().join(format!("og-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("http-cache")).unwrap();
        std::fs::write(dir.join("http-cache").join("a.json"), "{}").unwrap();
        std::fs::write(dir.join("requests.log"), "time\n").unwrap();
        std::fs::create_dir_all(dir.join("m.runs")).unwrap();
        let model = dir.join("m.ographis");
        let ws = Workspace::from_json(r#"{"nodes": [{"id": "h", "type": "HttpCaller", "params": {"url": "https://a.se", "log": "requests.log"}}]}"#).unwrap();
        let k = kept(&model, &ws);
        assert_eq!(k.iter().map(|x| x.1).collect::<Vec<_>>(), ["answers kept from the web", "the log of requests", "the history of runs"]);
        assert_eq!(k[0].2, 2);
        assert!(clear(&k.iter().map(|x| x.0.clone()).collect::<Vec<_>>()).is_empty());
        assert!(kept(&model, &ws).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

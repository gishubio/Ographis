//! Calls picked from the description of a web API, as OpenAPI (and Swagger 2) writes it,
//! in JSON or YAML: each call with its method, address and parameters, to fill in HTTP
//! request with.

use crate::model::{err, GbError, Result};
use serde_json::Value as Json;

/// A parameter of a call.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    /// Where it goes: path, query or header.
    pub place: String,
    pub required: bool,
    pub description: String,
}

/// One call of the API.
#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub method: String,
    /// The path, such as /items/{id}.
    pub path: String,
    pub summary: String,
    pub params: Vec<Param>,
    /// What the body is, such as application/json, for a call that sends one.
    pub body_type: Option<String>,
    /// What the answer is, such as application/geo+json.
    pub answer_type: Option<String>,
}

/// What a description holds: its title, the address its calls start from, and the calls.
#[derive(Debug, Clone, PartialEq)]
pub struct Description {
    pub title: String,
    pub server: String,
    pub operations: Vec<Operation>,
}

/// Reads a description in JSON or YAML. `from` is the address or file it came from, for a
/// server written relative to it.
pub fn parse(text: &str, from: &str) -> Result<Description> {
    let doc: Json = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(v) => v,
        Err(_) => serde_yaml_ng::from_str(text).map_err(|e| GbError(format!("This is neither JSON nor YAML that can be read: {}", e)))?,
    };
    if doc.get("openapi").is_none() && doc.get("swagger").is_none() {
        return err("This is not a description of an API: it says neither openapi nor swagger at the top.");
    }
    let title = doc.pointer("/info/title").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let server = server_of(&doc, from);
    let mut operations = Vec::new();
    let Some(paths) = doc.get("paths").and_then(|p| p.as_object()) else { return err("The description has no paths, so no calls.") };
    for (path, item) in paths {
        // Parameters of the path apply to each of its calls.
        let shared = item.get("parameters").map(|p| params_of(&doc, p)).unwrap_or_default();
        for method in ["get", "post", "put", "patch", "delete"] {
            let Some(op) = item.get(method) else { continue };
            let mut params = shared.clone();
            for p in op.get("parameters").map(|p| params_of(&doc, p)).unwrap_or_default() {
                params.retain(|q| !(q.name == p.name && q.place == p.place));
                params.push(p);
            }
            // Swagger 2 writes the body as a parameter, and the types beside it.
            let body_param = params.iter().any(|p| p.place == "body");
            params.retain(|p| p.place != "body" && p.place != "formData");
            let body_type = op
                .pointer("/requestBody/content")
                .and_then(|c| c.as_object())
                .and_then(|c| c.keys().find(|k| k.contains("json")).or_else(|| c.keys().next()).cloned())
                .or_else(|| {
                    body_param.then(|| {
                        op.get("consumes")
                            .or_else(|| doc.get("consumes"))
                            .and_then(|c| c.get(0))
                            .and_then(|c| c.as_str())
                            .unwrap_or("application/json")
                            .to_string()
                    })
                });
            let answer_type = op
                .get("responses")
                .and_then(|r| r.as_object())
                .and_then(|r| r.iter().find(|(code, _)| code.starts_with('2')).map(|x| x.1))
                .and_then(|r| r.get("content"))
                .and_then(|c| c.as_object())
                .and_then(|c| c.keys().find(|k| k.contains("json")).or_else(|| c.keys().next()).cloned())
                .or_else(|| op.get("produces").or_else(|| doc.get("produces")).and_then(|c| c.get(0)).and_then(|c| c.as_str()).map(str::to_string));
            let summary =
                op.get("summary").or_else(|| op.get("operationId")).or_else(|| op.get("description")).and_then(|s| s.as_str()).unwrap_or("").trim().to_string();
            operations.push(Operation { method: method.to_uppercase(), path: path.clone(), summary, params, body_type, answer_type });
        }
    }
    if operations.is_empty() {
        return err("The description has no calls.");
    }
    Ok(Description { title, server, operations })
}

/// The address the calls start from: the first server of OpenAPI 3, or host and basePath of
/// Swagger 2, made whole by the address the description came from.
fn server_of(doc: &Json, from: &str) -> String {
    let origin = |u: &str| -> String {
        let after = u.find("://").map(|i| i + 3).unwrap_or(0);
        match u[after..].find('/') {
            Some(i) => u[..after + i].to_string(),
            None => u.to_string(),
        }
    };
    let web = from.starts_with("http://") || from.starts_with("https://");
    if let Some(url) = doc.pointer("/servers/0/url").and_then(|u| u.as_str()) {
        // Variables of the server take their defaults.
        let mut url = url.to_string();
        if let Some(vars) = doc.pointer("/servers/0/variables").and_then(|v| v.as_object()) {
            for (k, v) in vars {
                if let Some(d) = v.get("default").and_then(|d| d.as_str()) {
                    url = url.replace(&format!("{{{}}}", k), d);
                }
            }
        }
        let url = url.trim_end_matches('/').to_string();
        return if url.starts_with('/') && web { format!("{}{}", origin(from), url) } else { url };
    }
    if let Some(host) = doc.get("host").and_then(|h| h.as_str()) {
        let scheme = doc.pointer("/schemes/0").and_then(|s| s.as_str()).unwrap_or("https");
        let base = doc.get("basePath").and_then(|b| b.as_str()).unwrap_or("");
        return format!("{}://{}{}", scheme, host, base.trim_end_matches('/'));
    }
    if web {
        origin(from)
    } else {
        String::new()
    }
}

/// The parameters of a list, with those written as $ref looked up in the description.
fn params_of(doc: &Json, list: &Json) -> Vec<Param> {
    list.as_array()
        .map(|l| {
            l.iter()
                .filter_map(|p| {
                    let p = match p.get("$ref").and_then(|r| r.as_str()) {
                        Some(r) => doc.pointer(r.trim_start_matches('#'))?,
                        None => p,
                    };
                    let place = p.get("in")?.as_str()?.to_string();
                    Some(Param {
                        name: p.get("name")?.as_str()?.to_string(),
                        required: p.get("required").and_then(|r| r.as_bool()).unwrap_or(place == "path"),
                        description: p.get("description").and_then(|d| d.as_str()).unwrap_or("").trim().to_string(),
                        place,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The settings of HTTP request for a call: the address, with the parameters of the path
/// left as {name} to be filled in and those of the query that are needed written after ?,
/// the method, the content type and the headers. An address without {…} is plain;
/// otherwise it is an expression that puts the parts together, with the names of the
/// parameters as attributes.
pub fn settings_for(d: &Description, op: &Operation) -> Vec<(String, String)> {
    let mut url = format!("{}{}", d.server, op.path);
    let query: Vec<&Param> = op.params.iter().filter(|p| p.place == "query" && p.required).collect();
    for (k, p) in query.iter().enumerate() {
        url.push(if k == 0 && !url.contains('?') { '?' } else { '&' });
        url.push_str(&format!("{}={{{}}}", p.name, p.name));
    }
    let address = if url.contains('{') {
        // 'https://a.se/items/' || id || '?f=' || f
        let mut parts: Vec<String> = Vec::new();
        let mut rest = url.as_str();
        while let Some(open) = rest.find('{') {
            let Some(close) = rest[open..].find('}') else { break };
            if open > 0 {
                parts.push(format!("'{}'", rest[..open].replace('\'', "''")));
            }
            let name = &rest[open + 1..open + close];
            let plain = name.chars().all(|c| c.is_alphanumeric() || c == '_') && !name.chars().next().is_some_and(|c| c.is_ascii_digit());
            parts.push(if plain { name.to_string() } else { format!("\"{}\"", name) });
            rest = &rest[open + close + 1..];
        }
        if !rest.is_empty() {
            parts.push(format!("'{}'", rest.replace('\'', "''")));
        }
        parts.join(" || ")
    } else {
        url
    };
    let mut out = vec![("url".to_string(), address), ("method".to_string(), op.method.clone())];
    if let Some(t) = &op.body_type {
        out.push(("content_type".to_string(), t.clone()));
    }
    let mut headers: Vec<String> = Vec::new();
    if let Some(a) = &op.answer_type {
        headers.push(format!("Accept: {}", a));
    }
    for h in op.params.iter().filter(|p| p.place == "header" && p.required) {
        headers.push(format!("{}: ", h.name));
    }
    if !headers.is_empty() {
        out.push(("headers".to_string(), headers.join("; ")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPENAPI: &str = r#"
openapi: 3.0.0
info:
  title: Features of a city
servers:
  - url: /ogc/v1
paths:
  /collections/{collectionId}/items:
    parameters:
      - name: collectionId
        in: path
        required: true
    get:
      summary: The features of a collection
      parameters:
        - $ref: '#/components/parameters/limit'
        - name: f
          in: query
          required: true
      responses:
        '200':
          content:
            application/geo+json: {}
  /jobs:
    post:
      operationId: startJob
      requestBody:
        content:
          application/json: {}
      responses:
        '201':
          description: started
components:
  parameters:
    limit:
      name: limit
      in: query
"#;

    #[test]
    fn calls_are_read_and_filled_in() {
        let d = parse(OPENAPI, "https://karta.stad.se/ogc/v1/api").unwrap();
        assert_eq!(d.title, "Features of a city");
        assert_eq!(d.server, "https://karta.stad.se/ogc/v1");
        assert_eq!(d.operations.len(), 2);
        let items = &d.operations[0];
        assert_eq!((items.method.as_str(), items.summary.as_str()), ("GET", "The features of a collection"));
        assert_eq!(items.params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["collectionId", "limit", "f"]);
        let s = settings_for(&d, items);
        assert_eq!(s[0].1, "'https://karta.stad.se/ogc/v1/collections/' || collectionId || '/items?f=' || f");
        assert_eq!(s.iter().find(|x| x.0 == "headers").unwrap().1, "Accept: application/geo+json");
        let jobs = &d.operations[1];
        assert_eq!(jobs.summary, "startJob");
        let s = settings_for(&d, jobs);
        assert_eq!(s[0].1, "https://karta.stad.se/ogc/v1/jobs");
        assert_eq!(s[1].1, "POST");
        assert_eq!(s[2], ("content_type".into(), "application/json".into()));
        // Swagger 2, in JSON.
        let swagger = r#"{"swagger": "2.0", "host": "api.example.se", "basePath": "/v2", "schemes": ["https"],
            "paths": {"/kpi": {"get": {"summary": "Key figures", "produces": ["application/json"]}}}}"#;
        let d = parse(swagger, "kolada.json").unwrap();
        assert_eq!(settings_for(&d, &d.operations[0])[0].1, "https://api.example.se/v2/kpi");
        assert!(parse("{\"a\": 1}", "x").unwrap_err().0.contains("neither openapi nor swagger"));
    }
}

//! Run model: runs another model from this one, so that work can be split into models of
//! their own, each easy to follow, and run as a chain. By default this model waits until
//! the other has run; what comes after Run model runs after it. The lines of the other
//! model come in the log of this one, under the name of the other.

use super::*;
use crate::model::{err, fmt_count, Feature, Field, FieldType, GbError, Result, Table, Value};
use crate::run::{Level, Progress, RunOptions, Status, Workspace};
use std::cell::RefCell;
use std::path::PathBuf;

pub(super) const WAIT: &[(&str, &str)] = &[("true", "Wait until it has run, then go on"), ("false", "Start it and go on at once")];
pub(super) const ON_ERROR: &[(&str, &str)] = &[("stop", "Stop here too"), ("go", "Go on all the same")];

pub(super) const RUNNER_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "path",
        label: "Model",
        kind: ParamKind::FileOpen,
        default: "",
        hint: "The model to run, an .ographis file (or .json, as before 0.75). Paths in it start from its own folder",
    },
    ParamSpec {
        key: "wait",
        label: "This model",
        kind: ParamKind::Choice(WAIT),
        default: "true",
        hint: "Started without waiting, it runs by itself with og, and writes its log beside it",
    },
    ParamSpec {
        key: "variables",
        label: "Variables",
        kind: ParamKind::Text,
        default: "",
        hint: "Values for variables of the other model: year=2026; county=14. $(name) gives a variable of this model",
    },
    ParamSpec {
        key: "on_error",
        label: "If it fails",
        kind: ParamKind::Choice(ON_ERROR),
        default: "stop",
        hint: "Whether what comes after Run model runs when a node of the other model fails",
    },
];

thread_local! {
    /// The other models a run is inside, so that a model that runs itself, also by a
    /// detour, is caught rather than run without end.
    static RUNNING: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

pub(super) const DEEPEST: usize = 8;

pub(super) fn variables(text: &str) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for part in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once('=').ok_or_else(|| GbError(format!("\"{}\" is not a variable and a value. Write them as year=2026.", part)))?;
        let k = k.trim();
        if !crate::run::is_variable_name(k) {
            return err(format!("\"{}\" cannot be the name of a variable: letters, digits and _, not starting with a digit.", k));
        }
        out.push((k.to_string(), v.trim().to_string()));
    }
    Ok(out)
}

pub(super) fn run_model(p: &P, _inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let path = p.need("path", "Choose the model to run.")?;
    let file = ctx.resolve(&path);
    let full = file.canonicalize().map_err(|_| GbError(format!("The model {} is not there.", file.display())))?;
    let vars = variables(&p.get("variables").unwrap_or_default())?;
    let mut ws = Workspace::load(&full)?;
    let name = if ws.name.trim().is_empty() { full.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() } else { ws.name.clone() };
    for (k, v) in &vars {
        match ws.variables.iter_mut().find(|x| x.name == *k) {
            Some(x) => x.value = v.clone(),
            None => ctx.notes.warn(format!("{} has no variable {}; it is given to it all the same.", name, k)),
        }
        if !ws.variables.iter().any(|x| x.name == *k) {
            ws.variables.push(crate::run::Variable { name: k.clone(), value: v.clone(), ask: false });
        }
    }
    let base = full.parent().map(|d| d.to_path_buf()).unwrap_or_else(|| ctx.base_dir.to_path_buf());

    if p.get("wait").as_deref() == Some("false") {
        return start_alone(&full, &name, &vars, ctx);
    }

    // A model that runs itself, also through others, would never end.
    let chain = RUNNING.with(|r| r.borrow().clone());
    if chain.contains(&full) {
        let names: Vec<String> =
            chain.iter().chain(std::iter::once(&full)).map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
        return err(format!("The models run each other in a ring: {}. It would never end.", names.join(" → ")));
    }
    if chain.len() >= DEEPEST {
        return err(format!("Models run models {} deep. That is as deep as it goes.", DEEPEST));
    }

    let say = ctx.say;
    say(Level::Info, &format!("→ {}: runs {}", ctx.node_name, name));
    let total = ws.nodes.len() as u64;
    let done = std::cell::Cell::new(0u64);
    let progress = ctx.progress;
    let depth = chain.len() + 1;
    let indent = "  ".repeat(depth);
    let mut report = |pr: Progress| match pr {
        // Its first and last lines are said here in a line of this model's own.
        Progress::Log { entry } if entry.node.is_none() && (entry.msg.starts_with("Run") || entry.msg.starts_with("Running")) => {}
        Progress::Log { entry } => {
            // The lines of the other model, under its name, a step in.
            let msg = format!("{}{} › {}", indent, name, entry.msg);
            say(entry.level, &msg);
        }
        Progress::Finished { .. } => {
            done.set(done.get() + 1);
            progress("ran nodes of", done.get(), Some(total));
        }
        Progress::Started { .. } | Progress::LetGo { .. } => {}
    };
    RUNNING.with(|r| r.borrow_mut().push(full.clone()));
    let started = std::time::Instant::now();
    let result =
        crate::run::run_opts(&ws, ctx.backend, &base, &mut report, RunOptions { stop: Some(ctx.gate.stop), pause: Some(ctx.gate.pause), ..Default::default() });
    RUNNING.with(|r| {
        r.borrow_mut().pop();
    });
    if ctx.stopped() {
        return err(crate::model::STOPPED);
    }

    // A row for each node of the other model: how it went.
    let fields = vec![
        Field::new("model", FieldType::Text),
        Field::new("node", FieldType::Text),
        Field::new("tool", FieldType::Text),
        Field::new("status", FieldType::Text),
        Field::new("features", FieldType::Int),
        Field::new("files", FieldType::Text),
        Field::new("seconds", FieldType::Real),
        Field::new("error", FieldType::Text),
    ];
    let mut out = Table { fields, ..Table::default() };
    for id in &result.order {
        let Some(r) = result.nodes.get(id) else { continue };
        let node = ws.nodes.iter().find(|n| n.id == *id);
        let label = node.map(|n| if n.name.is_empty() { n.id.clone() } else { n.name.clone() }).unwrap_or_else(|| id.clone());
        let status = match r.status {
            Status::Ok => "ok",
            Status::Warn => "warning",
            Status::Error => "error",
            Status::Skipped => "skipped",
            Status::Disabled => "disabled",
        };
        // What came out of the first output, such as Passed of a test.
        let first = node.and_then(|n| super::node_type(&n.kind)).and_then(|t| t.outputs.first().copied());
        let count: usize = match first {
            Some(port) => r.outputs.get(port).map_or(0, |t| t.len()),
            None => r.inputs.values().map(|t| t.len()).sum(),
        };
        let files: Vec<String> = r.files.iter().map(|f| f.display().to_string()).collect();
        out.features.push(Feature {
            attrs: vec![
                Value::Text(name.clone()),
                Value::Text(label),
                Value::Text(node.map(|n| n.kind.clone()).unwrap_or_default()),
                Value::Text(status.into()),
                Value::Int(count as i64),
                if files.is_empty() { Value::Null } else { Value::Text(files.join("; ")) },
                Value::Real((r.ms / 100.0).round() / 10.0),
                r.error.clone().map_or(Value::Null, Value::Text),
            ],
            geom: None,
            z: None,
        });
        // What the other model wrote counts as written by this one, for Make zip file.
        for f in &r.files {
            ctx.written.push((label_of(node, id), f.clone()));
        }
    }
    let secs = started.elapsed().as_secs_f64();
    let summary =
        format!("{} ran: {} nodes, {} errors, {} warnings, {:.1} s", name, fmt_count(result.order.len() as u64), result.errors, result.warnings, secs);
    if result.errors > 0 {
        say(Level::Warn, &format!("← {}: {}", ctx.node_name, summary));
        if p.get("on_error").as_deref() != Some("go") {
            let first = result.nodes.values().find_map(|r| r.error.clone()).unwrap_or_default();
            return err(format!("{} failed: {}", name, first));
        }
        ctx.notes.warn(summary);
    } else {
        say(Level::Info, &format!("← {}: {}", ctx.node_name, summary));
    }
    Ok(vec![("Result".into(), out)])
}

pub(super) fn label_of(node: Option<&crate::run::Node>, id: &str) -> String {
    node.map(|n| if n.name.is_empty() { n.id.clone() } else { n.name.clone() }).unwrap_or_else(|| id.to_string())
}

/// Starts the model by itself with og, which lies beside the program, and goes on. Its log
/// goes to a file beside the model.
pub(super) fn start_alone(full: &std::path::Path, name: &str, vars: &[(String, String)], ctx: &mut NodeCtx) -> Result<Outputs> {
    let exe = std::env::current_exe().map_err(|e| GbError(format!("Cannot find the program: {}", e)))?;
    let dir = exe.parent().map(|d| d.to_path_buf()).unwrap_or_default();
    // In the tests and in a build folder, og lies some folders up: one for the tests of
    // earlier Rust, four for those of Rust 1.100, in target/debug/build/og-engine/…/out.
    let gb = dir.ancestors().take(5).flat_map(|d| ["og.exe", "og"].map(|n| d.join(n))).find(|p| p.is_file());
    let Some(gb) = gb else {
        return err("To start a model without waiting, the command line og must lie beside the program. Choose to wait instead.");
    };
    let log = full.with_extension("log");
    let mut cmd = std::process::Command::new(&gb);
    cmd.arg("run").arg(full).arg("--log").arg(&log);
    for (k, v) in vars {
        cmd.arg("--var").arg(format!("{}={}", k, v));
    }
    cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    cmd.spawn().map_err(|e| GbError(format!("Could not start {}: {}", name, e)))?;
    (ctx.say)(Level::Info, &format!("→ {}: started {} by itself; its log goes to {}", ctx.node_name, name, log.display()));
    let mut out = Table { fields: vec![Field::new("model", FieldType::Text), Field::new("log", FieldType::Text)], ..Table::default() };
    out.features.push(Feature { attrs: vec![Value::Text(name.to_string()), Value::Text(log.display().to_string())], geom: None, z: None });
    Ok(vec![("Result".into(), out)])
}

// ---------- Run for each ----------

pub(super) const EACH: &[(&str, &str)] = &[("row", "Each feature"), ("distinct", "Each different combination of the values, once")];

pub(super) const EACH_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "path",
        label: "Model",
        kind: ParamKind::FileOpen,
        default: "",
        hint: "The model to run, an .ographis file. Paths in it start from its own folder",
    },
    ParamSpec {
        key: "by",
        label: "Variables from",
        kind: ParamKind::Attributes("Input"),
        default: "",
        hint: "Each of these attributes becomes a variable of the other model by its own name, with the value of the row: county gives $(county). Empty: every attribute",
    },
    ParamSpec { key: "each", label: "Run once for", kind: ParamKind::Choice(EACH), default: "distinct", hint: "" },
    ParamSpec {
        key: "variables",
        label: "Other variables",
        kind: ParamKind::Text,
        default: "",
        hint: "Values that are the same for every run: year=2026; folder=out. $(name) gives a variable of this model",
    },
    ParamSpec {
        key: "on_error",
        label: "If a run fails",
        kind: ParamKind::Choice(&[("stop", "Stop here"), ("go", "Go on with the next")]),
        default: "stop",
        hint: "Gone on, Result tells which runs failed and why",
    },
];

pub(super) fn run_each(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let path = p.need("path", "Choose the model to run.")?;
    let file = ctx.resolve(&path);
    let full = file.canonicalize().map_err(|_| GbError(format!("The model {} is not there.", file.display())))?;
    let fixed = variables(&p.get("variables").unwrap_or_default())?;
    let by = p.list("by");
    let cols: Vec<usize> = if by.is_empty() { (0..table.fields.len()).collect() } else { by.iter().map(|a| table.need_field(a)).collect::<Result<_>>()? };
    for &c in &cols {
        let n = &table.fields[c].name;
        if !crate::run::is_variable_name(n) {
            return err(format!(
                "The attribute \"{}\" cannot be the name of a variable: letters, digits and _, not starting with a digit. Rename it first.",
                n
            ));
        }
    }
    // The runs: the values of each, in the order they first came.
    let mut runs: Vec<Vec<(String, String)>> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for f in &table.features {
        let vals: Vec<(String, String)> = cols.iter().map(|&c| (table.fields[c].name.clone(), f.attrs[c].to_text())).collect();
        if p.get("each").as_deref() == Some("row") || seen.insert(vals.clone()) {
            runs.push(vals);
        }
    }
    let chain = RUNNING.with(|r| r.borrow().clone());
    if chain.contains(&full) {
        return err("The model runs itself for each. It would never end.");
    }
    if chain.len() >= DEEPEST {
        return err(format!("Models run models {} deep. That is as deep as it goes.", DEEPEST));
    }
    let base = full.parent().map(|d| d.to_path_buf()).unwrap_or_else(|| ctx.base_dir.to_path_buf());
    let go_on = p.get("on_error").as_deref() == Some("go");
    let say = ctx.say;
    let progress = ctx.progress;
    let indent = "  ".repeat(chain.len() + 1);

    let mut fields: Vec<Field> = cols.iter().map(|&c| Field::new(table.fields[c].name.clone(), FieldType::Text)).collect();
    for (name, ty) in
        [("status", FieldType::Text), ("errors", FieldType::Int), ("warnings", FieldType::Int), ("seconds", FieldType::Real), ("error", FieldType::Text)]
    {
        if !fields.iter().any(|f| f.name.eq_ignore_ascii_case(name)) {
            fields.push(Field::new(name, ty));
        }
    }
    let width = fields.len();
    let mut out = Table { fields, ..Table::default() };
    let total = runs.len();
    let mut failed = 0usize;
    for (k, vals) in runs.into_iter().enumerate() {
        if ctx.stopped() {
            return err(crate::model::STOPPED);
        }
        let mut ws = Workspace::load(&full)?;
        let name = if ws.name.trim().is_empty() { full.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() } else { ws.name.clone() };
        for (key, v) in fixed.iter().chain(vals.iter()) {
            match ws.variables.iter_mut().find(|x| x.name == *key) {
                Some(x) => {
                    x.value = v.clone();
                    x.ask = false;
                }
                None => ws.variables.push(crate::run::Variable { name: key.clone(), value: v.clone(), ask: false }),
            }
        }
        let label = vals.iter().map(|(a, b)| format!("{}={}", a, b)).collect::<Vec<_>>().join(", ");
        say(Level::Info, &format!("→ {}: {} for {} ({} of {})", ctx.node_name, name, label, k + 1, total));
        let mut report = |pr: Progress| {
            if let Progress::Log { entry } = pr {
                if entry.level != Level::Info {
                    say(entry.level, &format!("{}{} › {}", indent, name, entry.msg));
                }
            }
        };
        RUNNING.with(|r| r.borrow_mut().push(full.clone()));
        let started = std::time::Instant::now();
        let result = crate::run::run_opts(
            &ws,
            ctx.backend,
            &base,
            &mut report,
            RunOptions { stop: Some(ctx.gate.stop), pause: Some(ctx.gate.pause), ..Default::default() },
        );
        RUNNING.with(|r| {
            r.borrow_mut().pop();
        });
        progress("runs", k as u64 + 1, Some(total as u64));
        let first = result.nodes.values().find_map(|r| r.error.clone());
        let mut attrs: Vec<Value> = vals.into_iter().map(|(_, v)| Value::Text(v)).collect();
        attrs.extend([
            Value::Text(
                if result.errors > 0 {
                    "error"
                } else if result.warnings > 0 {
                    "warning"
                } else {
                    "ok"
                }
                .into(),
            ),
            Value::Int(result.errors as i64),
            Value::Int(result.warnings as i64),
            Value::Real((started.elapsed().as_secs_f64() * 10.0).round() / 10.0),
            first.clone().map_or(Value::Null, Value::Text),
        ]);
        attrs.truncate(width);
        out.features.push(Feature { attrs, geom: None, z: None });
        for id in &result.order {
            if let Some(r) = result.nodes.get(id) {
                let node = ws.nodes.iter().find(|n| n.id == *id);
                for f in &r.files {
                    ctx.written.push((label_of(node, id), f.clone()));
                }
            }
        }
        if result.errors > 0 {
            failed += 1;
            if !go_on {
                return err(format!("{} failed for {}: {}", name, label, first.unwrap_or_default()));
            }
        }
    }
    if failed > 0 {
        ctx.notes.warn(format!("{} of {} runs failed; Result tells which.", fmt_count(failed as u64), fmt_count(total as u64)));
    } else {
        ctx.notes.info(format!("{} runs", fmt_count(total as u64)));
    }
    Ok(vec![("Result".into(), out)])
}

/// The tools of this module, for the registry in mod.rs.
pub(super) const TYPES: &[NodeType] = &[
    NodeType {
        name: "ModelRunner",
        title: "Run model",
        hidden: false,
        group: Group::Transformer,
        category: "Workflow",
        desc: "Runs another model, so that work can be split into models of their own and run as a chain: fetch, then prepare, then publish. It waits until the other model has run, and what is connected after it runs after that; or it starts the other model by itself and goes on. Connect a stream to After to run it after that stream is done. The log of the other model comes in this log, and Result tells how each of its nodes went.",
        inputs: &["After"],
        outputs: &["Result"],
        ports: None,
        params: RUNNER_PARAMS,
        run: run_model,
        summary: |p| {
            let m = p.get("path").map(|x| x.rsplit(['/', '\\']).next().unwrap_or("").to_string()).unwrap_or_else(|| "no model".into());
            if p.get("wait").as_deref() == Some("false") { format!("{} · without waiting", m) } else { m }
        },
    },
    NodeType {
        name: "ModelLooper",
        title: "Run for each",
        hidden: false,
        group: Group::Transformer,
        category: "Workflow",
        desc: "Runs another model once for each feature, or for each different value, with the values of attributes as variables of that model, such as a map for each county with county as a variable in the map model. The runs come one after the other. Result has a row for each run, with how it went.",
        inputs: &["Input"],
        outputs: &["Result"],
        ports: None,
        params: EACH_PARAMS,
        run: run_each,
        summary: |p| {
            let m = p.get("path").map(|x| x.rsplit(['/', '\\']).next().unwrap_or("").to_string()).unwrap_or_else(|| "no model".into());
            match p.get("by") {
                Some(b) => format!("{} for each {}", m, b),
                None => m,
            }
        },
    },
];

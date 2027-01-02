//! Ographis from the command line: run a model, look at a file, test the installation.

mod mcp;

use og_engine::csv_io::{self, CsvReadOpts};
use og_engine::io::{Backend, Notes};
use og_engine::model::{crs_label, Table, Value};
use og_engine::nodes::{Group, ParamKind, NODE_TYPES};
use og_engine::{geom, Level, Progress, Workspace};
use og_gdal::GdalBackend;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "Ographis – spatial ETL from the command line

Usage:
  og run <model.ographis | folder> [--var name=value] [--log file] [--inspect node[:port]] [--rows N] [--sample N]
             [--recursive] [--quiet] [--report file] [--offline]
      Runs a model, or every model in a folder by name, with a summary at the end.
      Paths in a model start from the folder the model is in.
      --var sets a variable of the model, used in its settings as $(name).
      --log adds the log, with date and time, to the end of a file.
      --inspect prints what came out of a node, for example --inspect tester:Passed
      Each run is kept in a folder beside the model, named after it (house.runs):
      a line in history.csv, and its log in the folder logs, where logs older than 30 days
      are removed. While a model runs it is locked, so that it does not start twice.
      --keep-logs N keeps the logs N days (0 keeps them all).
      --sample N is a trial run: every input reads at most the first N features.
      --no-history keeps neither history nor logs.
      --offline sends nothing beyond the computer: nodes that would reach the web or a
      database on another computer stop with an error.
      --no-lock runs even when the model is running already.
      --lock-hours H counts a lock older than H hours as left by a crash (24).
      Exit code: 0 all went well, 3 finished with warnings, 1 a node failed,
      4 the model was running already, 2 the command is written wrong.
      For a folder, the worst of the models.
      For a folder, the summary at the end says what went wrong in each model, node by node.
      --recursive runs the models in the folders in it too, but not in folders of runs or out.
      --quiet prints a line for each model as it is done, rather than its whole log.
      --report file writes the summary to a file: .md, .html or .json by its extension.
      Before a release, for example: og run examples --recursive --quiet --no-history --report check.html
  og mcp [--folder DIR]... [--allow-web] [--allow-databases] [--allow-overwrite]
      Ographis as a server of the Model Context Protocol over standard input and output,
      for an assistant such as Claude: it describes data, finds tools, builds a model while
      the user sees it on the canvas, tries it on a sample, runs it and looks at the result.
      It uses only the folders given (the current folder when none is), never shows
      passwords or keys, never writes over a file it did not make, and goes to the web or
      writes to a database only when allowed. In Claude Desktop, under mcpServers:
        \"ographis\": {\"command\": \"C:\\\\Ographis\\\\og.exe\", \"args\": [\"mcp\", \"--folder\", \"C:\\\\data\"]}
  og history <model.ographis> [--last N] [--unlock]
      Shows the latest runs of a model: when, how long, how it went, what was written.
      --unlock removes a lock left by a run that crashed.
  og info <file>
      Shows the layers, feature counts, coordinate system and attributes of a file.
  og nodes [--json]
      Lists the inputs, tools and outputs with their ports and parameters,
      and the functions available in expressions. --json writes them as JSON,
      for a program or an AI assistant to read.
  og check <model.ographis | folder>
      Checks a model without running it: node types, ports, connections, settings
      and their values, variables and how expressions are written. Says what is
      wrong and what would be right. Exit code 0 when it is fine, 1 otherwise.
  og check-ifc <file.ifc | folder>... [--schema-only] [--json]
      Checks IFC files against the specification of their version, IFC2X3, IFC4
      or IFC4.3: the syntax, the schema, its rules, and good practice. A folder is
      looked through with its subfolders. --schema-only leaves out the rules;
      --json writes every remark as JSON. Exit code 1 when a file has an error.
  og check-ids <requirements.ids> <file.ifc>... [--json] [--bcf <out.bcf>]
      Checks IFC files against an Information Delivery Specification (IDS 1.0):
      for each specification, whether the model meets it, and the objects that
      fail with why. --json writes the results as JSON; --bcf writes the objects
      that fail as BCF topics, for a BIM viewer. Exit code 1 when one fails.
  og schema
      Writes a JSON Schema of the model file, for editors that check JSON.
  og connections
      Lists the database and API connections of the settings, which models name,
      and where the settings are kept. Passwords are not shown.
  og picture <model.ographis> <file.png | file.jpg | file.webp | file.pdf>
      Draws the model as on the canvas: its nodes, connections, groups, comments
      and notes, for documentation.
  og tidy <model.ographis> [out.ographis]
      Lays out the model so that no node, comment, note or group lies over
      another: wider columns and higher rows where needed, in the same order.
      Writes over the model unless another file is given, and tells which
      connections still cross or pass under a node.
  og doc <model.ographis> [file.html]
      Describes the model as one web page: a picture of it, what it reads and
      writes, its variables and connections, and each step with its comment and
      settings, without passwords. Beside the model, as model.html, by default.
  og formats [--html file]
      Lists the formats Ographis reads and writes, and whether GDAL or Ographis
      itself handles them. --html writes them as a web page.
  og doctor
      Tests that GDAL and PROJ work in this installation.
  og report [model.ographis] [file.zip]
      Makes a zip to attach to an issue on GitHub: the versions of Ographis and GDAL,
      the operating system, the model with its passwords and keys taken out, the log
      of its latest run and the latest faults. Look in it before it is sent.
  og version
";

fn main() -> ExitCode {
    og_engine::crash::install(concat!("og ", env!("CARGO_PKG_VERSION")));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    match cmd {
        "run" => cmd_run(&args[1..]),
        "mcp" => mcp::serve(&args[1..]),
        "info" => cmd_info(&args[1..]),
        "history" => cmd_history(&args[1..]),
        "nodes" if args.get(1).map(|a| a.as_str()) == Some("--json") => {
            print_out(&serde_json::to_string_pretty(&og_engine::reference::nodes_json()).expect("JSON"))
        }
        "nodes" => cmd_nodes(),
        "check" => cmd_check(&args[1..]),
        "check-ifc" => cmd_check_ifc(&args[1..]),
        "check-ids" => cmd_check_ids(&args[1..]),
        "schema" => print_out(&serde_json::to_string_pretty(&og_engine::reference::model_schema()).expect("JSON")),
        "doctor" => cmd_doctor(),
        "report" => cmd_report(&args[1..]),
        "picture" => cmd_picture(&args[1..]),
        "tidy" => cmd_tidy(&args[1..]),
        "doc" => cmd_doc(&args[1..]),
        "formats" => cmd_formats(&args[1..]),
        "connections" => cmd_connections(),
        "version" | "--version" | "-V" => {
            let version = env!("CARGO_PKG_VERSION");
            println!("Ographis {} · {}", version.strip_suffix(".0").unwrap_or(version), GdalBackend::new().describe());
            ExitCode::SUCCESS
        }
        "help" | "--help" | "-h" => {
            print!("{}", HELP);
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("Unknown command: {}\n\n{}", other, HELP);
            ExitCode::from(2)
        }
    }
}

fn cmd_check_ids(args: &[String]) -> ExitCode {
    use og_engine::ifc_check::{ids, step};
    let json = args.iter().any(|a| a == "--json");
    let bcf = args.iter().position(|a| a == "--bcf").and_then(|k| args.get(k + 1)).cloned();
    let files: Vec<&String> = args.iter().enumerate().filter(|(k, a)| !a.starts_with("--") && (*k == 0 || args[k - 1] != "--bcf")).map(|(_, a)| a).collect();
    let Some((ids_file, models)) = files.split_first().filter(|(_, m)| !m.is_empty()) else {
        return usage("og check-ids needs an IDS file and IFC files.");
    };
    let specs = match std::fs::read_to_string(ids_file).map_err(|e| e.to_string()).and_then(|t| ids::read(&t)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{}: {}", ids_file, e);
            return ExitCode::from(2);
        }
    };
    let mut bad = false;
    let mut all = Vec::new();
    let mut topics = Vec::new();
    for f in models {
        let results = match std::fs::read(f).map_err(|e| e.to_string()).and_then(|b| ids::check(&specs, &step::read(&b).0)) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("{}: {}", f, e);
                bad = true;
                continue;
            }
        };
        for r in &results {
            bad |= !r.passed;
            if json {
                all.push(serde_json::json!({
                    "file": f, "specification": r.name, "passed": r.passed, "applies_to": r.applicable.len(), "why": r.why,
                    "failures": r.failures.iter().map(|x| serde_json::json!({"id": x.id, "line": x.line, "class": x.class, "global_id": x.global_id, "why": x.why})).collect::<Vec<_>>(),
                }));
            } else {
                println!(
                    "{}: {}: {} ({} objects, {} fail){}",
                    f,
                    r.name,
                    if r.passed { "met" } else { "not met" },
                    r.applicable.len(),
                    r.failures.len(),
                    r.why.as_ref().map_or(String::new(), |w| format!(". {}", w))
                );
                for x in r.failures.iter().take(20) {
                    println!("    #{} {} {}: {}", x.id, x.class, x.global_id, x.why.join("; "));
                }
                if r.failures.len() > 20 {
                    println!("    and {} more", r.failures.len() - 20);
                }
            }
            for x in &r.failures {
                topics.push(og_engine::bcf::Topic {
                    title: format!("{}: {}", r.name, x.class),
                    description: x.why.join("\n"),
                    label: "IDS".into(),
                    global_ids: if x.global_id.is_empty() { vec![] } else { vec![x.global_id.clone()] },
                    camera: None,
                });
            }
        }
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&all).expect("JSON"));
    }
    if let Some(out) = bcf {
        if let Err(e) = og_engine::bcf::write(Path::new(&out), &topics, "Ographis") {
            eprintln!("{}", e.0);
            return ExitCode::from(2);
        }
        if !json {
            println!("{} topics written to {}", topics.len(), out);
        }
    }
    if bad {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn cmd_check_ifc(args: &[String]) -> ExitCode {
    use og_engine::ifc_check::{check, Depth};
    let depth = if args.iter().any(|a| a == "--schema-only") { Depth::Schema } else { Depth::All };
    let json = args.iter().any(|a| a == "--json");
    let mut files = Vec::new();
    fn walk(p: &Path, out: &mut Vec<std::path::PathBuf>) {
        if p.is_dir() {
            let mut entries: Vec<_> = std::fs::read_dir(p).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
            entries.sort();
            for e in entries {
                walk(&e, out);
            }
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ifc")) {
            out.push(p.to_path_buf());
        }
    }
    for a in args.iter().filter(|a| !a.starts_with("--")) {
        let p = Path::new(a);
        if !p.exists() {
            eprintln!("{} is not there.", a);
            return ExitCode::from(2);
        }
        walk(p, &mut files);
    }
    if files.is_empty() {
        return usage("og check-ifc needs IFC files, or folders with them.");
    }
    let mut bad = false;
    let mut all = Vec::new();
    for f in &files {
        let bytes = match std::fs::read(f) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{}: {}", f.display(), e);
                bad = true;
                continue;
            }
        };
        let r = check(&bytes, depth, &|| true);
        let errors = r.remarks.iter().filter(|x| x.level == "error").count();
        bad |= errors > 0;
        if json {
            for x in &r.remarks {
                all.push(serde_json::json!({
                    "file": f.display().to_string(), "id": x.id, "line": x.line, "class": x.class, "global_id": x.global_id,
                    "rule": x.rule, "level": x.level, "message": x.message,
                }));
            }
            continue;
        }
        println!(
            "{}: {} {}, {} records, {} errors, {} warnings",
            f.display(),
            r.schema,
            if errors == 0 { "ok" } else { "has errors" },
            r.records,
            errors,
            r.remarks.len() - errors
        );
        let mut by: std::collections::BTreeMap<&str, (usize, &og_engine::ifc_check::Remark)> = Default::default();
        for x in &r.remarks {
            by.entry(x.rule.as_str()).or_insert((0, x)).0 += 1;
        }
        for (rule, (n, x)) in by {
            println!("    {} × {}: {}{}", n, rule, x.id.map_or(String::new(), |i| format!("#{} ", i)), x.message);
        }
        if !r.not_checked.is_empty() {
            for (rule, (n, why)) in &r.not_checked {
                println!("    not checked: {} × {} ({})", n, rule, why);
            }
        }
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&all).expect("JSON"));
    }
    if bad {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// What tidying found: the overlaps before, those after, and the connections that cross or
/// pass under a node.
type Tidied = (usize, Vec<(String, String)>, Vec<String>);

fn cmd_tidy(args: &[String]) -> ExitCode {
    let Some(model) = args.first() else {
        return usage("og tidy needs a model.");
    };
    let out = args.get(1).unwrap_or(model);
    let tidied = (|| -> Result<Tidied, String> {
        let text = std::fs::read_to_string(model).map_err(|e| format!("Cannot read {}: {}", model, e))?;
        let mut ws = Workspace::from_json(&text).map_err(|e| e.0)?;
        let before = og_engine::tidy::overlaps(&ws).map_err(|e| e.0)?.len();
        og_engine::tidy::tidy(&mut ws).map_err(|e| e.0)?;
        let after = og_engine::tidy::overlaps(&ws).map_err(|e| e.0)?;
        let mut crossed: Vec<String> =
            og_engine::tidy::crossings(&ws).map_err(|e| e.0)?.into_iter().map(|(a, b)| format!("crossing: {} and {}", a, b)).collect();
        crossed.extend(og_engine::tidy::hidden_wires(&ws).map_err(|e| e.0)?.into_iter().map(|(w, n)| format!("under node {}: {}", n, w)));
        // Only the places change in the file; all else stays as it was written.
        let mut json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{} is not JSON: {}", model, e))?;
        let place = |v: &mut serde_json::Value, x: f64, y: f64| {
            v["x"] = serde_json::json!(x as i64);
            v["y"] = serde_json::json!(y as i64);
        };
        if let Some(nodes) = json.get_mut("nodes").and_then(|v| v.as_array_mut()) {
            for v in nodes {
                if let Some(n) = ws.nodes.iter().find(|n| v["id"].as_str() == Some(n.id.as_str())) {
                    place(v, n.x, n.y);
                }
            }
        }
        if let Some(groups) = json.get_mut("groups").and_then(|v| v.as_array_mut()) {
            for (v, g) in groups.iter_mut().zip(&ws.groups) {
                place(v, g.x, g.y);
                v["w"] = serde_json::json!(g.w as i64);
                v["h"] = serde_json::json!(g.h as i64);
            }
        }
        if let Some(notes) = json.get_mut("notes").and_then(|v| v.as_array_mut()) {
            for (v, n) in notes.iter_mut().zip(&ws.notes) {
                place(v, n.x, n.y);
            }
        }
        let written = serde_json::to_string_pretty(&json).expect("JSON") + if text.ends_with('\n') { "\n" } else { "" };
        std::fs::write(out, written).map_err(|e| format!("Cannot write {}: {}", out, e))?;
        Ok((before, after, crossed))
    })();
    match tidied {
        Ok((before, after, crossed)) => {
            println!(
                "{} laid out to {}: {} overlaps before, {} after, {} connections crossing or under a node",
                model,
                out,
                before,
                after.len(),
                crossed.len()
            );
            // What is still in the way, so that it can be moved by hand.
            for (a, b) in &after {
                println!("  {} and {}", a, b);
            }
            // Connections that cross, or pass under a node, so that nodes or ports can be moved
            // to part them.
            for c in &crossed {
                println!("  {}", c);
            }
            if after.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(e) => {
            eprintln!("{}", e);
            ExitCode::from(1)
        }
    }
}

fn cmd_picture(args: &[String]) -> ExitCode {
    let (Some(model), Some(out)) = (args.first(), args.get(1)) else {
        return usage("og picture needs a model and the file to draw it to.");
    };
    let ws = match Workspace::load(Path::new(model)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("{}", e.0);
            return ExitCode::from(1);
        }
    };
    match og_engine::modelpic::export(&ws, Path::new(out)) {
        Ok(()) => {
            println!("{} drawn to {}", model, out);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", e.0);
            ExitCode::from(1)
        }
    }
}

fn cmd_doc(args: &[String]) -> ExitCode {
    let Some(model) = args.first() else {
        return usage("og doc needs a model.");
    };
    let out = args.get(1).map(PathBuf::from).unwrap_or_else(|| Path::new(model).with_extension("html"));
    let ws = match Workspace::load(Path::new(model)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("{}", e.0);
            return ExitCode::from(1);
        }
    };
    match og_engine::modeldoc::write(&ws, Some(Path::new(model)), &out) {
        Ok(()) => {
            println!("{} described in {}", model, out.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", e.0);
            ExitCode::from(1)
        }
    }
}

fn cmd_report(args: &[String]) -> ExitCode {
    let model = args.iter().find(|a| a.ends_with(".ographis") || a.ends_with(".json")).map(Path::new);
    let out =
        args.iter().find(|a| a.ends_with(".zip")).cloned().unwrap_or_else(|| format!("ographis-report-{}.zip", chrono::Local::now().format("%Y%m%d-%H%M")));
    if let Some(m) = model.filter(|m| !m.exists()) {
        eprintln!("There is no model {}.", m.display());
        return ExitCode::from(1);
    }
    let version = env!("CARGO_PKG_VERSION");
    let about = format!("Ographis {} · {}", version.strip_suffix(".0").unwrap_or(version), GdalBackend::new().describe());
    match og_engine::bugreport::bundle(model, Path::new(&out), &about) {
        Ok(b) => {
            println!("Written to {}, with:", b.file.display());
            for p in &b.parts {
                println!("  - {}", p);
            }
            println!("Look in it before you attach it to an issue: https://github.com/gishubio/Ographis/issues/new/choose");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", e.0);
            ExitCode::from(1)
        }
    }
}

fn cmd_formats(args: &[String]) -> ExitCode {
    match args.first().map(|s| s.as_str()) {
        Some("--html") => {
            let Some(out) = args.get(1) else { return usage("og formats --html needs the file to write.") };
            let version = env!("CARGO_PKG_VERSION");
            let html = og_engine::formats::html(version.strip_suffix(".0").unwrap_or(version), &GdalBackend::new().describe());
            if let Err(e) = std::fs::write(out, html) {
                eprintln!("Cannot write {}: {}", out, e);
                return ExitCode::from(1);
            }
            println!("The formats written to {}", out);
            ExitCode::SUCCESS
        }
        None => {
            print!("{}", og_engine::formats::text());
            ExitCode::SUCCESS
        }
        Some(other) => usage(&format!("Unknown option for og formats: {}", other)),
    }
}

fn usage(msg: &str) -> ExitCode {
    eprintln!("{}\n\n{}", msg, HELP);
    ExitCode::from(2)
}

/// How a run ended, as the exit code of the program: 0 when all went well, 1 when a node
/// failed, 3 when it finished with warnings. 2 is for a command that is written wrong.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Outcome {
    Ok,
    Warnings,
    Errors,
    Locked,
}

impl Outcome {
    fn code(self) -> ExitCode {
        match self {
            Outcome::Ok => ExitCode::SUCCESS,
            Outcome::Warnings => ExitCode::from(3),
            Outcome::Errors => ExitCode::from(1),
            Outcome::Locked => ExitCode::from(4),
        }
    }
    fn word(self) -> &'static str {
        match self {
            Outcome::Ok => "OK",
            Outcome::Warnings => "WARNINGS",
            Outcome::Errors => "ERRORS",
            Outcome::Locked => "RUNNING",
        }
    }
}

struct RunArgs {
    inspect: Vec<String>,
    rows: usize,
    vars: Vec<(String, String)>,
    log: Option<std::fs::File>,
    /// The log of the run of one model, in its runs folder.
    run_log: Option<std::fs::File>,
    history: bool,
    keep_logs: u32,
    lock: bool,
    lock_hours: f64,
    /// A trial run: every input reads at most this many features.
    sample: Option<usize>,
    /// Only a line for each model, rather than its whole log.
    quiet: bool,
    /// The warnings and errors of the model running: how bad, the node, and what was said.
    problems: Vec<(&'static str, String, String)>,
}

impl RunArgs {
    /// Prints a line of the log, and writes it with the date and time to the log file.
    fn say(&mut self, tag: &str, msg: &str) {
        if !self.quiet {
            println!("{} {}", tag, msg);
        }
        if let Some(f) = self.log.as_mut() {
            use std::io::Write;
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
            // Keys and passwords in addresses are taken out of the files of logs.
            let _ = writeln!(f, "{} {} {}", now, tag, og_engine::bugreport::scrub(msg));
        }
        if let Some(f) = self.run_log.as_mut() {
            use std::io::Write;
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
            // Keys and passwords in addresses are taken out of the files of logs.
            let _ = writeln!(f, "{} {} {}", now, tag, og_engine::bugreport::scrub(msg));
        }
    }
}

fn cmd_run(args: &[String]) -> ExitCode {
    let (mut file, mut inspect, mut rows) = (None, Vec::new(), 20usize);
    let mut vars: Vec<(String, String)> = Vec::new();
    let mut log_path: Option<PathBuf> = None;
    let (mut history, mut keep_logs, mut lock, mut lock_hours) = (true, 30u32, true, 24.0f64);
    let mut sample: Option<usize> = None;
    let (mut recursive, mut quiet, mut report_path) = (false, false, None::<PathBuf>);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--recursive" | "-r" => recursive = true,
            "--quiet" | "-q" => quiet = true,
            "--report" => {
                i += 1;
                match args.get(i) {
                    Some(v) => report_path = Some(PathBuf::from(v)),
                    None => return usage("--report needs a file to write to: .md, .html or .json."),
                }
            }
            "--inspect" | "-i" => {
                i += 1;
                match args.get(i) {
                    Some(v) => inspect.push(v.clone()),
                    None => return usage("--inspect needs a node id."),
                }
            }
            "--rows" | "-n" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse().ok()) {
                    Some(v) => rows = v,
                    None => return usage("--rows needs a whole number."),
                }
            }
            "--var" | "-v" => {
                i += 1;
                match args.get(i).and_then(|v| v.split_once('=')) {
                    Some((name, value)) if og_engine::run::is_variable_name(name.trim()) => vars.push((name.trim().to_string(), value.to_string())),
                    _ => return usage("--var needs a name and a value, as in --var year=2026."),
                }
            }
            "--log" | "-l" => {
                i += 1;
                match args.get(i) {
                    Some(v) => log_path = Some(PathBuf::from(v)),
                    None => return usage("--log needs a file to write the log to."),
                }
            }
            "--no-history" => history = false,
            "--offline" => og_engine::web::set_offline(true),
            "--sample" => {
                i += 1;
                match args.get(i).and_then(|v| v.replace([' ', '_'], "").parse().ok()).filter(|v: &usize| *v > 0) {
                    Some(v) => sample = Some(v),
                    None => return usage("--sample needs a number of features, as in --sample 1000."),
                }
            }
            "--no-lock" => lock = false,
            "--keep-logs" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse().ok()) {
                    Some(v) => keep_logs = v,
                    None => return usage("--keep-logs needs a number of days."),
                }
            }
            "--lock-hours" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse().ok()).filter(|v: &f64| *v > 0.0) {
                    Some(v) => lock_hours = v,
                    None => return usage("--lock-hours needs a number of hours."),
                }
            }
            a if a.starts_with('-') => return usage(&format!("Unknown option: {}", a)),
            a => file = Some(PathBuf::from(a)),
        }
        i += 1;
    }
    let file = match file {
        Some(f) => f,
        None => return usage("Say which model to run, or which folder of models."),
    };
    // The log file is added to, so that runs from a schedule are kept one after another.
    let log = match &log_path {
        Some(p) => {
            if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
                let _ = std::fs::create_dir_all(dir);
            }
            match std::fs::OpenOptions::new().create(true).append(true).open(p) {
                Ok(f) => Some(f),
                Err(e) => {
                    eprintln!("ERROR Cannot write the log to {}: {}", p.display(), e);
                    return ExitCode::from(1);
                }
            }
        }
        None => None,
    };
    let mut opts = RunArgs { inspect, rows, vars, log, run_log: None, history, keep_logs, lock, lock_hours, sample, quiet, problems: Vec::new() };
    if file.is_dir() {
        // Every model in the folder, in the order of their names, and in its folders too
        // when asked.
        let mut models = models_in(&file, recursive);
        models.sort();
        if models.is_empty() {
            eprintln!("ERROR There are no models (.ographis or .json) in {}.", file.display());
            return ExitCode::from(1);
        }
        if !opts.inspect.is_empty() {
            return usage("--inspect works with one model, not a folder.");
        }
        let started_all = chrono::Local::now();
        // Said at once, so that it is clear that something is going on while the first
        // model runs.
        if opts.quiet {
            println!("Running {} models in {}, a line as each is done:", models.len(), file.display());
        }
        let mut summary: Vec<Checked> = Vec::new();
        for (k, m) in models.iter().enumerate() {
            let started = std::time::Instant::now();
            opts.problems.clear();
            let outcome = run_model(m, &mut opts);
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            let name = m.strip_prefix(&file).unwrap_or(m).to_string_lossy().replace('\\', "/");
            if opts.quiet {
                println!("{:>4}/{}  {:<8}  {:>8}  {}", k + 1, models.len(), outcome.word(), og_engine::model::fmt_duration(ms), name);
            } else {
                println!();
            }
            summary.push(Checked { name, outcome, ms, problems: std::mem::take(&mut opts.problems) });
        }
        let width = summary.iter().map(|s| s.name.chars().count()).max().unwrap_or(0);
        if !opts.quiet {
            println!();
        }
        opts.say("INFO ", &format!("{} models in {}:", summary.len(), file.display()));
        for c in &summary {
            opts.say("INFO ", &format!("  {:<width$}  {:<8}  {}", c.name, c.outcome.word(), og_engine::model::fmt_duration(c.ms), width = width));
        }
        // What went wrong, model by model, so that it can be read without the logs.
        let troubled: Vec<&Checked> = summary.iter().filter(|c| !c.problems.is_empty()).collect();
        if !troubled.is_empty() {
            println!();
            println!("What went wrong or was warned about:");
            for c in &troubled {
                println!("  {}", c.name);
                for (tag, node, msg) in c.problems.iter().take(12) {
                    if node.is_empty() {
                        println!("    {} {}", tag, msg);
                    } else {
                        println!("    {} {}: {}", tag, node, msg);
                    }
                }
                if c.problems.len() > 12 {
                    println!("    … and {} more", c.problems.len() - 12);
                }
            }
        }
        let count = |o: Outcome| summary.iter().filter(|c| c.outcome == o).count();
        let total_ms: f64 = summary.iter().map(|c| c.ms).sum();
        println!();
        println!(
            "{} models: {} OK, {} with warnings, {} with errors{}, in {}",
            summary.len(),
            count(Outcome::Ok),
            count(Outcome::Warnings),
            count(Outcome::Errors),
            if count(Outcome::Locked) > 0 { format!(", {} running already", count(Outcome::Locked)) } else { String::new() },
            og_engine::model::fmt_duration(total_ms)
        );
        if let Some(path) = report_path {
            match write_report(&path, &file, &summary, started_all) {
                Ok(()) => println!("The report is in {}", path.display()),
                Err(e) => {
                    eprintln!("ERROR The report cannot be written to {}: {}", path.display(), e);
                    return ExitCode::from(1);
                }
            }
        }
        return summary.iter().map(|s| s.outcome).max().unwrap_or(Outcome::Ok).code();
    }
    if report_path.is_some() || recursive {
        return usage("--report and --recursive are for a folder of models.");
    }
    run_model(&file, &mut opts).code()
}

/// How one model of a folder went.
struct Checked {
    /// Its path from the folder.
    name: String,
    outcome: Outcome,
    ms: f64,
    /// How bad, the node, and what was said.
    problems: Vec<(&'static str, String, String)>,
}

/// The models in a folder, and in the folders in it when `recursive`. The folders of runs
/// and of results, and hidden ones, are passed by.
fn models_in(dir: &Path, recursive: bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            let passed = name.starts_with('.') || name.ends_with(".runs") || matches!(name.as_str(), "out" | "target" | "http-cache");
            if recursive && !passed {
                out.extend(models_in(&p, true));
            }
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ographis"))
            || (p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) && is_model(&p))
        {
            out.push(p);
        }
    }
    out
}

/// Whether a .json file is a model, with nodes, rather than data, such as GeoJSON or
/// CityJSON beside the models.
fn is_model(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .is_some_and(|v| v.get("nodes").is_some_and(|n| n.is_array()))
}

/// The report of a folder of models: Markdown, HTML or JSON, by the extension of the file.
fn write_report(path: &Path, folder: &Path, summary: &[Checked], started: chrono::DateTime<chrono::Local>) -> std::io::Result<()> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let when = started.format("%Y-%m-%d %H:%M").to_string();
    let count = |o: Outcome| summary.iter().filter(|c| c.outcome == o).count();
    let head =
        format!("{} models: {} OK, {} with warnings, {} with errors", summary.len(), count(Outcome::Ok), count(Outcome::Warnings), count(Outcome::Errors));
    let version = env!("CARGO_PKG_VERSION");
    let text = match ext.as_str() {
        "json" => {
            let models: Vec<serde_json::Value> = summary
                .iter()
                .map(|c| {
                    serde_json::json!({
                        "model": c.name,
                        "outcome": c.outcome.word(),
                        "ms": (c.ms * 10.0).round() / 10.0,
                        "problems": c.problems.iter().map(|(t, n, m)| serde_json::json!({"level": t.trim(), "node": n, "message": m})).collect::<Vec<_>>(),
                    })
                })
                .collect();
            serde_json::to_string_pretty(&serde_json::json!({"folder": folder.display().to_string(), "started": when, "version": version, "models": models}))
                .unwrap_or_default()
        }
        "html" | "htm" => {
            let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            let mut rows = String::new();
            for c in summary {
                let colour = match c.outcome {
                    Outcome::Ok => "#1a7f37",
                    Outcome::Warnings => "#9a6700",
                    _ => "#cf222e",
                };
                let problems: String = c
                    .problems
                    .iter()
                    .map(|(t, n, m)| {
                        format!(
                            "<div class=\"{}\">{}{}</div>",
                            t.trim().to_lowercase(),
                            if n.is_empty() { String::new() } else { format!("<b>{}</b>: ", esc(n)) },
                            esc(m)
                        )
                    })
                    .collect();
                rows.push_str(&format!(
                    "<tr><td>{}</td><td style=\"color:{}\"><b>{}</b></td><td class=\"num\">{}</td><td>{}</td></tr>\n",
                    esc(&c.name),
                    colour,
                    c.outcome.word(),
                    og_engine::model::fmt_duration(c.ms),
                    problems
                ));
            }
            format!(
                "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Models in {folder}</title>\n<style>\nbody{{font-family:system-ui,sans-serif;margin:2rem;color:#1f2328}}\ntable{{border-collapse:collapse;width:100%}}\ntd,th{{border-bottom:1px solid #d0d7de;padding:.35rem .6rem;text-align:left;vertical-align:top}}\n.num{{text-align:right;white-space:nowrap}}\n.error{{color:#cf222e}}\n.warn{{color:#9a6700}}\n</style></head><body>\n<h1>Models in {folder}</h1>\n<p>{head}. Run {when} with Ographis {version}.</p>\n<table><tr><th>Model</th><th>Outcome</th><th class=\"num\">Time</th><th>Warnings and errors</th></tr>\n{rows}</table>\n</body></html>\n",
                folder = esc(&folder.display().to_string()),
                head = head,
                when = when,
                version = version,
                rows = rows
            )
        }
        _ => {
            let mut md = format!(
                "# Models in {}\n\n{}. Run {} with Ographis {}.\n\n| Model | Outcome | Time |\n|---|---|---:|\n",
                folder.display(),
                head,
                when,
                version
            );
            for c in summary {
                md.push_str(&format!("| {} | {} | {} |\n", c.name.replace('|', "\\|"), c.outcome.word(), og_engine::model::fmt_duration(c.ms)));
            }
            let troubled: Vec<&Checked> = summary.iter().filter(|c| !c.problems.is_empty()).collect();
            if !troubled.is_empty() {
                md.push_str("\n## Warnings and errors\n");
                for c in troubled {
                    md.push_str(&format!("\n### {}\n\n", c.name));
                    for (t, n, m) in &c.problems {
                        if n.is_empty() {
                            md.push_str(&format!("- **{}** {}\n", t.trim(), m));
                        } else {
                            md.push_str(&format!("- **{}** {}: {}\n", t.trim(), n, m));
                        }
                    }
                }
            }
            md
        }
    };
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, og_engine::bugreport::scrub(&text))
}

/// Runs one model and prints its log, with a lock, a log of its own and a line in its
/// history. Says how it ended.
fn run_model(file: &Path, opts: &mut RunArgs) -> Outcome {
    use og_engine::history;
    let started = chrono::Local::now().naive_local();
    // A model that runs already, as from a schedule that comes round before the last run
    // is done, is not started again.
    let _lock = if opts.lock {
        match history::lock(file, "og", opts.lock_hours) {
            Ok(l) => Some(l),
            Err(h) => {
                opts.say(
                    "ERROR",
                    &format!(
                        "{} is running already, {}. It was not started again. If that run has crashed, remove the lock with og history --unlock.",
                        file.display(),
                        h.describe()
                    ),
                );
                opts.problems.push(("ERROR", String::new(), "It was running already, and was not started again.".into()));
                return Outcome::Locked;
            }
        }
    } else {
        None
    };
    let log_name = if opts.history {
        let path = history::log_file(file, started);
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")));
        match std::fs::File::create(&path) {
            Ok(f) => {
                opts.run_log = Some(f);
                path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            }
            Err(e) => {
                eprintln!("WARN  The log of the run cannot be kept in {}: {}", path.display(), e);
                String::new()
            }
        }
    } else {
        String::new()
    };
    let outcome = run_model_inner(file, opts, started, &log_name);
    opts.run_log = None;
    if opts.history && opts.keep_logs > 0 {
        history::clean_logs(file, opts.keep_logs);
    }
    outcome
}

fn run_model_inner(file: &Path, opts: &mut RunArgs, started: chrono::NaiveDateTime, log_name: &str) -> Outcome {
    let mut ws = match Workspace::load(file) {
        Ok(w) => w,
        Err(e) => {
            opts.say("ERROR", &format!("{}: {}", file.display(), e));
            opts.problems.push(("ERROR", String::new(), e.to_string()));
            return Outcome::Errors;
        }
    };
    // The names of the nodes, for the summary of what went wrong.
    let labels: std::collections::HashMap<String, String> = ws.nodes.iter().map(|n| (n.id.clone(), n.label().to_string())).collect();
    let base = file.parent().filter(|p| !p.as_os_str().is_empty()).map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    for (name, value) in &opts.vars {
        ws.set_variable(name, value);
    }
    // A password is not written in the log.
    let shown_vars: Vec<String> =
        ws.variables.iter().map(|v| if og_engine::run::is_secret(&v.name) { format!("{}=…", v.name) } else { format!("{}={}", v.name, v.value) }).collect();
    let head = if shown_vars.is_empty() { format!("Running {}", file.display()) } else { format!("Running {} with {}", file.display(), shown_vars.join(", ")) };
    opts.say("INFO ", &head);
    let backend = GdalBackend::new();
    // The log is printed as it is written, so that a long run shows how far it has come.
    let sample = opts.sample;
    // Without anything to look at afterwards, what each step made is let go when it is used.
    let lean = opts.inspect.is_empty();
    let report = &mut |p: Progress| {
        if let Progress::Log { entry } = p {
            let tag = match entry.level {
                Level::Info => "INFO ",
                Level::Warn => "WARN ",
                Level::Error => "ERROR",
            };
            // What went wrong, by node; not the line at the end that counts it up, nor the
            // nodes that were skipped because of it.
            if tag != "INFO " && !entry.msg.starts_with("Run ended") && !entry.msg.ends_with("skipped because a node upstream failed") {
                let node = entry.node.as_ref().map(|id| labels.get(id).cloned().unwrap_or_else(|| id.clone())).unwrap_or_default();
                let msg = entry.msg.strip_prefix(&format!("{}: ", node)).unwrap_or(&entry.msg).to_string();
                opts.problems.push((tag, node, msg));
            }
            opts.say(tag, &entry.msg);
        }
    };
    let result = og_engine::run_opts(&ws, Some(&backend), &base, report, og_engine::RunOptions { sample, lean, ..Default::default() });
    let rows = opts.rows;
    for spec in &opts.inspect {
        let (id, port) = match spec.split_once(':') {
            Some((a, b)) => (a, Some(b)),
            None => (spec.as_str(), None),
        };
        println!();
        let node = match ws.nodes.iter().find(|n| n.id == id) {
            Some(n) => n,
            None => {
                println!("There is no node {}. Available: {}.", id, ws.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>().join(", "));
                continue;
            }
        };
        let res = match result.nodes.get(id) {
            Some(r) => r,
            None => continue,
        };
        if let Some(e) = &res.error {
            println!("{}: {}", node.label(), e);
            continue;
        }
        // A writer has no output ports, so what came in is shown there.
        let (map, default_port) = if res.outputs.is_empty() { (&res.inputs, "Input") } else { (&res.outputs, "") };
        let mut ports: Vec<&String> = map.keys().collect();
        ports.sort();
        let chosen = port.map(|p| p.to_string()).or_else(|| {
            if ports.len() == 1 {
                Some(ports[0].clone())
            } else if !default_port.is_empty() {
                Some(default_port.to_string())
            } else {
                None
            }
        });
        let shown: Vec<&String> = match &chosen {
            Some(p) => ports.iter().copied().filter(|x| *x == p).collect(),
            None => ports.clone(),
        };
        if shown.is_empty() {
            println!(
                "There is no port {} on {}. Available: {}.",
                port.unwrap_or(""),
                node.label(),
                ports.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            );
        }
        for p in shown {
            print_table(&format!("{} · {}", node.label(), p), &map[p], rows);
        }
    }
    if opts.history {
        let mut run = og_engine::history::Run::of(&result, started, "og", false);
        run.log = log_name.to_string();
        if let Err(e) = og_engine::history::record(file, &run) {
            eprintln!("WARN  {}", e);
        }
        if let Err(e) = og_engine::history::record_lineage(file, &ws, &result, &run) {
            eprintln!("WARN  {}", e);
        }
    }
    if result.errors > 0 {
        Outcome::Errors
    } else if result.warnings > 0 {
        Outcome::Warnings
    } else {
        Outcome::Ok
    }
}

fn cmd_history(args: &[String]) -> ExitCode {
    let (mut file, mut last, mut unlock) = (None, 20usize, false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--last" | "-n" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse().ok()) {
                    Some(v) => last = v,
                    None => return usage("--last needs a whole number."),
                }
            }
            "--unlock" => unlock = true,
            a if a.starts_with('-') => return usage(&format!("Unknown option: {}", a)),
            a => file = Some(PathBuf::from(a)),
        }
        i += 1;
    }
    let Some(file) = file else { return usage("Say which model to show the history of.") };
    if unlock {
        if og_engine::history::unlock(&file) {
            println!("The lock of {} was removed.", file.display());
        } else {
            println!("{} has no lock.", file.display());
        }
        return ExitCode::SUCCESS;
    }
    if let Some(h) = og_engine::history::holder(&file, 24.0) {
        println!("Running now, {}.", h.describe());
    }
    let runs = og_engine::history::history(&file);
    if runs.is_empty() {
        println!("{} has not been run with a history yet.", file.display());
        return ExitCode::SUCCESS;
    }
    println!("{} — the latest {} of {} runs, in {}", file.display(), last.min(runs.len()), runs.len(), og_engine::history::runs_dir(&file).display());
    println!("{:<19}  {:>8}  {:<8}  {:>8}  {:>5}  {:<7}  log / message", "started", "seconds", "outcome", "written", "files", "by");
    for r in runs.iter().take(last) {
        let tail = if r.message.is_empty() { r.log.clone() } else { format!("{}  {}", r.log, r.message) };
        println!("{:<19}  {:>8}  {:<8}  {:>8}  {:>5}  {:<7}  {}", r.started, r.seconds, r.outcome, r.written, r.files, r.by, tail);
    }
    ExitCode::SUCCESS
}

fn cell(v: &Value) -> String {
    let s = match v {
        Value::Null => "–".to_string(),
        other => other.to_text(),
    };
    let s = s.replace('\n', " ");
    if s.chars().count() > 30 {
        s.chars().take(29).collect::<String>() + "…"
    } else {
        s
    }
}

fn print_table(title: &str, t: &Table, rows: usize) {
    println!("{} — {} features · {}", title, t.len(), crs_label(t.crs));
    if t.fields.is_empty() && t.is_empty() {
        return;
    }
    let numeric: Vec<bool> = t.fields.iter().map(|f| f.ty != og_engine::FieldType::Text).collect();
    let mut head = vec!["#".to_string()];
    if t.crs.is_some() {
        head.push("geometry".to_string());
    }
    head.extend(t.field_names());
    let mut body: Vec<Vec<String>> = Vec::new();
    for (i, f) in t.features.iter().take(rows).enumerate() {
        let mut r = vec![(i + 1).to_string()];
        if t.crs.is_some() {
            r.push(f.geom.as_ref().map(geom::type_name).unwrap_or("–").to_string());
        }
        r.extend(f.attrs.iter().map(cell));
        body.push(r);
    }
    let width: Vec<usize> = (0..head.len()).map(|c| body.iter().map(|r| r[c].chars().count()).chain([head[c].chars().count()]).max().unwrap_or(0)).collect();
    let offset = head.len() - t.fields.len();
    let line = |r: &[String]| {
        r.iter()
            .enumerate()
            .map(|(c, s)| {
                let pad = " ".repeat(width[c] - s.chars().count());
                let right = c == 0 || (c >= offset && numeric[c - offset]);
                if right {
                    format!("{}{}", pad, s)
                } else {
                    format!("{}{}", s, pad)
                }
            })
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_string()
    };
    println!("{}", line(&head));
    for r in &body {
        println!("{}", line(r));
    }
    if t.len() > rows {
        println!("… and {} more. Show more with --rows.", t.len() - rows);
    }
}

fn cmd_info(args: &[String]) -> ExitCode {
    let path = match args.first() {
        Some(p) => Path::new(p),
        None => return usage("Give a file."),
    };
    if !path.exists() {
        eprintln!("ERROR The file does not exist: {}", path.display());
        return ExitCode::from(1);
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let plain_json = og_engine::nodes::is_plain_json(path);
    if plain_json || matches!(ext.as_str(), "csv" | "txt" | "tsv") {
        let mut notes = Notes::default();
        let read = if plain_json {
            og_engine::json::read_table(path, None, og_engine::json::Lists::Text, false, &mut notes)
        } else {
            csv_io::read_csv(path, &CsvReadOpts::default(), &mut notes)
        };
        return match read {
            Ok(t) => {
                println!("{}", path.display());
                println!("  {} rows · {} · {}", t.len(), crs_label(t.crs), notes.info.join(", "));
                for f in &t.fields {
                    println!("    {:<24} {}", f.name, f.ty.label());
                }
                for w in &notes.warnings {
                    println!("  WARN  {}", w);
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("ERROR {}", e);
                ExitCode::from(1)
            }
        };
    }
    match GdalBackend::new().layers(path) {
        Ok(layers) => {
            println!("{}", path.display());
            for l in layers {
                let crs = match (l.crs, &l.crs_name) {
                    (Some(c), _) => crs_label(Some(c)),
                    (None, Some(n)) => format!("{} (no EPSG code)", n),
                    (None, None) => "no coordinate system".to_string(),
                };
                println!("  {} — {} features · {} · {}", l.name, l.count.map(|c| c.to_string()).unwrap_or_else(|| "unknown number of".into()), l.geometry, crs);
                for f in &l.fields {
                    println!("    {:<24} {}", f.name, f.ty.label());
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("ERROR {}", e);
            ExitCode::from(1)
        }
    }
}

fn cmd_connections() -> ExitCode {
    let file = og_engine::settings::settings_file();
    println!("Settings: {}", file.as_ref().map_or("no folder for settings".to_string(), |f| f.display().to_string()));
    match og_engine::settings::Settings::load() {
        Err(e) => {
            eprintln!("{}", e);
            ExitCode::from(1)
        }
        Ok(s) => {
            if s.connections.is_empty() {
                println!("No database connections. Add them in the program under Edit → Settings.");
            }
            for c in &s.connections {
                let host = if c.host.is_empty() { "localhost" } else { &c.host };
                let port = if c.port.is_empty() { "5432" } else { &c.port };
                println!("{}  ·  {} {} on {}:{} as {}", c.name, c.kind, c.database, host, port, if c.user.is_empty() { "-" } else { &c.user });
            }
            for c in &s.apis {
                let kind = og_engine::web::AUTH_KINDS.iter().find(|k| k.0 == c.auth).map_or(c.auth.as_str(), |k| k.1);
                let only = if c.base_url.trim().is_empty() { String::new() } else { format!(", only for {}", c.base_url.trim()) };
                println!("{}  ·  API: {}{}", c.name, kind, only);
            }
            ExitCode::SUCCESS
        }
    }
}

fn cmd_nodes() -> ExitCode {
    for t in NODE_TYPES.iter() {
        let group = match t.group {
            Group::Reader => "input",
            Group::Transformer => "tool",
            Group::Writer => "output",
        };
        // The name in workspace files, and what the tool is called in the program.
        let shown = if t.title == t.name { String::new() } else { format!(" · {}", t.title) };
        let kept = match (t.hidden, t.name) {
            (true, "PostgisReader") => ", in the program the PostGIS button of Input",
            (true, "PostgisWriter") => ", in the program the PostGIS button of Output",
            (true, "LayeredPdfWriter") => ", in the program the format GeoSpatial PDF of Output",
            (true, "QgisProjectWriter") => ", in the program the format QGIS project of Output",
            (true, "SldWriter") => ", in the program the format SLD styles of Output",
            (true, "WebMapWriter") => ", in the program the format Web map of Output",
            (true, _) => ", kept for older models and not offered in the program",
            _ => "",
        };
        println!("{}{} ({}{})", t.name, shown, group, kept);
        println!("  {}", t.desc);
        if !t.inputs.is_empty() {
            println!("  in:  {}", t.inputs.join(", "));
        }
        if t.ports.is_some() {
            println!("  out: as the settings say, such as {}", t.outputs.join(", "));
        } else if !t.outputs.is_empty() {
            println!("  out: {}", t.outputs.join(", "));
        }
        for p in t.params {
            let kind = match p.kind {
                ParamKind::AttributeTable(_) => " [list of {name, action: keep | rename | remove, to}]".to_string(),
                ParamKind::NewAttributes(_) => " [list of {name, value}]".to_string(),
                ParamKind::Cases(_) => " [list of {name, test}, in order]".to_string(),
                ParamKind::Values(..) => " [list of values]".to_string(),
                ParamKind::Choice(list) => format!(" [{}]", list.iter().map(|c| if c.0.is_empty() { "empty" } else { c.0 }).collect::<Vec<_>>().join(" | ")),
                _ => String::new(),
            };
            let default = if p.default.is_empty() { String::new() } else { format!(" = {}", p.default) };
            let hint = if p.hint.is_empty() { String::new() } else { format!(" — {}", p.hint) };
            println!("    {}{}{}  {}{}", p.key, default, kind, p.label, hint);
        }
        println!();
    }
    println!("Expressions follow QGIS: fields are written by name or in \"double quotes\", text in 'single quotes'.");
    println!("Operators: + - * / // % || = <> < <= > >= AND OR NOT IS NULL IN LIKE ILIKE. Variables: $area and $length in m² and m.");
    for h in og_engine::expr::function_help() {
        println!("  {}", h);
    }
    ExitCode::SUCCESS
}

/// Writes a text to standard output. A reader that stops early, such as head, is no fault.
fn print_out(text: &str) -> ExitCode {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", text);
    ExitCode::SUCCESS
}

fn cmd_check(args: &[String]) -> ExitCode {
    let Some(path) = args.first().map(PathBuf::from) else {
        eprintln!("Write the model to check: og check model.ographis");
        return ExitCode::from(2);
    };
    let files: Vec<PathBuf> = if path.is_dir() {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&path)
            .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ographis"))).collect())
            .unwrap_or_default();
        v.sort();
        v
    } else {
        vec![path]
    };
    let mut fine = true;
    for file in &files {
        let text = match std::fs::read_to_string(file) {
            Ok(t) => t,
            Err(e) => {
                println!("ERROR {}: cannot be read: {}", file.display(), e);
                fine = false;
                continue;
            }
        };
        let found = og_engine::reference::check(&text);
        let errors = found.iter().filter(|f| f.error).count();
        for f in &found {
            println!("{} {}: {}", if f.error { "ERROR" } else { "WARN " }, file.display(), f.message);
        }
        if found.is_empty() {
            println!("OK    {}", file.display());
        }
        fine &= errors == 0;
    }
    if fine {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn cmd_doctor() -> ExitCode {
    let mut ok = true;
    for c in GdalBackend::new().doctor() {
        match c.result {
            Ok(v) => println!("OK    {}: {}", c.what, v),
            Err(e) => {
                // PostGIS is not needed yet, and the program works without reading workbooks.
                let optional = c.what.contains("PostGIS") || c.what.contains("(reading)");
                ok &= optional;
                println!("{} {}: {}", if optional { "–    " } else { "ERROR" }, c.what, e);
            }
        }
    }
    println!("{}", if ok { "The installation works." } else { "The installation needs attention. See docs/BUILD-WINDOWS.md." });
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

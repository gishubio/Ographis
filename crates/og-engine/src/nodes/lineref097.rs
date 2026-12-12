//! Overlay along lines, added in 0.97.3: linear referencing of two kinds of stretches on the
//! same lines, such as the speed limits and the road classes of NVDB. Each stretch on Lines
//! is cut where a stretch on Events begins or ends within it, and each piece gets the
//! attributes of the event that covers it. Run again with another stream on Events, a third
//! kind joins in, as the pieces keep their measures.

use super::geom_transform::number_param;
use super::vector093::{lines_of, merge_lines, part_of};
use super::*;
use crate::model::{fmt_count, Field, FieldType, Table, Value};
use geo::{Euclidean, Geometry, Length, LineString};
use std::collections::HashMap;

const WITHOUT: &[(&str, &str)] = &[("keep", "Are kept, with the attributes of the events empty"), ("other", "Go to Other")];

const PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "line_key",
        label: "Line key of the stretches",
        kind: ParamKind::Attribute("Lines"),
        default: "",
        hint: "Which line, such as a road link, each stretch on Lines lies on: Element_Id in NVDB",
    },
    ParamSpec {
        key: "line_from",
        label: "From",
        kind: ParamKind::Attribute("Lines"),
        default: "",
        hint: "Where each stretch on Lines begins along its line: Start_Measure in NVDB. Its geometry runs from here",
    },
    ParamSpec { key: "line_to", label: "To", kind: ParamKind::Attribute("Lines"), default: "", hint: "Where it ends: End_Measure in NVDB" },
    ParamSpec {
        key: "event_key",
        label: "Line key of the events",
        kind: ParamKind::Attribute("Events"),
        default: "",
        hint: "The same for the events. Empty: the same name as on Lines",
    },
    ParamSpec {
        key: "event_from",
        label: "Events from",
        kind: ParamKind::Attribute("Events"),
        default: "",
        hint: "Where each event begins, in the same measures. Empty: the same name as on Lines",
    },
    ParamSpec {
        key: "event_to",
        label: "Events to",
        kind: ParamKind::Attribute("Events"),
        default: "",
        hint: "Where each event ends. Empty: the same name as on Lines",
    },
    ParamSpec {
        key: "attributes",
        label: "Attributes to fetch",
        kind: ParamKind::Attributes("Events"),
        default: "",
        hint: "From the event that covers each piece, such as Klass. Empty fetches all but the key and the measures",
    },
    ParamSpec {
        key: "prefix",
        label: "Prefix",
        kind: ParamKind::Text,
        default: "",
        hint: "Put in front of the fetched names, such as class_. Without it, a name the stretches already have is not fetched",
    },
    ParamSpec { key: "without", label: "Pieces without an event", kind: ParamKind::Choice(WITHOUT), default: "keep", hint: "" },
    ParamSpec {
        key: "tolerance",
        label: "Tolerance",
        kind: ParamKind::Text,
        default: "0.000001",
        hint: "Ends closer than this, in the units of the measures, are the same place, so that rounding makes no slivers. NVDB measures shares of a link from 0 to 1",
    },
];

/// One event: where it lies along its line, and its row.
struct Event {
    from: f64,
    to: f64,
    row: usize,
}

fn run_overlay(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let lines = input(inp, "Lines");
    let events = input(inp, "Events");
    let named = |k: &str| p.get(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let lk_name = p.need("line_key", "Choose the attribute of the stretches on Lines that says which line they lie on.")?;
    let lf_name = p.need("line_from", "Choose the attribute with where each stretch on Lines begins.")?;
    let lt_name = p.need("line_to", "Choose the attribute with where each stretch on Lines ends.")?;
    let (lk, lf, lt) = (lines.need_field(&lk_name)?, lines.need_field(&lf_name)?, lines.need_field(&lt_name)?);
    let tolerance = number_param(p, "tolerance", "Tolerance")?.unwrap_or(1e-6).max(0.0);
    let keep_without = p.get("without").as_deref() != Some("other");

    // The events by their line, with the attributes to fetch. An attribute asked for that no
    // event has, as when a web API leaves out empty values or nothing came in on Events, is
    // made empty, so that what comes after finds it.
    let prefix = p.get("prefix").unwrap_or_default();
    let wanted = p.list("attributes");
    let mut by_line: HashMap<String, Vec<Event>> = HashMap::new();
    let mut fetched: Vec<(Option<usize>, String, FieldType)> = Vec::new();
    let mut clashes = Vec::new();
    let mut take = |at: Option<usize>, name: String, ty: FieldType, fetched: &mut Vec<(Option<usize>, String, FieldType)>| {
        if lines.field_index(&name).is_some() || fetched.iter().any(|f| f.1 == name) {
            clashes.push(name);
        } else {
            fetched.push((at, name, ty));
        }
    };
    if events.features.is_empty() {
        for n in &wanted {
            take(None, format!("{}{}", prefix, n), FieldType::Text, &mut fetched);
        }
    } else {
        let ek = events.need_field(&named("event_key").unwrap_or(lk_name.clone()))?;
        let ef = events.need_field(&named("event_from").unwrap_or(lf_name.clone()))?;
        let et = events.need_field(&named("event_to").unwrap_or(lt_name.clone()))?;
        if wanted.is_empty() {
            for i in (0..events.fields.len()).filter(|i| ![ek, ef, et].contains(i)) {
                take(Some(i), format!("{}{}", prefix, events.fields[i].name), events.fields[i].ty, &mut fetched);
            }
        } else {
            let mut missing = Vec::new();
            for n in &wanted {
                let at = events.field_index(n);
                if at.is_none() {
                    missing.push(n.clone());
                }
                take(at, format!("{}{}", prefix, n), at.map_or(FieldType::Text, |i| events.fields[i].ty), &mut fetched);
            }
            if !missing.is_empty() {
                ctx.notes.info(format!("no event has {}, so it is empty", missing.join(", ")));
            }
        }
        let mut unusable = 0usize;
        for (row, f) in events.features.iter().enumerate() {
            match (f.attrs[ef].as_f64(), f.attrs[et].as_f64()) {
                (Some(a), Some(b)) if !f.attrs[ek].is_null() => {
                    by_line.entry(f.attrs[ek].to_text()).or_default().push(Event { from: a.min(b), to: a.max(b), row });
                }
                _ => unusable += 1,
            }
        }
        if unusable > 0 {
            ctx.notes.warn(format!("{} events have no line key or no measures, and were left out.", fmt_count(unusable as u64)));
        }
    }
    if !clashes.is_empty() {
        ctx.notes.warn(format!("Not taken from Events, since the names are already there: {}. Give a prefix to take them.", clashes.join(", ")));
    }

    let mut fields = lines.fields.clone();
    for (_, name, ty) in &fetched {
        fields.push(Field::new(name.clone(), *ty));
    }
    // The measures of the pieces are decimals, also where the stretches had whole numbers.
    for at in [lf, lt] {
        fields[at].ty = FieldType::Real;
    }
    let mut out = Table { fields: fields.clone(), crs: lines.crs, ..lines.like() };
    let mut other = Table { fields, crs: lines.crs, ..lines.like() };
    let empty = vec![Value::Null; fetched.len()];
    let (mut whole, mut cut, mut several, mut without) = (0usize, 0usize, 0usize, 0usize);
    for f in &lines.features {
        let key = f.attrs[lk].to_text();
        let (Some(from), Some(to)) = (f.attrs[lf].as_f64(), f.attrs[lt].as_f64()) else {
            // Without measures it cannot be cut: on as it is.
            let mut g = f.clone();
            g.attrs.extend(empty.iter().cloned());
            whole += 1;
            if keep_without {
                out.features.push(g)
            } else {
                other.features.push(g)
            }
            continue;
        };
        let (lo, hi) = (from.min(to), from.max(to));
        let near: Vec<&Event> = by_line.get(&key).map(|v| v.iter().filter(|e| e.from < hi - tolerance && e.to > lo + tolerance).collect()).unwrap_or_default();
        // Where the pieces begin and end: the ends of the stretch and of the events within it.
        let mut breaks = vec![lo, hi];
        for e in &near {
            for m in [e.from, e.to] {
                if m > lo + tolerance && m < hi - tolerance {
                    breaks.push(m);
                }
            }
        }
        breaks.sort_by(f64::total_cmp);
        breaks.dedup_by(|b, a| (*b - *a).abs() <= tolerance);
        if let Some(last) = breaks.last_mut() {
            *last = hi;
        }
        let line: Option<LineString<f64>> = f
            .geom
            .as_ref()
            .and_then(|g| merge_lines(lines_of(g), 1e-6).into_iter().map(|(l, _)| l).max_by(|a, b| Euclidean.length(a).total_cmp(&Euclidean.length(b))));
        let length = line.as_ref().map(|l| Euclidean.length(l)).unwrap_or(0.0);
        let pieces: Vec<(f64, f64)> = breaks.windows(2).map(|w| (w[0], w[1])).filter(|(a, b)| b - a > tolerance).collect();
        if pieces.len() > 1 {
            cut += 1;
        }
        for (a, b) in pieces {
            let middle = (a + b) / 2.0;
            let covering: Vec<&&Event> = near.iter().filter(|e| e.from <= middle && middle <= e.to).collect();
            if covering.len() > 1 {
                several += 1;
            }
            let mut g = f.clone();
            // The piece keeps the direction of its stretch.
            let (pa, pb) = if from <= to { (a, b) } else { (b, a) };
            g.attrs[lf] = Value::Real(pa);
            g.attrs[lt] = Value::Real(pb);
            match covering.first() {
                Some(e) => g.attrs.extend(fetched.iter().map(|(i, _, _)| i.map_or(Value::Null, |i| events.features[e.row].attrs[i].clone()))),
                None => g.attrs.extend(empty.iter().cloned()),
            }
            let is_whole = (a - lo).abs() <= tolerance && (b - hi).abs() <= tolerance;
            if !is_whole {
                // The geometry runs from `from` to `to`: each measure is a share of its length.
                let span = to - from;
                g.geom = line.as_ref().and_then(|l| {
                    let at = |m: f64| if span.abs() > 0.0 { ((m - from) / span).clamp(0.0, 1.0) * length } else { 0.0 };
                    part_of(l, at(a), at(b)).map(Geometry::LineString)
                });
                g.z = None;
            }
            if covering.is_empty() {
                without += 1;
                if !keep_without {
                    other.features.push(g);
                    continue;
                }
            }
            out.features.push(g);
        }
    }
    if several > 0 {
        ctx.notes.warn(format!(
            "{} pieces lie under more than one event, and got the attributes of the first. Events of one kind that overlap on the same line may be worth a look.",
            fmt_count(several as u64)
        ));
    }
    if whole > 0 {
        ctx.notes.warn(format!("{} stretches have no measures, and went on whole without events.", fmt_count(whole as u64)));
    }
    ctx.notes.info(format!(
        "{} stretches, {} of them cut, into {} pieces; {} without an event",
        fmt_count(lines.len() as u64),
        fmt_count(cut as u64),
        fmt_count((out.len() + other.len()) as u64),
        fmt_count(without as u64)
    ));
    Ok(vec![("Output".into(), out), ("Other".into(), other)])
}

pub(super) const TYPES: &[NodeType] = &[NodeType {
    name: "EventOverlay",
    title: "Overlay along lines",
    hidden: false,
    group: Group::Transformer,
    category: "Geometry",
    desc: "Linear referencing: two kinds of stretches along the same lines, such as the speed limits and the road classes of NVDB, made into one. Each stretch on Lines is cut where an event on Events begins or ends within it, by their measures along the line, and each piece gets the attributes of the event that covers it. The pieces keep their measures, so a third kind can be laid on in the same way.",
    inputs: &["Lines", "Events"],
    outputs: &["Output", "Other"],
    ports: None,
    params: PARAMS,
    run: run_overlay,
    summary: |p| {
        let what = p.list("attributes").join(", ");
        if what.is_empty() { p.get("line_key").unwrap_or_default() } else { what }
    },
}];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Feature, Field, FieldType, Table, Value};
    use geo::{line_string, Geometry};

    fn stretches(rows: &[(&str, f64, f64, Value)], name: &str, with_geometry: bool) -> Table {
        Table {
            fields: vec![
                Field::new("Element_Id", FieldType::Text),
                Field::new("Start_Measure", FieldType::Real),
                Field::new("End_Measure", FieldType::Real),
                Field::new(name, FieldType::Int),
            ],
            features: rows
                .iter()
                .map(|(k, a, b, v)| {
                    // Link 1:1 runs 100 m east from the origin: a share is a hundredth of it.
                    let g = with_geometry.then(|| Geometry::LineString(line_string![(x: a * 100.0, y: 0.0), (x: b * 100.0, y: 0.0)]));
                    Feature::new(vec![Value::Text(k.to_string()), Value::Real(*a), Value::Real(*b), v.clone()], g)
                })
                .collect(),
            crs: Some(3006),
            ..Default::default()
        }
    }

    #[test]
    fn stretches_are_cut_where_the_events_begin_and_end() {
        // Speed limits: 50 on the first 0.6 of the link, 70 on the rest; another link at 30.
        let speed = stretches(&[("1:1", 0.0, 0.6, Value::Int(50)), ("1:1", 0.6, 1.0, Value::Int(70)), ("2:2", 0.0, 1.0, Value::Int(30))], "speed", true);
        // Road classes: 3 up to 0.3, 5 from there, with a rounding at the end of the link.
        let class = stretches(&[("1:1", 0.0, 0.3, Value::Int(3)), ("1:1", 0.3000004, 0.9999997, Value::Int(5))], "Klass", false);
        let (out, notes) = run_for_test(
            "EventOverlay",
            &[("line_key", "Element_Id"), ("line_from", "Start_Measure"), ("line_to", "End_Measure"), ("attributes", "Klass")],
            vec![("Lines", speed), ("Events", class)],
        )
        .unwrap();
        let t = &out.iter().find(|o| o.0 == "Output").unwrap().1;
        let rows: Vec<(String, i64, Option<i64>, f64)> = t
            .features
            .iter()
            .map(|f| {
                let len = Euclidean.length(match f.geom.as_ref().unwrap() {
                    Geometry::LineString(l) => l,
                    g => panic!("{:?}", g),
                });
                (f.attrs[0].to_text(), f.attrs[3].as_f64().unwrap() as i64, f.attrs[4].as_f64().map(|v| v as i64), (len * 1000.0).round() / 1000.0)
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                ("1:1".to_string(), 50, Some(3), 30.0),
                ("1:1".to_string(), 50, Some(5), 30.0),
                ("1:1".to_string(), 70, Some(5), 40.0),
                ("2:2".to_string(), 30, None, 100.0),
            ],
            "cut at 0.3, no sliver at 0.3000004 or at the end; the other link whole and without a class"
        );
        assert_eq!(t.features[1].attrs[1].as_f64(), Some(0.3));
        assert!(notes.info.iter().any(|n| n.contains("3 stretches, 1 of them cut, into 4 pieces; 1 without an event")), "{:?}", notes.info);
        // Pieces without an event can go to Other instead.
        let speed = stretches(&[("2:2", 0.0, 1.0, Value::Int(30))], "speed", true);
        let class = stretches(&[("1:1", 0.0, 1.0, Value::Int(3))], "Klass", false);
        let (out, _) = run_for_test(
            "EventOverlay",
            &[("line_key", "Element_Id"), ("line_from", "Start_Measure"), ("line_to", "End_Measure"), ("prefix", "c_"), ("without", "other")],
            vec![("Lines", speed), ("Events", class)],
        )
        .unwrap();
        let other = &out.iter().find(|o| o.0 == "Other").unwrap().1;
        assert_eq!((out[0].1.len(), other.len()), (0, 1));
        assert_eq!(other.field_names().last().map(String::as_str), Some("c_Klass"), "all but the key and the measures, with the prefix");
        // An attribute no event has, as a web API leaves out empty values, is made empty; so
        // is one asked for when nothing came in on Events.
        let speed = stretches(&[("1:1", 0.0, 1.0, Value::Int(30))], "speed", true);
        for events in [stretches(&[("1:1", 0.0, 1.0, Value::Int(3))], "Klass", false), Table::default()] {
            let (out, notes) = run_for_test(
                "EventOverlay",
                &[("line_key", "Element_Id"), ("line_from", "Start_Measure"), ("line_to", "End_Measure"), ("attributes", "Beteckning")],
                vec![("Lines", speed.clone()), ("Events", events)],
            )
            .unwrap();
            assert_eq!(out[0].1.field_names().last().map(String::as_str), Some("Beteckning"), "{:?}", notes);
            assert!(out[0].1.features[0].attrs[4].is_null());
        }
    }
}

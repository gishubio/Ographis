//! Show over time: features that come and go at their times, such as houses by the year they
//! were built and pulled down, as frames for Draw map and Render 3D scene to draw with
//! *Frames by frame*. Each feature is kept once, with the first and last frame it is in, and
//! how many frames it takes to come and to go: on a map it fades in and out, in 3D it rises
//! from the ground and sinks back. A row without a shape for each frame tells its time.

use super::*;
use crate::model::{err, fmt_count, Feature, Field, FieldType, GbError, Result, Table, Value};

const SHOW_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "shown_from",
        label: "Shown from",
        kind: ParamKind::Expression("Features"),
        default: "",
        hint: "When each comes: a year, such as byggår, or a date or time, such as 2026-05-01. Empty: from the start",
    },
    ParamSpec {
        key: "shown_until",
        label: "Shown until",
        kind: ParamKind::Expression("Features"),
        default: "",
        hint: "When each goes: it is not shown from then on. Empty: to the end",
    },
    ParamSpec { key: "from", label: "From", kind: ParamKind::Text, default: "", hint: "The first moment of the film, such as 1900 or 2026-05-01. Empty: the first that comes" },
    ParamSpec { key: "to", label: "To", kind: ParamKind::Text, default: "", hint: "The last moment. Empty: the last that comes or goes" },
    ParamSpec {
        key: "frames",
        label: "Frames",
        kind: ParamKind::Text,
        default: "",
        hint: "How many moments to show, evenly spread from the first to the last. Empty: one for each year, or the whole number of what comes, up to 600; else 120",
    },
    ParamSpec {
        key: "fade",
        label: "Comes over",
        kind: ParamKind::Text,
        default: "5",
        hint: "Frames for each to come and to go: on a map it fades in and out, in Render 3D scene it rises from the ground and sinks back. 0: at once",
    },
];

/// The attributes that this tool gives, which Draw map and Render 3D scene read.
pub(crate) const FRAME_LAST: &str = "frame_last";
pub(crate) const FADE_IN: &str = "fade_in";
pub(crate) const FADE_OUT: &str = "fade_out";

/// The rows of a stream that are in a frame, each with how far it has come, from just
/// begun (near 0) to fully there (1). A stream from Show over time, with frame_last, has a
/// feature in each frame from its frame to its last; any other has those whose value is
/// the value of the frame.
pub(crate) fn rows_in_frame(t: &Table, k: usize, value: &str) -> Vec<(usize, f32)> {
    let last = t.field_index(FRAME_LAST);
    let at = last.and(crate::model::parse_number(value));
    match (last, at) {
        (Some(li), Some(v)) => {
            let fi = t.field_index(FADE_IN);
            let fo = t.field_index(FADE_OUT);
            let num = |f: &Feature, i: Option<usize>| i.and_then(|i| f.attrs[i].as_f64().or_else(|| crate::model::parse_number(&f.attrs[i].to_text())));
            t.features
                .iter()
                .enumerate()
                .filter_map(|(r, f)| {
                    let (a, b) = (num(f, Some(k))?, num(f, Some(li))?);
                    if v < a - 1e-9 || v > b + 1e-9 {
                        return None;
                    }
                    let (fin, fout) = (num(f, fi).unwrap_or(0.0).max(0.0), num(f, fo).unwrap_or(0.0).max(0.0));
                    let come = if fin > 0.0 { (v - a + 1.0) / (fin + 1.0) } else { 1.0 };
                    let go = if fout > 0.0 { (b - v + 1.0) / (fout + 1.0) } else { 1.0 };
                    Some((r, come.min(go).clamp(0.0, 1.0) as f32))
                })
                .collect()
        }
        _ => t.features.iter().enumerate().filter(|(_, f)| f.attrs[k].to_text() == value).map(|(r, _)| (r, 1.0)).collect(),
    }
}

/// When something is, as a number to count with: a year or another number as it is, or a
/// date or time as seconds.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Clock {
    Numbers,
    Times,
}

fn moment(v: &Value, clock: Clock) -> Option<f64> {
    if v.is_null() || v.to_text().trim().is_empty() {
        return None;
    }
    match clock {
        Clock::Numbers => v.as_f64().or_else(|| crate::model::parse_number(&v.to_text())),
        Clock::Times => crate::expr::seconds_of(v),
    }
}

fn is_number(v: &Value) -> bool {
    v.as_f64().is_some() || crate::model::parse_number(&v.to_text()).is_some()
}

/// The time of a frame as it is written on it: a year as a whole number, a date, or a date
/// and time, as fine as the frames are apart.
fn label(t: f64, step: f64, clock: Clock, whole: bool) -> String {
    match clock {
        Clock::Numbers if whole => format!("{}", t.round() as i64),
        Clock::Numbers => {
            let d = if step > 0.0 { (-step.log10()).ceil().clamp(0.0, 6.0) as usize } else { 2 };
            format!("{:.*}", d, t)
        }
        Clock::Times => {
            let Some(d) = chrono::DateTime::from_timestamp(t.round() as i64, 0).map(|d| d.naive_utc()) else { return String::new() };
            let day = 86_400.0;
            let f = if step >= 360.0 * day {
                "%Y"
            } else if step >= 28.0 * day {
                "%Y-%m"
            } else if step >= 0.99 * day {
                "%Y-%m-%d"
            } else if step >= 60.0 {
                "%Y-%m-%d %H:%M"
            } else {
                "%Y-%m-%d %H:%M:%S"
            };
            d.format(f).to_string()
        }
    }
}

fn set_field(t: &mut Table, name: &str, ty: FieldType) -> usize {
    match t.field_index(name) {
        Some(i) => {
            t.fields[i].ty = ty;
            i
        }
        None => {
            t.fields.push(Field::new(name, ty));
            for f in t.features.iter_mut() {
                f.attrs.push(Value::Null);
            }
            t.fields.len() - 1
        }
    }
}

fn run_show(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let t = input(inp, "Features");
    if t.is_empty() {
        return err("No features came in. Connect features with a time, such as houses with the year they were built.");
    }
    let names = t.field_names();
    let compile = |key: &str, what: &str| -> Result<Option<crate::expr::Compiled>> {
        match p.get(key).filter(|s| !s.trim().is_empty()) {
            None => Ok(None),
            Some(s) => crate::expr::compile(&s, &names).map(Some).map_err(|e| GbError(format!("{}: {}", what, e.0))),
        }
    };
    let from_expr = compile("shown_from", "Shown from")?;
    let until_expr = compile("shown_until", "Shown until")?;
    if from_expr.is_none() && until_expr.is_none() {
        return err("Say when each feature comes, when it goes, or both: an attribute such as byggår, or an expression.");
    }
    let eval = |e: &Option<crate::expr::Compiled>, f: &Feature, i: usize| -> Result<Value> {
        match e {
            None => Ok(Value::Null),
            Some(e) => e.eval(&crate::expr::Row { feature: f, index: i, geographic: None }).map_err(|e| super::attr_filter::at_row(e, i)),
        }
    };
    let mut comes = Vec::with_capacity(t.len());
    let mut goes = Vec::with_capacity(t.len());
    for (i, f) in t.features.iter().enumerate() {
        comes.push(eval(&from_expr, f, i)?);
        goes.push(eval(&until_expr, f, i)?);
    }
    // Years and other numbers are counted as they are; dates and times in seconds.
    let given = |k: &str| p.get(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let (from_text, to_text) = (given("from"), given("to"));
    let all_numbers = comes.iter().chain(goes.iter()).filter(|v| !v.is_null() && !v.to_text().trim().is_empty()).all(is_number)
        && [&from_text, &to_text].iter().all(|s| s.as_ref().is_none_or(|s| crate::model::parse_number(s).is_some()));
    let clock = if all_numbers { Clock::Numbers } else { Clock::Times };
    let starts: Vec<Option<f64>> = comes.iter().map(|v| moment(v, clock)).collect();
    let ends: Vec<Option<f64>> = goes.iter().map(|v| moment(v, clock)).collect();
    let unread = comes.iter().zip(&starts).chain(goes.iter().zip(&ends)).filter(|(v, m)| !v.is_null() && !v.to_text().trim().is_empty() && m.is_none()).count();
    if unread > 0 {
        ctx.notes.warn(format!("{} times could not be read, and were taken as empty.", fmt_count(unread as u64)));
    }
    let read = |s: &Option<String>, what: &str| -> Result<Option<f64>> {
        match s {
            None => Ok(None),
            Some(s) => moment(&Value::Text(s.clone()), clock).map(Some).ok_or_else(|| {
                GbError(format!(
                    "{} should be {}, not {}.",
                    what,
                    if clock == Clock::Numbers { "a number such as a year" } else { "a date or time, such as 2026-05-01" },
                    s
                ))
            }),
        }
    };
    let known: Vec<f64> = starts.iter().chain(ends.iter()).flatten().copied().collect();
    let lo = known.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = known.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let first = match read(&from_text, "From")? {
        Some(v) => v,
        None if lo.is_finite() => lo,
        None => return err("No feature has a time that can be read. Say when they come or go, or give From and To."),
    };
    let last = match read(&to_text, "To")? {
        Some(v) => v,
        None => hi,
    };
    if last < first {
        return err("To comes before From.");
    }
    let span = last - first;
    let whole = clock == Clock::Numbers && first.fract() == 0.0 && span.fract() == 0.0;
    let frames = match given("frames") {
        Some(s) => crate::model::parse_number(&s).ok_or_else(|| GbError(format!("Frames should be a number, not {}.", s)))?.round().clamp(1.0, 5000.0) as usize,
        None if whole && span <= 599.0 => span as usize + 1,
        None => 120,
    };
    let step = if frames > 1 { span / (frames - 1) as f64 } else { 0.0 };
    let whole = whole && step.fract() == 0.0;
    let fade = given("fade")
        .map(|s| crate::model::parse_number(&s).ok_or_else(|| GbError(format!("Comes over should be a number of frames, not {}.", s))))
        .transpose()?
        .unwrap_or(5.0);
    let fade = fade.round().clamp(0.0, 1000.0) as i64;
    let tol = step.abs().max(span.abs()).max(1.0) * 1e-9;
    let at = |k: usize| first + step * k as f64;
    // The first and last frame of each, from 0.
    let first_frame = |s: Option<f64>| -> usize {
        match s {
            None => 0,
            Some(s) if step == 0.0 => usize::from(s > first + tol) * frames,
            Some(s) => ((s - first - tol) / step).ceil().max(0.0) as usize,
        }
    };
    let last_frame = |e: Option<f64>| -> Option<usize> {
        match e {
            None => Some(frames - 1),
            Some(e) if step == 0.0 => (e > first + tol).then_some(0),
            Some(e) => {
                let k = ((e - first - tol) / step).ceil() - 1.0;
                (k >= 0.0).then(|| (k as usize).min(frames - 1))
            }
        }
    };
    let mut out = t.clone();
    let fi = set_field(&mut out, "frame", FieldType::Int);
    let li = set_field(&mut out, FRAME_LAST, FieldType::Int);
    let ii = set_field(&mut out, FADE_IN, FieldType::Int);
    let oi = set_field(&mut out, FADE_OUT, FieldType::Int);
    let ti = set_field(&mut out, "frame_time", FieldType::Text);
    let mut never = 0usize;
    for (r, f) in out.features.iter_mut().enumerate() {
        let a = first_frame(starts[r]);
        let b = last_frame(ends[r]);
        match b.filter(|b| a <= *b && a < frames) {
            Some(b) => {
                f.attrs[fi] = Value::Int(a as i64 + 1);
                f.attrs[li] = Value::Int(b as i64 + 1);
                // Coming in the film, and going in it: those there from the start, or still
                // there at the end, come and go at once.
                let comes = starts[r].is_some_and(|s| s > first + tol);
                let goes = ends[r].is_some() && b < frames - 1;
                f.attrs[ii] = Value::Int(if comes { fade } else { 0 });
                f.attrs[oi] = Value::Int(if goes { fade } else { 0 });
                f.attrs[ti] = Value::Text(label(at(a), step, clock, whole));
            }
            None => {
                never += 1;
                for k in [fi, li, ii, oi, ti] {
                    f.attrs[k] = Value::Null;
                }
            }
        }
    }
    // A row for each frame, without a shape, that tells its time.
    let width = out.fields.len();
    for k in 0..frames {
        let mut attrs = vec![Value::Null; width];
        attrs[fi] = Value::Int(k as i64 + 1);
        attrs[li] = Value::Int(k as i64 + 1);
        attrs[ii] = Value::Int(0);
        attrs[oi] = Value::Int(0);
        attrs[ti] = Value::Text(label(at(k), step, clock, whole));
        out.features.push(Feature { attrs, geom: None, z: None });
    }
    ctx.notes.info(format!(
        "{} frames from {} to {}{}",
        frames,
        label(first, step, clock, whole),
        label(last, step, clock, whole),
        if fade > 0 { format!(", coming and going over {} frames", fade) } else { String::new() }
    ));
    if never > 0 {
        ctx.notes.warn(format!("{} features are in no frame: they go before From or come after To.", fmt_count(never as u64)));
    }
    Ok(vec![("Frames".into(), out)])
}

fn summary_show(p: &P) -> String {
    let from = p.get("shown_from").filter(|s| !s.trim().is_empty());
    let until = p.get("shown_until").filter(|s| !s.trim().is_empty());
    match (from, until) {
        (Some(a), Some(b)) => format!("from {} until {}", a, b),
        (Some(a), None) => format!("from {}", a),
        (None, Some(b)) => format!("until {}", b),
        (None, None) => "when each comes and goes".into(),
    }
}

pub(super) const TYPES: &[NodeType] = &[NodeType {
    name: "TimeShower",
    title: "Show over time",
    hidden: false,
    group: Group::Transformer,
    category: "Maps",
    desc: "Features that come and go at their times, such as houses by the year they were built and pulled down, or events by their dates, as frames to play: evenly spread from the first moment to the last, one for each year when the times are years. Each feature is kept once, with the first frame it is in (frame), the last (frame_last), how many frames it takes to come and to go (fade_in, fade_out) and the time of its first frame (frame_time); a row without a shape for each frame tells its time. Draw map and Render 3D scene draw a picture a frame with Frames by frame: on a map each fades in and out, in 3D it rises from the ground and sinks back. Layers without frame are in every frame, and the frames of Animate positions can go along.",
    inputs: &["Features"],
    outputs: &["Frames"],
    ports: None,
    params: SHOW_PARAMS,
    run: run_show,
    summary: summary_show,
}];

#[cfg(test)]
mod tests {
    use super::*;

    fn run(rows: &[(&str, &str)], params: &[(&str, &str)]) -> Table {
        let mut t = Table { fields: vec![Field::new("built", FieldType::Text), Field::new("gone", FieldType::Text)], crs: Some(3006), ..Default::default() };
        for (k, (a, b)) in rows.iter().enumerate() {
            let v = |s: &str| if s.is_empty() { Value::Null } else { Value::Text(s.into()) };
            t.features.push(Feature { attrs: vec![v(a), v(b)], geom: Some(geo::Geometry::Point(geo::Point::new(k as f64, 0.0))), z: None });
        }
        let (out, _) = run_for_test("TimeShower", params, vec![("Features", t)]).unwrap();
        out.into_iter().next().unwrap().1
    }

    #[test]
    fn houses_come_and_go_by_their_years() {
        let t = run(&[("1900", ""), ("1950", "1970"), ("2000", "")], &[("shown_from", "built"), ("shown_until", "gone"), ("fade", "3")]);
        let f = |r: usize, name: &str| t.features[r].attrs[t.field_index(name).unwrap()].to_text();
        // A frame a year, 1900 to 2000, and a row for each frame that tells its time.
        assert_eq!(t.features.len(), 3 + 101);
        assert_eq!((f(0, "frame"), f(0, "frame_last"), f(0, "fade_in"), f(0, "fade_out")), ("1".into(), "101".into(), "0".into(), "0".into()));
        // Built in 1950, gone in 1970: shown 1950 to 1969, fading in and out.
        assert_eq!(
            (f(1, "frame"), f(1, "frame_last"), f(1, "fade_in"), f(1, "fade_out"), f(1, "frame_time")),
            ("51".into(), "70".into(), "3".into(), "3".into(), "1950".into())
        );
        assert_eq!((f(2, "frame"), f(2, "frame_last"), f(2, "fade_out")), ("101".into(), "101".into(), "0".into()));
        assert_eq!(f(3 + 50, "frame_time"), "1950");
        // In frame 52 (1951) the second house has come half way, by two of four steps.
        let rows = rows_in_frame(&t, t.field_index("frame").unwrap(), "52");
        let second = rows.iter().find(|(r, _)| *r == 1).unwrap().1;
        assert!((second - 0.5).abs() < 1e-6, "{}", second);
        assert!(rows.iter().any(|(r, w)| *r == 0 && *w == 1.0));
        assert!(!rows.iter().any(|(r, _)| *r == 2));
        // In 1969, its last year, it has nearly gone.
        let rows = rows_in_frame(&t, t.field_index("frame").unwrap(), "70");
        assert!((rows.iter().find(|(r, _)| *r == 1).unwrap().1 - 0.25).abs() < 1e-6);
    }

    #[test]
    fn dates_give_frames_with_dates() {
        let t = run(&[("2026-05-01", ""), ("2026-05-11", "2026-05-21")], &[("shown_from", "built"), ("shown_until", "gone"), ("frames", "21"), ("fade", "0")]);
        let f = |r: usize, name: &str| t.features[r].attrs[t.field_index(name).unwrap()].to_text();
        assert_eq!(t.features.len(), 2 + 21);
        assert_eq!((f(1, "frame"), f(1, "frame_last"), f(1, "frame_time")), ("11".into(), "20".into(), "2026-05-11".into()));
        assert_eq!(f(2 + 20, "frame_time"), "2026-05-21");
        // A stream with frames of its own, as Animate positions gives, is matched by value.
        let rows = rows_in_frame(&t, t.field_index("frame_time").unwrap(), "2026-05-11");
        assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), vec![1, 2 + 10]);
    }
}

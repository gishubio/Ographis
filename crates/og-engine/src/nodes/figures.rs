//! Figures of attributes over a group of features, as Aggregate gives them: written one
//! attribute a line, such as `population: sum, median, p90`.

use crate::model::{err, fmt_real, Feature, Field, FieldType, Result, Table, Value};

/// What is given of an attribute.
#[derive(Debug, Clone, PartialEq)]
enum Fig {
    Sum,
    Min,
    Max,
    Mean,
    Median,
    Percentile(f64),
    Distinct,
    First,
    List,
}

/// One figure: of which attribute, what, and the name of the attribute it becomes.
#[derive(Debug, Clone)]
pub struct Figure {
    at: usize,
    fig: Fig,
    pub name: String,
}

/// The figures written in a setting. Empty gives none.
pub fn parse(text: &str, table: &Table) -> Result<Vec<Figure>> {
    let mut out = Vec::new();
    for line in text.lines().flat_map(|l| l.split(';')).map(str::trim).filter(|l| !l.is_empty()) {
        let Some((attr, whats)) = line.split_once(':') else {
            return err(format!("Write the figures as attribute: sum, median, such as population: sum, p90. Not \"{}\".", line));
        };
        let attr = attr.trim();
        let at = table.need_field(attr)?;
        for w in whats.split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()) {
            let fig = match w.as_str() {
                "sum" | "summa" => Fig::Sum,
                "min" => Fig::Min,
                "max" => Fig::Max,
                "mean" | "average" | "medel" => Fig::Mean,
                "median" => Fig::Median,
                "distinct" | "unique" => Fig::Distinct,
                "first" => Fig::First,
                "list" => Fig::List,
                p if p.starts_with('p') && p[1..].parse::<f64>().is_ok_and(|v| (0.0..=100.0).contains(&v)) => Fig::Percentile(p[1..].parse().unwrap_or(50.0)),
                other => {
                    return err(format!("\"{}\" is not a figure. Give sum, min, max, mean, median, a percentile such as p90, distinct, first or list.", other))
                }
            };
            let end = match &fig {
                Fig::Percentile(v) => format!("p{}", fmt_real(*v).replace(['.', ','], "_")),
                _ => w.clone(),
            };
            out.push(Figure { at, fig, name: format!("{}_{}", attr, end) });
        }
    }
    Ok(out)
}

/// The attributes the figures become.
pub fn fields(figs: &[Figure], table: &Table) -> Vec<Field> {
    figs.iter()
        .map(|f| {
            let ty = match f.fig {
                Fig::Distinct => FieldType::Int,
                Fig::List => FieldType::Text,
                Fig::First => table.fields[f.at].ty,
                Fig::Min | Fig::Max if table.fields[f.at].ty == FieldType::Int => FieldType::Int,
                _ => FieldType::Real,
            };
            Field::new(f.name.clone(), ty)
        })
        .collect()
}

/// A percentile of sorted numbers, between the two nearest as spreadsheets count it.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    let at = (sorted.len() - 1) as f64 * p / 100.0;
    let (lo, hi) = (at.floor() as usize, at.ceil() as usize);
    sorted[lo] + (sorted[hi] - sorted[lo]) * (at - lo as f64)
}

/// The figures of the features `members`, in the order of `figs`.
pub fn values(figs: &[Figure], features: &[Feature], members: &[usize], table: &Table) -> Vec<Value> {
    figs.iter()
        .map(|f| {
            let vals: Vec<&Value> = members.iter().map(|m| &features[*m].attrs[f.at]).filter(|v| !v.is_null()).collect();
            let mut nums: Vec<f64> = vals.iter().filter_map(|v| v.as_f64()).collect();
            nums.sort_by(|a, b| a.total_cmp(b));
            let int = table.fields[f.at].ty == FieldType::Int;
            match &f.fig {
                Fig::First => vals.first().map_or(Value::Null, |v| (*v).clone()),
                Fig::List => {
                    let mut texts: Vec<String> = Vec::new();
                    for v in &vals {
                        let t = v.to_text();
                        if !texts.contains(&t) {
                            texts.push(t);
                        }
                    }
                    if texts.is_empty() {
                        Value::Null
                    } else {
                        Value::Text(texts.join(", "))
                    }
                }
                Fig::Distinct => {
                    let mut keys: Vec<String> = vals.iter().map(|v| v.to_text()).collect();
                    keys.sort();
                    keys.dedup();
                    Value::Int(keys.len() as i64)
                }
                _ if nums.is_empty() => Value::Null,
                Fig::Sum => Value::Real(nums.iter().sum()),
                Fig::Min if int => Value::Int(nums[0] as i64),
                Fig::Max if int => Value::Int(nums[nums.len() - 1] as i64),
                Fig::Min => Value::Real(nums[0]),
                Fig::Max => Value::Real(nums[nums.len() - 1]),
                Fig::Mean => Value::Real(nums.iter().sum::<f64>() / nums.len() as f64),
                Fig::Median => Value::Real(percentile(&nums, 50.0)),
                Fig::Percentile(p) => Value::Real(percentile(&nums, *p)),
            }
        })
        .collect()
}

//! Check against IDS: the objects of an IFC model checked against an Information Delivery
//! Specification.

use super::*;
use crate::model::{err, Field, FieldType, GbError, Result, Value};

const IDS_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "path",
        label: "IDS file",
        kind: ParamKind::FileOpen,
        default: "",
        hint: "The requirements as buildingSMART's Information Delivery Specification (.ids), such as a client's demands on the model",
    },
    ParamSpec {
        key: "model",
        label: "IFC model",
        kind: ParamKind::FileOpen,
        default: "",
        hint: "The IFC file to check. With it, every facet of IDS 1.0 is checked on the model itself, as buildingSMART's test cases have it: classifications, what objects are part of, data types, units and what occurrences have from their types. Objects that come in are then sorted by their GlobalId. Without it, the objects that come in are checked by their columns.",
    },
];

/// The table of the specifications: how many objects each applies to, how many fail it, and
/// whether the model meets it.
fn spec_table(rows: Vec<(String, i64, i64, bool, String)>) -> crate::model::Table {
    let mut t = crate::model::Table::default();
    for (n, ty) in [
        ("specification", FieldType::Text),
        ("applies_to", FieldType::Int),
        ("failed", FieldType::Int),
        ("passed", FieldType::Int),
        ("message", FieldType::Text),
    ] {
        t.fields.push(Field::new(n, ty));
    }
    for (name, n, bad, ok, msg) in rows {
        t.features.push(crate::model::Feature {
            attrs: vec![Value::Text(name), Value::Int(n), Value::Int(bad), Value::Int(ok as i64), if msg.is_empty() { Value::Null } else { Value::Text(msg) }],
            geom: None,
            z: None,
        });
    }
    t
}

fn run_ids(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let table = input(inp, "Input");
    let file = ctx.resolve(&p.need("path", "Choose the IDS file with the requirements.")?);
    let text = std::fs::read_to_string(&file).map_err(|e| GbError(format!("Cannot read {}: {}", file.display(), e)))?;
    if let Some(model) = p.get("model").filter(|m| !m.trim().is_empty()) {
        let model = ctx.resolve(&model);
        return run_ids_on_model(&text, &model, table, ctx);
    }
    let specs = crate::ids::read(&text)?;
    if table.field_index("IfcClass").is_none() && !table.is_empty() {
        return err("Connect objects read from an IFC file, or choose the IFC model: they are checked by their class, attributes and property sets, which this stream does not have.");
    }
    let checked = crate::ids::check(&specs, table);
    let (mut passed, mut failed) = (table.like(), table.like());
    for t in [&mut passed, &mut failed] {
        t.fields.push(Field::new("ids_specs", FieldType::Int));
        t.fields.push(Field::new("ids_failed", FieldType::Text));
    }
    for (row, f) in table.features.iter().enumerate() {
        let mut g = f.clone();
        g.attrs.push(Value::Int(checked.applied[row] as i64));
        g.attrs.push(crate::ids::joined(&checked.failures[row]));
        if checked.failures[row].is_empty() {
            passed.features.push(g);
        } else {
            failed.features.push(g);
        }
    }
    let mut rows = Vec::new();
    for (name, n, bad, min) in &checked.per_spec {
        let short = *n < *min as usize;
        if *n == 0 && *min > 0 {
            ctx.notes.warn(format!("{}: the model must have such objects, and has none.", name));
        } else if *n == 0 {
            ctx.notes.info(format!("{}: applies to no object", name));
        } else {
            ctx.notes.info(format!("{}: {} of {} objects meet it", name, fmt_count((n - bad) as u64), fmt_count(*n as u64)));
        }
        rows.push((
            name.clone(),
            *n as i64,
            *bad as i64,
            *bad == 0 && !short,
            if short { "The model must have such objects, and has none".to_string() } else { String::new() },
        ));
    }
    for what in &checked.unchecked {
        ctx.notes.warn(format!("{} cannot be checked from the columns of the objects, and was left out. Choose the IFC model to check it.", what));
    }
    let applied = checked.applied.iter().filter(|a| **a > 0).count();
    if applied == 0 && !table.is_empty() {
        ctx.notes.warn("No specification of the IDS applies to any of the objects that came in, so all of them passed.");
    }
    ctx.notes.info(format!("{} objects checked against {} specifications, {} fail", fmt_count(applied as u64), specs.len(), fmt_count(failed.len() as u64)));
    Ok(vec![("Passed".into(), passed), ("Failed".into(), failed), ("Specifications".into(), spec_table(rows))])
}

/// The IDS checked on the IFC model itself. Objects that come in are sorted by their
/// GlobalId; with none, the objects of the model come out, one row each.
fn run_ids_on_model(text: &str, model: &std::path::Path, table: &crate::model::Table, ctx: &mut NodeCtx) -> Result<Outputs> {
    use crate::ifc_check::ids;
    let specs = ids::read(text).map_err(GbError)?;
    let bytes = std::fs::read(model).map_err(|e| GbError(format!("Cannot read {}: {}", model.display(), e)))?;
    let (file, syntax) = crate::ifc_check::step::read(&bytes);
    if !syntax.is_empty() {
        ctx.notes.warn(format!(
            "{} records of {} cannot be read and were left out; Input with IFC check on tells which.",
            fmt_count(syntax.len() as u64),
            model.display()
        ));
    }
    let results = ids::check(&specs, &file).map_err(GbError)?;
    // Per object: the specifications that apply, and why it fails.
    let mut applied: std::collections::HashMap<u64, i64> = Default::default();
    let mut why: std::collections::BTreeMap<u64, (ids::Failure, Vec<String>)> = Default::default();
    let mut rows = Vec::new();
    for r in &results {
        for id in &r.applicable {
            *applied.entry(*id).or_default() += 1;
        }
        for f in &r.failures {
            let e = why.entry(f.id).or_insert_with(|| (f.clone(), Vec::new()));
            e.1.push(format!("{}: {}", r.name, f.why.join("; ")));
        }
        let msg = r.why.clone().unwrap_or_default();
        if r.passed {
            ctx.notes.info(format!("{}: {} objects meet it", r.name, fmt_count(r.applicable.len() as u64)));
        } else if let Some(w) = &r.why {
            ctx.notes.warn(format!("{}: {}", r.name, w));
        } else {
            ctx.notes.info(format!(
                "{}: {} of {} objects meet it",
                r.name,
                fmt_count((r.applicable.len() - r.failures.len()) as u64),
                fmt_count(r.applicable.len() as u64)
            ));
        }
        rows.push((r.name.clone(), r.applicable.len() as i64, r.failures.len() as i64, r.passed, msg));
    }
    let by_global: std::collections::HashMap<String, u64> = file
        .insts
        .iter()
        .filter_map(|i| match i.parts.first().and_then(|p| p.1.first()) {
            Some(crate::ifc_check::step::SV::Str(g)) if applied.contains_key(&i.id) => Some((g.clone(), i.id)),
            _ => None,
        })
        .collect();
    let (mut passed, mut failed);
    if !table.is_empty() {
        let Some(gi) = table.field_index("GlobalId").or_else(|| table.field_index("global_id")) else {
            return err(
                "The objects that come in have no GlobalId, so they cannot be found in the model. Leave Input unconnected to get the objects of the model.",
            );
        };
        passed = table.like();
        failed = table.like();
        for t in [&mut passed, &mut failed] {
            t.fields.push(Field::new("ids_specs", FieldType::Int));
            t.fields.push(Field::new("ids_failed", FieldType::Text));
        }
        for f in &table.features {
            let id = by_global.get(&f.attrs[gi].to_text()).copied();
            let mut g = f.clone();
            g.attrs.push(Value::Int(id.and_then(|i| applied.get(&i)).copied().unwrap_or(0)));
            match id.and_then(|i| why.get(&i)) {
                Some((_, w)) => {
                    g.attrs.push(Value::Text(w.join(" | ")));
                    failed.features.push(g);
                }
                None => {
                    g.attrs.push(Value::Null);
                    passed.features.push(g);
                }
            }
        }
    } else {
        let mut t = crate::model::Table::default();
        for (n, ty) in [
            ("GlobalId", FieldType::Text),
            ("IfcClass", FieldType::Text),
            ("Name", FieldType::Text),
            ("line", FieldType::Int),
            ("ids_specs", FieldType::Int),
            ("ids_failed", FieldType::Text),
        ] {
            t.fields.push(Field::new(n, ty));
        }
        passed = t.clone();
        failed = t;
        let m = crate::ifc_check::schema_for(&file.schema).map(|s| crate::ifc_check::eval::Model::new(s, &file));
        let mut ids_in_order: Vec<u64> = applied.keys().copied().collect();
        ids_in_order.sort_unstable();
        for id in ids_in_order {
            let inst = file.get(id);
            let a = inst.and_then(|i| i.parts.first()).map(|p| p.1.as_slice()).unwrap_or(&[]);
            let text = |k: usize| match a.get(k) {
                Some(crate::ifc_check::step::SV::Str(s)) => Value::Text(s.clone()),
                _ => Value::Null,
            };
            let root = m.as_ref().is_some_and(|m| m.isa(id, "IFCROOT"));
            let class = inst.and_then(|i| i.parts.first()).map(|p| p.0.clone()).unwrap_or_default();
            let label = crate::ifc_check::schema_for(&file.schema).and_then(|s| s.entities.get(&class)).map_or(class.clone(), |e| e.label.clone());
            let w = why.get(&id).map(|w| w.1.join(" | "));
            let row = crate::model::Feature {
                attrs: vec![
                    if root { text(0) } else { Value::Null },
                    Value::Text(label),
                    if root { text(2) } else { Value::Null },
                    Value::Int(inst.map_or(0, |i| i.line) as i64),
                    Value::Int(applied[&id]),
                    w.clone().map_or(Value::Null, Value::Text),
                ],
                geom: None,
                z: None,
            };
            if w.is_some() {
                failed.features.push(row);
            } else {
                passed.features.push(row);
            }
        }
    }
    let met = results.iter().filter(|r| r.passed).count();
    ctx.notes.info(format!("{} of {} specifications met; {} objects fail", met, results.len(), fmt_count(why.len() as u64)));
    Ok(vec![("Passed".into(), passed), ("Failed".into(), failed), ("Specifications".into(), spec_table(rows))])
}

pub(super) const TYPES: &[NodeType] = &[NodeType {
    name: "IdsChecker",
    title: "Check against IDS",
    hidden: false,
    group: Group::Transformer,
    category: "3D models and views",
    desc: "Checks the objects of an IFC model against an Information Delivery Specification (IDS 1.0): for each specification, the objects it applies to by class, attribute, classification, property, material or what they are part of, and what they must have, may have or must not have, with values as they are or as a list, a pattern or a range. Objects that meet every specification that applies go to Passed, the others to Failed with what they lack in ids_failed. Specifications tells for each how many objects it applies to, how many fail, and whether the model meets it, as the minimum and maximum number of such objects ask too. With the IFC model chosen, every facet is checked on the model itself, as buildingSMART's test cases have it: classifications and their parents, what objects are part of through aggregates, groups, systems, spatial structure and nesting, data types, values in the units of the project, and what occurrences have from their types. Without it, the columns of the objects that come in are checked, which have no classifications and no more than the storey of what an object is part of.",
    inputs: &["Input"],
    outputs: &["Passed", "Failed", "Specifications"],
    ports: None,
    params: IDS_PARAMS,
    run: run_ids,
    summary: |p| p.get("path").map(|f| f.rsplit(['/', '\\']).next().unwrap_or("").to_string()).unwrap_or_else(|| "no IDS file".into()),
}];

#[cfg(test)]
mod tests {
    use super::*;

    const IDS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ids:ids xmlns:ids="http://standards.buildingsmart.org/IDS" xmlns:xs="http://www.w3.org/2001/XMLSchema">
  <ids:info><ids:title>Krav</ids:title></ids:info>
  <ids:specifications>
    <ids:specification name="Walls have a fire rating" ifcVersion="IFC4">
      <ids:applicability minOccurs="1">
        <ids:entity><ids:name><ids:simpleValue>IFCWALL</ids:simpleValue></ids:name></ids:entity>
      </ids:applicability>
      <ids:requirements>
        <ids:property cardinality="required">
          <ids:propertySet><ids:simpleValue>Pset_WallCommon</ids:simpleValue></ids:propertySet>
          <ids:baseName><ids:simpleValue>FireRating</ids:simpleValue></ids:baseName>
          <ids:value><xs:restriction base="xs:string"><xs:enumeration value="EI30"/><xs:enumeration value="EI60"/></xs:restriction></ids:value>
        </ids:property>
        <ids:attribute cardinality="required"><ids:name><ids:simpleValue>Name</ids:simpleValue></ids:name></ids:attribute>
      </ids:requirements>
    </ids:specification>
    <ids:specification name="Doors are not of wood">
      <ids:applicability><ids:entity><ids:name><ids:simpleValue>IFCDOOR</ids:simpleValue></ids:name></ids:entity></ids:applicability>
      <ids:requirements>
        <ids:material cardinality="prohibited"><ids:value><xs:restriction><xs:pattern value=".*[Ww]ood.*"/></xs:restriction></ids:value></ids:material>
      </ids:requirements>
    </ids:specification>
  </ids:specifications>
</ids:ids>"#;

    #[test]
    fn objects_are_checked_against_an_ids() {
        let dir = std::env::temp_dir().join(format!("og-ids-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("krav.ids"), IDS).unwrap();
        let mut t = crate::model::Table::default();
        for n in ["GlobalId", "IfcClass", "Name", "material", "Pset_WallCommon.FireRating"] {
            t.fields.push(Field::new(n, FieldType::Text));
        }
        let row = |v: [&str; 5]| crate::model::Feature {
            attrs: v.iter().map(|s| if s.is_empty() { Value::Null } else { Value::Text(s.to_string()) }).collect(),
            geom: None,
            z: None,
        };
        t.features = vec![
            row(["a", "IfcWall", "Wall 1", "Concrete", "EI60"]),
            row(["b", "IfcWall", "Wall 2", "Concrete", "REI90"]),
            row(["c", "IfcWall", "", "Brick", ""]),
            row(["d", "IfcDoor", "Door", "Oak wood", ""]),
            row(["e", "IfcWindow", "Window", "Glass", ""]),
        ];
        let p = format!("{}", dir.join("krav.ids").display());
        let (out, notes) = run_for_test("IdsChecker", &[("path", p.as_str())], vec![("Input", t)]).unwrap();
        let get = |port: &str| out.iter().find(|o| o.0 == port).unwrap().1.clone();
        let (passed, failed) = (get("Passed"), get("Failed"));
        let ids: Vec<String> = failed.features.iter().map(|f| f.attrs[0].to_text()).collect();
        assert_eq!(ids, ["b", "c", "d"]);
        let why = |k: usize| failed.features[k].attrs[6].to_text();
        assert!(why(0).contains("FireRating"), "{}", why(0));
        assert!(why(1).contains("FireRating") && why(1).contains("Name"), "{}", why(1));
        assert!(why(2).contains("must not have a material"), "{}", why(2));
        assert_eq!(passed.len(), 2);
        assert_eq!(passed.features[1].attrs[5], Value::Int(0), "the window: no specification applies");
        assert!(notes.info.iter().any(|n| n.contains("1 of 3 objects meet it")), "{:?}", notes.info);
        let _ = std::fs::remove_dir_all(dir);
    }

    const MODEL: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');
FILE_NAME('model.ifc','2026-12-03T10:00:00',(''),(''),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'Project',$,$,$,$,$,#2);
#2=IFCUNITASSIGNMENT((#3));
#3=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
#4=IFCBUILDING('1hqIFTRjfV6AWq_bMtnZwI',$,'House',$,$,$,$,$,$,$,$,$);
#5=IFCRELAGGREGATES('2nJrDaLQfJ1QPhdJR0o97J',$,$,$,#1,(#4));
#6=IFCWALL('3b0AoFivPN6RDJO6UL_GfZ',$,'Wall 1',$,$,$,$,$,$);
#7=IFCWALL('1UJX0DW6PGVvNXUEmD0sBq',$,'Wall 2',$,$,$,$,$,$);
#8=IFCRELCONTAINEDINSPATIALSTRUCTURE('0WTUhjMwvT39YBFH2pryoM',$,$,$,(#6,#7),#4);
#9=IFCCLASSIFICATION($,$,$,'CoClass',$,$,$);
#10=IFCCLASSIFICATIONREFERENCE($,'NCD',$,#9,$,$);
#11=IFCRELASSOCIATESCLASSIFICATION('16MocU_IDOF8_x3Iqllz0d',$,$,$,(#6),#10);
#12=IFCPROPERTYSET('1n81bO_6nGjgypJwWUVavJ',$,'Pset_WallCommon',$,(#13));
#13=IFCPROPERTYSINGLEVALUE('Width',$,IFCLENGTHMEASURE(200.),$);
#14=IFCRELDEFINESBYPROPERTIES('1xdwj8qGXK4hzoNbvMdXJW',$,$,$,(#6,#7),#12);
ENDSEC;
END-ISO-10303-21;
";

    const MODEL_IDS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ids xmlns="http://standards.buildingsmart.org/IDS" xmlns:xs="http://www.w3.org/2001/XMLSchema">
  <info><title>Walls</title></info>
  <specifications>
    <specification name="Walls are classified in CoClass" ifcVersion="IFC4">
      <applicability minOccurs="1" maxOccurs="unbounded">
        <entity><name><simpleValue>IFCWALL</simpleValue></name></entity>
        <partOf relation="IFCRELCONTAINEDINSPATIALSTRUCTURE"><entity><name><simpleValue>IFCBUILDING</simpleValue></name></entity></partOf>
      </applicability>
      <requirements>
        <classification><system><simpleValue>CoClass</simpleValue></system></classification>
        <property dataType="IFCLENGTHMEASURE"><propertySet><simpleValue>Pset_WallCommon</simpleValue></propertySet><baseName><simpleValue>Width</simpleValue></baseName><value><simpleValue>0.2</simpleValue></value></property>
      </requirements>
    </specification>
  </specifications>
</ids>"#;

    #[test]
    fn the_ids_is_checked_on_the_model_itself() {
        let dir = std::env::temp_dir().join(format!("og-ids-model-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("walls.ids"), MODEL_IDS).unwrap();
        std::fs::write(dir.join("model.ifc"), MODEL).unwrap();
        let (ids, model) = (dir.join("walls.ids").display().to_string(), dir.join("model.ifc").display().to_string());
        let (out, notes) = run_for_test("IdsChecker", &[("path", ids.as_str()), ("model", model.as_str())], vec![]).unwrap();
        let get = |port: &str| out.iter().find(|o| o.0 == port).unwrap().1.clone();
        let (passed, failed, specs) = (get("Passed"), get("Failed"), get("Specifications"));
        // Wall 1 is classified, Wall 2 is not; both are 200 mm wide, which is 0.2 m.
        assert_eq!(passed.features.iter().map(|f| f.attrs[2].to_text()).collect::<Vec<_>>(), ["Wall 1"]);
        assert_eq!(failed.features.iter().map(|f| f.attrs[2].to_text()).collect::<Vec<_>>(), ["Wall 2"]);
        assert!(failed.features[0].attrs[5].to_text().contains("CoClass"), "{:?}", failed.features[0].attrs);
        assert_eq!(failed.features[0].attrs[0].to_text(), "1UJX0DW6PGVvNXUEmD0sBq");
        assert_eq!(specs.features[0].attrs[1], Value::Int(2));
        assert_eq!(specs.features[0].attrs[3], Value::Int(0));
        assert!(notes.info.iter().any(|n| n.contains("0 of 1 specifications met")), "{:?}", notes.info);
        let _ = std::fs::remove_dir_all(dir);
    }
}

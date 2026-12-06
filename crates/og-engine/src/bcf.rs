//! BCF 2.1: issues about a BIM model, as a zip that viewers such as Solibri, BIMcollab,
//! Revit and BlenderBIM open. Each topic says what is wrong, selects the objects it is about
//! by their GlobalId, and has a viewpoint that looks at them when where they are is known.

use crate::model::{GbError, Result};
use std::io::Write;
use std::path::Path;

/// Where a viewpoint looks from: the box around the objects, in the coordinates of the model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Debug, Clone, Default)]
pub struct Topic {
    pub title: String,
    pub description: String,
    pub label: String,
    pub global_ids: Vec<String>,
    pub camera: Option<Bounds>,
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' && c != '\r' => {}
            c => o.push(c),
        }
    }
    o
}

/// GUIDs as BCF wants them: random, version 4, from the time and a counter.
struct Guids(u64);

impl Guids {
    fn new() -> Self {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        Guids(t ^ (std::process::id() as u64).rotate_left(32))
    }
    fn next(&mut self) -> String {
        let mut word = || {
            // splitmix64
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let (a, b) = (word(), word());
        let b = (b & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000;
        let a = (a & 0xFFFF_FFFF_FFFF_0FFF) | 0x0000_0000_0000_4000;
        format!("{:08x}-{:04x}-{:04x}-{:04x}-{:012x}", a >> 32, (a >> 16) & 0xFFFF, a & 0xFFFF, b >> 48, b & 0xFFFF_FFFF_FFFF)
    }
}

/// The time now as BCF writes it, in UTC.
fn now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days to a date, after Howard Hinnant.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, m, d, rest / 3600, rest / 60 % 60, rest % 60)
}

fn markup(t: &Topic, guid: &str, viewpoint: &str, author: &str, when: &str) -> String {
    let label = if t.label.is_empty() { String::new() } else { format!("    <Labels>{}</Labels>\n", esc(&t.label)) };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Markup>\n  <Topic Guid=\"{guid}\" TopicType=\"Issue\" TopicStatus=\"Open\">\n    <Title>{}</Title>\n{label}    <CreationDate>{when}</CreationDate>\n    <CreationAuthor>{}</CreationAuthor>\n    <Description>{}</Description>\n  </Topic>\n  <Viewpoints Guid=\"{viewpoint}\">\n    <Viewpoint>viewpoint.bcfv</Viewpoint>\n  </Viewpoints>\n</Markup>\n",
        esc(&t.title),
        esc(author),
        esc(&t.description)
    )
}

fn xyz(name: &str, v: [f64; 3]) -> String {
    format!("<{name}><X>{}</X><Y>{}</Y><Z>{}</Z></{name}>", v[0], v[1], v[2])
}

/// A camera that sees the whole box, from above at an angle, as a person would look at it.
pub fn camera(b: &Bounds) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let c = [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0, (b.min[2] + b.max[2]) / 2.0];
    let size = ((b.max[0] - b.min[0]).powi(2) + (b.max[1] - b.min[1]).powi(2) + (b.max[2] - b.min[2]).powi(2)).sqrt();
    // Far enough that the box fills about half of a view 60 degrees wide.
    let dist = size.max(1.0) * 1.6 + 2.0;
    let dir = {
        let d = [1.0f64, 1.0, -0.8];
        let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        [d[0] / n, d[1] / n, d[2] / n]
    };
    let eye = [c[0] - dir[0] * dist, c[1] - dir[1] * dist, c[2] - dir[2] * dist];
    // Up: at right angles to the direction, toward +Z.
    let side = [dir[1], -dir[0], 0.0];
    let up = [side[1] * dir[2] - side[2] * dir[1], side[2] * dir[0] - side[0] * dir[2], side[0] * dir[1] - side[1] * dir[0]];
    let n = (up[0] * up[0] + up[1] * up[1] + up[2] * up[2]).sqrt();
    let up = [up[0] / n, up[1] / n, up[2] / n];
    let up = if up[2] < 0.0 { [-up[0], -up[1], -up[2]] } else { up };
    (eye, dir, up)
}

fn viewpoint(t: &Topic, guid: &str) -> String {
    let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<VisualizationInfo Guid=\"{guid}\">\n  <Components>\n");
    if !t.global_ids.is_empty() {
        s.push_str("    <Selection>\n");
        for g in &t.global_ids {
            s.push_str(&format!("      <Component IfcGuid=\"{}\"/>\n", esc(g)));
        }
        s.push_str("    </Selection>\n");
    }
    s.push_str("    <Visibility DefaultVisibility=\"true\"/>\n  </Components>\n");
    if let Some(b) = &t.camera {
        let (eye, dir, up) = camera(b);
        s.push_str(&format!(
            "  <PerspectiveCamera>\n    {}\n    {}\n    {}\n    <FieldOfView>60</FieldOfView>\n  </PerspectiveCamera>\n",
            xyz("CameraViewPoint", eye),
            xyz("CameraDirection", dir),
            xyz("CameraUpVector", up)
        ));
    }
    s.push_str("</VisualizationInfo>\n");
    s
}

/// Writes the topics as a BCF 2.1 zip.
pub fn write(path: &Path, topics: &[Topic], author: &str) -> Result<()> {
    let named = |e: &dyn std::fmt::Display| GbError(format!("Cannot write {}: {}", path.display(), e));
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| named(&e))?;
    }
    let file = std::fs::File::create(path).map_err(|e| named(&e))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let put = |zip: &mut zip::ZipWriter<std::fs::File>, name: &str, text: &str| -> Result<()> {
        zip.start_file(name, options).map_err(|e| named(&e))?;
        zip.write_all(text.as_bytes()).map_err(|e| named(&e))
    };
    put(
        &mut zip,
        "bcf.version",
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Version VersionId=\"2.1\">\n  <DetailedVersion>2.1</DetailedVersion>\n</Version>\n",
    )?;
    let mut guids = Guids::new();
    let when = now();
    for t in topics {
        let (topic, vp) = (guids.next(), guids.next());
        put(&mut zip, &format!("{}/markup.bcf", topic), &markup(t, &topic, &vp, author, &when))?;
        put(&mut zip, &format!("{}/viewpoint.bcfv", topic), &viewpoint(t, &vp))?;
    }
    zip.finish().map_err(|e| named(&e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topics_are_written_as_bcf() {
        let dir = std::env::temp_dir().join(format!("og-bcf-{}", std::process::id()));
        let path = dir.join("issues.bcf");
        let topics = vec![
            Topic {
                title: "Walls are classified: IfcWall".into(),
                description: "is not classified in 'CoClass' & more".into(),
                label: "IDS".into(),
                global_ids: vec!["1UJX0DW6PGVvNXUEmD0sBq".into()],
                camera: Some(Bounds { min: [0.0, 0.0, 0.0], max: [10.0, 0.2, 3.0] }),
            },
            Topic { title: "No place".into(), ..Default::default() },
        ];
        write(&path, &topics, "Ographis").unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let names: Vec<String> = z.file_names().map(|s| s.unwrap().to_string()).collect();
        assert_eq!(names.len(), 5, "{:?}", names);
        let read = |z: &mut zip::ZipArchive<std::fs::File>, n: &str| {
            let mut s = String::new();
            std::io::Read::read_to_string(&mut z.by_name(n).unwrap(), &mut s).unwrap();
            s
        };
        let markups: Vec<&String> = names.iter().filter(|n| n.ends_with("markup.bcf")).collect();
        let first = markups.iter().map(|n| read(&mut z, n)).find(|m| m.contains("Walls")).unwrap();
        assert!(first.contains("&amp; more") && first.contains("<Labels>IDS</Labels>"), "{}", first);
        let folder = names.iter().find(|n| read(&mut z, n).contains("Walls")).unwrap().split('/').next().unwrap().to_string();
        let vp = read(&mut z, &format!("{}/viewpoint.bcfv", folder));
        assert!(vp.contains("IfcGuid=\"1UJX0DW6PGVvNXUEmD0sBq\"") && vp.contains("<PerspectiveCamera>"), "{}", vp);
        // Every element can be read as XML.
        for n in &names {
            let text = read(&mut z, n);
            let mut r = quick_xml::Reader::from_str(&text);
            loop {
                match r.read_event() {
                    Ok(quick_xml::events::Event::Eof) => break,
                    Err(e) => panic!("{}: {}", n, e),
                    _ => {}
                }
            }
        }
        // The camera looks at the middle of the box.
        let (eye, look, up) = camera(&Bounds { min: [0.0, 0.0, 0.0], max: [10.0, 10.0, 10.0] });
        let to = [5.0 - eye[0], 5.0 - eye[1], 5.0 - eye[2]];
        let n = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt();
        assert!((to[0] / n - look[0]).abs() < 1e-9 && (to[2] / n - look[2]).abs() < 1e-9);
        assert!(up[2] > 0.0 && (up[0] * look[0] + up[1] * look[1] + up[2] * look[2]).abs() < 1e-9);
        assert!(now().ends_with('Z') && now().len() == 20);
        let _ = std::fs::remove_dir_all(dir);
    }
}

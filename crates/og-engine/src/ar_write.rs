//! AR on the table: a folder to put on a web server, such as GitHub Pages, with a page that
//! shows a 3D model and puts it on a table through the camera of a phone or a tablet. The
//! phone does the AR itself: AR Quick Look on iPhone and iPad, Scene Viewer or WebXR on
//! Android, reached through <model-viewer> from Google, which comes with the folder. The model
//! is made small, such as 50 cm across, with its middle at the bottom so that it stands on
//! the table; it is written as glTF for the page and Android, and as USDZ with Y up for
//! Apple. A QR code on the page, and beside it, leads a phone to the page.

use crate::mesh::Mesh;
use crate::model::{err, GbError, Result, Table};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// <model-viewer> 4.4.0 from Google, under the Apache License 2.0, with three.js (MIT) and
/// Lit (BSD-3-Clause) built in; their notices are in the file.
const MODEL_VIEWER: &[u8] = include_bytes!("../assets/model-viewer/model-viewer.min.js");
const MODEL_VIEWER_LICENCE: &[u8] = include_bytes!("../assets/model-viewer/LICENSE");

/// For the page on a printed marker: three.js 0.164 (MIT) with its glTF loader, and AR.js 3.4.8
/// (MIT), which finds the Hiro marker in the picture of the camera, with the parameters of the
/// camera and the pattern of the marker that come with it.
const MARKER_FILES: &[(&str, &[u8])] = &[
    ("lib/three.module.min.js", include_bytes!("../assets/ar-marker/three.module.min.js")),
    ("lib/GLTFLoader.js", include_bytes!("../assets/ar-marker/GLTFLoader.js")),
    ("lib/BufferGeometryUtils.js", include_bytes!("../assets/ar-marker/BufferGeometryUtils.js")),
    ("lib/ar-threex.mjs", include_bytes!("../assets/ar-marker/ar-threex.mjs")),
    ("lib/three.LICENSE.txt", include_bytes!("../assets/ar-marker/three.LICENSE.txt")),
    ("lib/ar.js.LICENSE.txt", include_bytes!("../assets/ar-marker/ar.js.LICENSE.txt")),
    ("data/camera_para.dat", include_bytes!("../assets/ar-marker/camera_para.dat")),
    ("data/patt.hiro", include_bytes!("../assets/ar-marker/patt.hiro")),
    ("marker.png", include_bytes!("../assets/ar-marker/hiro.png")),
];

/// How the model is put on the table.
#[derive(Debug, Clone)]
pub struct ArOpts {
    /// The heading of the page.
    pub title: String,
    /// The longest side of the model on the table, in centimetres. None: its real size.
    pub size_cm: Option<f64>,
    /// At most this many triangles, so that a phone shows it smoothly. None: as it is.
    pub most: Option<usize>,
    /// The largest texture, in pixels on its longer side.
    pub texture_most: usize,
    /// Where the folder will be on the web, for the QR code, such as
    /// https://name.github.io/models/house/. None: no QR code.
    pub address: Option<String>,
    /// The size stays as it is in AR; otherwise it can be pinched larger or smaller.
    pub fixed: bool,
    /// A picture of the model, shown while it loads and where the page cannot show 3D.
    pub poster: bool,
    /// Where the page first looks at the model from, in degrees clockwise from north, such as
    /// 225 from the south-west.
    pub from: f64,
    /// The side of a printed marker in centimetres, for a second page, marker.html, that puts
    /// the model on the marker through the camera in any browser. None: no such page.
    pub marker_cm: Option<f64>,
}

impl Default for ArOpts {
    fn default() -> Self {
        ArOpts {
            title: String::new(),
            size_cm: Some(50.0),
            most: Some(200_000),
            texture_most: 2048,
            address: None,
            fixed: true,
            poster: true,
            from: 225.0,
            marker_cm: None,
        }
    }
}

/// What was written: the triangles before and after, the real size and the size on the
/// table in metres (east–west, north–south, up), and the files.
#[derive(Debug, Clone, Default)]
pub struct ArReport {
    pub before: usize,
    pub after: usize,
    pub real: [f64; 3],
    pub shown: [f64; 3],
    pub files: Vec<PathBuf>,
}

impl ArReport {
    /// The scale on the table as its denominator, such as 400 for 1:400. 1 at real size.
    pub fn denominator(&self) -> f64 {
        let (r, s) = (self.real.iter().cloned().fold(0.0, f64::max), self.shown.iter().cloned().fold(0.0, f64::max));
        if s > 0.0 {
            r / s
        } else {
            1.0
        }
    }
}

impl ArReport {
    /// The scale as it is written on the page and in the log, such as 1:16 190: to tens from
    /// 1:100. None near real size.
    pub fn scale_label(&self) -> Option<String> {
        let d = self.denominator();
        if d <= 1.5 {
            return None;
        }
        let rounded = if d >= 100.0 { (d / 10.0).round() * 10.0 } else { d.round() };
        Some(format!("1:{}", crate::model::fmt_count(rounded as u64)))
    }
}

/// The model small, with its middle at the bottom at 0, 0, 0: `scale` times its size.
fn on_the_table(m: &Mesh, scale: f64) -> Mesh {
    let mut out = m.clone();
    if let Some((lo, hi)) = m.bounds() {
        let (cx, cy, z0) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]);
        for p in &mut out.positions {
            *p = [(p[0] - cx) * scale, (p[1] - cy) * scale, (p[2] - z0) * scale];
        }
    }
    out
}

/// Text for HTML, with <, >, & and quotes made safe.
fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A length on the table in words: 48 cm, or 2.4 m.
fn length(m: f64) -> String {
    if m < 1.0 {
        format!("{} cm", (m * 100.0).round())
    } else {
        format!("{} m", (m * 10.0).round() / 10.0)
    }
}

/// The QR code of `text` as an SVG of black squares on white, with a quiet zone of four.
pub fn qr_svg(text: &str) -> Result<String> {
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).map_err(|_| GbError("The address is too long for a QR code.".into()))?;
    let n = qr.size();
    let side = n + 8;
    let mut path = String::new();
    for y in 0..n {
        for x in 0..n {
            if qr.get_module(x, y) {
                let _ = write!(path, "M{},{}h1v1h-1z", x + 4, y + 4);
            }
        }
    }
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {side} {side}\" shape-rendering=\"crispEdges\"><rect width=\"{side}\" height=\"{side}\" fill=\"#fff\"/><path d=\"{path}\" fill=\"#000\"/></svg>\n"
    ))
}

/// The QR code of `text` as a PNG, `px` pixels to a square, with a quiet zone of four.
pub fn qr_png(text: &str, px: u32) -> Result<Vec<u8>> {
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).map_err(|_| GbError("The address is too long for a QR code.".into()))?;
    let side = (qr.size() as u32 + 8) * px;
    let img = image::GrayImage::from_fn(side, side, |x, y| {
        let (mx, my) = ((x / px) as i32 - 4, (y / px) as i32 - 4);
        image::Luma([if qr.get_module(mx, my) { 0 } else { 255 }])
    });
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).map_err(|e| GbError(format!("The QR code cannot be written: {}", e)))?;
    Ok(out)
}

/// A picture of the model from the south-west, on a see-through background, for the page to
/// show while the model loads.
fn poster(m: &Mesh, from: f64, stop: &AtomicBool) -> Option<Vec<u8>> {
    let s = crate::render3d::Settings {
        width: 720,
        height: 720,
        background: crate::render3d::Background::Clear,
        ground: false,
        samples: 12,
        azimuth: from,
        elevation: 30.0,
        zoom: 1.35,
        ..Default::default()
    };
    let rows = std::sync::atomic::AtomicU64::new(0);
    let img = crate::render3d::render(&[m], None, None, &s, &rows, stop)?;
    let rgba = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.rgba)?;
    let mut out = Vec::new();
    rgba.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
    Some(out)
}

/// The page: the model in 3D with a button for AR, the title and the scale, and the QR code
/// on a screen without touch.
fn page(o: &ArOpts, r: &ArReport, has_poster: bool, has_qr: bool) -> String {
    let marker = o.marker_cm.is_some();
    let title = html(&o.title);
    let mut about = Vec::new();
    let longest = r.shown.iter().cloned().fold(0.0, f64::max);
    if o.size_cm.is_some() {
        about.push(format!("{} on the table", length(longest)));
        about.extend(r.scale_label());
    } else {
        about.push("real size".into());
    }
    about.push(format!("{} triangles", crate::model::fmt_count(r.after as u64)));
    let marker_link = if marker { " · <a href=\"marker.html\">On a printed marker</a>" } else { "" };
    let poster = if has_poster { " poster=\"poster.png\"" } else { "" };
    let scale = if o.fixed { "fixed" } else { "auto" };
    // The camera of <model-viewer> turns about the model from the south, where glTF has +z,
    // towards the east.
    let theta = (180.0 - o.from).rem_euclid(360.0);
    let theta = if theta > 180.0 { theta - 360.0 } else { theta };
    let qr = if has_qr { "\n<aside class=\"qr\"><img src=\"qr.svg\" alt=\"QR code of this page\"><span>Open on a phone or tablet</span></aside>" } else { "" };
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="generator" content="Ographis {version}">
<title>{title}</title>
<link rel="icon" href="data:,">
<script type="module" src="model-viewer.min.js"></script>
<style>
:root {{ color-scheme: light dark; --ink: #1d2327; --muted: #5f6b73; --paper: #f4f2ee; --accent: #b4235a; }}
@media (prefers-color-scheme: dark) {{ :root {{ --ink: #eceff1; --muted: #a7b1b8; --paper: #16191b; }} }}
html, body {{ margin: 0; height: 100%; background: var(--paper); color: var(--ink); font: 16px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif; }}
model-viewer {{ width: 100%; height: 100%; --poster-color: transparent; }}
header {{ position: fixed; top: 0; left: 0; right: 0; padding: 16px 20px; pointer-events: none; }}
header a {{ color: var(--accent); pointer-events: auto; }}
h1 {{ margin: 0; font-size: 1.35rem; font-weight: 650; }}
header p {{ margin: 0.15rem 0 0; color: var(--muted); font-size: 0.92rem; }}
#ar {{ position: absolute; left: 50%; bottom: 28px; transform: translateX(-50%); border: 0; border-radius: 999px; padding: 14px 26px; background: var(--accent); color: #fff; font: 600 1rem system-ui, sans-serif; box-shadow: 0 4px 14px rgba(0, 0, 0, 0.25); cursor: pointer; }}
.qr {{ position: fixed; right: 20px; bottom: 20px; display: flex; flex-direction: column; align-items: center; gap: 6px; font-size: 0.8rem; color: var(--muted); }}
.qr img {{ width: 132px; height: 132px; border-radius: 6px; }}
.no-ar {{ position: fixed; left: 50%; bottom: 28px; transform: translateX(-50%); width: max-content; max-width: calc(100% - 40px); margin: 0; padding: 12px 18px; border-radius: 14px; background: var(--ink); color: var(--paper); font-size: 0.92rem; text-align: center; }}
@media (pointer: coarse) {{ .qr {{ display: none; }} }}
</style>
</head>
<body>
<model-viewer src="model.glb" ios-src="model.usdz"{poster} alt="{title}, a 3D model" ar ar-modes="webxr scene-viewer quick-look" ar-scale="{scale}" ar-placement="floor" camera-controls touch-action="pan-y" camera-orbit="{theta}deg 62deg auto" shadow-intensity="1" environment-image="neutral">
<button slot="ar-button" id="ar">View on the table</button>
</model-viewer>
<header><h1>{title}</h1><p>{about}{marker_link}</p></header>{qr}
<p class="no-ar" id="no-ar" hidden></p>
<script>
// On Android, AR is started by Chrome: Firefox has neither Scene Viewer nor WebXR. Say so
// where the button would have been, rather than leaving it out without a word.
const viewer = document.querySelector("model-viewer");
viewer.addEventListener("load", () => {{
  if (!/android/i.test(navigator.userAgent) || viewer.canActivateAR) return;
  const note = document.getElementById("no-ar");
  note.textContent = /firefox/i.test(navigator.userAgent)
    ? "AR does not work in Firefox. Open this page in Chrome to put the model on the table{firefox_marker}."
    : "AR is not available in this browser. Open this page in Chrome, with Google Play Services for AR.";
  note.hidden = false;
}});
</script>
</body>
</html>
"##,
        version = env!("CARGO_PKG_VERSION"),
        about = html(&about.join(" · ")),
        firefox_marker = if marker { ", or use the printed marker" } else { "" },
    )
}

/// The page that puts the model on a printed marker, the Hiro marker of AR.js, through the
/// camera, in any browser that may use it: Firefox on Android and the browsers of iPhones too.
/// The model stands on the marker, as large as on the table, with north to the top of it.
fn marker_page(o: &ArOpts, r: &ArReport, marker_cm: f64) -> String {
    let title = html(&o.title);
    // AR.js counts the side of the marker as 1; the model is in metres.
    let scale = 100.0 / marker_cm;
    let _ = r;
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="generator" content="Ographis {version}">
<title>{title} on a marker</title>
<link rel="icon" href="data:,">
<style>
html, body {{ margin: 0; height: 100%; overflow: hidden; font: 16px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif; }}
video, canvas {{ position: absolute; top: 0; left: 0; }}
#say {{ position: fixed; left: 50%; bottom: 28px; transform: translateX(-50%); width: max-content; max-width: calc(100% - 40px); margin: 0; padding: 12px 18px; border-radius: 14px; background: rgba(0, 0, 0, 0.6); color: #fff; text-align: center; z-index: 10; }}
#say a {{ color: #ffb3cf; }}
</style>
<script type="importmap">{{ "imports": {{ "three": "./lib/three.module.min.js" }} }}</script>
</head>
<body>
<p id="say">Point the camera at the marker, printed {marker} cm wide. <a href="marker.png" download>The marker</a></p>
<script type="module">
import * as THREE from "three";
import {{ GLTFLoader }} from "./lib/GLTFLoader.js";
import {{ ArToolkitSource, ArToolkitContext, ArMarkerControls }} from "./lib/ar-threex.mjs";

const say = document.getElementById("say");
const renderer = new THREE.WebGLRenderer({{ antialias: true, alpha: true }});
renderer.setClearColor(0x000000, 0);
renderer.setPixelRatio(window.devicePixelRatio);
document.body.appendChild(renderer.domElement);
const scene = new THREE.Scene();
const camera = new THREE.Camera();
scene.add(camera);
scene.add(new THREE.HemisphereLight(0xffffff, 0x777777, 2.4));
const sun = new THREE.DirectionalLight(0xffffff, 1.8);
sun.position.set(-1, 3, 2);
scene.add(sun);

const source = new ArToolkitSource({{ sourceType: "webcam", sourceWidth: 1280, sourceHeight: 960 }});
const context = new ArToolkitContext({{ cameraParametersUrl: "data/camera_para.dat", detectionMode: "mono", patternRatio: 0.5 }});
const fit = () => {{
  source.onResizeElement();
  source.copyElementSizeTo(renderer.domElement);
  if (context.arController) source.copyElementSizeTo(context.arController.canvas);
}};
source.init(() => setTimeout(fit, 300), () => {{ say.textContent = "The camera cannot be used. Allow it, and open the page over https."; }});
window.addEventListener("resize", () => setTimeout(fit, 100));
context.init(() => camera.projectionMatrix.copy(context.getProjectionMatrix()));

// On the marker: north to its top, the model standing on it, as large as on the table.
const marker = new THREE.Group();
scene.add(marker);
new ArMarkerControls(context, marker, {{ type: "pattern", patternUrl: "data/patt.hiro", changeMatrixMode: "modelViewMatrix" }});
new GLTFLoader().load("model.glb", (gltf) => {{
  gltf.scene.scale.setScalar({scale});
  marker.add(gltf.scene);
}});

let seen = false;
renderer.setAnimationLoop(() => {{
  if (source.ready) context.update(source.domElement);
  if (marker.visible !== seen) {{
    seen = marker.visible;
    window.markerSeen = seen;
    say.style.display = seen ? "none" : "";
  }}
  renderer.render(scene, camera);
}});
</script>
</body>
</html>
"##,
        version = env!("CARGO_PKG_VERSION"),
        marker = crate::model::fmt_real(marker_cm),
        scale = scale,
    )
}

/// The marker to print, at its size: an SVG in centimetres, with a line that says how large.
fn marker_svg(o: &ArOpts, marker_cm: f64) -> String {
    use base64::Engine;
    let png = MARKER_FILES.iter().find(|f| f.0 == "marker.png").map(|f| f.1).unwrap_or_default();
    let data = base64::engine::general_purpose::STANDARD.encode(png);
    let (w, h) = (marker_cm + 4.0, marker_cm + 6.0);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}cm\" height=\"{h}cm\" viewBox=\"0 0 {w} {h}\"><rect width=\"{w}\" height=\"{h}\" fill=\"#fff\"/><image x=\"2\" y=\"2\" width=\"{m}\" height=\"{m}\" href=\"data:image/png;base64,{data}\"/><text x=\"2\" y=\"{ty}\" font-family=\"sans-serif\" font-size=\"0.45\" fill=\"#444\">{title}: print at 100 %, the black square {m} cm wide. North is at the top.</text></svg>\n",
        w = crate::model::fmt_real(w),
        h = crate::model::fmt_real(h),
        m = crate::model::fmt_real(marker_cm),
        ty = crate::model::fmt_real(marker_cm + 3.4),
        title = html(&o.title),
    )
}

/// Writes the folder: index.html, model.glb, model.usdz, the picture, the QR code and
/// <model-viewer> with its licence.
pub fn write_ar(table: &Table, folder: &Path, o: &ArOpts, stop: &AtomicBool) -> Result<ArReport> {
    let mesh = table.mesh.as_deref().filter(|m| !m.tris.is_empty()).ok_or_else(|| {
        GbError(
            "Nothing came in with a 3D model to put on the table. Make one first, such as with Make a diorama, Extrude or Terrain to 3D model, or read one."
                .into(),
        )
    })?;
    let before = mesh.tris.len();
    let mut light = match o.most {
        Some(most) if before > most => crate::lighten::simplify(mesh, &crate::lighten::Simplify { most: Some(most), error: None, keep_edges: true }).0,
        _ => mesh.clone(),
    };
    light.merge_materials(true);
    crate::lighten::shrink_textures(&mut light, o.texture_most.max(64));
    let Some((lo, hi)) = light.bounds() else { return err("The 3D model has no size.") };
    let real = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let longest = real.iter().cloned().fold(0.0, f64::max);
    if longest <= 0.0 {
        return err("The 3D model has no size.");
    }
    let scale = match o.size_cm {
        Some(cm) if cm > 0.0 => cm / 100.0 / longest,
        Some(_) => return err("The size on the table must be more than 0 cm."),
        None => 1.0,
    };
    std::fs::create_dir_all(folder).map_err(|e| GbError(format!("Cannot create the folder {}: {}", folder.display(), e)))?;
    let mut report = ArReport { before, after: light.tris.len(), real, shown: real.map(|v| v * scale), files: Vec::new() };

    // The small model, without a place on the map: its features keep their attributes.
    let small = Table { crs: None, mesh: Some(Arc::new(on_the_table(&light, scale))), ..table.clone() };
    let glb = folder.join("model.glb");
    crate::mesh_write::write_glb_with(&small, &glb, &crate::mesh_write::GltfOpts { origin: Some([0.0; 3]), ..Default::default() })?;
    report.files.push(glb);
    let usdz = folder.join("model.usdz");
    crate::usd_write::write_usd(&small, &usdz, &crate::usd_write::UsdOpts { origin: Some([0.0; 3]), y_up: true, binary: true, ..Default::default() })?;
    report.files.push(usdz);

    let write = |name: &str, bytes: &[u8], files: &mut Vec<PathBuf>| -> Result<()> {
        let to = folder.join(name);
        std::fs::write(&to, bytes).map_err(|e| GbError(format!("Cannot write {}: {}", to.display(), e)))?;
        files.push(to);
        Ok(())
    };
    write("model-viewer.min.js", MODEL_VIEWER, &mut report.files)?;
    write("model-viewer.LICENSE.txt", MODEL_VIEWER_LICENCE, &mut report.files)?;
    let has_poster = match o.poster.then(|| poster(&light, o.from, stop)).flatten() {
        Some(png) => {
            write("poster.png", &png, &mut report.files)?;
            true
        }
        None => false,
    };
    let address = o.address.as_deref().map(str::trim).filter(|a| !a.is_empty());
    if let Some(a) = address {
        write("qr.svg", qr_svg(a)?.as_bytes(), &mut report.files)?;
        write("qr.png", &qr_png(a, 12)?, &mut report.files)?;
    }
    if let Some(cm) = o.marker_cm {
        if cm <= 0.0 {
            return err("The side of the printed marker must be more than 0 cm.");
        }
        for (name, bytes) in MARKER_FILES {
            if let Some(dir) = folder.join(name).parent() {
                std::fs::create_dir_all(dir).map_err(|e| GbError(format!("Cannot create the folder {}: {}", dir.display(), e)))?;
            }
            write(name, bytes, &mut report.files)?;
        }
        write("marker.svg", marker_svg(o, cm).as_bytes(), &mut report.files)?;
        write("marker.html", marker_page(o, &report, cm).as_bytes(), &mut report.files)?;
    }
    let text = page(o, &report, has_poster, address.is_some());
    write("index.html", text.as_bytes(), &mut report.files)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{Material, Tri, NONE};

    /// A house 20 m long, 10 m deep and 8 m high, standing at 100 m above the sea, far out on
    /// the map: two triangles for each of its five sides that show.
    fn house() -> Table {
        let (x0, y0, z0) = (418_000.0, 6_472_000.0, 100.0);
        let c = |x: f64, y: f64, z: f64| [x0 + x, y0 + y, z0 + z];
        let positions = vec![
            c(0.0, 0.0, 0.0),
            c(20.0, 0.0, 0.0),
            c(20.0, 10.0, 0.0),
            c(0.0, 10.0, 0.0),
            c(0.0, 0.0, 8.0),
            c(20.0, 0.0, 8.0),
            c(20.0, 10.0, 8.0),
            c(0.0, 10.0, 8.0),
        ];
        let quads = [[4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
        let mut tris = Vec::new();
        for q in quads {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                tris.push(Tri { v: t, n: [NONE; 3], t: [NONE; 3], material: 0, object: 0 });
            }
        }
        let mesh = Mesh {
            positions,
            tris,
            materials: vec![Material { name: "wall".into(), ..Default::default() }],
            objects: vec!["house".into()],
            ..Default::default()
        };
        Table { crs: Some(3006), features: vec![crate::model::Feature::new(Vec::new(), None)], mesh: Some(Arc::new(mesh)), ..Default::default() }
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("og-ar-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_model_is_put_on_the_table_at_its_size_with_its_middle_at_the_bottom() {
        let dir = folder("house");
        let o = ArOpts {
            title: "A <small> house".into(),
            size_cm: Some(40.0),
            address: Some("https://example.github.io/ar/house/".into()),
            poster: false,
            ..Default::default()
        };
        let stop = AtomicBool::new(false);
        let r = write_ar(&house(), &dir, &o, &stop).unwrap();
        assert_eq!((r.before, r.after), (10, 10));
        // 20 m becomes 40 cm: 1:50.
        assert!((r.shown[0] - 0.4).abs() < 1e-9 && (r.shown[2] - 0.16).abs() < 1e-9, "{:?}", r.shown);
        assert!((r.denominator() - 50.0).abs() < 1e-9);
        for name in ["index.html", "model.glb", "model.usdz", "model-viewer.min.js", "model-viewer.LICENSE.txt", "qr.svg", "qr.png"] {
            assert!(dir.join(name).is_file(), "{} is written", name);
        }
        // glTF, read back as it is in the file: Y up, the bottom at 0 and the middle over 0, 0.
        let t = crate::gltf_io::read_gltf(&dir.join("model.glb"), &crate::obj_io::ObjOpts { unit: Some(1.0), ..Default::default() }, &mut Default::default())
            .unwrap();
        let (lo, hi) = t.mesh.as_deref().unwrap().bounds().unwrap();
        for k in 0..3 {
            assert!((lo[k] + [0.2, 0.0, 0.1][k]).abs() < 1e-3 && (hi[k] - [0.2, 0.16, 0.1][k]).abs() < 1e-3, "{:?} {:?}", lo, hi);
        }
        // USDZ: a package that is not compressed, its layer binary USD, with Y up and the top
        // of the house at 0.16 m, as openusd reads it back.
        let mut zip = zip::ZipArchive::new(std::fs::File::open(dir.join("model.usdz")).unwrap()).unwrap();
        let mut entry = zip.by_index(0).unwrap();
        assert_eq!(entry.name().unwrap(), "model.usdc");
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        assert!(bytes.starts_with(b"PXR-USDC"));
        let main = openusd::sdf::Layer::from_bytes("model.usdc", bytes).unwrap().export_to_string().unwrap();
        assert!(main.contains("upAxis = \"Y\"") && main.contains("metersPerUnit = 1"), "{}", main);
        assert!(main.contains("(0.2, 0.16, -0.1)") || main.contains("(0.2, 0.16, 0.1)"), "{}", main);
        // The page: the title made safe, the scale, AR for both kinds of phone and the QR code.
        let page = std::fs::read_to_string(dir.join("index.html")).unwrap();
        assert!(page.contains("<h1>A &lt;small&gt; house</h1>"));
        assert!(page.contains("40 cm on the table · 1:50 · 10 triangles"));
        assert!(
            page.contains("src=\"model.glb\" ios-src=\"model.usdz\"")
                && page.contains("ar-modes=\"webxr scene-viewer quick-look\"")
                && page.contains("ar-scale=\"fixed\"")
                && page.contains("camera-orbit=\"-45deg 62deg auto\"")
        );
        assert!(page.contains("src=\"qr.svg\"") && !page.contains("poster="));
        // Firefox on Android is told to open the page in Chrome, where the button would be.
        assert!(page.contains("AR does not work in Firefox. Open this page in Chrome") && page.contains("viewer.canActivateAR"));
        let svg = std::fs::read_to_string(dir.join("qr.svg")).unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("M4,4h1v1h-1z"), "the finder square begins in the corner inside the quiet zone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_printed_marker_gets_a_page_of_its_own_and_a_marker_to_print() {
        let dir = folder("marker");
        let o = ArOpts { title: "House".into(), size_cm: Some(20.0), marker_cm: Some(8.0), poster: false, ..Default::default() };
        write_ar(&house(), &dir, &o, &AtomicBool::new(false)).unwrap();
        for name in [
            "marker.html",
            "marker.svg",
            "marker.png",
            "lib/three.module.min.js",
            "lib/GLTFLoader.js",
            "lib/BufferGeometryUtils.js",
            "lib/ar-threex.mjs",
            "data/camera_para.dat",
            "data/patt.hiro",
        ] {
            assert!(dir.join(name).is_file(), "{} is written", name);
        }
        let page = std::fs::read_to_string(dir.join("marker.html")).unwrap();
        // The side of the marker is 1 to AR.js: 100 / 8 times the model in metres.
        assert!(page.contains("gltf.scene.scale.setScalar(12.5)") && page.contains("printed 8 cm wide"), "{}", page);
        assert!(page.contains(r#""three": "./lib/three.module.min.js""#) && page.contains("patternUrl: \"data/patt.hiro\""));
        let svg = std::fs::read_to_string(dir.join("marker.svg")).unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("width=\"12cm\"") && svg.contains("the black square 8 cm wide"));
        // The page for the table leads to it, and tells Firefox on Android of it.
        let index = std::fs::read_to_string(dir.join("index.html")).unwrap();
        assert!(index.contains("href=\"marker.html\"") && index.contains("or use the printed marker"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_model_too_large_for_a_phone_is_made_lighter_and_real_size_is_kept_when_asked() {
        let dir = folder("real");
        let o = ArOpts { title: "House".into(), size_cm: None, most: Some(4), poster: false, ..Default::default() };
        let stop = AtomicBool::new(false);
        let r = write_ar(&house(), &dir, &o, &stop).unwrap();
        // Boxes of a few triangles are kept as they are, so it stays at ten.
        assert_eq!(r.before, 10);
        assert!((r.shown[0] - 20.0).abs() < 1e-9 && (r.denominator() - 1.0).abs() < 1e-9);
        let page = std::fs::read_to_string(dir.join("index.html")).unwrap();
        assert!(page.contains("real size · ") && !page.contains("qr.svg"));
        assert!(!dir.join("qr.svg").exists());
        let _ = std::fs::remove_dir_all(&dir);
        let empty = Table::default();
        assert!(write_ar(&empty, &dir, &o, &stop).unwrap_err().0.contains("Nothing came in with a 3D model"));
    }
}

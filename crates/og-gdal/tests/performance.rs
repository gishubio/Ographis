//! How long large data takes, and how much memory: fixed cases made of made-up data, the same
//! every time, so that a version that is slower or takes more than the last shows. Not run
//! with the other tests; run them, in a release build, with
//!
//! ```text
//! cargo test --release -p og-gdal --test performance -- --ignored --nocapture
//! ```
//!
//! Each case runs in a process of its own, so that the peak of memory is that case's alone.
//! The results are printed as a table, and written to target/performance.csv. See
//! docs/PERFORMANCE.md for what they were for each version.

use og_engine::cloud::Cloud;
use og_engine::io::{Backend, Notes, WriteOpts};
use og_engine::model::{Grid, Table};
use og_engine::Workspace;
use og_gdal::GdalBackend;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// A number that looks random, the same for the same seed.
fn noise(seed: u64) -> f64 {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// The largest the memory of this process has been, in megabytes, where it can be told.
fn peak_mb() -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}

/// The data of a case, made before the clock starts.
fn prepare(case: &str, dir: &Path) {
    let b = GdalBackend::new();
    match case {
        "overlay_areas" | "topology" | "slivers" => {
            // 150 × 150 parcels of about 100 m that share their corners, each a little moved
            // so that neighbours overlap or leave gaps here and there, and in every tenth a
            // strip of 2 m cut off as a parcel of its own: a sliver.
            let n = 150usize;
            let corner = |r: usize, c: usize| {
                let k = (r * (n + 1) + c) as u64;
                (300_000.0 + c as f64 * 100.0 + (noise(k) - 0.5) * 30.0, 6_400_000.0 + r as f64 * 100.0 + (noise(k + 99_991) - 0.5) * 30.0)
            };
            let mut csv = String::from("parcel;wkt\n");
            let mut id = 0u64;
            for r in 0..n {
                for c in 0..n {
                    let shake = if (r * n + c).is_multiple_of(7) { noise(id + 5) - 0.5 } else { 0.0 };
                    let mut q = [corner(r, c), corner(r, c + 1), corner(r + 1, c + 1), corner(r + 1, c)];
                    for p in &mut q {
                        p.0 += shake;
                    }
                    if (r * n + c) % 10 == 3 {
                        // The strip along the west side, 2 m wide.
                        let w = [q[0], (q[0].0 + 2.0, q[0].1), (q[3].0 + 2.0, q[3].1), q[3]];
                        let e = [(q[0].0 + 2.0, q[0].1), q[1], q[2], (q[3].0 + 2.0, q[3].1)];
                        for part in [w, e] {
                            csv.push_str(&format!(
                                "p{};POLYGON(({} {},{} {},{} {},{} {},{} {}))\n",
                                id, part[0].0, part[0].1, part[1].0, part[1].1, part[2].0, part[2].1, part[3].0, part[3].1, part[0].0, part[0].1
                            ));
                            id += 1;
                        }
                    } else {
                        csv.push_str(&format!(
                            "p{};POLYGON(({} {},{} {},{} {},{} {},{} {}))\n",
                            id, q[0].0, q[0].1, q[1].0, q[1].1, q[2].0, q[2].1, q[3].0, q[3].1, q[0].0, q[0].1
                        ));
                        id += 1;
                    }
                }
            }
            std::fs::write(dir.join("parcels.csv"), csv).unwrap();
            // Zones of 1 km, turned a little, to lay over the parcels.
            let mut zones = String::from("zone;wkt\n");
            for r in 0..16 {
                for c in 0..16 {
                    let (x, y) = (299_950.0 + c as f64 * 950.0, 6_399_950.0 + r as f64 * 950.0);
                    zones.push_str(&format!(
                        "z{}_{};POLYGON(({} {},{} {},{} {},{} {},{} {}))\n",
                        r,
                        c,
                        x,
                        y,
                        x + 960.0,
                        y + 40.0,
                        x + 920.0,
                        y + 1000.0,
                        x - 40.0,
                        y + 960.0,
                        x,
                        y
                    ));
                }
            }
            std::fs::write(dir.join("zones.csv"), zones).unwrap();
            let _ = &b;
        }
        "points_join" => {
            // A million points over 100 × 100 km, joined to the 10 × 10 squares they lie in.
            let mut csv = String::from("id;x;y;value\n");
            for i in 0..1_000_000u64 {
                csv.push_str(&format!(
                    "{};{:.1};{:.1};{:.2}\n",
                    i,
                    300_000.0 + noise(i) * 100_000.0,
                    6_400_000.0 + noise(i + 7) * 100_000.0,
                    noise(i + 13) * 100.0
                ));
            }
            std::fs::write(dir.join("points.csv"), csv).unwrap();
            let mut zones = String::from("zone;wkt\n");
            for r in 0..10 {
                for c in 0..10 {
                    let (x, y) = (300_000.0 + c as f64 * 10_000.0, 6_400_000.0 + r as f64 * 10_000.0);
                    zones.push_str(&format!(
                        "z{}_{};POLYGON(({x} {y},{} {y},{} {},{x} {},{x} {y}))\n",
                        r,
                        c,
                        x + 10_000.0,
                        x + 10_000.0,
                        y + 10_000.0,
                        y + 10_000.0
                    ));
                }
            }
            std::fs::write(dir.join("zones.csv"), zones).unwrap();
        }
        "polygons_buffer" => {
            // 200 000 small squares, as properties.
            let mut csv = String::from("id;wkt\n");
            for i in 0..200_000u64 {
                let (x, y) = (300_000.0 + (i % 500) as f64 * 40.0, 6_400_000.0 + (i / 500) as f64 * 40.0);
                let s = 10.0 + noise(i) * 20.0;
                csv.push_str(&format!("{};POLYGON(({x} {y},{} {y},{} {},{x} {},{x} {y}))\n", i, x + s, x + s, y + s, y + s));
            }
            std::fs::write(dir.join("squares.csv"), csv).unwrap();
        }
        "dissolve_groups" | "dissolve_one" | "dissolve_districts" => {
            // 60 000 uneven round areas of 40 corners that overlap, over 3 × 2 km, as stands
            // of forest or buffered points, each in one of 400 blocks by where it lies.
            let mut csv = String::from("id;block;district;wkt\n");
            for i in 0..60_000u64 {
                let (cx, cy) = (300_000.0 + noise(i) * 3000.0, 6_400_000.0 + noise(i + 1) * 2000.0);
                let r = 6.0 + noise(i + 2) * 10.0;
                let ring: Vec<String> = (0..=40)
                    .map(|k| {
                        let a = (k % 40) as f64 / 40.0 * std::f64::consts::TAU;
                        let rr = r * (0.8 + 0.4 * noise(i * 64 + (k % 40) as u64 + 3));
                        format!("{:.2} {:.2}", cx + rr * a.cos(), cy + rr * a.sin())
                    })
                    .collect();
                let block = format!("b{}_{}", ((cx - 300_000.0) / 150.0) as u64, ((cy - 6_400_000.0) / 100.0) as u64);
                // And in one of 120 districts of 250 × 200 m, some 500 areas each.
                let district = format!("d{}_{}", ((cx - 300_000.0) / 250.0) as u64, ((cy - 6_400_000.0) / 200.0) as u64);
                csv.push_str(&format!("{};{};{};POLYGON(({}))\n", i, block, district, ring.join(",")));
            }
            std::fs::write(dir.join("parcels.csv"), csv).unwrap();
        }
        "dissolve_cover" => {
            // Land cover that covers the ground: 160 × 150 cells of about 50 m, each of one of
            // eight kinds, with wavy edges of 60 corners each that neighbours share, so that
            // areas of one kind seldom meet, as in a map of land cover.
            let (nx, ny, step) = (160u64, 150u64, 50.0);
            const EDGE: u64 = 60;
            let corner = |i: u64, j: u64| {
                let inner = i > 0 && j > 0 && i < nx && j < ny;
                let (dx, dy) = if inner { ((noise(i * 7919 + j) - 0.5) * 20.0, (noise(j * 7919 + i + 5) - 0.5) * 20.0) } else { (0.0, 0.0) };
                (400_000.0 + i as f64 * step + dx, 6_500_000.0 + j as f64 * step + dy)
            };
            // An edge from one corner to the next, the same seen from both sides.
            let edge = |a: (u64, u64), b: (u64, u64)| -> Vec<(f64, f64)> {
                let (lo, hi, flip) = if a <= b { (a, b, false) } else { (b, a, true) };
                let (p, q) = (corner(lo.0, lo.1), corner(hi.0, hi.1));
                let seed = lo.0 * 100_003 + lo.1 * 977 + hi.0 * 31 + hi.1;
                let border = (lo.0 == hi.0 && (lo.0 == 0 || lo.0 == nx)) || (lo.1 == hi.1 && (lo.1 == 0 || lo.1 == ny));
                let mut pts: Vec<(f64, f64)> = (0..EDGE)
                    .map(|k| {
                        let t = k as f64 / EDGE as f64;
                        // Calm towards the corners, so that the edges of a cell never cross.
                        let wave = if border || k == 0 { 0.0 } else { (noise(seed * 13 + k) - 0.5) * 4.0 * (t * std::f64::consts::PI).sin() };
                        let (ex, ey) = (q.0 - p.0, q.1 - p.1);
                        let len = (ex * ex + ey * ey).sqrt();
                        (p.0 + ex * t - ey / len * wave, p.1 + ey * t + ex / len * wave)
                    })
                    .collect();
                pts.push(q);
                if flip {
                    pts.reverse();
                }
                pts.pop();
                pts
            };
            let mut csv = String::from("id;kind;wkt\n");
            for i in 0..nx {
                for j in 0..ny {
                    let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                    let mut ring: Vec<(f64, f64)> = Vec::new();
                    for k in 0..4 {
                        ring.extend(edge(c[k], c[(k + 1) % 4]));
                    }
                    ring.push(ring[0]);
                    let kind = (noise(i * 31_337 + j * 7 + 11) * 8.0) as u64;
                    let text: Vec<String> = ring.iter().map(|(x, y)| format!("{:.3} {:.3}", x, y)).collect();
                    csv.push_str(&format!("{};k{};POLYGON(({}))\n", i * ny + j, kind, text.join(",")));
                }
            }
            std::fs::write(dir.join("cover.csv"), csv).unwrap();
        }
        "raster_slope" | "contours" => {
            // A terrain of 4000 × 4000 cells of 2 m: 16 million heights.
            let (w, h) = (4000usize, 4000usize);
            let values: Vec<f32> = (0..w * h)
                .map(|k| {
                    let (c, r) = ((k % w) as f64, (k / w) as f64);
                    (100.0 + 30.0 * (c / 300.0).sin() * (r / 410.0).cos() + 5.0 * noise(k as u64)) as f32
                })
                .collect();
            let g = Grid {
                width: w,
                height: h,
                values,
                geotransform: [400_000.0, 2.0, 0.0, 6_480_000.0, 0.0, -2.0],
                crs: Some(3006),
                bands: Vec::new(),
                meta: Default::default(),
            };
            b.write(&g.into_table(), &dir.join("terrain.tif"), &WriteOpts::default(), &mut Notes::default()).unwrap();
        }
        "geometry_check" => {
            // 200 000 squares in a grid, every tenth a bow tie that crosses itself.
            let mut csv = String::from("id;wkt\n");
            for i in 0..200_000u64 {
                let (x, y) = (300_000.0 + (i % 500) as f64 * 20.0, 6_400_000.0 + (i / 500) as f64 * 20.0);
                if i % 10 == 0 {
                    csv.push_str(&format!("{};POLYGON(({x} {y},{} {},{} {y},{x} {},{x} {y}))\n", i, x + 15.0, y + 15.0, x + 15.0, y + 15.0));
                } else {
                    csv.push_str(&format!("{};POLYGON(({x} {y},{} {y},{} {},{x} {},{x} {y}))\n", i, x + 15.0, x + 15.0, y + 15.0, y + 15.0));
                }
            }
            std::fs::write(dir.join("squares.csv"), csv).unwrap();
        }
        "hot_spots" | "autocorrelation" => {
            // 100 000 points over 20 × 20 km, their values high in the north-east and low in the
            // south-west, with some chance in them.
            let mut csv = String::from("id;x;y;value\n");
            for i in 0..100_000u64 {
                let (x, y) = (noise(i) * 20_000.0, noise(i + 3) * 20_000.0);
                csv.push_str(&format!("{};{:.1};{:.1};{:.2}\n", i, 400_000.0 + x, 6_400_000.0 + y, (x + y) / 400.0 + noise(i + 11) * 40.0));
            }
            std::fs::write(dir.join("values.csv"), csv).unwrap();
        }
        "round_shapes" | "generalize_buildings" => {
            // 40 000 houses of 12 × 8 m in blocks of eight, 4 m apart, the blocks 30 m apart.
            let mut csv = String::from("id;wkt\n");
            let mut id = 0u64;
            for b in 0..5_000u64 {
                let (bx, by) = (400_000.0 + (b % 70) as f64 * 70.0, 6_400_000.0 + (b / 70) as f64 * 50.0);
                for h in 0..8u64 {
                    let (x, y) = (bx + (h % 4) as f64 * 16.0, by + (h / 4) as f64 * 12.0);
                    csv.push_str(&format!("{};POLYGON(({x} {y},{} {y},{} {},{x} {},{x} {y}))\n", id, x + 12.0, x + 12.0, y + 8.0, y + 8.0));
                    id += 1;
                }
            }
            std::fs::write(dir.join("houses.csv"), csv).unwrap();
        }
        "service_areas" | "allocate" => {
            // Roads in a grid of 150 × 150 crossings 100 m apart, each piece between two
            // crossings a line of its own; 40 facilities among them, and for allocation
            // 200 000 homes.
            let mut csv = String::from("id;wkt\n");
            let (x0, y0, step, n) = (400_000.0, 6_400_000.0, 100.0, 150u64);
            let mut id = 0;
            for i in 0..n {
                for j in 0..n {
                    let (x, y) = (x0 + i as f64 * step, y0 + j as f64 * step);
                    if i + 1 < n {
                        csv.push_str(&format!("{};LINESTRING({x} {y},{} {y})\n", id, x + step));
                        id += 1;
                    }
                    if j + 1 < n {
                        csv.push_str(&format!("{};LINESTRING({x} {y},{x} {})\n", id, y + step));
                        id += 1;
                    }
                }
            }
            std::fs::write(dir.join("roads.csv"), csv).unwrap();
            let mut csv = String::from("id;x;y\n");
            for i in 0..40u64 {
                csv.push_str(&format!("{};{:.1};{:.1}\n", i, x0 + noise(i) * 14_900.0, y0 + noise(i + 5) * 14_900.0));
            }
            std::fs::write(dir.join("facilities.csv"), csv).unwrap();
            let mut csv = String::from("id;x;y\n");
            for i in 0..200_000u64 {
                csv.push_str(&format!("{};{:.1};{:.1}\n", i, x0 + noise(i + 9) * 14_900.0, y0 + noise(i + 13) * 14_900.0));
            }
            std::fs::write(dir.join("homes.csv"), csv).unwrap();
        }
        "nearest" | "points_in_areas" => {
            // Round areas of 64 corners in a grid 2 km apart, 2 500 of them, and points over
            // the same 100 × 100 km: 200 000 to find the nearest area of, a million to place.
            let mut csv = String::from("id;wkt\n");
            for i in 0..2_500u64 {
                let (cx, cy) = (300_000.0 + (i % 50) as f64 * 2_000.0 + 1_000.0, 6_400_000.0 + (i / 50) as f64 * 2_000.0 + 1_000.0);
                let ring: Vec<String> = (0..=64)
                    .map(|k| {
                        let a = (k % 64) as f64 / 64.0 * std::f64::consts::TAU;
                        format!("{:.2} {:.2}", cx + 900.0 * a.cos(), cy + 900.0 * a.sin())
                    })
                    .collect();
                csv.push_str(&format!("{};POLYGON(({}))\n", i, ring.join(",")));
            }
            std::fs::write(dir.join("areas.csv"), csv).unwrap();
            let n = if case == "nearest" { 200_000u64 } else { 1_000_000 };
            let mut csv = String::from("id;x;y\n");
            for i in 0..n {
                csv.push_str(&format!("{};{:.1};{:.1}\n", i, 300_000.0 + noise(i) * 100_000.0, 6_400_000.0 + noise(i + 7) * 100_000.0));
            }
            std::fs::write(dir.join("points.csv"), csv).unwrap();
        }
        "points_reproject" => {
            // A million points over Sweden in SWEREF 99 TM, to WGS 84.
            let mut csv = String::from("id;x;y\n");
            for i in 0..1_000_000u64 {
                csv.push_str(&format!("{};{:.1};{:.1}\n", i, 300_000.0 + noise(i) * 500_000.0, 6_200_000.0 + noise(i + 7) * 1_400_000.0));
            }
            std::fs::write(dir.join("points.csv"), csv).unwrap();
        }
        "cloud_raster" | "cloud_ground" | "cloud_above" | "cloud_thin" | "cloud_reproject" => {
            // Five million points over 1 × 1 km, as a laser scan of 5 points a square metre.
            let n = 5_000_000usize;
            let mut c = Cloud::with_capacity(n, false);
            for i in 0..n {
                let (x, y) = (noise(i as u64) * 1000.0, noise(i as u64 + 3) * 1000.0);
                c.x.push(400_000.0 + x);
                c.y.push(6_480_000.0 + y);
                // Every fifth point is on a roof or a tree, a few metres up.
                let up = if i % 5 == 0 { 3.0 + noise(i as u64 + 11) * 12.0 } else { 0.0 };
                c.z.push(100.0 + (x / 50.0).sin() * 5.0 + noise(i as u64 + 5) * 0.3 + up);
                c.class.push(if case == "cloud_raster" || up == 0.0 { 2 } else { 1 });
                c.intensity.push((noise(i as u64 + 9) * 1000.0) as u16);
                c.ret.push(1);
                c.rets.push(1);
            }
            let t = Table { crs: Some(3006), points: Some(std::sync::Arc::new(c)), ..Default::default() };
            og_engine::pointcloud::write_las(&t, &dir.join("scan.laz"), None).unwrap();
        }
        other => panic!("no case {}", other),
    }
}

fn model(case: &str) -> &'static str {
    match case {
        "points_join" => {
            r#"{"nodes": [
            {"id": "points", "type": "Reader", "params": {"path": "points.csv", "x": "x", "y": "y", "crs": "EPSG:3006"}},
            {"id": "zones", "type": "Reader", "params": {"path": "zones.csv", "crs": "EPSG:3006"}},
            {"id": "join", "type": "SpatialJoiner", "params": {"relation": "within"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/joined.gpkg"}}],
          "edges": [{"from": ["points", "Output"], "to": ["join", "Features"]}, {"from": ["zones", "Output"], "to": ["join", "Join"]},
            {"from": ["join", "Joined"], "to": ["out", "Input"]}]}"#
        }
        "polygons_buffer" => {
            r#"{"nodes": [
            {"id": "squares", "type": "Reader", "params": {"path": "squares.csv", "crs": "EPSG:3006"}},
            {"id": "area", "type": "AreaCalculator", "params": {}},
            {"id": "buffer", "type": "Bufferer", "params": {"distance": "2"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/buffered.gpkg"}}],
          "edges": [{"from": ["squares", "Output"], "to": ["area", "Input"]}, {"from": ["area", "Output"], "to": ["buffer", "Input"]},
            {"from": ["buffer", "Buffered"], "to": ["out", "Input"]}]}"#
        }
        "dissolve_groups" => {
            r#"{"nodes": [
            {"id": "parcels", "type": "Reader", "params": {"path": "parcels.csv", "crs": "EPSG:3006"}},
            {"id": "dissolve", "type": "Dissolver", "params": {"group_by": ["block"], "count": "parcels"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/blocks.gpkg"}}],
          "edges": [{"from": ["parcels", "Output"], "to": ["dissolve", "Input"]}, {"from": ["dissolve", "Dissolved"], "to": ["out", "Input"]}]}"#
        }
        "dissolve_cover" => {
            r#"{"nodes": [
            {"id": "cover", "type": "Reader", "params": {"path": "cover.csv", "crs": "EPSG:3006"}},
            {"id": "dissolve", "type": "Dissolver", "params": {"group_by": ["kind"]}},
            {"id": "out", "type": "Writer", "params": {"path": "out/cover.gpkg"}}],
          "edges": [{"from": ["cover", "Output"], "to": ["dissolve", "Input"]}, {"from": ["dissolve", "Dissolved"], "to": ["out", "Input"]}]}"#
        }
        "dissolve_districts" => {
            r#"{"nodes": [
            {"id": "parcels", "type": "Reader", "params": {"path": "parcels.csv", "crs": "EPSG:3006"}},
            {"id": "dissolve", "type": "Dissolver", "params": {"group_by": ["district"]}},
            {"id": "out", "type": "Writer", "params": {"path": "out/districts.gpkg"}}],
          "edges": [{"from": ["parcels", "Output"], "to": ["dissolve", "Input"]}, {"from": ["dissolve", "Dissolved"], "to": ["out", "Input"]}]}"#
        }
        "dissolve_one" => {
            r#"{"nodes": [
            {"id": "parcels", "type": "Reader", "params": {"path": "parcels.csv", "crs": "EPSG:3006"}},
            {"id": "dissolve", "type": "Dissolver", "params": {}},
            {"id": "out", "type": "Writer", "params": {"path": "out/all.gpkg"}}],
          "edges": [{"from": ["parcels", "Output"], "to": ["dissolve", "Input"]}, {"from": ["dissolve", "Dissolved"], "to": ["out", "Input"]}]}"#
        }
        "raster_slope" => {
            r#"{"nodes": [
            {"id": "dem", "type": "Reader", "params": {"path": "terrain.tif", "raster_as": "grid"}},
            {"id": "slope", "type": "TerrainAnalyzer", "params": {"measure": "slope"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/slope.tif"}}],
          "edges": [{"from": ["dem", "Output"], "to": ["slope", "Heights"]}, {"from": ["slope", "Raster"], "to": ["out", "Input"]}]}"#
        }
        "cloud_raster" => {
            r#"{"nodes": [
            {"id": "scan", "type": "Reader", "params": {"path": "scan.laz"}},
            {"id": "dem", "type": "PointCloudRasterizer", "params": {"cell": "1", "stat": "mean"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/dem.tif"}}],
          "edges": [{"from": ["scan", "Output"], "to": ["dem", "Points"]}, {"from": ["dem", "Raster"], "to": ["out", "Input"]}]}"#
        }
        "geometry_check" => {
            r#"{"nodes": [
            {"id": "squares", "type": "Reader", "params": {"path": "squares.csv", "crs": "EPSG:3006"}},
            {"id": "check", "type": "GeometryValidator", "params": {}},
            {"id": "out", "type": "Writer", "params": {"path": "out/repaired.gpkg"}}],
          "edges": [{"from": ["squares", "Output"], "to": ["check", "Input"]}, {"from": ["check", "Repaired"], "to": ["out", "Input"]}]}"#
        }
        "contours" => {
            r#"{"nodes": [
            {"id": "dem", "type": "Reader", "params": {"path": "terrain.tif", "raster_as": "grid"}},
            {"id": "contours", "type": "ContourGenerator", "params": {"interval": "10"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/contours.gpkg"}}],
          "edges": [{"from": ["dem", "Output"], "to": ["contours", "Heights"]}, {"from": ["contours", "Contours"], "to": ["out", "Input"]}]}"#
        }
        "hot_spots" => {
            r#"{"nodes": [
            {"id": "values", "type": "Reader", "params": {"path": "values.csv", "x": "x", "y": "y", "crs": "EPSG:3006"}},
            {"id": "hot", "type": "HotSpots", "params": {"value": "value", "distance": "500"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/hot.gpkg"}}],
          "edges": [{"from": ["values", "Output"], "to": ["hot", "Input"]}, {"from": ["hot", "Output"], "to": ["out", "Input"]}]}"#
        }
        "autocorrelation" => {
            r#"{"nodes": [
            {"id": "values", "type": "Reader", "params": {"path": "values.csv", "x": "x", "y": "y", "crs": "EPSG:3006"}},
            {"id": "moran", "type": "SpatialAutocorrelation", "params": {"value": "value", "neighbours": "nearest", "k": "8", "permutations": "499"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/moran.gpkg"}}],
          "edges": [{"from": ["values", "Output"], "to": ["moran", "Input"]}, {"from": ["moran", "Features"], "to": ["out", "Input"]}]}"#
        }
        "round_shapes" => {
            r#"{"nodes": [
            {"id": "houses", "type": "Reader", "params": {"path": "houses.csv", "crs": "EPSG:3006"}},
            {"id": "round", "type": "ShapeRounder", "params": {"radius": "2"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/round.gpkg"}}],
          "edges": [{"from": ["houses", "Output"], "to": ["round", "Input"]}, {"from": ["round", "Rounded"], "to": ["out", "Input"]}]}"#
        }
        "overlay_areas" => {
            r#"{"nodes": [
            {"id": "parcels", "type": "Reader", "params": {"path": "parcels.csv", "crs": "EPSG:3006"}},
            {"id": "zones", "type": "Reader", "params": {"path": "zones.csv", "crs": "EPSG:3006"}},
            {"id": "overlay", "type": "AreaOnAreaOverlayer", "params": {}},
            {"id": "out", "type": "Writer", "params": {"path": "out/overlay.gpkg"}}],
          "edges": [{"from": ["parcels", "Output"], "to": ["overlay", "Areas"]}, {"from": ["zones", "Output"], "to": ["overlay", "Overlay"]},
            {"from": ["overlay", "Both"], "to": ["out", "Input"]}]}"#
        }
        "topology" => {
            r#"{"nodes": [
            {"id": "parcels", "type": "Reader", "params": {"path": "parcels.csv", "crs": "EPSG:3006"}},
            {"id": "check", "type": "TopologyChecker", "params": {"id": "parcel"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/overlaps.gpkg"}}],
          "edges": [{"from": ["parcels", "Output"], "to": ["check", "Areas"]}, {"from": ["check", "Overlaps"], "to": ["out", "Input"]}]}"#
        }
        "slivers" => {
            r#"{"nodes": [
            {"id": "parcels", "type": "Reader", "params": {"path": "parcels.csv", "crs": "EPSG:3006"}},
            {"id": "slivers", "type": "SliverEliminator", "params": {"area": "400"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/parcels.gpkg"}}],
          "edges": [{"from": ["parcels", "Output"], "to": ["slivers", "Areas"]}, {"from": ["slivers", "Areas"], "to": ["out", "Input"]}]}"#
        }
        "generalize_buildings" => {
            r#"{"nodes": [
            {"id": "houses", "type": "Reader", "params": {"path": "houses.csv", "crs": "EPSG:3006"}},
            {"id": "blocks", "type": "BuildingGeneralizer", "params": {"join": "5"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/blocks.gpkg"}}],
          "edges": [{"from": ["houses", "Output"], "to": ["blocks", "Buildings"]}, {"from": ["blocks", "Generalized"], "to": ["out", "Input"]}]}"#
        }
        "service_areas" => {
            r#"{"nodes": [
            {"id": "roads", "type": "Reader", "params": {"path": "roads.csv", "crs": "EPSG:3006"}},
            {"id": "facilities", "type": "Reader", "params": {"path": "facilities.csv", "x": "x", "y": "y", "crs": "EPSG:3006"}},
            {"id": "areas", "type": "ServiceAreas", "params": {"breaks": "1000, 2000, 3000", "each": "each"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/areas.gpkg"}}],
          "edges": [{"from": ["roads", "Output"], "to": ["areas", "Network"]}, {"from": ["facilities", "Output"], "to": ["areas", "Facilities"]},
            {"from": ["areas", "Areas"], "to": ["out", "Input"]}]}"#
        }
        "allocate" => {
            r#"{"nodes": [
            {"id": "roads", "type": "Reader", "params": {"path": "roads.csv", "crs": "EPSG:3006"}},
            {"id": "facilities", "type": "Reader", "params": {"path": "facilities.csv", "x": "x", "y": "y", "crs": "EPSG:3006"}},
            {"id": "homes", "type": "Reader", "params": {"path": "homes.csv", "x": "x", "y": "y", "crs": "EPSG:3006"}},
            {"id": "allocate", "type": "NetworkAllocation", "params": {}},
            {"id": "out", "type": "Writer", "params": {"path": "out/homes.gpkg"}},
            {"id": "out_areas", "type": "Writer", "params": {"path": "out/areas.gpkg"}}],
          "edges": [{"from": ["roads", "Output"], "to": ["allocate", "Network"]}, {"from": ["facilities", "Output"], "to": ["allocate", "Facilities"]},
            {"from": ["homes", "Output"], "to": ["allocate", "Demand"]}, {"from": ["allocate", "Demand"], "to": ["out", "Input"]},
            {"from": ["allocate", "Areas"], "to": ["out_areas", "Input"]}]}"#
        }
        "nearest" => {
            r#"{"nodes": [
            {"id": "points", "type": "Reader", "params": {"path": "points.csv", "x": "x", "y": "y", "crs": "EPSG:3006"}},
            {"id": "areas", "type": "Reader", "params": {"path": "areas.csv", "crs": "EPSG:3006"}},
            {"id": "nearest", "type": "NeighborFinder", "params": {}},
            {"id": "out", "type": "Writer", "params": {"path": "out/nearest.gpkg"}}],
          "edges": [{"from": ["points", "Output"], "to": ["nearest", "Base"]}, {"from": ["areas", "Output"], "to": ["nearest", "Candidates"]},
            {"from": ["nearest", "Matched"], "to": ["out", "Input"]}]}"#
        }
        "points_in_areas" => {
            r#"{"nodes": [
            {"id": "points", "type": "Reader", "params": {"path": "points.csv", "x": "x", "y": "y", "crs": "EPSG:3006"}},
            {"id": "areas", "type": "Reader", "params": {"path": "areas.csv", "crs": "EPSG:3006"}},
            {"id": "overlay", "type": "PointOnAreaOverlayer", "params": {}},
            {"id": "out", "type": "Writer", "params": {"path": "out/counted.gpkg"}}],
          "edges": [{"from": ["points", "Output"], "to": ["overlay", "Point"]}, {"from": ["areas", "Output"], "to": ["overlay", "Area"]},
            {"from": ["overlay", "Area"], "to": ["out", "Input"]}]}"#
        }
        "points_reproject" => {
            r#"{"nodes": [
            {"id": "points", "type": "Reader", "params": {"path": "points.csv", "x": "x", "y": "y", "crs": "EPSG:3006"}},
            {"id": "wgs", "type": "Reprojector", "params": {"crs": "EPSG:4326"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/points.gpkg"}}],
          "edges": [{"from": ["points", "Output"], "to": ["wgs", "Input"]}, {"from": ["wgs", "Reprojected"], "to": ["out", "Input"]}]}"#
        }
        "cloud_reproject" => {
            r#"{"nodes": [
            {"id": "scan", "type": "Reader", "params": {"path": "scan.laz", "crs": "EPSG:3006"}},
            {"id": "utm", "type": "Reprojector", "params": {"crs": "EPSG:32633"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/scan.laz"}}],
          "edges": [{"from": ["scan", "Output"], "to": ["utm", "Input"]}, {"from": ["utm", "Reprojected"], "to": ["out", "Input"]}]}"#
        }
        "cloud_ground" => {
            r#"{"nodes": [
            {"id": "scan", "type": "Reader", "params": {"path": "scan.laz"}},
            {"id": "ground", "type": "GroundClassifier", "params": {}},
            {"id": "out", "type": "Writer", "params": {"path": "out/classified.laz"}}],
          "edges": [{"from": ["scan", "Output"], "to": ["ground", "Points"]}, {"from": ["ground", "Points"], "to": ["out", "Input"]}]}"#
        }
        "cloud_above" => {
            r#"{"nodes": [
            {"id": "scan", "type": "Reader", "params": {"path": "scan.laz"}},
            {"id": "above", "type": "HeightAboveGround", "params": {}},
            {"id": "out", "type": "Writer", "params": {"path": "out/above.laz"}}],
          "edges": [{"from": ["scan", "Output"], "to": ["above", "Points"]}, {"from": ["above", "Points"], "to": ["out", "Input"]}]}"#
        }
        "cloud_thin" => {
            r#"{"nodes": [
            {"id": "scan", "type": "Reader", "params": {"path": "scan.laz"}},
            {"id": "thin", "type": "PointThinner", "params": {"size": "0.5"}},
            {"id": "out", "type": "Writer", "params": {"path": "out/thin.laz"}}],
          "edges": [{"from": ["scan", "Output"], "to": ["thin", "Points"]}, {"from": ["thin", "Points"], "to": ["out", "Input"]}]}"#
        }
        other => panic!("no case {}", other),
    }
}

const CASES: &[(&str, &str)] = &[
    ("points_join", "1 000 000 points from CSV joined to 100 squares, to GeoPackage"),
    ("polygons_buffer", "200 000 areas from CSV, area and a buffer, to GeoPackage"),
    ("dissolve_groups", "60 000 overlapping areas dissolved in 400 blocks, to GeoPackage"),
    ("dissolve_cover", "24 000 areas of land cover in eight kinds that cover the ground, dissolved by kind, to GeoPackage"),
    ("dissolve_districts", "60 000 overlapping areas dissolved in 120 districts, to GeoPackage"),
    ("dissolve_one", "60 000 overlapping areas dissolved all together, to GeoPackage"),
    ("raster_slope", "Slope of 4000 × 4000 heights, GeoTIFF to GeoTIFF"),
    ("cloud_raster", "5 000 000 points from LAZ to a 1 m terrain model"),
    ("geometry_check", "200 000 areas from CSV checked, 20 000 crossing themselves repaired, to GeoPackage"),
    ("points_reproject", "1 000 000 points from CSV reprojected from SWEREF 99 TM to WGS 84, to GeoPackage"),
    ("cloud_reproject", "5 000 000 points from LAZ reprojected from SWEREF 99 TM to UTM 33N, to LAZ"),
    ("cloud_ground", "5 000 000 points from LAZ, ground classified, to LAZ"),
    ("cloud_above", "5 000 000 points from LAZ, height above the ground, to LAZ"),
    ("cloud_thin", "5 000 000 points from LAZ thinned to 0.5 m, to LAZ"),
    ("service_areas", "Service areas within 1, 2 and 3 km of each of 40 facilities on 44 700 pieces of road, to GeoPackage"),
    ("allocate", "200 000 homes allocated to the nearest of 40 facilities along 44 700 pieces of road, to GeoPackage"),
    ("nearest", "The nearest of 2 500 round areas to each of 200 000 points, to GeoPackage"),
    ("points_in_areas", "1 000 000 points placed in 2 500 round areas and counted, to GeoPackage"),
    ("contours", "Contour lines every 10 m of a terrain of 4000 × 4000 cells, to GeoPackage"),
    ("hot_spots", "Hot spots among 100 000 points with neighbours within 500 m, to GeoPackage"),
    ("autocorrelation", "Spatial autocorrelation of 100 000 points, 8 nearest, 499 permutations, to GeoPackage"),
    ("round_shapes", "40 000 houses rounded by 2 m, to GeoPackage"),
    ("generalize_buildings", "40 000 houses joined into blocks where closer than 5 m, to GeoPackage"),
    ("overlay_areas", "24 750 parcels laid over 256 zones of 1 km, to GeoPackage"),
    ("topology", "24 750 parcels checked for overlaps and gaps, to GeoPackage"),
    ("slivers", "24 750 parcels, 2 250 slivers of 2 m merged into their neighbours, to GeoPackage"),
];

/// One case, in this process: prepares, runs, and prints a line the parent reads.
fn one(case: &str) {
    let dir = std::env::temp_dir().join(format!("og-perf-{}-{}", case, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    prepare(case, &dir);
    let before = peak_mb();
    let ws = Workspace::from_json(model(case)).unwrap();
    let b = GdalBackend::new();
    let start = Instant::now();
    // As og run does it: what a step made is let go once the steps after it have used it.
    let r = og_engine::run_opts(&ws, Some(&b), &dir, &mut |_| {}, og_engine::RunOptions { lean: true, ..Default::default() });
    let seconds = start.elapsed().as_secs_f64();
    assert_eq!(r.errors, 0, "{}: {:?}", case, r.log);
    // With OG_PERF_LOG, what each step said and how long it took.
    if std::env::var("OG_PERF_LOG").is_ok() {
        for l in &r.log {
            println!("{}", l.msg);
        }
    }
    let peak = peak_mb();
    if std::env::var("OG_PERF_KEEP").is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    // The peak while preparing may be higher than the run's; then the run's is not known.
    let run_peak = match (before, peak) {
        (Some(a), Some(b)) if b > a => format!("{:.0}", b),
        (Some(_), Some(b)) => format!("<{:.0}", b),
        _ => "–".to_string(),
    };
    println!("RESULT;{};{:.2};{}", case, seconds, run_peak);
}

#[test]
#[ignore]
fn performance() {
    // The child: one case.
    if let Ok(case) = std::env::var("OG_PERF_CASE") {
        one(&case);
        return;
    }
    let only = std::env::var("OG_PERF_ONLY").ok();
    let exe = std::env::current_exe().unwrap();
    let mut rows = Vec::new();
    for (case, what) in CASES {
        if only.as_deref().is_some_and(|o| !o.split(',').any(|x| x == *case)) {
            continue;
        }
        let out = std::process::Command::new(&exe)
            .args(["performance", "--exact", "--ignored", "--nocapture", "--test-threads=1"])
            .env("OG_PERF_CASE", case)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let line = text
            .lines()
            .find_map(|l| l.find("RESULT;").map(|at| &l[at..]))
            .unwrap_or_else(|| panic!("{} gave no result:\n{}\n{}", case, text, String::from_utf8_lossy(&out.stderr)));
        let parts: Vec<&str> = line.split(';').collect();
        rows.push((case.to_string(), what.to_string(), parts[2].to_string(), parts[3].to_string()));
    }
    let version = env!("CARGO_PKG_VERSION");
    println!("\n| Case | What | Seconds | Peak memory, MB |\n| --- | --- | --- | --- |");
    for (case, what, s, m) in &rows {
        println!("| {} | {} | {} | {} |", case, what, s, m);
    }
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/performance.csv");
    let mut csv = String::from("version;case;seconds;peak_mb\n");
    for (case, _, s, m) in &rows {
        csv.push_str(&format!("{};{};{};{}\n", version, case, s, m));
    }
    let _ = std::fs::write(&target, csv);
}

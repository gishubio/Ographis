//! MP4 video: the frames of an animation, such as from Draw map or Render 3D scene with
//! Frames by, encoded as AV1 and put in an MP4 file. AV1 is free of royalties, and plays in
//! browsers, VLC and on newer phones and computers.

use crate::model::{GbError, RasterImage, Result};
use std::path::Path;

/// The OBUs of a temporal unit of AV1, without the temporal delimiters, which an MP4 sample
/// leaves out.
fn without_delimiters(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let header = b[i];
        let kind = (header >> 3) & 0x0F;
        let extension = header & 0x04 != 0;
        let has_size = header & 0x02 != 0;
        let mut j = i + 1 + extension as usize;
        if !has_size {
            // Without a size, the OBU runs to the end.
            if kind != 2 {
                out.extend_from_slice(&b[i..]);
            }
            break;
        }
        let mut size = 0usize;
        for k in 0..8 {
            let Some(&c) = b.get(j) else { return b.to_vec() };
            j += 1;
            size |= ((c & 0x7F) as usize) << (7 * k);
            if c & 0x80 == 0 {
                break;
            }
        }
        let end = (j + size).min(b.len());
        if kind != 2 {
            out.extend_from_slice(&b[i..end]);
        }
        i = end;
    }
    out
}

fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(body.len() + 8);
    v.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
    v.extend_from_slice(kind);
    v.extend_from_slice(body);
    v
}

fn full(kind: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut b = vec![version, (flags >> 16) as u8, (flags >> 8) as u8, flags as u8];
    b.extend_from_slice(body);
    bx(kind, &b)
}

const MATRIX: [u32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];

fn u32s(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_be_bytes()).collect()
}

/// An MP4 file of AV1 frames: each sample the OBUs of a frame, the configuration of the
/// stream in av1C.
fn mp4(samples: &[(Vec<u8>, bool)], config: &[u8], width: u32, height: u32, fps: u32) -> Vec<u8> {
    let timescale = fps * 100;
    let delta = 100u32;
    let duration_ms = (samples.len() as u64 * 1000 / fps.max(1) as u64) as u32;
    let ftyp = bx(b"ftyp", &[b"isom".as_slice(), &512u32.to_be_bytes(), b"isom", b"iso6", b"av01", b"mp41"].concat());
    let data: Vec<u8> = samples.iter().flat_map(|s| s.0.iter().copied()).collect();
    let mdat_at = ftyp.len() as u32 + 8;
    let mdat = bx(b"mdat", &data);
    let mvhd =
        full(b"mvhd", 0, 0, &[u32s(&[0, 0, 1000, duration_ms, 0x0001_0000]), vec![1, 0, 0, 0], vec![0; 8], u32s(&MATRIX), vec![0; 24], u32s(&[2])].concat());
    let tkhd = full(
        b"tkhd",
        0,
        3,
        &[u32s(&[0, 0, 1, 0, duration_ms]), vec![0; 8], vec![0, 0, 0, 0, 0, 0, 0, 0], u32s(&MATRIX), u32s(&[width << 16, height << 16])].concat(),
    );
    let mdhd = full(b"mdhd", 0, 0, &[u32s(&[0, 0, timescale, samples.len() as u32 * delta]), vec![0x55, 0xC4, 0, 0]].concat());
    let hdlr = full(b"hdlr", 0, 0, &[vec![0; 4], b"vide".to_vec(), vec![0; 12], b"VideoHandler\0".to_vec()].concat());
    let vmhd = full(b"vmhd", 0, 1, &[0; 8]);
    let dinf = bx(b"dinf", &full(b"dref", 0, 0, &[u32s(&[1]), full(b"url ", 0, 1, &[])].concat()));
    let av1c = bx(b"av1C", config);
    let mut name = [0u8; 32];
    let label = b"Ographis AV1";
    name[0] = label.len() as u8;
    name[1..=label.len()].copy_from_slice(label);
    let av01 = bx(
        b"av01",
        &[
            vec![0; 6],
            vec![0, 1],
            vec![0; 16],
            (width as u16).to_be_bytes().to_vec(),
            (height as u16).to_be_bytes().to_vec(),
            u32s(&[0x0048_0000, 0x0048_0000, 0]),
            vec![0, 1],
            name.to_vec(),
            vec![0, 0x18, 0xFF, 0xFF],
            av1c,
        ]
        .concat(),
    );
    let stsd = full(b"stsd", 0, 0, &[u32s(&[1]), av01].concat());
    let stts = full(b"stts", 0, 0, &u32s(&[1, samples.len() as u32, delta]));
    let sync: Vec<u32> = samples.iter().enumerate().filter(|(_, s)| s.1).map(|(k, _)| k as u32 + 1).collect();
    let stss = full(b"stss", 0, 0, &[u32s(&[sync.len() as u32]), u32s(&sync)].concat());
    let stsc = full(b"stsc", 0, 0, &u32s(&[1, 1, samples.len() as u32, 1]));
    let sizes: Vec<u32> = samples.iter().map(|s| s.0.len() as u32).collect();
    let stsz = full(b"stsz", 0, 0, &[u32s(&[0, sizes.len() as u32]), u32s(&sizes)].concat());
    let stco = full(b"stco", 0, 0, &u32s(&[1, mdat_at]));
    let stbl = bx(b"stbl", &[stsd, stts, stss, stsc, stsz, stco].concat());
    let minf = bx(b"minf", &[vmhd, dinf, stbl].concat());
    let mdia = bx(b"mdia", &[mdhd, hdlr, minf].concat());
    let trak = bx(b"trak", &[tkhd, mdia].concat());
    let moov = bx(b"moov", &[mvhd, trak].concat());
    [ftyp, mdat, moov].concat()
}

/// Writes frames as an MP4 video of AV1, so many frames a second. Frames of another size than
/// the first are fitted to it; the size is made even, as the colours at half size ask.
pub fn write_mp4(path: &Path, frames: &[&RasterImage], fps: u32, going: &dyn Fn(usize) -> bool) -> Result<u64> {
    use rav1e::prelude::*;
    let first = frames.first().ok_or_else(|| GbError("There are no frames to write as video.".into()))?;
    let (w, h) = (first.width & !1, first.height & !1);
    if w < 16 || h < 16 {
        return Err(GbError("The frames are too small for a video: at least 16 × 16 pixels.".into()));
    }
    let fps = fps.clamp(1, 120);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
    let enc = EncoderConfig {
        width: w,
        height: h,
        time_base: Rational::new(1, fps as u64),
        bit_depth: 8,
        chroma_sampling: ChromaSampling::Cs420,
        pixel_range: PixelRange::Limited,
        color_description: Some(ColorDescription {
            color_primaries: ColorPrimaries::BT709,
            transfer_characteristics: TransferCharacteristics::SRGB,
            matrix_coefficients: MatrixCoefficients::BT709,
        }),
        // Sharp enough for the lines and text of maps.
        quantizer: 70,
        min_key_frame_interval: 12,
        max_key_frame_interval: (fps as u64 * 4).max(12),
        tile_cols: if w >= 1280 { 2 } else { 1 },
        tile_rows: if h >= 720 { 2 } else { 1 },
        ..EncoderConfig::with_speed_preset(10)
    };
    let cfg = Config::new().with_encoder_config(enc).with_threads(threads);
    let mut ctx: Context<u8> = cfg.new_context().map_err(|e| GbError(format!("The video encoder cannot start: {}", e)))?;
    let config = ctx.container_sequence_header();
    let mut samples: Vec<(Vec<u8>, bool)> = Vec::with_capacity(frames.len());
    let (mut y, mut u, mut v) = (vec![0u8; w * h], vec![0u8; w * h / 4], vec![0u8; w * h / 4]);
    let take = |ctx: &mut Context<u8>, samples: &mut Vec<(Vec<u8>, bool)>| -> Result<bool> {
        loop {
            match ctx.receive_packet() {
                Ok(p) => samples.push((without_delimiters(&p.data), p.frame_type == FrameType::KEY)),
                Err(EncoderStatus::Encoded) => {}
                Err(EncoderStatus::NeedMoreData) => return Ok(false),
                Err(EncoderStatus::LimitReached) => return Ok(true),
                Err(e) => return Err(GbError(format!("A frame could not be encoded: {:?}", e))),
            }
        }
    };
    for (k, f) in frames.iter().enumerate() {
        if !going(k) {
            return Err(GbError(crate::model::STOPPED.into()));
        }
        // The frame on white, as video has no see-through, in the colours of video: Y, and U
        // and V at half size, as BT.709 has them.
        let px = |x: usize, y: usize| -> [f32; 3] {
            let (sx, sy) = ((x * f.width / w).min(f.width - 1), (y * f.height / h).min(f.height - 1));
            let i = (sy * f.width + sx) * 4;
            let a = f.rgba[i + 3] as f32 / 255.0;
            [0, 1, 2].map(|c| f.rgba[i + c] as f32 * a + 255.0 * (1.0 - a))
        };
        for yy in 0..h {
            for xx in 0..w {
                let [r, g, b] = px(xx, yy);
                y[yy * w + xx] = (16.0 + 219.0 * (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
        for yy in 0..h / 2 {
            for xx in 0..w / 2 {
                let mut s = [0.0f32; 3];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = px(xx * 2 + dx, yy * 2 + dy);
                    for c in 0..3 {
                        s[c] += p[c] / 4.0;
                    }
                }
                let [r, g, b] = s;
                let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                u[yy * (w / 2) + xx] = (128.0 + 224.0 * (b - luma) / 1.8556 / 255.0).round().clamp(0.0, 255.0) as u8;
                v[yy * (w / 2) + xx] = (128.0 + 224.0 * (r - luma) / 1.5748 / 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
        let mut frame = ctx.new_frame();
        frame.planes[0].copy_from_raw_u8(&y, w, 1);
        frame.planes[1].copy_from_raw_u8(&u, w / 2, 1);
        frame.planes[2].copy_from_raw_u8(&v, w / 2, 1);
        ctx.send_frame(frame).map_err(|e| GbError(format!("A frame could not be encoded: {:?}", e)))?;
        take(&mut ctx, &mut samples)?;
    }
    ctx.flush();
    for _ in 0..frames.len() + 64 {
        if take(&mut ctx, &mut samples)? {
            break;
        }
    }
    if samples.is_empty() {
        return Err(GbError("The video encoder gave nothing to write.".into()));
    }
    let file = mp4(&samples, &config, w as u32, h as u32, fps);
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| GbError(format!("Cannot create the folder {}: {}", dir.display(), e)))?;
    }
    std::fs::write(path, &file).map_err(|e| GbError(format!("Cannot write {}: {}", path.display(), e)))?;
    Ok(file.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_written_as_mp4() {
        let frames: Vec<RasterImage> = (0..12)
            .map(|k| {
                let (w, h) = (97usize, 64usize);
                let mut rgba = vec![255u8; w * h * 4];
                for y in 20..40 {
                    for x in (k * 6)..(k * 6 + 12).min(w) {
                        let i = (y * w + x) * 4;
                        rgba[i..i + 3].copy_from_slice(&[200, 30, 30]);
                    }
                }
                RasterImage { width: w, height: h, rgba, geotransform: [0.0, 1.0, 0.0, 0.0, 0.0, -1.0], vector: None }
            })
            .collect();
        let dir = std::env::temp_dir().join(format!("og-mp4-{}", std::process::id()));
        let path = dir.join("a.mp4");
        let refs: Vec<&RasterImage> = frames.iter().collect();
        let n = write_mp4(&path, &refs, 10, &|_| true).unwrap();
        let b = std::fs::read(&path).unwrap();
        assert_eq!(b.len() as u64, n);
        assert_eq!(&b[4..8], b"ftyp");
        // The boxes are where they say, and the samples are all there.
        let find = |kind: &[u8]| b.windows(4).position(|w| w == kind).unwrap();
        assert!(find(b"moov") > find(b"mdat"));
        let stsz = find(b"stsz");
        assert_eq!(u32::from_be_bytes(b[stsz + 12..stsz + 16].try_into().unwrap()), 12);
        // AV1, with its configuration: marker and version, then the sequence header.
        assert!(find(b"av01") > 0);
        let av1c = find(b"av1C");
        assert_eq!(b[av1c + 4], 0x81);
        // 96 × 64: made even.
        let tkhd = find(b"tkhd");
        assert_eq!(u32::from_be_bytes(b[tkhd + 80..tkhd + 84].try_into().unwrap()) >> 16, 96);
        let _ = std::fs::remove_dir_all(dir);
    }
}

//! Colours for a printing press, through the ICC profile the printer names, such as PSO
//! Coated v3: the colours of a map, made for a screen in sRGB, as the cyan, magenta, yellow
//! and black that this press needs to give them, and the other way, how the inks will look,
//! for a proof on the screen. Added in 0.97.7; before, colours became inks by a simple rule.
//!
//! Greys and black are given in black ink only, as printers want for text and thin lines:
//! made of four inks they get coloured edges when the plates are a little out of register.

use moxcms::{ColorProfile, DataColorSpace, Layout, RenderingIntent, TransformOptions};
use std::sync::Arc;

type Executor = Arc<moxcms::Transform8BitExecutor>;

/// The profile of a press, ready to turn colours into inks and back.
pub struct Press {
    to_inks: Executor,
    to_screen: Executor,
    /// For each grey of a screen, the black ink alone that this press needs to print it as
    /// light, from the tone of each amount of black on its paper.
    greys: [u8; 256],
}

impl Press {
    /// From the bytes of an ICC profile of a press in CMYK. An error says why it cannot be
    /// used, such as a profile of a screen in RGB.
    pub fn new(icc: &[u8]) -> Result<Press, String> {
        let press = ColorProfile::new_from_slice(icc).map_err(|e| format!("it is not an ICC profile that can be read ({:?})", e))?;
        if press.color_space != DataColorSpace::Cmyk {
            return Err(format!("it is a profile of {:?}, not of a press in CMYK", press.color_space));
        }
        let srgb = ColorProfile::new_srgb();
        // Perceptual: the colours a press cannot give are moved in with the others, so that
        // they keep their order, as printers do with pictures and maps.
        let options = TransformOptions { rendering_intent: RenderingIntent::Perceptual, ..Default::default() };
        let to_inks =
            srgb.create_transform_8bit(Layout::Rgb, &press, Layout::Rgba, options).map_err(|e| format!("its colours cannot be reached from sRGB ({:?})", e))?;
        // Back on the screen as they are, the white of the paper as white: what a proof shows.
        let proofing = TransformOptions { rendering_intent: RenderingIntent::RelativeColorimetric, ..Default::default() };
        let to_screen =
            press.create_transform_8bit(Layout::Rgba, &srgb, Layout::Rgb, proofing).map_err(|e| format!("its inks cannot be shown on a screen ({:?})", e))?;
        // How light each amount of black ink alone prints, and from that the black for each
        // grey: the amount whose tone is nearest.
        let blacks: Vec<u8> = (0..=255u8).flat_map(|k| [0, 0, 0, k]).collect();
        let mut tones = vec![0u8; 256 * 3];
        to_screen.transform(&blacks, &mut tones).map_err(|e| format!("its black ink cannot be shown on a screen ({:?})", e))?;
        let tone: Vec<i32> = tones.as_chunks::<3>().0.iter().map(|t| (t[0] as i32 + t[1] as i32 + t[2] as i32) / 3).collect();
        let mut greys = [0u8; 256];
        for (v, g) in greys.iter_mut().enumerate() {
            *g = (0..256).min_by_key(|&k| (tone[k] - v as i32).abs() * 256 + k as i32).unwrap_or(0) as u8;
        }
        // Black is all the black ink there is, and white none.
        greys[0] = 255;
        greys[255] = 0;
        Ok(Press { to_inks, to_screen, greys })
    }

    /// Colours as r, g, b after one another, as inks: c, m, y, k for each, 0 none and 255
    /// all of it. Greys in black ink only.
    pub fn inks(&self, rgb: &[u8]) -> Vec<u8> {
        let n = rgb.len() / 3;
        let mut out = vec![0u8; n * 4];
        if self.to_inks.transform(&rgb[..n * 3], &mut out).is_err() {
            // Should not happen with counts that match; the simple rule then.
            for (p, o) in rgb.as_chunks::<3>().0.iter().zip(out.as_chunks_mut::<4>().0) {
                *o = crate::vector::cmyk_of(p[0], p[1], p[2]);
            }
        }
        for (p, o) in rgb.as_chunks::<3>().0.iter().zip(out.as_chunks_mut::<4>().0) {
            if p[0] == p[1] && p[1] == p[2] {
                *o = [0, 0, 0, self.greys[p[0] as usize]];
            }
        }
        out
    }

    /// One colour as inks.
    pub fn ink(&self, r: u8, g: u8, b: u8) -> [u8; 4] {
        let v = self.inks(&[r, g, b]);
        [v[0], v[1], v[2], v[3]]
    }

    /// Colours as r, g, b after one another, as they will look in print: turned into inks and
    /// shown again in sRGB.
    pub fn printed(&self, rgb: &[u8]) -> Vec<u8> {
        let inks = self.inks(rgb);
        let mut out = vec![0u8; rgb.len() / 3 * 3];
        if self.to_screen.transform(&inks, &mut out).is_err() {
            return rgb.to_vec();
        }
        out
    }

    /// A picture in r, g, b, a as it will look in print; how much shows is kept.
    pub fn proof(&self, rgba: &[u8]) -> Vec<u8> {
        let rgb: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
        let printed = self.printed(&rgb);
        printed.as_chunks::<3>().0.iter().zip(rgba.as_chunks::<4>().0).flat_map(|(c, p)| [c[0], c[1], c[2], p[3]]).collect()
    }

    /// The colours that will look much otherwise in print, as far as `at_least` in ΔE (CIE
    /// 1976): each with how it will look and how far that is, the farthest first.
    pub fn far(&self, colours: &[[u8; 3]], at_least: f32) -> Vec<([u8; 3], [u8; 3], f32)> {
        let flat: Vec<u8> = colours.iter().flatten().copied().collect();
        let printed = self.printed(&flat);
        let mut out: Vec<([u8; 3], [u8; 3], f32)> =
            colours.iter().zip(printed.as_chunks::<3>().0).map(|(c, p)| (*c, *p, delta_e(*c, *p))).filter(|(_, _, d)| *d >= at_least).collect();
        out.sort_by(|a, b| b.2.total_cmp(&a.2));
        out
    }
}

/// How far apart two colours of sRGB look: ΔE of CIE 1976 in Lab, where about 2 is just seen
/// and 10 is plainly another colour.
pub fn delta_e(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (x, y) = (lab(a), lab(b));
    ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2)).sqrt()
}

/// A colour of sRGB in CIE Lab, white of D65.
fn lab(c: [u8; 3]) -> [f32; 3] {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(c[0]), lin(c[1]), lin(c[2]));
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    let f = |t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The profile of offset printing on coated paper, FOGRA39L, as TeX Live ships it for
    /// PDF/X: "free of known copyright restrictions", as it says itself.
    const PRESS: &[u8] = include_bytes!("../tests/fixtures/FOGRA39L_coated.icc");

    #[test]
    fn colours_become_the_inks_of_the_press_and_greys_black_ink_only() {
        let press = Press::new(PRESS).expect("a CMYK profile");
        // Black and greys: black ink only, as much as prints them as light.
        assert_eq!(press.ink(0, 0, 0), [0, 0, 0, 255]);
        let grey = press.ink(128, 128, 128);
        assert_eq!(&grey[..3], &[0, 0, 0]);
        let printed = press.printed(&[128, 128, 128]);
        assert!((printed[0] as i32 - 128).abs() <= 4, "{:?} prints as {:?}", grey, printed);
        // Lighter greys get less black.
        assert!(press.ink(200, 200, 200)[3] < grey[3]);
        // Paper white: no ink.
        assert_eq!(press.ink(255, 255, 255), [0, 0, 0, 0]);
        // A strong red: mostly magenta and yellow, little cyan, as a press gives it.
        let red = press.ink(220, 30, 30);
        assert!(red[1] > 180 && red[2] > 150 && red[0] < 60, "{:?}", red);
        // Through the profile, not by the simple rule, which gives no cyan and no black.
        let blue = press.ink(40, 90, 200);
        assert_ne!(blue, crate::vector::cmyk_of(40, 90, 200));
    }

    #[test]
    fn a_bright_screen_colour_is_found_far_from_what_the_press_gives() {
        let press = Press::new(PRESS).expect("a CMYK profile");
        let far = press.far(&[[0, 225, 255], [120, 120, 120], [200, 180, 150]], 10.0);
        // The bright cyan of a screen is out of what inks give; a grey and a beige are not.
        assert_eq!(far.len(), 1, "{:?}", far);
        assert_eq!(far[0].0, [0, 225, 255]);
        assert!(far[0].2 > 10.0);
        // The proof keeps how much shows.
        let proof = press.proof(&[0, 225, 255, 128]);
        assert_eq!(proof[3], 128);
        assert_eq!(&proof[..3], &far[0].1);
    }

    #[test]
    fn a_profile_of_a_screen_is_not_one_of_a_press() {
        let srgb = ColorProfile::new_srgb().encode().expect("sRGB as bytes");
        let e = Press::new(&srgb).err().expect("refused");
        assert!(e.contains("not of a press in CMYK"), "{}", e);
        assert!(Press::new(b"not a profile").is_err());
    }

    #[test]
    fn delta_e_is_zero_for_the_same_and_large_for_black_and_white() {
        assert_eq!(delta_e([10, 20, 30], [10, 20, 30]), 0.0);
        assert!((delta_e([0, 0, 0], [255, 255, 255]) - 100.0).abs() < 0.5);
    }
}

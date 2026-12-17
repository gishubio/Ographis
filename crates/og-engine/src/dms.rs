//! Coordinates in degrees as people write them: read from text such as 57°42'31"N or
//! N 57° 42.520', and written as degrees, minutes and seconds, or degrees and decimal
//! minutes, from decimal degrees. Parse coordinates, Extract coordinates from point and the
//! expression functions from_dms and to_dms share them.

use crate::model::fmt_real;

/// Which way a coordinate goes, when a letter says so.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    North,
    East,
}

/// One coordinate as written: its value and, when a letter gave it, which way it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub value: f64,
    pub axis: Option<Axis>,
}

/// The numbers of a text with the mark after each: ° ' " or none. A decimal comma is read
/// as one when a digit follows it directly.
fn numbers_with_marks(s: &str, comma_decimal: bool) -> Vec<(f64, Option<char>, bool)> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit() {
            let negative = i > 0 && chars[i - 1] == '-';
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i + 1 < chars.len() && (chars[i] == '.' || (comma_decimal && chars[i] == ',')) && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let text: String = chars[start..i].iter().map(|c| if *c == ',' { '.' } else { *c }).collect();
            let mut j = i;
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            let mark = chars.get(j).copied().filter(|m| matches!(m, '°' | '\'' | '"'));
            if mark.is_some() {
                i = j + 1;
            }
            if let Ok(v) = text.parse::<f64>() {
                out.push((v, mark, negative));
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Degrees, minutes and seconds put together into coordinates: a new one starts with a
/// number marked ° when the one before has its degrees, or with an unmarked number when it
/// has all three.
fn degrees_of(tokens: &[(f64, Option<char>, bool)]) -> std::result::Result<Vec<f64>, String> {
    let mut out: Vec<[Option<f64>; 3]> = Vec::new();
    let mut signs: Vec<bool> = Vec::new();
    for &(v, mark, negative) in tokens {
        let slot = match mark {
            Some('°') => 0,
            Some('\'') => 1,
            Some('"') => 2,
            _ => match out.last() {
                None => 0,
                Some(c) if c[0].is_some() && c[1].is_none() => 1,
                Some(c) if c[1].is_some() && c[2].is_none() => 2,
                _ => 0,
            },
        };
        let start_new = match out.last() {
            None => true,
            Some(c) => c[slot].is_some() || (slot == 0 && c[0].is_some()),
        };
        if start_new {
            out.push([None, None, None]);
            signs.push(negative);
        }
        out.last_mut().expect("pushed above")[slot] = Some(v);
    }
    out.iter()
        .zip(signs)
        .map(|(c, negative)| {
            let (d, m, s) = (c[0].unwrap_or(0.0), c[1].unwrap_or(0.0), c[2].unwrap_or(0.0));
            if m >= 60.0 || s >= 60.0 {
                return Err(format!("{} minutes or {} seconds is 60 or more", fmt_real(m), fmt_real(s)));
            }
            let v = d + m / 60.0 + s / 3600.0;
            Ok(if negative { -v } else { v })
        })
        .collect()
}

/// The coordinates written in a text, in the order written, each with the way a letter
/// says it goes. Two, or three where the last is a height.
pub fn parse_coordinates(text: &str) -> std::result::Result<Vec<Part>, String> {
    // The marks as typed by people and by programs.
    let mut s: String = text
        .trim()
        .chars()
        .map(|c| match c {
            '′' | '’' | '‘' | '´' | '`' => '\'',
            '″' | '“' | '”' => '"',
            'º' | '˚' => '°',
            c => c,
        })
        .collect();
    s = s.replace("''", "\"");
    let upper = s.to_uppercase();
    if upper.is_empty() {
        return Err("empty".into());
    }
    // A letter for the way, before or after the numbers: N and S, E and W, and Ö and V as in
    // Swedish. Only a letter that stands alone, so that words are not read.
    let letters: Vec<(usize, char)> = upper
        .char_indices()
        .filter(|(i, c)| {
            matches!(c, 'N' | 'S' | 'E' | 'W' | 'Ö' | 'V') && {
                let before = upper[..*i].chars().next_back();
                let after = upper[i + c.len_utf8()..].chars().next();
                !before.is_some_and(|b| b.is_alphabetic()) && !after.is_some_and(|a| a.is_alphabetic())
            }
        })
        .collect();
    let axis_of = |c: char| if matches!(c, 'N' | 'S') { Axis::North } else { Axis::East };
    let negative_of = |c: char| matches!(c, 'S' | 'W' | 'V');
    if !letters.is_empty() {
        // Letters first, as N 57° 42.5', or last, as 57°42'31"N: the text is cut at them.
        let first_is_letter = letters[0].0 == 0;
        let mut chunks: Vec<(String, char)> = Vec::new();
        if first_is_letter {
            for (k, (at, c)) in letters.iter().enumerate() {
                let end = letters.get(k + 1).map_or(upper.len(), |l| l.0);
                chunks.push((upper[at + c.len_utf8()..end].to_string(), *c));
            }
        } else {
            let mut from = 0;
            for (at, c) in &letters {
                chunks.push((upper[from..*at].to_string(), *c));
                from = at + c.len_utf8();
            }
        }
        let mut parts = Vec::new();
        for (chunk, letter) in chunks {
            let tokens = numbers_with_marks(&chunk, true);
            let values = degrees_of(&tokens)?;
            let [v] = values[..] else {
                return Err(format!("\"{}\" is not one coordinate", chunk.trim()));
            };
            let v = if negative_of(letter) { -v.abs() } else { v };
            parts.push(Part { value: v, axis: Some(axis_of(letter)) });
        }
        return Ok(parts);
    }
    // Without letters: with marks, degrees and minutes; else numbers apart by a comma, a
    // semicolon or a space, with a decimal point, or a decimal comma when they are apart
    // otherwise.
    let marked = s.contains(['°', '\'', '"']);
    let comma_decimal = !s.contains('.') && (s.contains(';') || s.contains(' ') || s.matches(',').count() >= 2 || marked);
    let tokens = numbers_with_marks(&s, comma_decimal);
    let values = if marked { degrees_of(&tokens)? } else { tokens.iter().map(|t| if t.2 { -t.0 } else { t.0 }).collect() };
    Ok(values.into_iter().map(|value| Part { value, axis: None }).collect())
}

/// x, y and maybe a height from the parts as written.
pub fn place_of(parts: &[Part], order: &str, degrees: bool) -> std::result::Result<(f64, f64, Option<f64>), String> {
    let (two, z) = match parts {
        [a, b] => ([*a, *b], None),
        [a, b, c] => ([*a, *b], Some(c.value)),
        [_] => return Err("only one coordinate".into()),
        [] => return Err("no numbers".into()),
        _ => return Err(format!("{} numbers, not two", parts.len())),
    };
    let [a, b] = two;
    let (x, y) = match (a.axis, b.axis) {
        (Some(Axis::North), Some(Axis::East)) => (b.value, a.value),
        (Some(Axis::East), Some(Axis::North)) => (a.value, b.value),
        (Some(_), Some(_)) => return Err("both letters say the same way".into()),
        _ => match order {
            "xy" => (a.value, b.value),
            "yx" => (b.value, a.value),
            _ if degrees => {
                if a.value.abs() > 90.0 && b.value.abs() <= 90.0 {
                    (a.value, b.value)
                } else {
                    (b.value, a.value)
                }
            }
            _ => {
                if a.value >= b.value {
                    (b.value, a.value)
                } else {
                    (a.value, b.value)
                }
            }
        },
    };
    if degrees && (y.abs() > 90.0 || x.abs() > 180.0) {
        return Err(format!("{} and {} are not degrees of latitude and longitude", fmt_real(y), fmt_real(x)));
    }
    Ok((x, y, z))
}

/// Whether a text has the marks of degrees, minutes or seconds.
fn has_marks(text: &str) -> bool {
    text.contains(['°', 'º', '˚', '\'', '"', '′', '″', '’', '”'])
}

/// One coordinate in decimal degrees from text: 57°42'31"N, N 57° 42.520', -11.9737,
/// 57 42 31 or 57:42:31. With `want`, the one that goes that way of two in the text, as
/// 57°42'31"N 11°58'25"E. None for text that cannot be read, or two coordinates when
/// it is not said which.
pub fn read_one(text: &str, want: Option<Axis>) -> Option<f64> {
    // One number with a decimal comma, such as 57,7087, is one coordinate and not two.
    let t = text.trim();
    let one_number = t.matches(',').count() == 1 && !t.contains(['.', ' ', ';']) && t.split(',').all(|p| !p.is_empty());
    let text = if one_number { t.replace(',', ".") } else { text.to_string() };
    let text = text.as_str();
    let parts = parse_coordinates(text).ok()?;
    let fits = |p: &Part| want.is_none() || p.axis.is_none() || p.axis == want;
    let value = match (&parts[..], want) {
        ([one], _) if fits(one) => Some(one.value),
        ([_, _] | [_, _, _], Some(axis)) if parts.iter().any(|p| p.axis.is_some()) || has_marks(text) || !looks_like_dms(&parts) => {
            let (x, y, _) = place_of(&parts, "auto", true).ok()?;
            Some(if axis == Axis::North { y } else { x })
        }
        ([_, _] | [_, _, _], _) if !has_marks(text) && looks_like_dms(&parts) => {
            // Degrees, minutes and seconds written as plain numbers apart.
            let d = parts[0].value;
            let (m, s) = (parts[1].value, parts.get(2).map_or(0.0, |p| p.value));
            let v = d.abs() + m / 60.0 + s / 3600.0;
            Some(if d < 0.0 || text.trim_start().starts_with('-') { -v } else { v })
        }
        _ => None,
    }?;
    let most = if want == Some(Axis::East) {
        180.0
    } else if want == Some(Axis::North) {
        90.0
    } else {
        180.0
    };
    (value.is_finite() && value.abs() <= most).then_some(value)
}

/// Whether plain numbers can be degrees, minutes and seconds: whole degrees, minutes below
/// 60, whole when seconds follow, and seconds below 60.
fn looks_like_dms(parts: &[Part]) -> bool {
    let whole = |v: f64| v.fract() == 0.0;
    match parts {
        [d, m] => whole(d.value) && (0.0..60.0).contains(&m.value),
        [d, m, s] => whole(d.value) && whole(m.value) && (0.0..60.0).contains(&m.value) && (0.0..60.0).contains(&s.value),
        _ => false,
    }
}

/// The letters for which way a coordinate goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Letters {
    /// N, S, E and W.
    English,
    /// N, S, Ö and V.
    Swedish,
    /// No letter, a minus sign for south and west.
    Sign,
}

/// How degrees are written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Degrees and decimal minutes, rather than degrees, minutes and seconds.
    pub minutes: bool,
    /// Decimals of the seconds, or of the minutes.
    pub decimals: usize,
    pub letters: Letters,
    /// The letter before the number, as N 57° 42.520', rather than after it.
    pub letter_first: bool,
    /// ′ and ″ rather than ' and ".
    pub primes: bool,
    /// A decimal comma rather than a point.
    pub comma: bool,
    /// Degrees with leading zeros: two for latitude, three for longitude.
    pub pad: bool,
}

impl Default for Style {
    fn default() -> Self {
        Style { minutes: false, decimals: 1, letters: Letters::English, letter_first: false, primes: false, comma: false, pad: false }
    }
}

/// The words of a style, as to_dms takes them, separated by spaces or commas.
pub const STYLE_WORDS: &str = "dm for degrees and decimal minutes, sv for Ö and V, sign for a minus sign, first for the letter first, primes for ′ and ″, comma for a decimal comma, pad for zeros before the degrees";

impl Style {
    /// A style from words such as "dm sv comma", with the decimals given or, without, 1 for
    /// seconds and 3 for minutes.
    pub fn from_words(words: &str, decimals: Option<usize>) -> Result<Style, String> {
        let mut s = Style::default();
        for w in words.split([' ', ',', ';']).map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()) {
            match w.as_str() {
                "dm" => s.minutes = true,
                "dms" => s.minutes = false,
                "sv" => s.letters = Letters::Swedish,
                "en" => s.letters = Letters::English,
                "sign" => s.letters = Letters::Sign,
                "first" => s.letter_first = true,
                "primes" => s.primes = true,
                "comma" => s.comma = true,
                "pad" => s.pad = true,
                other => return Err(format!("\"{}\" is not a word of the style. The words are: {}", other, STYLE_WORDS)),
            }
        }
        s.decimals = decimals.unwrap_or(if s.minutes { 3 } else { 1 }).min(9);
        Ok(s)
    }
}

/// Decimal degrees written as `style` says: 57°42'31.2"N, or 57°42.520'N with minutes.
/// Rounded as a whole, so that 59.96 seconds become the next minute and not 60.
pub fn format(value: f64, axis: Axis, style: &Style) -> Result<String, String> {
    let most = if axis == Axis::North { 90.0 } else { 180.0 };
    if !value.is_finite() || value.abs() > most {
        let what = if axis == Axis::North { "a latitude" } else { "a longitude" };
        return Err(format!("{} is not {}, which is from -{} to {} degrees", fmt_real(value), what, most, most));
    }
    let scale = 10u64.pow(style.decimals as u32);
    let per_degree = if style.minutes { 60 * scale } else { 3600 * scale };
    let total = (value.abs() * per_degree as f64).round() as u64;
    let degrees = total / per_degree;
    let rest = total % per_degree;
    let point = if style.comma { "," } else { "." };
    let (minute_mark, second_mark) = if style.primes { ('′', '″') } else { ('\'', '"') };
    let fraction = |units: u64| -> String {
        let whole = units / scale;
        if style.decimals == 0 {
            format!("{:02}", whole)
        } else {
            format!("{:02}{}{:0width$}", whole, point, units % scale, width = style.decimals)
        }
    };
    let body = if style.minutes {
        format!("{}°{}{}", pad(degrees, axis, style.pad), fraction(rest), minute_mark)
    } else {
        let minutes = rest / (60 * scale);
        let seconds = rest % (60 * scale);
        format!("{}°{:02}{}{}{}", pad(degrees, axis, style.pad), minutes, minute_mark, fraction(seconds), second_mark)
    };
    let negative = value < 0.0 && total > 0;
    let letter = match (style.letters, axis, negative) {
        (Letters::Sign, _, _) => return Ok(if negative { format!("-{}", body) } else { body }),
        (_, Axis::North, false) => 'N',
        (_, Axis::North, true) => 'S',
        (Letters::Swedish, Axis::East, false) => 'Ö',
        (Letters::Swedish, Axis::East, true) => 'V',
        (_, Axis::East, false) => 'E',
        (_, Axis::East, true) => 'W',
    };
    Ok(if style.letter_first { format!("{} {}", letter, body) } else { format!("{}{}", body, letter) })
}

fn pad(degrees: u64, axis: Axis, pad: bool) -> String {
    match (pad, axis) {
        (true, Axis::North) => format!("{:02}", degrees),
        (true, Axis::East) => format!("{:03}", degrees),
        _ => degrees.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(words: &str) -> Style {
        Style::from_words(words, None).unwrap()
    }

    #[test]
    fn degrees_are_written_as_people_write_them() {
        let lat = 57.708_666_7;
        let lon = 11.973_611;
        assert_eq!(format(lat, Axis::North, &style("")).unwrap(), "57°42'31.2\"N");
        assert_eq!(format(lon, Axis::East, &style("sv")).unwrap(), "11°58'25.0\"Ö");
        assert_eq!(format(lat, Axis::North, &style("dm first")).unwrap(), "N 57°42.520'");
        assert_eq!(format(lon, Axis::East, &style("pad primes comma")).unwrap(), "011°58′25,0″E");
        assert_eq!(format(-0.5, Axis::East, &style("")).unwrap(), "0°30'00.0\"W", "west of Greenwich though 0 degrees");
        assert_eq!(format(-0.5, Axis::North, &style("sign")).unwrap(), "-0°30'00.0\"");
        // 59.96 seconds round up to the next minute, never to 60.
        assert_eq!(format(57.0 + 42.0 / 60.0 + 59.96 / 3600.0, Axis::North, &Style::from_words("", Some(0)).unwrap()).unwrap(), "57°43'00\"N");
        assert_eq!(format(57.999_999_9, Axis::North, &style("dm")).unwrap(), "58°00.000'N");
        assert!(format(95.0, Axis::North, &style("")).is_err());
        assert!(Style::from_words("dm bold", None).is_err());
    }

    #[test]
    fn one_coordinate_is_read_from_text() {
        let near = |a: Option<f64>, b: f64| assert!(a.is_some_and(|a| (a - b).abs() < 1e-9), "{:?} is not {}", a, b);
        near(read_one("57°42'31.2\"N", None), 57.708_666_666_666_7);
        near(read_one("N 57° 42.520'", None), 57.708_666_666_666_7);
        near(read_one("11°58'25\"V", None), -(11.0 + 58.0 / 60.0 + 25.0 / 3600.0));
        near(read_one("57 42 31.2", None), 57.708_666_666_666_7);
        near(read_one("-57:42:31.2", None), -57.708_666_666_666_7);
        near(read_one("57,7087", None), 57.7087);
        // Two in one text: the one asked for.
        let both = "57°42'31.2\"N 11°58'25\"E";
        near(read_one(both, Some(Axis::North)), 57.708_666_666_666_7);
        near(read_one(both, Some(Axis::East)), 11.0 + 58.0 / 60.0 + 25.0 / 3600.0);
        near(read_one("57.7087, 11.9736", Some(Axis::East)), 11.9736);
        assert_eq!(read_one(both, None), None, "which of the two is not said");
        assert_eq!(read_one("57.7087, 11.9736", None), None);
        assert_eq!(read_one("not a place", None), None);
        assert_eq!(read_one("57°72'00\"N", None), None, "72 minutes");
        // What is written is read back the same.
        for v in [57.708_666_7, -33.856_8, 0.25, -0.000_1] {
            let text = format(v, Axis::North, &Style::from_words("", Some(4)).unwrap()).unwrap();
            near(read_one(&text, None), (v * 3600.0 * 1e4).round() / 3600.0 / 1e4);
        }
    }
}

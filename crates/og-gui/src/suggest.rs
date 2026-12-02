//! Suggestions while an expression is written: the attributes of the stream and the
//! functions that begin with the word at the cursor. Arrow keys choose, Tab or Enter takes
//! the suggestion, Escape closes the list.

use crate::theme::{self, Palette};
use eframe::egui::{self, text::CCursor, text::CCursorRange, Key, RichText, TextEdit, Ui};

/// A suggestion: what is put in, what is shown, and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub insert: String,
    pub shown: String,
    pub kind: &'static str,
}

/// The word that ends at the cursor, as the start of it in characters and the word.
pub fn word_at(text: &str, cursor: usize) -> (usize, String) {
    let chars: Vec<char> = text.chars().collect();
    let end = cursor.min(chars.len());
    let mut start = end;
    while start > 0 && (chars[start - 1].is_alphanumeric() || chars[start - 1] == '_') {
        start -= 1;
    }
    (start, chars[start..end].iter().collect())
}

/// What could finish a word: attributes first, then functions, those that begin with it
/// before those that only have it.
pub fn candidates(word: &str, fields: &[String], quote: &dyn Fn(&str) -> String) -> Vec<Suggestion> {
    let w = word.to_lowercase();
    if w.is_empty() || w.chars().all(|c| c.is_ascii_digit()) {
        return Vec::new();
    }
    let mut out: Vec<(u8, Suggestion)> = Vec::new();
    for f in fields {
        let l = f.to_lowercase();
        if l == w {
            continue;
        }
        let rank = if l.starts_with(&w) {
            0
        } else if l.contains(&w) && w.len() >= 2 {
            2
        } else {
            continue;
        };
        out.push((rank, Suggestion { insert: quote(f), shown: f.clone(), kind: "attribute" }));
    }
    for (name, lo, _, _) in og_engine::expr::functions() {
        if name.starts_with(&w) && name != w {
            let insert = if lo == 0 { format!("{}()", name) } else { format!("{}(", name) };
            out.push((1, Suggestion { insert, shown: format!("{}(…)", name), kind: "function" }));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.shown.to_lowercase().cmp(&b.1.shown.to_lowercase())));
    out.into_iter().map(|o| o.1).take(8).collect()
}

/// When the cursor is in a text being written after an attribute and =, <>, != or IN (…),
/// such as kind = 'res|: the attribute, where the text begins (after the quote), and what
/// is written of it so far.
pub fn value_at(text: &str, cursor: usize) -> Option<(String, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let end = cursor.min(chars.len());
    // Inside a text: an odd number of quotes before the cursor.
    let quotes: Vec<usize> = (0..end).filter(|i| chars[*i] == '\'').collect();
    if quotes.len().is_multiple_of(2) {
        return None;
    }
    let open = *quotes.last()?;
    let partial: String = chars[open + 1..end].iter().collect();
    // Back over spaces, then the operator; in a list of IN, over the texts before.
    let mut i = open;
    let skip_space = |i: &mut usize| {
        while *i > 0 && chars[*i - 1].is_whitespace() {
            *i -= 1;
        }
    };
    skip_space(&mut i);
    loop {
        if i > 0 && chars[i - 1] == ',' {
            // 'a', 'b', '|: back over the text before the comma.
            i -= 1;
            skip_space(&mut i);
            if i == 0 || chars[i - 1] != '\'' {
                return None;
            }
            i -= 1;
            while i > 0 && chars[i - 1] != '\'' {
                i -= 1;
            }
            if i == 0 {
                return None;
            }
            i -= 1;
            skip_space(&mut i);
            continue;
        }
        break;
    }
    let before: String = chars[..i].iter().collect();
    let lower = before.to_lowercase();
    let rest = if let Some(r) = lower.strip_suffix('(') {
        let r = r.trim_end();
        let r = r.strip_suffix("in")?;
        if r.ends_with(|c: char| c.is_alphanumeric() || c == '_') {
            return None;
        }
        r.len()
    } else if lower.ends_with("<>") || lower.ends_with("!=") {
        lower.len() - 2
    } else if lower.ends_with('=') {
        lower.len() - 1
    } else {
        return None;
    };
    let head: Vec<char> = before.chars().take(rest).collect();
    let mut j = head.len();
    while j > 0 && head[j - 1].is_whitespace() {
        j -= 1;
    }
    let attr: String = if j > 0 && head[j - 1] == '"' {
        let close = j - 1;
        let mut k = close;
        while k > 0 && head[k - 1] != '"' {
            k -= 1;
        }
        if k == 0 {
            return None;
        }
        head[k..close].iter().collect()
    } else {
        let mut k = j;
        while k > 0 && (head[k - 1].is_alphanumeric() || head[k - 1] == '_' || head[k - 1] == '.') {
            k -= 1;
        }
        head[k..j].iter().collect()
    };
    (!attr.is_empty()).then_some((attr, open + 1, partial))
}

/// The values of an attribute that could finish a text: those that begin with what is
/// written before those that only have it.
pub fn value_candidates(partial: &str, values: &[String]) -> Vec<Suggestion> {
    let w = partial.to_lowercase();
    let mut out: Vec<(u8, Suggestion)> = values
        .iter()
        .filter_map(|v| {
            let l = v.to_lowercase();
            let rank = if l.starts_with(&w) {
                0
            } else if l.contains(&w) {
                1
            } else {
                return None;
            };
            (l != w).then(|| (rank, Suggestion { insert: format!("{}'", v.replace('\'', "''")), shown: v.clone(), kind: "value" }))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.shown.to_lowercase().cmp(&b.1.shown.to_lowercase())));
    out.into_iter().map(|o| o.1).take(10).collect()
}

/// The text with the word at `start..cursor` replaced by `insert`, and where the cursor goes.
pub fn accept(text: &str, start: usize, cursor: usize, insert: &str) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let before: String = chars[..start.min(chars.len())].iter().collect();
    let after: String = chars[cursor.min(chars.len())..].iter().collect();
    (format!("{}{}{}", before, insert, after), start + insert.chars().count())
}

/// The function whose parentheses the cursor is in, and which of its arguments, from 0:
/// in round(area / 1000, | it is round and 1. Not in a text in quotes.
pub fn call_at(text: &str, cursor: usize) -> Option<(String, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let end = cursor.min(chars.len());
    // Where texts in quotes are, so that a ( or , in one does not count.
    let mut quoted = vec![false; end];
    let mut q: Option<char> = None;
    for (i, c) in chars[..end].iter().enumerate() {
        match q {
            Some(open) if *c == open => q = None,
            Some(_) => quoted[i] = true,
            None if *c == '\'' || *c == '"' => q = Some(*c),
            None => {}
        }
        if q.is_some() {
            quoted[i] = true;
        }
    }
    let mut depth = 0i32;
    let mut commas = 0usize;
    for i in (0..end).rev() {
        if quoted[i] {
            continue;
        }
        match chars[i] {
            ')' => depth += 1,
            ',' if depth == 0 => commas += 1,
            '(' if depth > 0 => depth -= 1,
            '(' => {
                let mut start = i;
                while start > 0 && (chars[start - 1].is_alphanumeric() || chars[start - 1] == '_') {
                    start -= 1;
                }
                let name: String = chars[start..i].iter().collect::<String>().to_lowercase();
                return (!name.is_empty()).then_some((name, commas));
            }
            _ => {}
        }
    }
    None
}

/// The line of help of the function the cursor is in, and which argument it is at.
pub fn help_at(text: &str, cursor: usize) -> Option<(String, usize)> {
    let (name, arg) = call_at(text, cursor)?;
    og_engine::expr::functions().into_iter().find(|f| f.0 == name).map(|f| (f.3.to_string(), arg))
}

/// The field of an expression, with the list of suggestions under it while it is written.
#[allow(clippy::too_many_arguments)]
pub fn expression_field(
    ui: &mut Ui,
    pal: &Palette,
    value: &mut String,
    fields: &[String],
    on: bool,
    id: egui::Id,
    quote: &dyn Fn(&str) -> String,
    values: &dyn Fn(&str) -> Vec<String>,
) -> egui::Response {
    let list_id = id.with("suggestions");
    // The list from the frame before: its keys are taken before the field sees them.
    let (open, mut chosen): (bool, usize) = ui.data_mut(|d| d.get_temp(list_id).unwrap_or((false, 0)));
    let mut take = false;
    let mut close = false;
    if on && open {
        ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, Key::ArrowDown) {
                chosen += 1;
            }
            if i.consume_key(egui::Modifiers::NONE, Key::ArrowUp) {
                chosen = chosen.saturating_sub(1);
            }
            take = i.consume_key(egui::Modifiers::NONE, Key::Tab) || i.consume_key(egui::Modifiers::NONE, Key::Enter);
            close = i.consume_key(egui::Modifiers::NONE, Key::Escape);
        });
    }
    // While the list is open, Tab stays in the field, to take the suggestion.
    let output = TextEdit::multiline(value).id(id).desired_width(f32::INFINITY).desired_rows(2).font(theme::mono(12.5)).lock_focus(on && open).show(ui);
    let response = output.response.response.clone();
    if !on || !response.has_focus() {
        ui.data_mut(|d| d.insert_temp(list_id, (false, 0usize)));
        return response;
    }
    let cursor = output.cursor_range.map(|r| r.primary.index.0).unwrap_or_else(|| value.chars().count());
    // The help of the function the cursor is in, under the field while it is written.
    if let Some((help, arg)) = help_at(value, cursor) {
        ui.label(RichText::new(format!("{}  · argument {}", help, arg + 1)).small().color(pal.muted));
    }
    // In a text after an attribute and =: its values in the data; otherwise attributes and
    // functions.
    let (start, found) = match value_at(value, cursor) {
        Some((attr, start, partial)) if !close => (start, value_candidates(&partial, &values(&attr))),
        Some((_, start, _)) => (start, Vec::new()),
        None => {
            let (start, word) = word_at(value, cursor);
            (start, if close { Vec::new() } else { candidates(&word, fields, quote) })
        }
    };
    if found.is_empty() {
        ui.data_mut(|d| d.insert_temp(list_id, (false, 0usize)));
        return response;
    }
    chosen = chosen.min(found.len() - 1);
    let mut picked = take.then(|| found[chosen].clone());
    // The list, under the field.
    let at = response.rect.left_bottom() + egui::vec2(0.0, 2.0);
    egui::Area::new(list_id).order(egui::Order::Foreground).fixed_pos(at).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(220.0);
            for (k, s) in found.iter().enumerate() {
                let b = egui::Button::selectable(k == chosen, RichText::new(&s.shown).font(theme::mono(12.0)))
                    .right_text(RichText::new(s.kind).small().color(pal.muted));
                if ui.add(b).clicked() {
                    picked = Some(s.clone());
                }
            }
            ui.label(RichText::new("Tab or Enter takes it · Escape closes").small().color(pal.muted));
        });
    });
    match picked {
        Some(s) => {
            let (text, at) = accept(value, start, cursor, &s.insert);
            *value = text;
            if let Some(mut state) = TextEdit::load_state(ui.ctx(), id) {
                state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(at))));
                state.store(ui.ctx(), id);
            }
            response.request_focus();
            ui.data_mut(|d| d.insert_temp(list_id, (false, 0usize)));
        }
        None => {
            ui.data_mut(|d| d.insert_temp(list_id, (true, chosen)));
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_suggested_in_a_text_after_an_attribute() {
        assert_eq!(value_at("kind = 'res", 11), Some(("kind".into(), 8, "res".into())));
        assert_eq!(value_at("\"land use\" <> '", 15), Some(("land use".into(), 15, "".into())));
        assert_eq!(value_at("kind IN ('a', 'b', 'c", 21), Some(("kind".into(), 20, "c".into())));
        assert_eq!(value_at("kind = 'a' and x", 16), None);
        assert_eq!(value_at("upper('ab", 9), None);
        let v = value_candidates("re", &["residential".into(), "retail".into(), "forest".into(), "farmland reserve".into()]);
        assert_eq!(v.iter().map(|s| s.shown.as_str()).collect::<Vec<_>>(), ["residential", "retail", "farmland reserve", "forest"]);
        assert_eq!(value_candidates("", &["O'Brien".into()])[0].insert, "O''Brien'");
    }

    #[test]
    fn the_function_at_the_cursor_is_found_with_its_argument() {
        let t = "round(area / 1000, 2) + upper(name)";
        assert_eq!(call_at(t, 8), Some(("round".into(), 0)));
        assert_eq!(call_at(t, 19), Some(("round".into(), 1)));
        assert_eq!(call_at(t, 23), None, "after the parentheses");
        assert_eq!(call_at(t, 33), Some(("upper".into(), 0)));
        // A comma and a parenthesis in a text do not count.
        assert_eq!(call_at("concat('a, (b', na", 18), Some(("concat".into(), 1)));
        assert_eq!(call_at("ROUND(coalesce(x, 0), ", 22), Some(("round".into(), 1)), "inner calls are skipped");
        assert!(help_at("round(x, ", 9).is_some_and(|(h, a)| h.starts_with("round(") && a == 1));
    }

    #[test]
    fn the_word_at_the_cursor_is_finished() {
        let fields = vec!["population".to_string(), "pop_density".to_string(), "name".to_string(), "Tätort namn".to_string()];
        let quote = |f: &str| if f.contains(' ') { format!("\"{}\"", f) } else { f.to_string() };
        assert_eq!(word_at("round(pop", 9), (6, "pop".to_string()));
        let c = candidates("pop", &fields, &quote);
        assert_eq!(c[0].shown, "pop_density");
        assert_eq!(c[1].shown, "population");
        let c = candidates("rou", &fields, &quote);
        assert_eq!(c[0], Suggestion { insert: "round(".into(), shown: "round(…)".into(), kind: "function" });
        assert_eq!(candidates("namn", &fields, &quote)[0].insert, "\"Tätort namn\"");
        assert!(candidates("12", &fields, &quote).is_empty());
        assert_eq!(accept("round(pop / 2", 6, 9, "population"), ("round(population / 2".to_string(), 16));
    }
}

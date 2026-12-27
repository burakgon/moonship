//! The rows of a Plugin's panel, from the value its commands keep: words
//! Moonship draws as its own, never the Plugin's (ADR-0081).

use crate::json::{self, Kind, Value};

/// The most rows a panel draws, and the most characters of each word.
pub const MOST_ROWS: usize = 50;
pub const LONGEST: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub tone: Tone,
    pub detail: String,
}

/// How a row reads, in Moonship's own colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Bad,
    Warn,
    Unknown,
}

impl Tone {
    pub fn of(word: &str) -> Tone {
        match word {
            "good" => Tone::Good,
            "bad" => Tone::Bad,
            "warn" => Tone::Warn,
            _ => Tone::Unknown,
        }
    }
}

/// The rows of `value`, as a Plugin kept it: those with a label, at most
/// [`MOST_ROWS`], each word cleaned and cut to [`LONGEST`] characters.
pub fn rows(value: &str) -> Vec<Row> {
    let Some(parsed) = json::parse(value) else { return Vec::new() };
    let Some(Value { kind: Kind::Array(items), .. }) = parsed.get("rows") else { return Vec::new() };
    let word = |item: &Value, name: &str| item.get(name).and_then(Value::as_str).map(clean).unwrap_or_default();
    items
        .iter()
        .filter(|item| item.get("label").and_then(Value::as_str).is_some_and(|label| !label.trim().is_empty()))
        .take(MOST_ROWS)
        .map(|item| Row { label: word(item, "label"), value: word(item, "value"), tone: Tone::of(&word(item, "tone")), detail: word(item, "detail") })
        .collect()
}

/// `text` with a line's breaks as spaces and no other control character,
/// cut to [`LONGEST`] characters.
pub fn clean(text: &str) -> String {
    clean_to(text, LONGEST)
}

/// `text` cleaned as [`clean`] does, cut to `most` characters.
pub fn clean_to(text: &str, most: usize) -> String {
    let cleaned: String = text.chars().filter_map(|c| if matches!(c, '\n' | '\r' | '\t') { Some(' ') } else if c.is_control() { None } else { Some(c) }).collect();
    if cleaned.chars().count() <= most {
        return cleaned;
    }
    let mut cut: String = cleaned.chars().take(most.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_row_has_a_label_a_value_a_tone_and_a_detail() {
        let value = r#"{"rows":[
            {"label":"openssh","value":"2 good, 1 bad","tone":"bad","detail":"apple.conf puts ecdh-sha2-nistp256 first"},
            {"label":"nodejs","value":"1 good","tone":"good"},
            {"label":"azure","tone":"warn"},
            {"label":"python","tone":"purple"}]}"#;
        assert_eq!(rows(value), vec![
            Row { label: "openssh".into(), value: "2 good, 1 bad".into(), tone: Tone::Bad, detail: "apple.conf puts ecdh-sha2-nistp256 first".into() },
            Row { label: "nodejs".into(), value: "1 good".into(), tone: Tone::Good, detail: String::new() },
            Row { label: "azure".into(), value: String::new(), tone: Tone::Warn, detail: String::new() },
            Row { label: "python".into(), value: String::new(), tone: Tone::Unknown, detail: String::new() },
        ]);
    }

    #[test]
    fn what_any_program_wrote_is_drawn_capped_and_without_control_characters() {
        let long = "x".repeat(300);
        let many: Vec<String> = (0..80).map(|n| format!(r#"{{"label":"row {n}"}}"#)).collect();
        let value = format!(r#"{{"rows":[{{"label":"a\u001b[31mred\nline","detail":"{long}"}},{}]}}"#, many.join(","));
        let rows = rows(&value);
        assert_eq!(rows.len(), MOST_ROWS);
        assert_eq!(rows[0].label, "a[31mred line");
        assert_eq!(rows[0].detail.chars().count(), LONGEST);
        assert!(rows[0].detail.ends_with('…'));
    }

    #[test]
    fn a_value_that_is_no_list_of_rows_has_none() {
        assert!(rows("null").is_empty());
        assert!(rows(r#"{"rows":"no"}"#).is_empty());
        assert!(rows(r#"{"rows":[{"value":"no label"}, 3]}"#).is_empty());
        assert!(rows("not json").is_empty());
    }
}

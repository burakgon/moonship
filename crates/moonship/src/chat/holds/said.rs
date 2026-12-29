//! What the file of a skill says to an agent, as a person puts it into the
//! field with ":" and its name (0.54): all of it but the head between two
//! lines of "---".

use std::path::Path;

/// More than this is no text to put into a field.
const MOST: u64 = 64 << 10;

pub fn said_in(path: &Path) -> Result<String, String> {
    let gone = || "The skill’s file could not be read.".to_owned();
    let about = std::fs::metadata(path).map_err(|_| gone())?;
    if !about.is_file() {
        return Err(gone());
    }
    if about.len() > MOST {
        return Err("The skill’s file is too long for the field.".into());
    }
    without_head(&std::fs::read_to_string(path).map_err(|_| gone())?).ok_or_else(|| "The skill’s file says nothing.".into())
}

/// The words of a file without its head; none where there are no more.
fn without_head(text: &str) -> Option<String> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut lines = text.split_inclusive('\n');
    let body = match lines.next() {
        Some(first) if first.trim_end() == "---" => {
            let mut at = first.len();
            lines
                .find_map(|line| {
                    at += line.len();
                    matches!(line.trim_end(), "---" | "...").then_some(at)
                })
                .map_or(text.as_str(), |at| &text[at..])
        }
        _ => &text,
    };
    let body = body.trim();
    (!body.is_empty()).then(|| body.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_is_said_without_its_head() {
        for (file, says) in [
            ("---\nname: verify\ndescription: A reminder\n---\nRun the relevant checks.\n", Some("Run the relevant checks.")),
            ("\u{feff}---\r\nname: verify\r\n...\r\nRead the diff.\r\n", Some("Read the diff.")),
            ("Read the diff.\n\n---\n\nRun checks.", Some("Read the diff.\n\n---\n\nRun checks.")),
            ("---\nname: empty\n---\n", None),
        ] {
            assert_eq!(without_head(file).as_deref(), says, "{file:?}");
        }
        assert!(said_in(Path::new("/nowhere/SKILL.md")).unwrap_err().contains("could not be read"));
    }
}

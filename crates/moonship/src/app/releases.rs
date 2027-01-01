//! The same small Markdown subset backs the offline history and one
//! release's preview. Remote text never supplies actions or destinations.
use crate::store::New;
use crate::{restore, update::Version};
use std::sync::Arc;

const CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Preview {
    Loading,
    Ready(Arc<Notes>),
    Unavailable(&'static str),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Notes {
    pub version: Version,
    pub date: String,
    pub entries: Vec<Entry>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Entry {
    Heading(String),
    Change(String),
}

fn valid(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(|c| c.is_control() || matches!(c,
        '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}'
    ))
}

/// A line as the card shows it. The notes are GitHub's page too, where two
/// asterisks around words make them bold and backticks make them code:
/// here those marks are left out, in pairs. One alone stays as it is, and
/// so does whatever stands between backticks.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['*', '`']) {
        let mark = if rest[at..].starts_with("**") { "**" } else { &rest[at..at + 1] };
        let inner = &rest[at + mark.len()..];
        match inner.find(mark).filter(|&end| end > 0 && mark != "*") {
            Some(end) => {
                out.push_str(&rest[..at]);
                if mark == "`" { out.push_str(&inner[..end]) } else { out.push_str(&plain(&inner[..end])) }
                rest = &inner[end + mark.len()..];
            }
            None => {
                out.push_str(&rest[..at + 1]);
                rest = &rest[at + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn parse(section: &str) -> Option<Notes> {
    let mut lines = section.lines();
    let header = lines.next()?.strip_prefix("## ")?;
    let (number, date) = header.split_once(" · ").unwrap_or((header, ""));
    let version = Version::parse(number)?;
    if !date.is_empty()
        && (date.len() != 10
            || !date.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 4 | 7) {
                    b == b'-'
                } else {
                    b.is_ascii_digit()
                }
            }))
    {
        return None;
    }
    let mut entries = Vec::new();
    let mut changes = 0;
    for line in lines.filter(|s| !s.is_empty()) {
        if entries.len() >= 96 || line.len() > 768 || !valid(line) {
            return None;
        }
        entries.push(if let Some(title) = line.strip_prefix("### ") {
            if title.trim().is_empty() || title.len() > 100 {
                return None;
            }
            Entry::Heading(plain(title))
        } else {
            let text = line.strip_prefix("- ")?.trim();
            if text.is_empty() {
                return None;
            }
            changes += 1;
            Entry::Change(plain(text))
        });
    }
    (changes > 0).then(|| Notes {
        version,
        date: date.into(),
        entries,
    })
}

pub(super) fn history() -> impl Iterator<Item = Notes> {
    let starts = CHANGELOG.match_indices("\n## ").map(|(i, _)| i + 1);
    starts
        .clone()
        .zip(starts.skip(1).chain([CHANGELOG.len()]))
        .take(6)
        .filter_map(|(start, end)| parse(&CHANGELOG[start..end]))
}

pub(super) fn preview(version: Version, bytes: Option<Vec<u8>>) -> Preview {
    let Some(bytes) = bytes else {
        return Preview::Unavailable(
            "Couldn’t load these notes. Check your connection or open the release on GitHub.",
        );
    };
    match std::str::from_utf8(&bytes).ok().and_then(parse) {
        Some(n) if n.version == version => Preview::Ready(Arc::new(n)),
        _ => Preview::Unavailable(
            "These notes don’t match the update. Check the release on GitHub before installing.",
        ),
    }
}

/// Whether this version came since the user was last told what is new. To
/// whoever opens Moonship for the first time everything is.
pub(super) fn unread() -> bool {
    last_read().is_some_and(|version| version.is_some_and(|version| version != version!().as_bytes()))
}

/// Where the version is kept of which the user was told last what is new.
fn path() -> Option<std::path::PathBuf> {
    super::kept::place("release-read")
}

/// Which that is, if they were told. None where that cannot be read now.
fn last_read() -> Option<Option<Vec<u8>>> {
    path().and_then(|path| super::kept::read(&path).ok())
}

fn keep_read(version: &str) {
    let Some(path) = path() else { return };
    if let Err(reason) = super::kept::store(path).change(|_| true, |_| Ok((New::Bytes(version.into()), ()))) {
        eprintln!("moonship: {reason}");
    }
}

/// Remembers the version someone begins with. Up to 0.16 that was kept only
/// once the notes had been read: whoever has Terminals or projects of such a
/// version, but no word of it, has something to catch up on.
pub(super) fn begin() {
    let Some(path) = restore::path().filter(|_| last_read() == Some(None)) else { return };
    if path.exists() || path.with_file_name("restore.projects").exists() {
        keep_read("before 0.17");
    } else {
        mark_read();
    }
}

pub(super) fn mark_read() {
    keep_read(version!());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_that_was_read_about_is_this_one_or_the_last_wherever_its_writing_ends() {
        crate::app::kept::before_or_after(|| path().unwrap(), "0.1.0", version!(), mark_read);
    }

    #[test]
    fn shipped_history_begins_with_this_build_and_round_trips_as_an_asset() {
        let all: Vec<_> = history().collect();
        assert_eq!(all.len(), CHANGELOG.matches("\n## ").count().min(6));
        assert!(all.windows(2).all(|w| w[0].version > w[1].version));
        assert_eq!(all[0].version, Version::current());
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let export = std::process::Command::new("python3")
            .arg("-I")
            .arg(root.join("tools/release-notes.py"))
            .arg(version!())
            .output()
            .unwrap();
        assert!(export.status.success());
        assert_eq!(
            preview(Version::current(), Some(export.stdout)),
            Preview::Ready(Arc::new(all.into_iter().next().unwrap()))
        );
    }

    #[test]
    fn the_marks_meant_for_githubs_page_are_left_out_of_the_card() {
        for (written, shown) in [
            ("Choose **Resume a Conversation…** under the **+** beside the tabs.", "Choose Resume a Conversation… under the + beside the tabs."),
            ("Start Codex with `codex --yolo` or `codex -m`, and press **Chat**.", "Start Codex with codex --yolo or codex -m, and press Chat."),
            ("**Bold with `code` in it** and after", "Bold with code in it and after"),
            ("What stands in code stays: `a ** b` and `**`", "What stands in code stays: a ** b and **"),
            ("One ** alone, one ` alone and 2 * 3 * 4 stay", "One ** alone, one ` alone and 2 * 3 * 4 stay"),
            ("Nothing between: **** and ``", "Nothing between: **** and ``"),
            ("Çalışma **alanları** “aynı” kalır", "Çalışma alanları “aynı” kalır"),
            ("", ""),
        ] {
            assert_eq!(plain(written), shown);
        }
        let notes = parse("## 8.9.10\n### The **+** opens a card\n- Press **Tab** for `--chrome`.\n").unwrap();
        assert_eq!(notes.entries, [Entry::Heading("The + opens a card".into()), Entry::Change("Press Tab for --chrome.".into())]);
        // None of the shipped history shows a mark of a pair.
        for notes in history() {
            for entry in &notes.entries {
                let (Entry::Heading(text) | Entry::Change(text)) = entry;
                assert_eq!(&plain(text), text, "{} of {:?}", text, notes.version);
            }
        }
    }

    #[test]
    fn the_newest_notes_are_written_without_marks() {
        // Whoever updates reads them first in the Moonship they still have,
        // and one of before 0.25 shows every asterisk and backtick.
        let newest = CHANGELOG.split("\n## ").nth(1).unwrap();
        assert!(newest.starts_with(version!()), "{}", &newest[..20]);
        for line in newest.lines() {
            assert!(!line.contains("**") && !line.contains('`'), "{line}");
        }
    }

    #[test]
    fn the_program_has_the_number_of_its_workspace() {
        // The packages and the phones take it from there, the program from version.rs.
        let workspace = include_str!("../../../../Cargo.toml");
        assert!(workspace.contains(&format!("\n[workspace.metadata]\nversion = \"{}\"\n", version!())), "{}", version!());
    }

    #[test]
    fn an_untrusted_preview_cannot_switch_release_or_inject_controls() {
        let v = Version::parse("8.9.10").unwrap();
        let good = "## 8.9.10\n### Çalışma alanları\n- Aynı sekmeye dön.\n";
        assert!(matches!(
            preview(v, Some(good.as_bytes().to_vec())),
            Preview::Ready(_)
        ));
        for bad in [
            good.replace("8.9.10", "8.9.9"),
            good.repeat(2),
            format!("{good}- \u{202e}abc"),
            format!("{good}- Hi\0"),
            format!("{good}- {}", "Z".repeat(800)),
            format!("{good}### {0}", "Z".repeat(101)),
            format!("{good}<script>"),
        ] {
            assert!(matches!(
                preview(v, Some(bad.into_bytes())),
                Preview::Unavailable(_)
            ));
        }
    }
}

//! The same small Markdown subset backs the offline history and one
//! release's preview. Remote text never supplies actions or destinations.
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
            Entry::Heading(title.into())
        } else {
            let text = line.strip_prefix("- ")?.trim();
            if text.is_empty() {
                return None;
            }
            changes += 1;
            Entry::Change(text.into())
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
    last_read().is_some_and(|version| version != env!("CARGO_PKG_VERSION"))
}

fn last_read() -> Option<String> {
    std::fs::read_to_string(restore::path()?.with_file_name("release-read")).ok()
}

/// Remembers the version someone begins with. Up to 0.16 that was kept only
/// once the notes had been read: whoever has Terminals or projects of such a
/// version, but no word of it, has something to catch up on.
pub(super) fn begin() {
    let Some(path) = restore::path().filter(|_| last_read().is_none()) else { return };
    if path.exists() || path.with_file_name("restore.projects").exists() {
        let _ = restore::write(&path.with_file_name("release-read"), b"before 0.17");
    } else {
        mark_read();
    }
}

pub(super) fn mark_read() {
    if let Some(path) = restore::path() {
        let _ = restore::write(
            &path.with_file_name("release-read"),
            env!("CARGO_PKG_VERSION").as_bytes(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            .arg(env!("CARGO_PKG_VERSION"))
            .output()
            .unwrap();
        assert!(export.status.success());
        assert_eq!(
            preview(Version::current(), Some(export.stdout)),
            Preview::Ready(Arc::new(all.into_iter().next().unwrap()))
        );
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

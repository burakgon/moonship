//! A copy of a whole conversation of Claude Code's (0.51), for a program that
//! keeps its own in another folder.
//!
//! Claude Code has a conversation in `<home>/projects/<place>/<id>.jsonl`, a
//! record on each line, and beside it under the same id what its sub-agents
//! said and what was too long for a record, the files as they were before each
//! change (`file-history`) and its list of tasks. It finds one by the name of
//! that file, wherever it lies in `projects`, and takes a record of another
//! conversation's id for another's. So every line is copied as it is with the
//! new id in the place of its `sessionId`, which is what Claude Code itself
//! does as it forks one. All else in it stays, also what was thought, which is
//! signed: the model takes it from whichever account it comes.

use crate::json::{self, Value};
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// Where Claude Code has a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lies {
    pub home: PathBuf,
    /// The folder it is in there, which Claude Code names after the one that
    /// the conversation works in.
    pub place: String,
    pub id: String,
}

impl Lies {
    /// Of the conversation in `record`: none where it lies nowhere that Claude
    /// Code looks.
    pub fn of(record: &Path) -> Option<Self> {
        let id = record.file_stem()?.to_str().filter(|id| crate::resume::uuid(id) && record.extension().is_some_and(|ending| ending == "jsonl"))?;
        let place = record.parent()?;
        let projects = place.parent().filter(|projects| projects.file_name().is_some_and(|name| name == "projects"))?;
        Some(Self { home: projects.parent()?.to_owned(), place: place.file_name()?.to_str()?.to_owned(), id: id.to_owned() })
    }

    /// The same conversation as a copy in `home`, under an id of its own.
    pub fn anew(&self, home: PathBuf) -> Self {
        Self { home, place: self.place.clone(), id: crate::chat::new_session() }
    }

    fn folder(&self) -> PathBuf {
        self.home.join("projects").join(&self.place)
    }

    pub fn record(&self) -> PathBuf {
        self.folder().join(format!("{}.jsonl", self.id))
    }

    /// The folders beside its record that are its own.
    fn beside(&self) -> [PathBuf; 3] {
        [self.folder().join(&self.id), self.home.join("file-history").join(&self.id), self.home.join("tasks").join(&self.id)]
    }

    fn plan(&self, slug: &str) -> PathBuf {
        self.home.join("plans").join(format!("{slug}.md"))
    }
}

/// A copy that was just made: it goes again with this, unless it `stays`.
#[derive(Debug, Default)]
pub struct Made(Vec<PathBuf>);

impl Made {
    pub fn stays(mut self) {
        self.0.clear();
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        for path in self.0.iter().rev() {
            let _ = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
        }
    }
}

/// Copies all of the conversation `from` to where `to` says. Nothing that is
/// there is written over, and what is `from` is only read. Its record comes
/// last, and whole: nobody finds a part of a conversation.
pub fn copy(from: &Lies, to: &Lies) -> io::Result<Made> {
    let mut made = Made::default();
    folder(&to.folder())?;
    for (of, into) in from.beside().iter().zip(to.beside()) {
        if of.is_dir() {
            folder(into.parent().unwrap_or(&to.home))?;
            made.0.push(into.clone());
            all(of, &into, &to.id)?;
        }
    }
    let (record, part) = (to.record(), to.record().with_extension("part"));
    made.0.push(part.clone());
    let slug = records(&from.record(), &part, &to.id)?;
    // The plan it wrote last lies by a name of its own, for all of them.
    if let Some((of, into)) = slug.map(|slug| (from.plan(&slug), to.plan(&slug))).filter(|(of, into)| of.is_file() && !into.exists()) {
        folder(into.parent().unwrap_or(&to.home))?;
        made.0.push(into.clone());
        std::fs::copy(of, into)?;
    }
    if record.exists() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    std::fs::rename(&part, &record)?;
    made.0.push(record);
    Ok(made)
}

/// Makes `folder`, for its owner alone, where it is not there yet.
fn folder(folder: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

/// All that is in the folder `from`, into a new one; the records in it under
/// the id `id`.
fn all(from: &Path, to: &Path, id: &str) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(to)?;
    for one in std::fs::read_dir(from)? {
        let one = one?;
        let (of, into, kind) = (one.path(), to.join(one.file_name()), one.file_type()?);
        if kind.is_dir() {
            all(&of, &into, id)?;
        } else if kind.is_file() && of.extension().is_some_and(|ending| ending == "jsonl") {
            records(&of, &into, id)?;
        } else if of.is_file() {
            std::fs::copy(of, into)?;
        }
    }
    Ok(())
}

/// The records in `from` into the new file `to`, each under the id `id`, and
/// the name of the plan that the last of them tells of. A last line that is
/// still being written is left.
fn records(from: &Path, to: &Path, id: &str) -> io::Result<Option<String>> {
    let mut lines = BufReader::with_capacity(1 << 20, File::open(from)?);
    let mut to = BufWriter::with_capacity(1 << 20, OpenOptions::new().write(true).create_new(true).mode(0o600).open(to)?);
    let (mut line, mut slug) = (Vec::new(), None);
    let id = format!("\"{id}\"");
    while lines.read_until(b'\n', &mut line)? > 0 {
        let whole = line.ends_with(b"\n");
        // An agent's line that is no record is not this program's to judge.
        let record = std::str::from_utf8(&line).ok().and_then(json::parse_lenient);
        if let Some(named) = record.as_ref().and_then(|record| record.get("slug")).and_then(Value::as_str).filter(|slug| plain(slug)) {
            slug = Some(named.to_owned());
        }
        match record.as_ref().and_then(|record| record.get("sessionId")) {
            Some(own) => {
                for part in [&line[..own.start], id.as_bytes(), &line[own.end..]] {
                    to.write_all(part)?;
                }
            }
            None if whole || record.is_some() => to.write_all(&line)?,
            None => break,
        }
        if !whole {
            to.write_all(b"\n")?;
        }
        line.clear();
    }
    to.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
    Ok(slug)
}

/// Whether `slug` is the bare name of a file.
fn plain(slug: &str) -> bool {
    !slug.is_empty() && slug.len() <= 200 && slug.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    const OLD: &str = "ff23b1e0-d7dd-4d69-8522-9e47431abb38";

    /// Two accounts' folders, gone with this.
    struct Homes(PathBuf);

    impl Homes {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("moonship-carry-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn of(&self, account: &str) -> PathBuf {
            self.0.join(account)
        }

        /// The conversation as the first account has it, of `lines`.
        fn kept(&self, lines: &str) -> Lies {
            let lies = Lies { home: self.of("first"), place: "-dev-orbit".into(), id: OLD.into() };
            self.put(&lies.record(), lines);
            lies
        }

        fn put(&self, path: &Path, text: &str) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        /// All files of an account, by where they lie in it.
        fn all(&self, account: &str) -> Vec<(String, String)> {
            fn into(folder: &Path, of: &Path, all: &mut Vec<(String, String)>) {
                for one in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                    let path = one.path();
                    match path.is_dir() {
                        true => into(&path, of, all),
                        false => all.push((path.strip_prefix(of).unwrap().display().to_string(), std::fs::read_to_string(&path).unwrap())),
                    }
                }
            }
            let mut all = Vec::new();
            into(&self.of(account), &self.of(account), &mut all);
            all.sort();
            all
        }
    }

    impl Drop for Homes {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Every line is there, in its order and to the byte, but for whose it is:
    /// thoughts with what they are signed by, a compaction, a branch left by
    /// going back, what a tool printed that speaks of the conversation's own
    /// id, and lines that are no record.
    #[test]
    fn a_whole_conversation_is_another_accounts_with_every_line_as_it_was() {
        let homes = Homes::new("whole");
        let lines = [
            format!(r#"{{"type":"permission-mode","permissionMode":"plan","sessionId":"{OLD}"}}"#),
            format!(r#"{{"parentUuid":null,"isSidechain":false,"type":"user","uuid":"u1","message":{{"role":"user","content":"Which \"sessionId\":\"{OLD}\" is this?"}},"sessionId":"{OLD}","slug":"calm-otter"}}"#),
            format!(r#"{{"parentUuid":"u1","sessionId":"{OLD}","type":"assistant","uuid":"a1","message":{{"id":"m1","content":[{{"type":"thinking","thinking":"It asks.","signature":"RXJ+/==" }}]}},"session_id":"{OLD}"}}"#),
            r#"{"type":"file-history-snapshot","messageId":"u1","snapshot":{"trackedFileBackups":{}}}"#.to_owned(),
            format!(r#"{{"type":"system","subtype":"compact_boundary","uuid":"c1","parentUuid":null,"logicalParentUuid":"a1","sessionId":"{OLD}"}}"#),
            "not a record at all".to_owned(),
            format!(r#"{{"parentUuid":"c1","type":"user","uuid":"u2","toolUseResult":{{"sessionId":"{OLD}","stdout":"ğüş"}},"sessionId":"{OLD}"}}"#),
        ];
        let from = homes.kept(&(lines.join("\n") + "\n"));
        let was = homes.all("first");
        let to = from.anew(homes.of("work"));
        assert!(to.id != OLD && crate::resume::uuid(&to.id));
        copy(&from, &to).unwrap().stays();
        let text = std::fs::read_to_string(homes.of("work").join("projects/-dev-orbit").join(format!("{}.jsonl", to.id))).unwrap();
        // Nothing but the record's own member is another.
        let own = format!(r#""sessionId":"{OLD}""#);
        let expected: Vec<String> = lines
            .iter()
            .map(|line| match line.as_str() {
                line if line.contains("Which") => line.replacen(&format!(r#"}},{own},"slug""#), &format!(r#"}},"sessionId":"{}","slug""#, to.id), 1),
                line if line.contains("toolUseResult") => line.replacen(&format!(r#"}},{own}"#), &format!(r#"}},"sessionId":"{}""#, to.id), 1),
                line => line.replacen(&own, &format!(r#""sessionId":"{}""#, to.id), 1),
            })
            .collect();
        assert_eq!(text, expected.join("\n") + "\n");
        assert!(text.lines().filter_map(J::parse).filter(|record| record.str("uuid").is_some()).all(|record| record.str("sessionId") == Some(&to.id)));
        assert_eq!(homes.all("first"), was, "the conversation it is of is only read");
    }

    /// What lies beside it goes along: what its sub-agents said, under the new
    /// id as well, what was too long for the record, the files as they were,
    /// its tasks and the plan it wrote. Another conversation's stays.
    #[test]
    fn what_lies_beside_a_conversation_goes_along_and_no_others() {
        let homes = Homes::new("beside");
        let from = homes.kept(&format!("{{\"type\":\"user\",\"uuid\":\"u1\",\"sessionId\":\"{OLD}\",\"slug\":\"calm-otter\"}}\n"));
        let first = homes.of("first");
        let other = "306505f1-ed48-4685-bd9d-5cff75e4f1e3";
        for (path, text) in [
            (format!("projects/-dev-orbit/{OLD}/subagents/agent-a1.jsonl"), format!("{{\"agentId\":\"a1\",\"sessionId\":\"{OLD}\",\"isSidechain\":true}}\n")),
            (format!("projects/-dev-orbit/{OLD}/subagents/agent-a1.meta.json"), r#"{"agentType":"Explore"}"#.into()),
            (format!("projects/-dev-orbit/{OLD}/tool-results/b1.txt"), "one\ntwo\n".into()),
            (format!("file-history/{OLD}/ab@v1"), "as it was".into()),
            (format!("tasks/{OLD}/1.json"), "{}".into()),
            ("plans/calm-otter.md".into(), "# The plan".into()),
            ("plans/other.md".into(), "# Another".into()),
            (format!("projects/-dev-orbit/{other}.jsonl"), "{}\n".into()),
            (format!("file-history/{other}/cd@v1"), "another".into()),
            (".claude.json".into(), r#"{"oauthAccount":{}}"#.into()),
            (".credentials.json".into(), "secret".into()),
        ] {
            homes.put(&first.join(path), &text);
        }
        let to = from.anew(homes.of("work"));
        copy(&from, &to).unwrap().stays();
        let id = &to.id;
        let there = homes.all("work");
        let mut expected = vec![
            (format!("file-history/{id}/ab@v1"), "as it was".to_owned()),
            ("plans/calm-otter.md".into(), "# The plan".into()),
            (format!("projects/-dev-orbit/{id}.jsonl"), format!("{{\"type\":\"user\",\"uuid\":\"u1\",\"sessionId\":\"{id}\",\"slug\":\"calm-otter\"}}\n")),
            (format!("projects/-dev-orbit/{id}/subagents/agent-a1.jsonl"), format!("{{\"agentId\":\"a1\",\"sessionId\":\"{id}\",\"isSidechain\":true}}\n")),
            (format!("projects/-dev-orbit/{id}/subagents/agent-a1.meta.json"), r#"{"agentType":"Explore"}"#.into()),
            (format!("projects/-dev-orbit/{id}/tool-results/b1.txt"), "one\ntwo\n".into()),
            (format!("tasks/{id}/1.json"), "{}".into()),
        ];
        expected.sort();
        assert_eq!(there, expected);
    }

    /// Nothing is written over, and what could not be finished is gone again:
    /// a plan of that name that the other account has stays its own.
    #[test]
    fn a_copy_that_does_not_stay_leaves_nothing_and_writes_over_nothing() {
        let homes = Homes::new("undone");
        let from = homes.kept(&format!("{{\"type\":\"user\",\"uuid\":\"u1\",\"sessionId\":\"{OLD}\",\"slug\":\"calm-otter\"}}\n{{\"type\":\"assistant\",\"uu"));
        homes.put(&homes.of("first").join("plans/calm-otter.md"), "# The plan");
        homes.put(&homes.of("work").join("plans/calm-otter.md"), "# Its own");
        homes.put(&homes.of("first").join(format!("file-history/{OLD}/ab@v1")), "as it was");
        let was = homes.all("work");
        let to = from.anew(homes.of("work"));
        let made = copy(&from, &to).unwrap();
        // A line that was still being written is left.
        assert_eq!(std::fs::read_to_string(to.record()).unwrap(), format!("{{\"type\":\"user\",\"uuid\":\"u1\",\"sessionId\":\"{}\",\"slug\":\"calm-otter\"}}\n", to.id));
        drop(made);
        assert_eq!(homes.all("work"), was);
        // One of that id is there already: it stays as it is.
        homes.put(&to.record(), "theirs");
        assert!(copy(&from, &to).is_err());
        assert_eq!(std::fs::read_to_string(to.record()).unwrap(), "theirs");
        assert!(!to.home.join("file-history").join(&to.id).exists());
        // Nor is anything made of one that is not there.
        let gone = Lies { id: "306505f1-ed48-4685-bd9d-5cff75e4f1e3".into(), ..from.clone() };
        assert!(copy(&gone, &from.anew(homes.of("work"))).is_err());
    }

    /// The same account's folder takes one as well: an account may be told
    /// apart by a variable alone.
    #[test]
    fn a_copy_may_lie_beside_the_conversation_it_is_of() {
        let homes = Homes::new("same");
        let from = homes.kept(&format!("{{\"type\":\"user\",\"uuid\":\"u1\",\"sessionId\":\"{OLD}\"}}\n"));
        let to = from.anew(from.home.clone());
        copy(&from, &to).unwrap().stays();
        assert_eq!(homes.all("first").len(), 2);
        assert!(std::fs::read_to_string(from.record()).unwrap().contains(OLD));
    }

    #[test]
    fn a_record_is_known_by_where_it_lies() {
        let lies = Lies::of(Path::new(&format!("/home/dev/.claude-work/projects/-dev-orbit/{OLD}.jsonl"))).unwrap();
        assert_eq!((lies.home.to_str(), lies.place.as_str(), lies.id.as_str()), (Some("/home/dev/.claude-work"), "-dev-orbit", OLD));
        assert_eq!(lies.record().to_str(), Some(&*format!("/home/dev/.claude-work/projects/-dev-orbit/{OLD}.jsonl")));
        for other in ["/home/dev/notes.jsonl".to_owned(), format!("/home/dev/chats/-dev-orbit/{OLD}.jsonl"), format!("/home/dev/.claude/projects/-dev-orbit/{OLD}.json"), "/home/dev/.claude/projects/-dev-orbit/agent-1.jsonl".into()] {
            assert_eq!(Lies::of(Path::new(&other)), None, "{other}");
        }
    }
}

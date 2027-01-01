//! What the person said of setting up the agents of this computer, and what
//! Moonship put where: one file beside Restore's, in the state folder, which
//! is this computer's own and is carried to no other with the settings. Where
//! it went, what is on the disk says it again (`Setup::look`).

use super::Part;
use crate::chat::js::J;
use crate::store::{Store, Trouble};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Its name in Moonship's folder.
const FILE: &str = "agent-setup";

/// The most it holds, for the reader and for the writer.
const MOST: u64 = 1 << 20;

/// What its file is.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) enum Held {
    /// There is none: nobody was asked yet, or by a Moonship that kept none.
    #[default]
    None,
    /// It is there and says nothing that can be read. Then nobody knows what
    /// the person said, or took away.
    Damaged,
    Is(Note),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Note {
    /// What the person said when asked; none while nobody was.
    pub said: Option<bool>,
    /// Whether the yes holds for the agents and accounts that come later.
    pub later: bool,
    /// The profiles that have Moonship, by their ids; `codex@*` for all of
    /// an agent's, those that come later too.
    pub covers: Vec<String>,
    pub put: Vec<Put>,
    /// The profiles of Codex whose chats said that Codex is still to be told
    /// whether it may run the hook: they say it once.
    pub heard: Vec<String>,
    pub others: Others,
    /// The folders of agents that were not there at the last look, as one on a
    /// disk that is away: what is noted of them holds until they are.
    pub away: Vec<PathBuf>,
}

/// A piece of Moonship's that is in its place, or was until somebody took it
/// away.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Put {
    pub part: Part,
    pub path: PathBuf,
    /// Of a file that is Moonship's whole, the number of the edition put
    /// there and the digest of its bytes.
    pub edition: usize,
    pub sum: String,
    /// The person keeps what they made of it.
    pub kept: bool,
}

/// What is said to the other computers from this one, whose windows say it
/// as each is connected.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Others {
    /// Whether a computer that is connected later is set up too.
    pub all: bool,
    /// Those that were away as the person said something of them, each with
    /// the word that says it there: one of [`OWED`].
    pub owed: Vec<(String, String)>,
}

/// To set its agents up, to leave them, and to take Moonship out of them.
const OWED: [&str; 3] = ["yes", "no", "away"];

fn file(state: &Path) -> Store {
    Store::new(state.join(FILE)).at_most(MOST)
}

/// A note that does not read gets another name beside its own, before one is
/// begun anew.
pub(super) fn aside(state: &Path) -> Result<PathBuf, Trouble> {
    file(state).aside()
}

impl Note {
    /// What the file in Moonship's folder `state` says. An error is one that
    /// cannot be read now.
    pub fn read(state: &Path) -> Result<Held, Trouble> {
        let held = file(state).read()?;
        Ok(held.map_or(Held::None, |held| std::str::from_utf8(&held).ok().and_then(Note::parse).map_or(Held::Damaged, Held::Is)))
    }

    fn parse(text: &str) -> Option<Note> {
        let note = J::parse(text).filter(|note| matches!(note, J::Obj(_)))?;
        let words = |note: &J, key: &str| note.arr(key).iter().filter_map(J::as_str).map(str::to_owned).collect::<Vec<_>>();
        let put = |put: &J| {
            let path = PathBuf::from(put.str("path")?);
            Some(Put { part: Part::named(put.str("part")?)?, path, edition: put.num("edition").unwrap_or_default() as usize, sum: put.str("sum").unwrap_or_default().to_owned(), kept: put.flag("kept") })
        };
        let others = note.get("others").cloned().unwrap_or_default();
        let owed = others.get("owed").map(J::members).unwrap_or_default().iter().filter_map(|(name, word)| Some((name.clone(), word.as_str().filter(|word| OWED.contains(word))?.to_owned())));
        Some(Note {
            said: note.get("said").and_then(|said| if let J::Bool(said) = said { Some(*said) } else { None }),
            later: note.flag("later"),
            covers: words(&note, "covers"),
            put: note.arr("put").iter().filter_map(put).collect(),
            heard: words(&note, "heard"),
            others: Others { all: others.flag("all"), owed: owed.collect() },
            away: words(&note, "away").into_iter().map(PathBuf::from).collect(),
        })
    }

    fn text(&self) -> String {
        let put = |put: &Put| {
            let mut said = J::obj().with("part", put.part.word()).with("path", put.path.to_string_lossy().into_owned());
            if !put.sum.is_empty() {
                said = said.with("edition", put.edition).with("sum", &put.sum);
            }
            if put.kept { said.with("kept", true) } else { said }
        };
        let mut note = J::obj().with("version", 1usize);
        if let Some(said) = self.said {
            note = note.with("said", said);
        }
        let mut note = note.with("later", self.later).with("covers", self.covers.iter().map(J::from).collect::<Vec<_>>()).with("put", self.put.iter().map(put).collect::<Vec<_>>());
        if !self.heard.is_empty() {
            note.set("heard", self.heard.iter().map(J::from).collect::<Vec<_>>());
        }
        if self.others != Others::default() {
            note.set("others", self.others.json());
        }
        if !self.away.is_empty() {
            note.set("away", self.away.iter().map(|home| J::from(home.to_string_lossy().into_owned())).collect::<Vec<_>>());
        }
        note.pretty() + "\n"
    }

    /// Its own lock is held ([`lock`]).
    pub fn keep(&self, state: &Path) -> Result<(), String> {
        let (path, text) = (state.join(FILE), self.text());
        let kept = if text.len() as u64 > MOST { Err(std::io::ErrorKind::FileTooLarge.into()) } else { crate::road::put(&path, text.as_bytes()) };
        kept.map_err(|why| format!("Cannot write {}: {}.", crate::projects::tools::tilde(&path), crate::store::words(&why)))
    }

    pub fn of(&self, path: &Path) -> Option<&Put> {
        self.put.iter().find(|put| put.path == path)
    }

    /// Whether the yes holds for profile `id`.
    pub fn covers(&self, id: &str) -> bool {
        let agent = id.split('@').next().unwrap_or_default();
        self.later || self.covers.iter().any(|covered| covered == id || covered.strip_suffix("@*") == Some(agent))
    }

    pub fn cover(&mut self, whom: String) {
        if !self.covers.contains(&whom) {
            self.covers.push(whom);
        }
    }
}

impl Others {
    /// `all`, `some`, or what is owed: a word of [`OWED`] and the computers,
    /// and `told NAME…` for those that have heard it.
    pub fn change(&mut self, words: &[&str]) -> Result<(), String> {
        match words {
            ["all"] => self.all = true,
            ["some"] => self.all = false,
            [word, names @ ..] if *word == "told" || OWED.contains(word) => {
                self.owed.retain(|(name, _)| !names.contains(&name.as_str()));
                if *word != "told" {
                    self.owed.extend(names.iter().map(|name| ((*name).to_owned(), (*word).to_owned())));
                }
            }
            _ => return Err(super::UNKNOWN.into()),
        }
        Ok(())
    }

    pub fn json(&self) -> J {
        J::obj().with("all", self.all).with("owed", J::Obj(self.owed.iter().map(|(name, word)| (name.clone(), J::from(word))).collect()))
    }
}

/// The agents are set up by one program at a time: two that write a file at
/// the same moment would each spoil the other's. Held until it is dropped;
/// one that waits longer than `patience` gives up.
pub(super) fn lock(state: &Path, patience: Duration) -> Result<std::fs::File, String> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(state);
    let path = state.join(FILE).with_extension("lock");
    let cannot = |why: std::io::Error| format!("cannot write {}: {why}", path.display());
    let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(&path).map_err(cannot)?;
    let until = Instant::now() + patience;
    while !crate::sys::try_lock(&file).map_err(cannot)? {
        if Instant::now() >= until {
            return Err("Moonship is setting up the agents of this computer just now. Try again.".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_read_as_it_was_written_and_what_a_later_moonship_adds_is_passed_over() {
        let note = Note {
            said: Some(true),
            later: true,
            covers: vec!["claude@*".into(), "codex@work".into()],
            put: vec![
                Put { part: Part::Skill, path: "/home/ada/.claude/skills/moonship/SKILL.md".into(), edition: 11, sum: "ab12".into(), kept: false },
                Put { part: Part::Hook, path: "/home/ada/.codex/hooks.json".into(), edition: 0, sum: String::new(), kept: false },
                Put { part: Part::Extension, path: "/home/ada/.pi/agent/extensions/moonship.js".into(), edition: 2, sum: "cd".into(), kept: true },
            ],
            heard: vec!["codex".into()],
            others: Others { all: true, owed: vec![("studio".into(), "yes".into()), ("loft".into(), "away".into())] },
            away: vec!["/Volumes/Work/claude".into()],
        };
        assert_eq!(Note::parse(&note.text()), Some(note.clone()));
        assert_eq!(Note::parse(&Note::default().text()), Some(Note::default()));
        // A part, a member and a word of a later one's.
        let later = note.text().replace("\"later\": true", "\"later\": true, \"soon\": [1]").replace("\"part\": \"hook\"", "\"part\": \"bell\"");
        let read = Note::parse(&later).unwrap();
        assert_eq!((read.said, read.later, read.put.len()), (Some(true), true, 2));
        for odd in ["", "yes", "{", "[]"] {
            assert_eq!(Note::parse(odd), None, "{odd}");
        }
    }

    #[test]
    fn the_yes_holds_for_a_profile_for_all_of_an_agents_or_for_whatever_comes() {
        let mut note = Note::default();
        assert!(!note.covers("codex"));
        note.cover("codex@work".into());
        note.cover("codex@work".into());
        assert_eq!(note.covers.len(), 1);
        assert!(note.covers("codex@work") && !note.covers("codex") && !note.covers("codex@home"));
        note.cover("claude@*".into());
        assert!(note.covers("claude") && note.covers("claude@work") && !note.covers("pi"));
        note.later = true;
        assert!(note.covers("pi"));
    }

    /// As 0.43.0 wrote it, before there were other computers in it.
    #[test]
    fn what_a_person_decided_in_0_43_reads_and_is_written_as_it_was() {
        let file = "{\n  \"version\": 1,\n  \"said\": false,\n  \"later\": false,\n  \"covers\": [],\n  \"put\": []\n}\n";
        assert_eq!(Note::parse(file).unwrap().text(), file);
    }

    #[test]
    fn a_computer_that_is_away_is_owed_the_last_that_was_said_of_it_until_it_heard_it() {
        let mut others = Others::default();
        others.change(&["yes", "studio", "loft"]).unwrap();
        others.change(&["no", "loft"]).unwrap();
        assert_eq!(others.json().text(), r#"{"all":false,"owed":{"studio":"yes","loft":"no"}}"#);
        others.change(&["all"]).unwrap();
        others.change(&["told", "studio", "loft"]).unwrap();
        assert_eq!(others, Others { all: true, owed: Vec::new() });
        others.change(&["some"]).unwrap();
        assert_eq!(others, Others::default());
        assert!(others.change(&["maybe", "studio"]).is_err());
    }
}

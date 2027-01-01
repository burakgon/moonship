//! What Moonship sets up in the agents of this computer, and keeps so once
//! the person said yes (ADR 0072): its skill, its hooks, Claude Code's mod
//! and Pi's extension, in each agent's usual folder and in every one a
//! profile has its agent keep its own in.
//!
//! The Core looks after it beside its loop (`core/setup.rs`): as it begins,
//! as an agent or a profile comes, and before one starts in a folder of its
//! own. What the yes holds for is put there; what an earlier Moonship put is
//! brought up to date whatever was said, but only where it is as Moonship
//! wrote it. A file the person changed stays theirs until they say
//! otherwise, and what they took away stays away.

use super::{Agent, CODEX_COMMAND, Paths, SETS_UP, same};
use crate::chat::js::J;
use crate::claude::{self, mods};
use crate::hooks;
use crate::profiles::Profiles;
use crate::store::{New, Reason, Store, Why};
use note::{Held, Note, Put};
use std::path::{Path, PathBuf};
use std::time::Duration;

mod command;
mod note;
#[cfg(test)]
mod tests;

pub use command::{changed, run, status};

/// The line that marks a skill file as Moonship's.
const MARK: &str = r#"<!-- Installed by "moonship skill setup". Remove it with "moonship skill remove". -->"#;

// Keep one copy of each published stub. A byte-for-byte match on an
// earlier edition lets us update automatically without overwriting edits
// or downgrading a newer installation. v1 and v2 predate version markers.
// Append a revision only when the installed skill changes. The guide itself
// always comes from the current binary.
const REVISIONS: &[&str] = &[
    include_str!("../../skills/moonship-v1.md"),
    include_str!("../../skills/moonship-v2.md"),
    include_str!("../../skills/moonship-v3.md"),
    include_str!("../../skills/moonship-v4.md"),
    include_str!("../../skills/moonship-v5.md"),
    include_str!("../../skills/moonship-v6.md"),
    include_str!("../../skills/moonship-v7.md"),
    include_str!("../../skills/moonship-v8.md"),
    include_str!("../../skills/moonship-v9.md"),
    include_str!("../../skills/moonship-v10.md"),
    include_str!("../../skills/moonship-v11.md"),
    include_str!("../../skills/moonship-v12.md"),
    include_str!("../../skills/moonship-v13.md"),
    include_str!("../../skills/moonship-v14.md"),
];
pub const SKILL_VERSION: usize = REVISIONS.len();

/// The same of the extension for Pi, whose mark is its first line.
const EXTENSION_MARK: &str = r#"// Installed by "moonship skill setup". Remove it with "moonship skill remove"."#;
const EXTENSIONS: &[&str] = &[include_str!("../../extensions/pi-v1.js"), include_str!("../../extensions/pi-v2.js")];

/// The most a file of Moonship's is read to.
const LARGEST: u64 = 1 << 20;

/// How long whoever asks for something waits for another program that sets
/// up the agents; and a start, which goes on without it.
const PATIENCE: Duration = Duration::from_secs(10);
const PATIENCE_OF_A_START: Duration = Duration::from_millis(500);

/// What a Core answers to words of another version.
pub const UNKNOWN: &str = "This Moonship does not know that of setting up agents.";

/// The member of a list of projects that tells how the agents of its
/// computer are set up ([`Told::list`]).
pub const LISTED: &str = "agentSetup";

/// What Moonship adds to an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Skill,
    Hook,
    Mod,
    Extension,
}

const PARTS: [Part; 4] = [Part::Skill, Part::Hook, Part::Mod, Part::Extension];

impl Part {
    /// As `moonship skill setup` and its card name it.
    pub fn word(self) -> &'static str {
        match self {
            Part::Skill => "skill",
            Part::Hook => "hook",
            Part::Mod => "mod",
            Part::Extension => "extension",
        }
    }

    pub fn named(word: &str) -> Option<Part> {
        PARTS.into_iter().find(|part| part.word() == word)
    }

    /// Every edition of the file it is, the newest last; none of a hook,
    /// which is a part of a file of the agent's, nor of the mod, a folder.
    fn editions(self) -> &'static [&'static str] {
        match self {
            Part::Skill => REVISIONS,
            Part::Extension => EXTENSIONS,
            Part::Hook | Part::Mod => &[],
        }
    }

    fn mark(self) -> &'static str {
        if self == Part::Extension { EXTENSION_MARK } else { MARK }
    }
}

/// What is where an agent reads Moonship's skill, or loads its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skill {
    /// This version's.
    Current,
    /// Moonship's, as another version wrote it, or as edited since.
    Outdated,
    Missing,
    /// One of the same name that Moonship did not write.
    Foreign,
    /// One that cannot be read.
    Unreadable,
}

pub fn skill_state(path: &Path) -> Skill {
    state_of(path, Part::Skill)
}

/// The same of the extension at `path`.
pub fn extension_state(path: &Path) -> Skill {
    state_of(path, Part::Extension)
}

fn state_of(path: &Path, part: Part) -> Skill {
    match found_at(part, path, None) {
        Found::Current => Skill::Current,
        Found::Earlier | Found::Later | Found::Edited => Skill::Outdated,
        Found::Nothing => Skill::Missing,
        Found::Anothers => Skill::Foreign,
        Found::Unread(_) => Skill::Unreadable,
    }
}

/// Where this computer has what Moonship sets up: the usual folder of each
/// agent, the one where agents share skills, and Moonship's own state.
#[derive(Debug, Clone)]
struct Here {
    homes: Vec<(Agent, PathBuf)>,
    skills: PathBuf,
    state: PathBuf,
}

impl Here {
    fn now() -> Result<Here, String> {
        let skills = SETS_UP.into_iter().filter(|agent| *agent != Agent::Claude).find_map(|agent| Some(agent.skill()?.parent()?.parent()?.to_owned()));
        let state = crate::restore::path().and_then(|path| Some(path.parent()?.to_owned()));
        let homes = SETS_UP.into_iter().filter_map(|agent| Some((agent, agent.home()?))).collect();
        skills.zip(state).map(|(skills, state)| Here { homes, skills, state }).ok_or_else(|| "there is no home folder".to_owned())
    }

    fn home(&self, agent: Agent) -> Option<&Path> {
        self.homes.iter().find(|(of, _)| *of == agent).map(|(_, home)| home.as_path())
    }

    /// The agents that are here: by their folder, or by their program.
    fn agents(&self) -> Vec<Agent> {
        let paths = Paths::default();
        self.homes.iter().filter(|(agent, home)| home.is_dir() || paths.find(agent.name()).is_some()).map(|(agent, _)| *agent).collect()
    }

    /// Where `part` goes for `agent`, whose own is in `home`; none where it
    /// has no such part.
    fn path(&self, part: Part, agent: Agent, home: &Path) -> Option<PathBuf> {
        match part {
            Part::Skill => Some(agent.skill_in(home).unwrap_or_else(|| self.skills.join("moonship").join("SKILL.md"))),
            Part::Hook => agent.hook_in(home).map(|(path, _)| path),
            Part::Mod => (agent == Agent::Claude).then(|| self.state.join(mods::FOLDER)),
            Part::Extension => agent.extension_in(home),
        }
    }
}

/// Where an agent keeps its own: its usual folder, or one that a profile has
/// it keep its own in.
#[derive(Debug, Clone, PartialEq)]
struct Place {
    agent: Agent,
    home: PathBuf,
    /// The first profile whose own folder it is, where it is not the
    /// agent's usual one.
    own: Option<String>,
    /// All that keep theirs there, by their ids.
    profiles: Vec<String>,
}

/// The places of `agents`: of each its usual one, then those its profiles
/// have it keep its own in, each once.
fn places(here: &Here, agents: &[Agent], profiles: &Profiles) -> Vec<Place> {
    let mut places: Vec<Place> = Vec::new();
    for &agent in agents {
        let Some(usual) = here.home(agent) else { continue };
        let first = places.len();
        places.push(Place { agent, home: usual.to_owned(), own: None, profiles: Vec::new() });
        for profile in profiles.offered(&[agent]) {
            let at = match profile.keeps() {
                None => first,
                Some(home) => places[first..].iter().position(|place| same(&place.home, &home)).map_or(places.len(), |at| first + at),
            };
            if at == places.len() {
                places.push(Place { agent, home: profile.keeps().unwrap_or_default(), own: Some(profile.id()), profiles: Vec::new() });
            }
            places[at].profiles.push(profile.id());
        }
    }
    places
}

/// One thing of Moonship's in the one place it goes to.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    part: Part,
    path: PathBuf,
    /// The agents it is for: more than one where they share a skill, and
    /// none where the one it was for is gone.
    agents: Vec<Agent>,
    /// The folder its agent keeps its own in, and the profile whose own
    /// that is where it is not the agent's usual one.
    home: PathBuf,
    own: Option<String>,
    /// The profiles that have it.
    profiles: Vec<String>,
    found: Found,
}

/// What is in the place of a piece.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Found {
    Nothing,
    /// As this Moonship has it.
    Current,
    /// As an earlier one, or a later one, put it.
    Earlier,
    Later,
    /// Moonship's by its mark, and as no Moonship wrote it.
    Edited,
    Anothers,
    /// It cannot be read: why.
    Unread(String),
}

/// How a piece stands, by what is there and by what is noted of it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stand {
    There,
    Earlier,
    /// Not there, and Moonship never put it there.
    Never,
    /// Not there, though Moonship put it: somebody took it away.
    Gone,
    Changed,
    Anothers,
    /// One of the two, which the person keeps.
    Kept,
    Cannot(String),
}

impl Stand {
    fn word(&self) -> &'static str {
        match self {
            Stand::There => "there",
            Stand::Earlier => "earlier",
            Stand::Never => "never",
            Stand::Gone => "gone",
            Stand::Changed => "changed",
            Stand::Anothers => "anothers",
            Stand::Kept => "kept",
            Stand::Cannot(_) => "cannot",
        }
    }
}

impl Piece {
    fn hook(&self) -> &'static str {
        if self.agents.first() == Some(&Agent::Codex) { CODEX_COMMAND } else { claude::COMMAND }
    }

    /// Whether more than one kind of agent reads it, whichever of them are
    /// here: that it is there does not tell for whom it was put.
    fn shared(&self) -> bool {
        self.part == Part::Skill && !self.agents.contains(&Agent::Claude)
    }

    fn look(&mut self, note: &Note) {
        self.found = self.found_now(note);
    }

    fn found_now(&self, note: &Note) -> Found {
        match self.part {
            Part::Hook => match hooks::state(&self.path, self.hook()) {
                hooks::State::Installed => Found::Current,
                hooks::State::NotFound | hooks::State::NotInstalled => Found::Nothing,
                hooks::State::Unreadable(why) => Found::Unread(why),
            },
            Part::Mod => match mods::state(&self.path) {
                Skill::Missing => Found::Nothing,
                Skill::Current => Found::Current,
                _ => Found::Earlier,
            },
            part => found_at(part, &self.path, note.of(&self.path)),
        }
    }

    fn stand(&self, note: &Note) -> Stand {
        let noted = note.of(&self.path);
        match &self.found {
            Found::Current | Found::Later => Stand::There,
            Found::Earlier => Stand::Earlier,
            Found::Nothing if noted.is_some() => Stand::Gone,
            Found::Nothing => Stand::Never,
            Found::Edited | Found::Anothers if noted.is_some_and(|put| put.kept) => Stand::Kept,
            Found::Edited => Stand::Changed,
            Found::Anothers => Stand::Anothers,
            Found::Unread(why) => Stand::Cannot(why.clone()),
        }
    }

    /// Whether the folder of its agent is there, or the agent makes nothing
    /// of one that is there before it: that of a profile it makes itself, as
    /// it first starts.
    fn has_a_place(&self) -> bool {
        self.own.is_none() || self.part == Part::Mod || self.home.is_dir()
    }

    /// Puts it there: whether it did. What somebody saved in its place since
    /// it was looked at stays.
    fn put(&self, note: &Note) -> Result<bool, String> {
        let folder = self.path.parent().ok_or("it has no folder")?;
        if self.part != Part::Mod {
            std::fs::create_dir_all(folder).map_err(|e| crate::store::words(&e))?;
        }
        match self.part {
            Part::Mod => mods::put(&self.path).map(|()| true),
            Part::Hook => hooks::change(&self.path, self.hook(), true).map(|()| true),
            // Where a link leads, if it is kept elsewhere: the link stays.
            Part::Skill | Part::Extension => self.becomes(note, &New::Bytes(self.part.editions().last().copied().unwrap_or_default().into())),
        }
    }

    /// Takes it away: whether it did. Of a file kept elsewhere the link alone
    /// goes, where the agent reads it.
    fn take(&self, note: &Note) -> Result<bool, String> {
        match self.part {
            Part::Mod => mods::remove(&self.path).map(|()| true),
            Part::Hook => hooks::change(&self.path, self.hook(), false).map(|()| true),
            Part::Skill | Part::Extension => {
                let gone = if !hooks::is_link(&self.path) {
                    self.becomes(note, &New::Gone)?
                } else if found_at(self.part, &self.path, note.of(&self.path)) == self.found {
                    std::fs::remove_file(&self.path).map_err(|e| crate::store::words(&e))?;
                    true
                } else {
                    false
                };
                // Its folder goes with it, if nothing else of the user's is there.
                if let Some(folder) = self.path.parent().filter(|_| gone) {
                    let _ = std::fs::remove_dir(folder);
                }
                Ok(gone)
            }
        }
    }

    /// Has the file, which is Moonship's whole, be `new` where it is still what
    /// it was found to be.
    fn becomes(&self, note: &Note, new: &New) -> Result<bool, String> {
        let done = Store::new(&self.path).at_most(LARGEST).theirs().change_as(|_| true, |held| {
            let now = held.map_or(Found::Nothing, |held| told_apart(self.part, held, note.of(&self.path)));
            Ok(if now == self.found { (new.clone(), true) } else { (New::Same, false) })
        });
        done.map_err(|Reason(why)| why)
    }
}

/// What is at `path`, where the file that `part` is goes, by what Moonship
/// noted as it put it there.
fn found_at(part: Part, path: &Path, noted: Option<&Put>) -> Found {
    match Store::new(path).at_most(LARGEST).read() {
        Ok(None) => Found::Nothing,
        Ok(Some(bytes)) => told_apart(part, &bytes, noted),
        Err(trouble) if trouble.why == Why::Large => Found::Anothers,
        // Also a link that leads nowhere, which is one of the person's.
        Err(trouble) => Found::Unread(trouble.reason()),
    }
}

fn told_apart(part: Part, bytes: &[u8], noted: Option<&Put>) -> Found {
    let editions = part.editions();
    if let Some(at) = editions.iter().rposition(|edition| bytes == edition.as_bytes()) {
        return if at + 1 == editions.len() { Found::Current } else { Found::Earlier };
    }
    let theirs = |edition: usize| if edition > editions.len() { Some(Found::Later) } else { None };
    if let Some(put) = noted.filter(|put| !put.sum.is_empty() && put.sum == sum(bytes)) {
        return theirs(put.edition).unwrap_or(Found::Earlier);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) if text.lines().any(|line| line == part.mark()) => theirs(edition_said(text)).unwrap_or(Found::Edited),
        _ => Found::Anothers,
    }
}

/// The edition a skill says it is; 0 where it says none.
fn edition_said(text: &str) -> usize {
    text.lines().find_map(|line| line.strip_prefix("<!-- Moonship skill version ")?.strip_suffix(" -->")?.parse().ok()).unwrap_or(0)
}

fn sum(bytes: &[u8]) -> String {
    crate::sys::sha256(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Every piece in `places`: the skills, the hooks, the mod and the
/// extensions of the usual ones, then all in each folder of a profile's.
fn pieces(here: &Here, places: &[Place]) -> Vec<Piece> {
    let add = |pieces: &mut Vec<Piece>, part: Part, place: &Place| {
        let Some(path) = here.path(part, place.agent, &place.home) else { return };
        match pieces.iter_mut().find(|piece| piece.part == part && same(&piece.path, &path)) {
            Some(piece) => {
                if !piece.agents.contains(&place.agent) {
                    piece.agents.push(place.agent);
                }
                piece.profiles.extend(place.profiles.iter().cloned());
            }
            None => pieces.push(Piece { part, path, agents: vec![place.agent], home: place.home.clone(), own: place.own.clone(), profiles: place.profiles.clone(), found: Found::Nothing }),
        }
    };
    let mut pieces = Vec::new();
    for part in PARTS {
        places.iter().filter(|place| place.own.is_none()).for_each(|place| add(&mut pieces, part, place));
    }
    for place in places.iter().filter(|place| place.own.is_some()) {
        PARTS.into_iter().for_each(|part| add(&mut pieces, part, place));
    }
    pieces
}

/// What is to be done.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Wish<'a> {
    /// What an earlier Moonship put brought up to date, and no more.
    Renewed,
    /// That, and what the yes holds for: as the Core does by itself.
    Covered,
    /// All of it, what was taken away too: the person asks for it.
    All,
    /// The same of one profile.
    Of(&'a str),
    /// Moonship's in place of what is at this path.
    Over(&'a Path),
    /// Moonship's away: `all` of it, or what the agents have that it is
    /// about, and nothing of the others'.
    Away { all: bool },
}

/// What was done to a piece, or would be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Create,
    Update,
    Replace,
    Add,
    Remove,
    /// Nothing to do: as it was asked to be already.
    Unchanged,
    /// Nothing to do: there is nothing of Moonship's there.
    Absent,
    /// The person's own, or another's: not Moonship's to change.
    LeftAlone,
}

impl Action {
    fn word(self, dry: bool) -> &'static str {
        match (self, dry) {
            (Action::Create, false) => "created",
            (Action::Create, true) => "to create",
            (Action::Update, false) => "updated",
            (Action::Update, true) => "to update",
            (Action::Replace, false) => "replaced",
            (Action::Replace, true) => "to replace",
            (Action::Add, false) => "added",
            (Action::Add, true) => "to add",
            (Action::Remove, false) => "removed",
            (Action::Remove, true) => "to remove",
            (Action::Unchanged, _) => "unchanged",
            (Action::Absent, _) => "not there",
            (Action::LeftAlone, _) => "left alone",
        }
    }

    fn changes(self) -> bool {
        matches!(self, Action::Create | Action::Update | Action::Replace | Action::Add | Action::Remove)
    }
}

/// What came of a piece.
struct Step {
    at: usize,
    action: Action,
    /// Why it could not be done, if it could not.
    problem: Option<String>,
    /// How many of Codex's hooks move when Moonship's goes: Codex knows
    /// the hooks it was told to trust by their places.
    moved: usize,
}

/// All that Moonship sets up on this computer, as it stands.
struct Setup {
    here: Here,
    note: Note,
    /// As its file has it.
    kept: Held,
    agents: Vec<Agent>,
    places: Vec<Place>,
    pieces: Vec<Piece>,
    /// Those of every agent, also of one that is not here or not asked
    /// about: what is noted of them stays.
    every: Vec<Piece>,
    /// What could not be done of the last wish, by the path it was about.
    failed: Vec<(PathBuf, String)>,
}

impl Setup {
    /// Reads how it stands for `agents`. Where Moonship kept nothing of it,
    /// as one of before did not, what is on the disk says what the person
    /// said. Where it did and that does not read, nothing says it: a hook that
    /// is not there may be one they took away. An error is a note that cannot
    /// be read now, and nothing is known then.
    fn look(here: Here, agents: Vec<Agent>, profiles: &Profiles) -> Result<Setup, String> {
        let kept = Note::read(&here.state)?;
        let every = pieces(&here, &places(&here, &SETS_UP, profiles));
        let places = places(&here, &agents, profiles);
        let note = if let Held::Is(note) = &kept { note.clone() } else { Note::default() };
        let mut setup = Setup { note, kept, agents, pieces: pieces(&here, &places), every, places, here, failed: Vec::new() };
        setup.others_there();
        setup.look_again();
        if setup.kept == Held::None {
            setup.as_it_was();
        }
        setup.remember();
        Ok(setup)
    }

    /// Files of Moonship's that no agent found here reads: one an agent
    /// left behind, which an agent Moonship does not know may read. They
    /// are kept up to date and nothing else.
    fn others_there(&mut self) {
        let here = &self.here;
        let usual = here.homes.iter().flat_map(|(agent, home)| PARTS.into_iter().filter_map(|part| Some((part, here.path(part, *agent, home)?))));
        let noted = self.note.put.iter().map(|put| (put.part, put.path.clone()));
        for (part, path) in usual.chain(noted).filter(|(part, _)| *part != Part::Hook).collect::<Vec<_>>() {
            if !path.exists() || self.pieces.iter().any(|piece| same(&piece.path, &path)) {
                continue;
            }
            self.pieces.push(Piece { part, home: path.parent().unwrap_or(&path).to_owned(), path, agents: Vec::new(), own: None, profiles: Vec::new(), found: Found::Nothing });
        }
    }

    fn look_again(&mut self) {
        for piece in &mut self.pieces {
            piece.look(&self.note);
        }
    }

    /// What an earlier Moonship left: an agent that has something of its own
    /// from it has it by the person's yes, with all its accounts. A skill
    /// that agents share tells that only of one which has nothing else. What
    /// it asked by itself and was refused stays refused.
    fn as_it_was(&mut self) {
        for piece in &mut self.every {
            piece.look(&self.note);
        }
        let there = |piece: &Piece| !matches!(piece.found, Found::Nothing | Found::Anothers | Found::Unread(_));
        for agent in SETS_UP {
            let theirs = || self.every.iter().filter(|piece| piece.agents.contains(&agent));
            let own = theirs().any(|piece| !piece.shared());
            if theirs().filter(|piece| !own || !piece.shared()).any(there) {
                self.note.cover(format!("{}@*", agent.name()));
            }
        }
        let (hook, mods) = earlier_answers(&self.here.state);
        let taken: Vec<Piece> = self.every.iter().filter(|piece| {
            piece.agents.contains(&Agent::Claude) && piece.own.is_none() && piece.found == Found::Nothing && (piece.part == Part::Hook && hook.is_some() || piece.part == Part::Mod && mods.as_deref() == Some("no"))
        }).cloned().collect();
        if hook.is_some() && self.note.covers.is_empty() && !taken.is_empty() {
            self.note.said = Some(false);
        }
        for piece in taken {
            self.note.put.push(Put { part: piece.part, path: piece.path, edition: 0, sum: String::new(), kept: false });
        }
    }

    /// Notes what is there of Moonship's, whoever put it, and forgets what
    /// went with the folder it was in.
    fn remember(&mut self) {
        self.forget_new_folders();
        for piece in &self.pieces {
            let edition = match piece.found {
                Found::Current | Found::Earlier | Found::Later | Found::Edited => std::fs::read(&piece.path).ok().filter(|_| !piece.part.editions().is_empty()),
                _ => continue,
            };
            let (edition, sum) = match &edition {
                Some(bytes) if piece.found != Found::Edited => {
                    let known = piece.part.editions().iter().rposition(|edition| bytes == edition.as_bytes());
                    (known.map_or_else(|| self.note.of(&piece.path).map_or(0, |put| put.edition).max(edition_said(&String::from_utf8_lossy(bytes))), |at| at + 1), sum(bytes))
                }
                _ => (0, String::new()),
            };
            match self.note.put.iter_mut().find(|put| put.path == piece.path) {
                // What it was before the person changed it stays noted.
                Some(put) if piece.found != Found::Edited => (put.edition, put.sum, put.kept) = (edition, sum, false),
                Some(_) => {}
                None => self.note.put.push(Put { part: piece.part, path: piece.path.clone(), edition, sum, kept: false }),
            }
        }
        let every = &self.every;
        self.note.put.retain(|put| every.iter().any(|piece| piece.path == put.path) || put.part != Part::Hook && put.path.exists());
    }

    /// A folder of an agent that is not there may be on a disk that is away
    /// for a moment, so what is noted of it stays: what the person took out of
    /// it, and what they keep as they made it. One that is there again with
    /// nothing in it of what is noted is a new one, and has that before it.
    fn forget_new_folders(&mut self) {
        let Setup { every, note, .. } = self;
        let mut homes: Vec<(&Path, Vec<&Piece>)> = Vec::new();
        for piece in every.iter().filter(|piece| piece.part != Part::Mod && !piece.shared() && note.of(&piece.path).is_some()) {
            match homes.iter_mut().find(|(home, _)| *home == piece.home) {
                Some((_, pieces)) => pieces.push(piece),
                None => homes.push((&piece.home, vec![piece])),
            }
        }
        let was = std::mem::take(&mut note.away);
        for (home, pieces) in homes {
            if !home.is_dir() {
                note.away.push(home.to_owned());
            } else if was.iter().any(|away| away == home) && pieces.iter().all(|piece| piece.found_now(note) == Found::Nothing) {
                note.put.retain(|put| pieces.iter().all(|piece| piece.path != put.path));
            }
        }
    }

    fn covered(&self, piece: &Piece) -> bool {
        match piece.profiles.as_slice() {
            [] => piece.agents.iter().any(|agent| self.note.covers(&format!("{}@", agent.name()))),
            profiles => profiles.iter().any(|id| self.note.covers(id)),
        }
    }

    /// What `wish` does to each piece, or would; `force` puts Moonship's in
    /// place of a changed one and of another's too.
    fn steps(&self, wish: Wish<'_>, force: bool) -> Vec<Step> {
        self.pieces.iter().enumerate().filter(|(_, piece)| piece.has_a_place()).map(|(at, piece)| {
            let stand = piece.stand(&self.note);
            let asked = match wish {
                Wish::All => !piece.agents.is_empty(),
                Wish::Of(id) => piece.profiles.iter().any(|profile| profile == id),
                Wish::Over(path) => piece.path == path,
                Wish::Renewed | Wish::Covered | Wish::Away { .. } => false,
            };
            let put = if piece.part == Part::Hook { Action::Add } else { Action::Create };
            let over = asked && (force || matches!(wish, Wish::Over(_)));
            let action = match (&stand, wish) {
                (_, Wish::Away { all: false }) if piece.agents.is_empty() => Action::LeftAlone,
                (Stand::Cannot(_), _) => Action::Unchanged,
                (Stand::Never | Stand::Gone, Wish::Away { .. }) => Action::Absent,
                // What the person wrote is theirs, also into a file of
                // Moonship's.
                (Stand::Anothers | Stand::Changed | Stand::Kept, Wish::Away { .. }) => Action::LeftAlone,
                (_, Wish::Away { .. }) => Action::Remove,
                (Stand::There, _) => Action::Unchanged,
                (Stand::Earlier, _) => Action::Update,
                (Stand::Never, Wish::Covered) if !piece.agents.is_empty() && self.covered(piece) => put,
                (Stand::Never | Stand::Gone, _) if asked => put,
                (Stand::Never | Stand::Gone, _) => Action::Absent,
                (Stand::Changed | Stand::Anothers | Stand::Kept, _) if over => Action::Replace,
                (Stand::Changed | Stand::Anothers | Stand::Kept, _) => Action::LeftAlone,
            };
            let moved = if piece.part == Part::Hook && action == Action::Remove && piece.agents.contains(&Agent::Codex) { hooks::moved_by_removing(&piece.path, piece.hook()) } else { 0 };
            Step { at, action, problem: if let Stand::Cannot(why) = stand { Some(why) } else { None }, moved }
        }).collect()
    }

    /// Does it, and notes what it did.
    fn act(&mut self, wish: Wish<'_>, force: bool) -> Vec<Step> {
        let mut steps = self.steps(wish, force);
        self.failed.clear();
        for step in steps.iter_mut().filter(|step| step.action.changes()) {
            let piece = &self.pieces[step.at];
            match if step.action == Action::Remove { piece.take(&self.note) } else { piece.put(&self.note) } {
                Ok(true) => {
                    if let Some(put) = self.note.put.iter_mut().find(|put| put.path == piece.path) {
                        put.kept = false;
                    }
                }
                // Somebody saved it at this moment: it is told as it is now.
                Ok(false) => step.action = Action::LeftAlone,
                Err(why) => {
                    self.failed.push((piece.path.clone(), why.clone()));
                    step.problem = Some(why);
                }
            }
        }
        self.look_again();
        self.remember();
        steps
    }

    /// The person said yes of this computer: of all that is here, and where
    /// `later` of what comes.
    fn agreed(&mut self, later: bool) {
        (self.note.said, self.note.later) = (Some(true), later);
        // Without the later ones, the accounts that are here now.
        let ids: Vec<String> = self.places.iter().flat_map(|place| place.profiles.clone()).collect();
        ids.into_iter().for_each(|id| self.note.cover(id));
    }

    /// What a window or a command asks or says: `status`; `yes [later]` and
    /// `no` of this computer; `joins`, where it came to those of a person who
    /// said yes for all; `put PROFILE`; `keep PATH` and `use PATH` of a file
    /// that was changed; `heard PROFILE`, where a chat said that Codex is
    /// still to be told of the hook; `others …` of what is to be said to
    /// other computers (`Others::change`).
    ///
    /// Where the note does not read, what the person says now begins it anew.
    /// What no person says of this computer now does not: a yes of theirs that
    /// another computer passes on may be from before they took something away.
    fn say(&mut self, words: &[&str]) -> Result<Vec<Step>, String> {
        if self.kept == Held::Damaged {
            if matches!(words, ["joins"] | ["heard", _]) {
                return Ok(Vec::new());
            }
            if *words != ["status"] {
                self.begin_anew()?;
            }
        }
        Ok(match words {
            ["status"] => Vec::new(),
            ["yes"] | ["yes", "later"] => {
                // One that was said before is for what came since: what was
                // taken away meanwhile is asked for by itself.
                let wish = if self.note.said == Some(true) { Wish::Covered } else { Wish::All };
                self.agreed(words.len() > 1);
                self.act(wish, false)
            }
            ["joins"] => {
                self.agreed(true);
                self.act(Wish::Covered, false)
            }
            ["no"] => {
                (self.note.said, self.note.later) = (Some(false), false);
                Vec::new()
            }
            ["put", id] => {
                self.note.cover((*id).to_owned());
                self.act(Wish::Of(id), false)
            }
            ["keep", path] => {
                let kept = Path::new(path);
                let part = self.pieces.iter().find(|piece| piece.path == kept).ok_or("It is not there any more.")?.part;
                if self.note.of(kept).is_none() {
                    self.note.put.push(Put { part, path: kept.to_owned(), edition: 0, sum: String::new(), kept: true });
                }
                self.note.put.iter_mut().filter(|put| put.path == kept).for_each(|put| put.kept = true);
                Vec::new()
            }
            ["use", path] => self.act(Wish::Over(Path::new(path)), false),
            ["heard", id] => {
                if !self.note.heard.iter().any(|heard| heard == id) {
                    self.note.heard.push((*id).to_owned());
                }
                Vec::new()
            }
            ["others", rest @ ..] => {
                self.note.others.change(rest)?;
                Vec::new()
            }
            _ => return Err(UNKNOWN.into()),
        })
    }

    /// The note did not read, and the person decides anew: what was there stays
    /// beside it.
    fn begin_anew(&mut self) -> Result<(), String> {
        if self.kept == Held::Damaged {
            note::aside(&self.here.state)?;
            self.kept = Held::None;
        }
        Ok(())
    }

    fn keep(&mut self) -> Result<(), String> {
        match &self.kept {
            Held::None if self.note != Note::default() => self.write(),
            Held::Is(kept) if *kept != self.note => self.write(),
            _ => Ok(()),
        }
    }

    fn write(&mut self) -> Result<(), String> {
        self.note.keep(&self.here.state)?;
        self.kept = Held::Is(self.note.clone());
        // They are in this note from now on.
        EARLIER_ANSWERS.iter().for_each(|name| drop(std::fs::remove_file(self.here.state.join(name))));
        Ok(())
    }

    /// How profile `id` of `place` stands: the word for it, and the piece it
    /// is about where it is about one.
    fn stands(&self, place: &Place, id: &str) -> (&'static str, Option<(&Piece, Option<String>)>) {
        if place.own.is_some() && !place.home.is_dir() {
            // It is set up as it first starts there.
            return (if self.note.covers(id) { "set" } else { "never" }, None);
        }
        let mut told = ("set", None);
        let mut rank = 0;
        for piece in self.pieces.iter().filter(|piece| piece.profiles.iter().any(|profile| profile == id)) {
            let failed = self.failed.iter().find(|(path, _)| *path == piece.path).map(|(_, why)| why.clone());
            let (of, word, why) = match (piece.stand(&self.note), failed) {
                (Stand::Cannot(why), _) | (_, Some(why)) => (5, "cannot", Some(why)),
                (Stand::Never, _) => (4, "never", None),
                (Stand::Gone, _) => (3, "gone", None),
                (Stand::Changed | Stand::Anothers, _) => (2, "changed", None),
                (Stand::There, _) if piece.part == Part::Hook && place.agent == Agent::Codex && codex_asks(&place.home, &piece.path) => (1, "asks", None),
                _ => continue,
            };
            if of > rank {
                (rank, told) = (of, (word, (word != "never").then_some((piece, why))));
            }
        }
        told
    }

    /// What every window, and a phone, is told with the list of projects:
    /// what was said, and how each profile stands.
    fn list(&self) -> J {
        let mut rows = Vec::new();
        for agent in &self.agents {
            for place in self.places.iter().filter(|place| place.agent == *agent) {
                for (at, id) in place.profiles.iter().enumerate() {
                    let (state, about) = self.stands(place, id);
                    let mut row = J::obj().with("id", id).with("state", state);
                    if at > 0 {
                        // The same folder as the one before it: no other
                        // account.
                        row = row.with("shares", true);
                    }
                    if state == "asks" && self.note.heard.contains(id) {
                        row = row.with("heard", true);
                    }
                    if let Some((piece, why)) = about {
                        row = row.with("part", piece.part.word()).with("path", piece.path.to_string_lossy().into_owned()).with("shown", shown(&piece.path));
                        if piece.found == Found::Anothers {
                            row = row.with("anothers", true);
                        }
                        if let Some(why) = why {
                            row = row.with("why", why);
                        }
                    }
                    rows.push(row);
                }
            }
        }
        let list = J::obj().with("later", self.note.later).with("profiles", rows);
        let list = if self.kept == Held::Damaged { list.with("why", LOST) } else { list };
        if let Some(said) = self.note.said { list.with("said", if said { "yes" } else { "no" }) } else { list }
    }

    /// The answer to whoever asks or says something of it: the same, with
    /// each file and what was done to it.
    fn answer(&self, steps: &[Step]) -> J {
        let files = self.pieces.iter().enumerate().filter(|(_, piece)| !piece.agents.is_empty()).map(|(at, piece)| {
            let step = steps.iter().find(|step| step.at == at);
            let names = piece.agents.iter().map(|agent| J::from(agent.name())).collect::<Vec<_>>();
            let mut file = J::obj().with("part", piece.part.word()).with("path", piece.path.to_string_lossy().into_owned()).with("shown", shown(&piece.path)).with("agents", names);
            file = file.with("profiles", piece.profiles.iter().map(J::from).collect::<Vec<_>>()).with("stands", piece.stand(&self.note).word());
            if let Some(own) = &piece.own {
                file = file.with("own", own);
            }
            if let Some(step) = step {
                file = file.with("done", if step.problem.is_some() { "failed" } else { step.action.word(false) });
            }
            if let Some(why) = step.and_then(|step| step.problem.as_ref()) { file.with("why", why) } else { file }
        }).collect::<Vec<_>>();
        J::obj().with(LISTED, self.list()).with("files", files).with("others", self.note.others.json())
    }

    fn told(&self, steps: &[Step]) -> Told {
        Told { list: self.list().text(), answer: self.answer(steps).text(), agents: self.agents.clone() }
    }
}

/// Why it is asked about once more.
const LOST: &str = "Moonship cannot read any more what you said of this, so it asks again.";

/// What goes with the list of projects where nothing is known of it, and why.
pub fn unknown(why: &str) -> String {
    J::obj().with("later", false).with("profiles", Vec::<J>::new()).with("why", why).text()
}

/// How the agents of this computer are set up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Told {
    /// What goes with the list of projects ([`LISTED`]), and the answer to
    /// whoever asked, both as JSON.
    pub list: String,
    pub answer: String,
    /// The agents that were found.
    pub agents: Vec<Agent>,
}

/// How it stands on this computer now, held against every other program that
/// sets up the agents.
fn open() -> Result<(std::fs::File, Setup), String> {
    let here = Here::now()?;
    let lock = note::lock(&here.state, PATIENCE)?;
    let agents = here.agents();
    let setup = Setup::look(here, agents, &crate::profiles::certain()?)?;
    Ok((lock, setup))
}

/// Looks at all of it, and does what the person's yes holds for.
pub fn tend() -> Result<Told, String> {
    done(Wish::Covered)
}

/// `moonship skill refresh`, which an installer asks of the Moonship it
/// brought: what one before it put is brought up to date.
pub fn renew() -> Result<(), String> {
    done(Wish::Renewed).map(drop)
}

fn done(wish: Wish<'_>) -> Result<Told, String> {
    let (_lock, mut setup) = open()?;
    let steps = setup.act(wish, false);
    setup.keep()?;
    Ok(setup.told(&steps))
}

/// What a window or a command asks or says of it ([`Setup::say`]). The rest
/// the Core answers itself.
pub fn asked(words: &[String]) -> Result<Told, String> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (_lock, mut setup) = open()?;
    let steps = setup.say(&words)?;
    setup.keep()?;
    Ok(setup.told(&steps))
}

/// Sets Moonship up in the folder where `agent` is about to start through
/// profile `id`, where the person's yes holds for it: the one `keeps` names,
/// or else its usual one. Nothing where another program is at it: the start
/// does not wait for it.
pub fn before_start(agent: Agent, id: &str, keeps: Option<&Path>) -> bool {
    let Some(here) = Here::now().ok().filter(|_| SETS_UP.contains(&agent)) else { return false };
    let Ok(Held::Is(note)) = Note::read(&here.state) else { return false };
    if !note.covers(id) {
        return false;
    }
    let Some(home) = keeps.or_else(|| here.home(agent)).map(Path::to_owned) else { return false };
    let place = Place { agent, home, own: keeps.map(|_| id.to_owned()), profiles: vec![id.to_owned()] };
    let mut pieces = pieces(&here, &[place]);
    pieces.retain_mut(|piece| {
        piece.look(&note);
        piece.has_a_place() && matches!(piece.stand(&note), Stand::Never | Stand::Earlier)
    });
    if pieces.is_empty() {
        return false;
    }
    let Ok(_lock) = note::lock(&here.state, PATIENCE_OF_A_START) else { return false };
    // What was put is noted as the Core looks next.
    pieces.iter().for_each(|piece| drop(piece.put(&note)));
    true
}

/// Puts Moonship's extension at `path`, for a Pi that asks for it in its
/// chat: never over one of another's.
pub fn put_extension(path: &Path) -> Result<(), String> {
    let state = Here::now()?.state;
    let _lock = note::lock(&state, PATIENCE)?;
    let home = path.parent().and_then(Path::parent).unwrap_or(path).to_owned();
    let mut piece = Piece { part: Part::Extension, path: path.to_owned(), agents: vec![Agent::Pi], home, own: None, profiles: Vec::new(), found: Found::Nothing };
    let note = if let Held::Is(note) = Note::read(&state)? { note } else { Note::default() };
    piece.look(&note);
    let done = match &piece.found {
        Found::Current | Found::Later => Ok(()),
        Found::Nothing | Found::Earlier => piece.put(&note).and_then(|did| if did { Ok(()) } else { Err("another program is changing it".into()) }),
        Found::Edited => Err(format!("it was changed since Moonship put it there: {}", FORCE)),
        Found::Anothers => Err(format!("it is an extension of another's named moonship: {FORCE}")),
        Found::Unread(why) => Err(why.clone()),
    };
    done.map_err(|why| format!("cannot change {}: {why}", path.display()))
}

const FORCE: &str = "`moonship skill setup --force` replaces it";

/// Takes Moonship out of `home`, a folder a profile had `agent` keep its own
/// in: its hook, its skill and its extension, where they are Moonship's.
/// Never out of the agent's usual folder, under whatever name.
pub fn leave(agent: Agent, home: &Path) {
    if let Ok(here) = Here::now().map_err(drop) {
        leave_in(&here, agent, home);
    }
}

fn leave_in(here: &Here, agent: Agent, home: &Path) {
    if here.home(agent).is_some_and(|usual| same(usual, home)) {
        return;
    }
    let place = Place { agent, home: home.to_owned(), own: Some(agent.name().to_owned()), profiles: Vec::new() };
    // Without it one that a later Moonship put is not known for Moonship's, and
    // stays.
    let note = if let Ok(Held::Is(note)) = Note::read(&here.state) { note } else { Note::default() };
    for mut piece in pieces(here, &[place]).into_iter().filter(|piece| piece.path.starts_with(home)) {
        piece.look(&note);
        // One the person changed is theirs.
        if matches!(piece.found, Found::Current | Found::Earlier | Found::Later) {
            let _ = piece.take(&note);
        }
    }
}

/// Notes how it stands, before a command changes one piece alone as the
/// person says: what they put there or take away so is noted as Moonship
/// looks next, and nothing else follows from it.
pub fn as_it_is() -> Result<(), String> {
    let (_lock, mut setup) = open()?;
    if setup.kept == Held::None { setup.write() } else { setup.keep() }
}

/// Whether Codex is still to ask the person if it may run Moonship's hook
/// in the file at `hooks`: it keeps what was said of each in its settings, by
/// the place of the hook in the file. Of settings that are not read, nothing
/// is said.
fn codex_asks(home: &Path, hooks: &Path) -> bool {
    let config = home.join("config.toml");
    if !config.exists() {
        return true;
    }
    let Some(said) = crate::sys::small_text(&config, LARGEST).and_then(|text| crate::mcp_list::read::toml(&text)) else { return false };
    let Some(place) = crate::sys::small_text(hooks, LARGEST).and_then(|text| {
        let root = crate::json::parse(&text)?;
        let [_, _, (_, group), (_, at)] = crate::hooks::ours(&root, "SessionStart", CODEX_COMMAND)?;
        Some(format!("session_start:{group}:{at}"))
    }) else { return false };
    let known = said.get("hooks").and_then(|hooks| hooks.get("state")).map(J::members).unwrap_or_default();
    let names = [Some(hooks.to_owned()), hooks.parent().and_then(|folder| folder.canonicalize().ok()).zip(hooks.file_name()).map(|(folder, name)| folder.join(name))];
    !names.into_iter().flatten().any(|path| {
        let key = format!("{}:{place}", path.display());
        known.iter().any(|(name, of)| *name == key && (of.get("trusted_hash").is_some() || of.get("enabled").is_some()))
    })
}

/// Where an earlier Moonship kept what it was told as it asked by itself
/// about Claude Code's hook and its mod.
const EARLIER_ANSWERS: [&str; 2] = ["claude-hook", "claude-mod-asked"];

fn earlier_answers(state: &Path) -> (Option<String>, Option<String>) {
    let said = |name: &str| crate::sys::small_text(&state.join(name), 1 << 10).map(|said| said.trim().to_owned());
    let [hook, mods] = EARLIER_ANSWERS.map(said);
    (hook, mods)
}

/// A path as the user would write it: from `~` in their home folder.
pub fn shown(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute() && home.parent().is_some());
    match home.as_deref().and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if !rest.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

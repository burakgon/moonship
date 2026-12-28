//! What a conversation has to do with others of this computer (0.52): the one
//! it began from, and those that began from it, a fork, a side question or one
//! that another agent went on with. No list of them is kept: the journal of a
//! copy says in its first line of which conversation it is one (`copy`), for as
//! long as it is kept, so the journals are looked through as somebody asks, off
//! the program's loop.

use super::journal::{self, Line};
use super::js::J;
use crate::conversations::{self, Conversation, moved};
use crate::projects::resuming::Here;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How many of those that came from one are told, the newest.
const MOST: usize = 60;
/// How long the program of one that ends may take until it is gone.
const ENDS: Duration = Duration::from_secs(5);

/// What a side question is called until something is said in it.
pub const SIDE: &str = "Side question";

/// What it is called then.
pub fn aside(words: &str) -> String {
    let words = conversations::titled(words).unwrap_or_default();
    format!("Side: {words}").chars().take(120).collect()
}

/// The conversation that is asked of.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Of {
    pub chat: String,
    pub agent: String,
    pub session: String,
    /// What its own head says it began from.
    pub from: Option<J>,
}

/// Looks a conversation up as its agent keeps it.
type Find<'a> = &'a dyn Fn(&str, &str) -> Option<Conversation>;

/// As `{"do":"kin"}` is answered.
pub fn told(of: &Of) -> J {
    let here = Here::look();
    let find = |agent: &str, id: &str| conversations::find(agent, moved::now(agent, id).as_deref().unwrap_or(id), &here.others);
    look(of, &journal::folders(), &here, &find)
}

/// How many came from it that are open or in which something was said, by how
/// they did: `{"side":2,"fork":1}`. One that `ends` is waited for first, as it
/// is open until its program is gone.
pub fn counts(of: &Of, ends: Option<&str>) -> J {
    let folders = journal::folders();
    if let Some(path) = ends.and_then(|chat| journal::find(&folders, chat)) {
        let until = Instant::now() + ENDS;
        while journal::held_at(&path) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    counted(of, copies(&folders))
}

fn counted(of: &Of, copies: Vec<Copy>) -> J {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for copy in of.its(copies).filter(|copy| said_in(&copy.path) || journal::held_at(&copy.path)).take(MOST) {
        let how = copy.how();
        match counts.iter_mut().find(|(of, _)| *of == how) {
            Some((_, count)) => *count += 1,
            None => counts.push((how.to_owned(), 1)),
        }
    }
    counts.into_iter().fold(J::obj(), |told, (how, count)| told.with(&how, count))
}

/// Whether its person said anything in the copy at `path` since it began.
pub fn said_in(path: &Path) -> bool {
    let (mut began, mut said) = (false, false);
    let _ = journal::walk(path, |line, _| {
        if let Line::Item { id, kind, .. } = line {
            began |= began_at(&id);
            said = began && kind == "user";
        }
        !said
    });
    said
}

/// Whether nothing at all came about in the copy at `path` since it began, as
/// far as it says where that was: it was opened and shut again.
pub fn unused(path: &Path) -> bool {
    let (mut began, mut used) = (false, false);
    let read = journal::walk(path, |line, _| {
        if let Line::Item { id, kind, .. } = line {
            used |= began && !matches!(kind.as_str(), "note" | "gone");
            began |= began_at(&id);
        }
        !used
    });
    read.is_ok() && began && !used
}

/// Whether `id` is the item under which a copy goes on by itself: what stands
/// over it was said in the conversation it is one of.
pub fn began_at(id: &str) -> bool {
    id.starts_with("from-")
}

fn look(of: &Of, folders: &[PathBuf], here: &Here, find: Find) -> J {
    let copies = copies(folders);
    // One that was opened anew is another chat: that before it has it.
    let from = of.from.clone().or_else(|| {
        let ours = |copy: &Copy| copy.chat != of.chat && !of.session.is_empty() && copy.kept().is_some_and(|kept| kept.says("agent") == of.agent && kept.says("session") == of.session);
        copies.iter().find(|copy| ours(copy)).map(|copy| copy.from.clone())
    });
    let mut told = J::obj();
    if let Some(from) = from {
        told.set("from", before(&from, folders, here, find));
    }
    let came = came(of, copies).into_iter().map(|(copy, kept)| {
        let row = J::obj().with("chat", copy.chat.as_str()).with("as", copy.how()).with("at", copy.from.str("at").unwrap_or_default());
        kept.told(row, &copy.chat, here, find)
    });
    told.with("came", J::Arr(came.collect()))
}

/// The copies that began from it, the newest first: not one that was shut
/// before anything was said in it, which is nothing to go back to.
fn came(of: &Of, copies: Vec<Copy>) -> Vec<(Copy, Kept)> {
    of.its(copies).filter_map(|copy| copy.kept().map(|kept| (copy, kept))).filter(|(_, kept)| kept.said.is_some() || kept.held()).take(MOST).collect()
}

/// The journal of `chat`, where that is one that came from it.
pub fn one(of: &Of, chat: &str) -> Option<PathBuf> {
    let path = journal::find(&journal::folders(), chat).filter(|_| journal::valid(chat))?;
    journal::head(&path)?.get("from").is_some_and(|from| of.is_of(from)).then_some(path)
}

impl Of {
    /// Whether it is the one a copy says in `from` that it is of.
    fn is_of(&self, from: &J) -> bool {
        from.str("chat") == Some(&self.chat) || !self.session.is_empty() && from.str("session") == Some(&self.session) && from.str("agent") == Some(&self.agent)
    }

    fn its(&self, copies: Vec<Copy>) -> impl Iterator<Item = Copy> {
        copies.into_iter().filter(|copy| copy.chat != self.chat && self.is_of(&copy.from))
    }
}

/// The conversation that one began from, whatever became of it since.
fn before(from: &J, folders: &[PathBuf], here: &Here, find: Find) -> J {
    let said = |key: &str| from.str(key).unwrap_or_default();
    let (chat, agent) = (said("chat"), said("agent"));
    let row = J::obj().with("chat", chat).with("as", from.str("as").unwrap_or("fork")).with("at", said("at"));
    let kept = Some(chat).filter(|chat| journal::valid(chat)).and_then(|chat| journal::find(folders, chat)).and_then(|path| Kept::read(&path));
    // One that goes on in its agent's own program has no journal, and what is
    // known of it is what it was as the copy was made.
    let kept = kept.unwrap_or_else(|| Kept { head: J::obj().with("agent", agent).with("session", said("session")).with("title", said("title")), ..Kept::default() });
    kept.told(row, chat, here, find)
}

/// A conversation that began as a copy of another.
struct Copy {
    chat: String,
    path: PathBuf,
    /// Of which, and how: as the first line has it.
    from: J,
}

impl Copy {
    fn kept(&self) -> Option<Kept> {
        Kept::read(&self.path)
    }

    fn how(&self) -> &str {
        self.from.str("as").unwrap_or("fork")
    }
}

/// Every one of `folders`, the one written last first.
fn copies(folders: &[PathBuf]) -> Vec<Copy> {
    let copy = |(chat, path, _): (String, PathBuf, SystemTime)| {
        let from = journal::head(&path)?.get("from").filter(|from| matches!(from, J::Obj(_)))?.clone();
        Some(Copy { chat, path, from })
    };
    journal::all(folders).into_iter().filter_map(copy).collect()
}

/// What the journal of a chat tells of it now.
#[derive(Default)]
struct Kept {
    path: PathBuf,
    head: J,
    /// The first that its person said in it: of a copy, since it began.
    said: Option<String>,
    /// When it was written last, in milliseconds since 1970.
    used: u64,
}

impl Kept {
    fn read(path: &Path) -> Option<Kept> {
        let written = std::fs::metadata(path).and_then(|meta| meta.modified()).ok()?;
        let mut head = J::obj();
        let mut said: Vec<(String, String)> = Vec::new();
        let words = |text: &str| J::parse(text).and_then(|item| conversations::titled(item.str("text")?)).unwrap_or_default();
        journal::walk(path, |line, text| {
            match line {
                Line::Head(change) => change.members().iter().for_each(|(key, value)| head.set(key, value.clone())),
                Line::Item { id, kind, .. } => match kind.as_str() {
                    // What stands over this was said in the other.
                    "note" if began_at(&id) => said.clear(),
                    "gone" => said.retain(|(of, _)| *of != id),
                    "user" => match said.iter_mut().find(|(of, _)| *of == id) {
                        Some((_, was)) => *was = words(text),
                        None => said.push((id, words(text))),
                    },
                    _ => {}
                },
            }
            true
        })
        .ok()?;
        let used = written.duration_since(UNIX_EPOCH).map_or(0, |at| at.as_millis() as u64);
        Some(Kept { path: path.to_owned(), head, said: said.into_iter().next().map(|(_, words)| words), used })
    }

    fn says(&self, key: &str) -> &str {
        self.head.str(key).unwrap_or_default()
    }

    fn held(&self) -> bool {
        !self.path.as_os_str().is_empty() && journal::held_at(&self.path)
    }

    /// What it is called, as its chat knows.
    fn name(&self) -> Option<String> {
        let said = self.said.as_deref().filter(|said| !said.is_empty());
        match self.says("title") {
            // One of before that had no other name.
            SIDE => said.map(aside).or_else(|| Some(SIDE.to_owned())),
            "" => said.map(str::to_owned),
            title => Some(title.to_owned()),
        }
    }

    /// `row` with what is known of it: its name, which one it is for whoever
    /// opens it again (`resume AGENT SESSION`), and the Terminal that has it.
    fn told(&self, mut row: J, chat: &str, here: &Here, find: Find) -> J {
        let (agent, session) = (self.says("agent"), self.says("session"));
        let id = Some(session).filter(|id| !id.is_empty() && conversations::look::by_command(agent)).or_else(|| Some(chat).filter(|chat| conversations::can_be(agent, chat) && !conversations::look::by_command(agent)));
        let terminal = here.terminal(agent, chat).or_else(|| here.terminal(agent, id?));
        // Its agent knows what became of it since it was a chat here.
        let found = id.and_then(|id| find(agent, id));
        let (since, running) = found.as_ref().map_or((false, false), |found| (self.used == 0 || found.used > self.used + 60_000, found.running));
        let theirs = found.as_ref().map(|found| found.title.clone());
        let name = if since { theirs.or_else(|| self.name()) } else { self.name().or(theirs) };
        row.set("agent", agent);
        if let Some(name) = name {
            row.set("name", name);
        }
        let folder = found.as_ref().map(|found| found.folder.as_str()).filter(|_| since).unwrap_or(self.says("folder"));
        let through = found.as_ref().map(|found| found.profile.as_str()).filter(|profile| !profile.is_empty()).unwrap_or(self.says("through"));
        for (key, value) in [("folder", folder), ("profile", through), ("branch", self.head.get("from").and_then(|from| from.str("branch")).unwrap_or_default())] {
            if !value.is_empty() {
                row.set(key, value);
            }
        }
        if let Some(terminal) = terminal {
            row.set("terminal", f64::from(terminal));
        }
        let used = self.used.max(found.as_ref().map_or(0, |found| found.used));
        if used > 0 {
            row.set("when", used as f64);
        }
        let open = terminal.is_some() || running || self.held();
        if !open {
            row.set("ended", true);
        }
        match id {
            // Its agent has it no more: there is nothing to open.
            _ if !open && found.is_none() => row.set("gone", true),
            Some(id) => row.set("session", id),
            None => {}
        }
        row
    }
}

#[cfg(test)]
mod tests;

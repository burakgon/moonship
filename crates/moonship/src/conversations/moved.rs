//! Conversations that go on in another folder than the one they were begun in
//! (0.50), as one without a project does once it has one (`core::turn`). Claude
//! Code and Codex keep the folder a conversation was begun in, and a copy that
//! goes on elsewhere has nothing of its own on the disk before something is said
//! in it. So that each is listed once, where it goes on, a small file beside the
//! chats of this computer says which folder that is, and which conversations it
//! was before: those are listed no more. Nothing that was said is in it, and
//! where it goes back the file does, too.
//!
//! `<state>/chats/moved/<agent>-<id>.json`, or `<chat>.json` of a chat: in the
//! person's state folder, as what a chat leaves for the next (`chat::unsent`),
//! since the Core, a chat and what starts an agent in a Terminal all need it.
use super::{Conversation, claude};
use crate::agents::Agent;
use crate::chat::js::J;
use crate::chat::journal;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Moved {
    /// As `chatAgents` names it.
    pub agent: String,
    /// What its agent calls it now: empty while it has no name for it, as of a
    /// chat in which nothing was said since.
    pub id: String,
    /// What it was before, the last one last.
    pub of: Vec<String>,
    pub folder: String,
    /// The chat it is, where it is one.
    pub chat: String,
    /// The folder it worked in before, and until when, in milliseconds since
    /// 1970: of one in a Terminal, whose turns say so (`chat::host::files`).
    pub stood: Option<(String, u64)>,
}

/// The folder of these files, in each folder of chats.
const PLACE: &str = "moved";
/// The most of them that are kept, the newest.
const MOST: usize = 2000;

impl Moved {
    pub fn read(told: &J) -> Option<Self> {
        let word = |key: &str| told.str(key).unwrap_or_default().to_owned();
        let of = told.arr("of").iter().filter_map(|one| one.as_str().map(str::to_owned)).collect();
        let stood = told.str("from").filter(|from| !from.is_empty()).zip(told.num("at")).map(|(from, at)| (from.to_owned(), at as u64));
        let moved = Self { agent: word("agent"), id: word("id"), of, folder: word("folder"), chat: word("chat"), stood };
        (!moved.agent.is_empty() && moved.folder.starts_with('/')).then_some(moved)
    }

    pub fn json(&self) -> J {
        let told = J::obj()
            .with("version", 1u64)
            .with("agent", self.agent.as_str())
            .with("id", self.id.as_str())
            .with("of", J::Arr(self.of.iter().map(J::from).collect()))
            .with("folder", self.folder.as_str())
            .with("chat", self.chat.as_str());
        match &self.stood {
            Some((from, at)) => told.with("from", from.as_str()).with("at", *at),
            None => told,
        }
    }

    /// The file's name: a chat has one, whatever its agent calls it.
    fn name(&self) -> Option<String> {
        let name = if self.chat.is_empty() { format!("{}-{}", self.agent, self.id) } else { self.chat.clone() };
        let plain = name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte));
        (plain && !name.ends_with('-') && name.len() <= 160).then(|| format!("{name}.json"))
    }

    fn is(&self, agent: &str, id: &str) -> bool {
        self.agent == agent && !id.is_empty() && (self.id == id || self.of.iter().any(|of| of == id))
    }
}

fn place() -> Option<PathBuf> {
    Some(crate::chat::state_folder()?.join("chats").join(PLACE))
}

/// All that are kept in the folders `places`, each with its file, the newest
/// last: what is told of one later counts.
fn all_in(places: &[PathBuf]) -> Vec<(PathBuf, Moved)> {
    let files = places.iter().filter_map(|place| std::fs::read_dir(place).ok()).flatten().flatten();
    let mut all: Vec<(SystemTime, PathBuf, Moved)> = files
        .filter(|file| file.path().extension().is_some_and(|ending| ending == "json"))
        .filter_map(|file| {
            let told = J::parse(&std::fs::read_to_string(file.path()).ok()?)?;
            Some((file.metadata().and_then(|meta| meta.modified()).unwrap_or(SystemTime::UNIX_EPOCH), file.path(), Moved::read(&told)?))
        })
        .collect();
    all.sort_by_key(|(at, ..)| *at);
    all.into_iter().map(|(_, path, moved)| (path, moved)).collect()
}

fn all() -> Vec<Moved> {
    all_in(place().as_slice()).into_iter().map(|(_, moved)| moved).collect()
}

/// Keeps that it goes on there.
pub fn note(moved: &Moved) {
    let Some((place, name)) = place().zip(moved.name()) else { return };
    if let Err(e) = crate::restore::write(&place.join(name), moved.json().text().as_bytes()) {
        eprintln!("moonship: it is not kept where a conversation goes on: {e}");
    }
}

/// The conversation `id` of `agent`, which was `copy` meanwhile, goes on in
/// `folder` again, where it was before; the copy is none any more.
pub fn back(agent: &str, id: &str, copy: &str, folder: &str) {
    let of = Some(copy).filter(|copy| !copy.is_empty() && *copy != id);
    if let Some((place, name)) = of.and_then(|copy| place().zip(Moved { agent: agent.into(), id: copy.into(), ..Moved::default() }.name())) {
        let _ = std::fs::remove_file(place.join(name));
    }
    note(&Moved { agent: agent.into(), id: id.into(), of: of.map(str::to_owned).into_iter().collect(), folder: folder.into(), ..Moved::default() });
}

/// The chat `chat` works where its agent says.
pub fn forget_chat(chat: &str) {
    if let Some((place, name)) = place().zip(Moved { chat: chat.into(), ..Moved::default() }.name()) {
        let _ = std::fs::remove_file(place.join(name));
    }
}

/// Whether the chat `chat` is one that went on in another folder.
pub fn is_kept(chat: &str) -> bool {
    place().zip(Moved { chat: chat.into(), ..Moved::default() }.name()).is_some_and(|(place, name)| place.join(name).is_file())
}

/// Lets go of the oldest, where they are too many.
pub fn sweep() {
    let all = all_in(place().as_slice());
    for (path, _) in &all[..all.len().saturating_sub(MOST)] {
        let _ = std::fs::remove_file(path);
    }
}

fn of(agent: &str, id: &str) -> Option<Moved> {
    all().into_iter().rev().find(|moved| moved.agent == agent && moved.id == id)
}

/// The one in a Terminal that `agent` calls `id`.
fn there(agent: &str, id: &str) -> Option<Moved> {
    let name = Moved { agent: agent.into(), id: id.into(), ..Moved::default() }.name()?;
    Moved::read(&J::parse(&std::fs::read_to_string(place()?.join(name)).ok()?)?)
}

/// What the conversation `id` of `agent` was before it went on where it is:
/// what was left to be sent by those names is its own.
pub fn before(agent: &str, id: &str) -> Vec<String> {
    there(agent, id).or_else(|| of(agent, id)).map(|moved| moved.of).unwrap_or_default()
}

/// The same of all it was, one after the other, of a conversation or a chat.
pub fn was(agent: &str, id: &str) -> Vec<String> {
    past(agent, id).into_iter().flat_map(|(_, moved)| moved.of).collect()
}

/// Lets go of what is kept of where it went on: it is deleted.
pub fn forget(agent: &str, id: &str) {
    for (path, _) in past(agent, id) {
        let _ = std::fs::remove_file(path);
    }
}

/// What is kept of the conversation or the chat `id` of `agent` and of each
/// that it was, once each.
fn past(agent: &str, id: &str) -> Vec<(PathBuf, Moved)> {
    let (mut all, mut next, mut past) = (all_in(place().as_slice()), vec![id.to_owned()], Vec::new());
    while let Some(id) = next.pop() {
        let (its, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|(_, moved)| moved.agent == agent && !id.is_empty() && (moved.id == id || moved.chat == id));
        next.extend(its.iter().flat_map(|(_, moved)| moved.of.iter().cloned()));
        past.extend(its);
        all = others;
    }
    past
}

/// The conversation in a Terminal that `agent` calls `id` was this one last.
pub fn copied_from(agent: &str, id: &str) -> Option<String> {
    there(agent, id)?.of.pop()
}

/// The folder that the conversation `id` of `agent` in a Terminal worked in
/// before, and until when (milliseconds since 1970).
pub fn stood(agent: &str, id: &str) -> Option<(String, u64)> {
    there(agent, id)?.stood
}

/// What the conversation `id` of `agent` is by now, where it went on as another
/// one: of a chat that has no name yet, the chat.
pub fn now(agent: &str, id: &str) -> Option<String> {
    let all = all();
    let next = |id: &str| {
        let moved = all.iter().rev().find(|moved| moved.agent == agent && moved.of.iter().any(|of| of == id))?;
        Some(if moved.id.is_empty() { &moved.chat } else { &moved.id }.clone()).filter(|now| !now.is_empty() && now != id)
    };
    std::iter::successors(next(id), |now| next(now)).take(MOST).last()
}

/// Has `all` have each once, where it goes on, by the name it has now: one
/// whose agent has nothing of it under that yet is told as it was before, and a
/// chat that has none yet as the chat it is.
pub(super) fn join(all: &mut Vec<Conversation>, chats: &[PathBuf]) {
    let places: Vec<PathBuf> = chats.iter().map(|chats| chats.join(PLACE)).collect();
    for (_, moved) in all_in(&places) {
        join_one(all, &moved, |chat| journal::find(chats, chat));
    }
}

fn join_one(all: &mut Vec<Conversation>, moved: &Moved, journal: impl Fn(&str) -> Option<PathBuf>) {
    let its = |c: &Conversation| moved.is(c.agent, &c.id);
    let of_chat = |c: &Conversation| !moved.chat.is_empty() && c.journal.as_deref().and_then(Path::file_stem).is_some_and(|name| name == moved.chat.as_str());
    let now = |c: &Conversation| c.agent == moved.agent && (c.id == moved.id || of_chat(c));
    let newest = || all.iter().enumerate().filter(|(_, c)| its(c)).max_by_key(|(_, c)| c.used).map(|(at, _)| at);
    let Some(shown) = all.iter().position(now).or_else(newest) else { return };
    let one = &mut all[shown];
    if now(one) {
    } else if !moved.id.is_empty() {
        moved.id.clone_into(&mut one.id);
    } else if let Some(journal) = Some(&moved.chat).filter(|chat| !chat.is_empty()).and_then(|chat| journal(chat)) {
        moved.chat.clone_into(&mut one.id);
        (one.journal, one.file) = (Some(journal), PathBuf::new());
    }
    moved.folder.clone_into(&mut one.folder);
    // Another account may have one by that name, which went nowhere.
    let (profile, mut at) = (one.profile.clone(), 0);
    all.retain(|c| {
        at += 1;
        at - 1 == shown || !its(c) || c.profile != profile
    });
}

/// The one its agent has nothing of under `id` yet, as `find` tells it of what
/// it was before; or with the folder it goes on in.
pub(super) fn find(agent: &str, id: &str, find: impl Fn(&str) -> Option<Conversation>) -> Option<Conversation> {
    let moved = of(agent, id);
    let found = find(id).or_else(|| moved.as_ref()?.of.iter().rev().find_map(|before| find(before)))?;
    Some(match moved {
        Some(moved) => Conversation { id: id.to_owned(), folder: moved.folder, ..found },
        None => found,
    })
}

/// Whether the conversation `id` of `agent` went on in `folder` from another.
pub fn goes_on_in(agent: &str, id: &str, folder: &str) -> bool {
    of(agent, id).is_some_and(|moved| crate::chat::same_folder(&moved.folder, folder))
}

/// [`goes_on_in`] for one in a Terminal, by its own file alone.
pub fn is_in(agent: &str, id: &str, folder: &str) -> bool {
    there(agent, id).is_some_and(|moved| crate::chat::same_folder(&moved.folder, folder))
}

/// Has the words `args` open a conversation of `agent` again in `folder` as one
/// that went on there takes it: Claude Code, which keeps what it has in `home`,
/// by a copy of all of it ([`copies`]), and Codex told that this is the folder,
/// or it would ask in which of the two it is to work.
pub fn resumed(agent: Agent, args: &mut Vec<String>, home: Option<&Path>, folder: &str) {
    let [how, id, rest @ ..] = &args[..] else { return };
    match (agent, how.as_str()) {
        (Agent::Claude, "--resume") if !rest.iter().any(|word| word == "--fork-session") => {
            let Some((from, new)) = copies(home, id, folder) else { return };
            args.splice(..2, crate::chat::claude_copies(&from, &new).map(str::to_owned));
        }
        (Agent::Codex, "resume") if !rest.iter().any(|word| word.starts_with("-C") || word.starts_with("--cd")) && goes_on_in("codex", id, folder) => args.extend(["-C".to_owned(), folder.to_owned()]),
        _ => {}
    }
}

/// By which conversation of Claude Code's, kept in `home`, and under which new
/// name the conversation `id` goes on in `folder`: where it went there and its
/// record is one of another folder still, it begins there as a copy of all of
/// it. Else none.
pub fn copies(home: Option<&Path>, id: &str, folder: &str) -> Option<(String, String)> {
    let moved = of("claude", id).filter(|moved| crate::chat::same_folder(&moved.folder, folder))?;
    let kept = |id: &str| crate::chat::claude_record(home?, id);
    match kept(id) {
        Some(path) if claude::begun_in(&path, folder) => None,
        Some(_) => {
            let new = crate::chat::new_session();
            note(&Moved { id: new.clone(), of: vec![id.to_owned()], chat: String::new(), ..moved });
            Some((id.to_owned(), new))
        }
        // It was to be copied with the first message, and none came.
        None => moved.of.iter().rev().find(|before| kept(before).is_some()).map(|before| (before.clone(), id.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(agent: &'static str, id: &str, folder: &str, used: u64) -> Conversation {
        Conversation { agent, id: id.into(), title: id.into(), folder: folder.into(), used, branch: String::new(), running: false, profile: String::new(), file: PathBuf::from(format!("/r/{id}.jsonl")), journal: None }
    }

    fn moved(agent: &str, id: &str, of: &[&str]) -> Moved {
        Moved { agent: agent.into(), id: id.into(), of: of.iter().map(|id| (*id).to_owned()).collect(), folder: "/home/dev/orbit".into(), ..Moved::default() }
    }

    fn shown(all: &[Conversation]) -> Vec<(&str, &str)> {
        all.iter().map(|c| (c.id.as_str(), c.folder.as_str())).collect()
    }

    #[test]
    fn each_is_told_once_where_it_goes_on() {
        let all = || vec![told("claude", "new", "/home/dev/orbit", 3), told("codex", "other", "/home/dev", 2), told("claude", "old", "/home/dev", 1)];
        // The copy has a record of its own: what it was is told no more.
        let mut one = all();
        join_one(&mut one, &moved("claude", "new", &["old"]), |_| None);
        assert_eq!(shown(&one), [("new", "/home/dev/orbit"), ("other", "/home/dev")]);
        // It has none yet: it is what it was, by its new name.
        let mut one = all();
        join_one(&mut one, &moved("claude", "later", &["old"]), |_| None);
        assert_eq!(shown(&one), [("new", "/home/dev/orbit"), ("other", "/home/dev"), ("later", "/home/dev/orbit")]);
        // The same one, whose agent says where it was begun.
        let mut one = all();
        join_one(&mut one, &moved("codex", "other", &[]), |_| None);
        assert_eq!(shown(&one)[1], ("other", "/home/dev/orbit"));
        // Another account's by the old name is a copy that went nowhere.
        let mut one = [all(), vec![Conversation { profile: "claude@home".into(), ..told("claude", "old", "/home/dev", 4) }]].concat();
        join_one(&mut one, &moved("claude", "new", &["old"]), |_| None);
        assert_eq!(shown(&one), [("new", "/home/dev/orbit"), ("other", "/home/dev"), ("old", "/home/dev")]);
        // Another agent's of that name is none of it, nor is there one to tell
        // of where nothing is kept.
        let mut one = all();
        join_one(&mut one, &moved("pi", "new", &["old"]), |_| None);
        assert_eq!(one, all());
    }

    #[test]
    fn a_chat_that_has_no_name_yet_hides_what_it_was() {
        let mut all = vec![told("antigravity", "0123", "/home/dev/orbit", 3), told("antigravity", "old", "/home/dev", 1)];
        all[0].journal = Some(PathBuf::from("/chats/aaaa.jsonl"));
        join_one(&mut all, &Moved { chat: "aaaa".into(), ..moved("antigravity", "", &["old"]) }, |_| None);
        assert_eq!(shown(&all), [("0123", "/home/dev/orbit")]);
        // One whose chats are not told from their journals is that chat until
        // it has a name again: it opens as it is.
        let mut all = vec![told("opencode", "ses_1", "/home/dev", 1)];
        join_one(&mut all, &Moved { chat: "bbbb".into(), ..moved("opencode", "", &["ses_1"]) }, |chat| Some(PathBuf::from(format!("/chats/{chat}.jsonl"))));
        assert_eq!((shown(&all), all[0].journal.clone()), (vec![("bbbb", "/home/dev/orbit")], Some(PathBuf::from("/chats/bbbb.jsonl"))));
    }

    /// By the folder the tests have for what is kept beside the chats.
    #[test]
    fn what_is_kept_says_what_one_is_by_now_and_where() {
        let conversation = |id: &str| Some(told("claude", id, "/home/dev", 1)).filter(|c| c.id.starts_with("kept-a"));
        let found = |id: &str| find("claude", id, conversation).map(|c| (c.id, c.folder));
        let is = |id: &str, folder: &str| Some((id.to_owned(), folder.to_owned()));
        assert_eq!((now("claude", "kept-a"), found("kept-a")), (None, is("kept-a", "/home/dev")));
        // The same one in another folder, then a copy of it, which its agent
        // has nothing of before something is said.
        note(&moved("claude", "kept-a", &[]));
        assert_eq!((now("claude", "kept-a"), found("kept-a")), (None, is("kept-a", "/home/dev/orbit")));
        note(&moved("claude", "kept-b", &["kept-a"]));
        assert_eq!((now("claude", "kept-a").as_deref(), found("kept-b")), (Some("kept-b"), is("kept-b", "/home/dev/orbit")));
        assert_eq!((now("codex", "kept-a"), now("claude", "kept-b")), (None, None));
        assert_eq!((before("claude", "kept-b"), before("claude", "kept-c"), stood("claude", "kept-b")), (vec!["kept-a".to_owned()], vec![], None));
        assert_eq!((copied_from("claude", "kept-b").as_deref(), copied_from("claude", "kept-a"), copied_from("claude", "kept-c")), (Some("kept-a"), None, None));
        note(&Moved { stood: Some(("/home/dev".into(), 1_798_395_449_215)), ..moved("claude", "kept-b", &["kept-a"]) });
        assert_eq!(stood("claude", "kept-b"), Some(("/home/dev".into(), 1_798_395_449_215)));
        // Back where it was, the copy is it.
        back("claude", "kept-a", "kept-b", "/home/dev");
        assert_eq!((now("claude", "kept-b").as_deref(), now("claude", "kept-a"), found("kept-a")), (Some("kept-a"), None, is("kept-a", "/home/dev")));
        // A chat is that chat until its agent has a name for it.
        let chat = Moved { chat: "c".repeat(32), ..moved("opencode", "", &["ses_1"]) };
        assert!(!is_kept(&chat.chat));
        note(&chat);
        assert_eq!((now("opencode", "ses_1"), is_kept(&chat.chat)), (Some("c".repeat(32)), true));
        note(&Moved { id: "ses_2".into(), ..chat });
        assert_eq!(now("opencode", "ses_1").as_deref(), Some("ses_2"));
        forget_chat(&"c".repeat(32));
        assert_eq!(now("opencode", "ses_1"), None);
        // Nothing but a name goes into a file's.
        assert_eq!((moved("claude", "../x", &[]).name(), moved("claude", "", &[]).name()), (None, None));
    }
}

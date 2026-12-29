//! A chat begun as a copy of another of this computer, up to the end of a
//! turn (0.29): a fork, in the same workspace or in one of its own, a side
//! question beside it, or another agent continuing it. What was said comes
//! in as it was; the agent makes its own copy of its conversation as the
//! first message is taken, or, for another agent, gets a brief of it with
//! that message.

use super::checkpoint::Repo;
use super::drive::back::Fork;
use super::drive::claude::switches::ALL as SWITCHES;
use super::js::J;
use super::talk::{self, Copied, Talk};
use std::sync::mpsc::{self, Receiver};

mod work;

/// How a chat begins that takes the place of a conversation in a Terminal
/// (`--as`): another agent goes on with it, and it is still the same one.
pub const HERE: &str = "here";

pub struct Copy {
    copied: Copied,
    /// As the head keeps it: `{"chat","at","as","agent","name","session",
    /// "title"?,"branch"?}`, the last three since 0.52: what it is found by
    /// once that chat is closed, and what it was called.
    from: J,
    pub fork: Option<Fork>,
    /// What another agent is told with the first message.
    carry: Option<String>,
    /// Words its field begins with, unsent: told in the hello until the
    /// first message goes.
    pub draft: Option<String>,
    /// What it is called, after the conversation it comes from.
    title: String,
}

impl Copy {
    pub fn side(&self) -> bool {
        self.from.str("as") == Some("side")
    }

    /// The model and the effort chosen in the conversation it comes from,
    /// where the same agent goes on. Its mode is not among them: a new chat
    /// starts in the person's own (rule 7).
    pub fn chosen(&self) -> (Option<String>, Option<String>) {
        if matches!(self.from.str("as"), Some("continue" | HERE)) {
            return (None, None);
        }
        let of = |id: &str| self.copied.head.str(id).filter(|value| !value.is_empty()).map(str::to_owned);
        (of("model"), of("effort"))
    }

    /// Into the head of the new chat.
    pub fn mark(&self, head: &mut J) {
        let here = self.from.str("as") == Some(HERE);
        if here {
            let own = self.copied.head.str("as").or(self.copied.head.str("agent")).unwrap_or_default();
            let last = self.copied.items.last().and_then(|item| item.num("at")).unwrap_or(0.0);
            talk::took_over(head, &self.copied.head, own, last);
        } else {
            head.set("from", self.from.clone());
        }
        if let Some(fork) = &self.fork {
            head.set("fork", fork.json());
        }
        // What was chosen there beside the model goes along, as that does.
        for id in SWITCHES {
            if let Some(chosen) = self.copied.head.get(id).filter(|_| !matches!(self.from.str("as"), Some("continue" | HERE))) {
                head.set(id, chosen.clone());
            }
        }
        if let Some(carry) = &self.carry {
            head.set(talk::CARRY, carry.as_str());
        }
        if let Some(draft) = &self.draft {
            head.set("draft", draft.as_str());
        }
        if !self.title.is_empty() {
            head.set("title", self.title.as_str());
        }
    }

    /// What was said, into the new chat, and a note of where it came from.
    pub fn into(self, talk: &mut Talk) {
        talk.copies(self.copied.items);
        if self.from.str("as") == Some(HERE) {
            let one = |head: &J, profile: &str| J::obj().with("agent", head.str("agent").unwrap_or_default()).with("name", head.str("name").unwrap_or_default()).with("profile", profile);
            let from = one(&self.copied.head, self.copied.head.str("as").or(self.copied.head.str("agent")).unwrap_or_default());
            let to = one(&talk.head, "");
            let id = format!("agent-{}", talk.new_id());
            return talk.import(vec![talk::goes_on_line(&id, &from, &to)]);
        }
        let mut note = J::obj().with("id", format!("from-{}", talk.new_id())).with("kind", "note").with("tone", "plain").with("text", says(&self.from)).with("of", "from");
        // Which one that is, for whoever leads there.
        for (key, told) in [("as", "as"), ("chat", "chat"), ("session", "session"), ("agent", "agent"), ("title", "name"), ("branch", "branch")] {
            if let Some(value) = self.from.str(key).filter(|value| !value.is_empty()) {
                note.set(told, value);
            }
        }
        talk.import(vec![note]);
    }
}

#[cfg(test)]
impl Copy {
    /// A fork of `copied` in the same workspace, as `of` begins one.
    pub fn fork(copied: Copied) -> Copy {
        Copy { copied, from: J::obj().with("as", "fork").with("name", "the agent"), fork: None, carry: None, draft: None, title: String::new() }
    }
}

/// What the note says under which a copy goes on by itself.
fn says(from: &J) -> String {
    let name = from.str("name").unwrap_or("the agent");
    let title = from.str("title").filter(|title| !title.is_empty());
    match (from.str("as"), title, from.str("branch")) {
        (Some("side"), ..) => "A side question: what is said here does not go into the conversation beside it.".to_owned(),
        (Some("continue"), Some(title), _) => format!("Continues “{title}”, a conversation with {name}. What was said there goes along with your first message here."),
        (Some("continue"), None, _) => format!("Continues a conversation with {name}. What was said there goes along with your first message here."),
        (_, Some(title), Some(branch)) => format!("Forked from “{title}” after this answer, into a workspace of its own on branch {branch}, with the files as they were then. What is said here does not go there."),
        (_, None, Some(branch)) => format!("Forked from a conversation with {name} after this answer, into a workspace of its own on branch {branch}, with the files as they were then. What is said here does not go there."),
        (_, Some(title), None) => format!("Forked from “{title}” after this answer. What is said here does not go there."),
        (_, None, None) => format!("Forked from a conversation with {name} after this answer. What is said here does not go there."),
    }
}

/// Tells chat `from`, where it is open on this computer, that chat `chat`
/// began from it, is called otherwise since or `ends`: on a thread of its own,
/// for a chat that answers late, which is over once what is given back is.
pub(super) fn tell(from: &str, chat: &str, ends: bool) -> Option<Receiver<()>> {
    if cfg!(test) {
        return None;
    }
    let (told, hears) = mpsc::channel();
    let (from, chat) = (from.to_owned(), chat.to_owned());
    let tells = std::thread::Builder::new().name("continued".into()).spawn(move || {
        if let Ok(mut line) = super::connect_beside(&from) {
            let mut says = J::obj().with("do", "continued").with("chat", chat);
            if ends {
                says.set("ends", true);
            }
            let _ = line.ask(says);
        }
        let _ = told.send(());
    });
    tells.ok().map(|_| hears)
}

/// The copy of chat `from` up to item `at` a new chat with `agent` begins
/// as: `chat` is the new chat's id. A fork into a workspace of its own makes
/// the workspace and moves `folder` there.
pub fn of(from: &str, at: &str, kind: Option<&str>, agent: &str, chat: &str, folder: &mut String) -> Result<Option<Copy>, String> {
    let (copied, there) = match talk::up_to(from, at) {
        // One that goes on in a Terminal is kept by its agent alone: the
        // program that reads it there tells what it was.
        Err(why) => (read_there(from, at).unwrap_or(Err(why))?, true),
        kept => (kept?, false),
    };
    let theirs = copied.head.str("agent").unwrap_or_default().to_owned();
    let name = copied.head.str("name").unwrap_or(&theirs).to_owned();
    let kind = kind.unwrap_or("fork");
    if !matches!(kind, "continue" | HERE) && theirs != agent {
        return Err("A fork goes on with the same agent: continue with another agent instead.".into());
    }
    let fork = match (kind, agent) {
        // Of a file that ends there, kept for it now: the conversation may
        // go on before Pi begins.
        ("side" | "fork" | "own", "pi") => Some(super::drive::pi::copy::keep(&copied, chat)?),
        _ => fork_of(&copied, kind, agent, &name, None)?,
    };
    let place = copied.head.str("folder").unwrap_or(folder.as_str()).to_owned();
    let carry = matches!(kind, "continue" | HERE).then(|| super::brief::brief(&super::brief::Of { name: &name, folder: &place, agent: &theirs, session: session_of(&copied) }, &copied.items));
    let mut record = J::obj().with("chat", from).with("at", at).with("as", kind).with("agent", theirs.as_str()).with("name", name.as_str()).with("session", session_of(&copied));
    let was = called(&copied);
    if let Some(was) = &was {
        record.set("title", was.as_str());
    }
    if kind == "own" {
        // The files of what is said in a Terminal are kept by the agent's
        // own name of the conversation.
        let kept = if there { super::kept::name(&theirs, copied.head.str("session").unwrap_or_default()).unwrap_or_default() } else { from.to_owned() };
        let (made, named) = own_workspace(&kept, &copied, &place, chat).inspect_err(|_| super::drive::pi::copy::made(chat))?;
        *folder = made;
        record.set("branch", named);
    } else if !place.is_empty() && std::path::Path::new(&place).is_dir() {
        // The same workspace as the conversation it comes from.
        *folder = place;
    }
    // Its row tells it from the conversation it comes from.
    let title = match (kind, was) {
        (HERE, _) => copied.head.str("title").unwrap_or_default().to_owned(),
        ("side", _) => super::kin::SIDE.to_owned(),
        ("continue", Some(was)) => format!("Continued: {was}"),
        ("continue", None) => format!("Continued from {name}"),
        (_, Some(was)) => format!("Fork of {}", was.strip_prefix("Fork of ").unwrap_or(&was)),
        (_, None) => format!("Fork of a conversation with {name}"),
    };
    let title: String = title.chars().take(120).collect();
    Ok(Some(Copy { copied, from: record, fork, carry, draft: None, title }))
}

/// What the conversation is called of which this is a copy: as it is named, or
/// by the first that was said in the one its last answer is of.
fn called(copied: &Copied) -> Option<String> {
    let begun = copied.items.iter().rposition(talk::begins).map_or(0, |at| at + 1);
    let first = || copied.items[begun..].iter().filter(|i| i.str("kind") == Some("user")).find_map(|i| crate::conversations::titled(i.str("text")?));
    copied.head.str("title").map(str::to_owned).or_else(first)
}

/// The name its agent has for that conversation: gone back in, and with no
/// message since, the one it is a copy of.
fn session_of(copied: &Copied) -> &str {
    copied.head.str("session").filter(|session| !session.is_empty()).or(copied.within.as_deref()).unwrap_or_default()
}

/// The copy of chat `from` up to item `at` where that chat is a conversation
/// that goes on in a Terminal, told by the program that reads it there, in
/// parts (`{"do":"copy"}`): the one that runs, or one begun for it where
/// that ended meanwhile. None where there is none, or one of before that
/// cannot.
fn read_there(from: &str, at: &str) -> Option<Result<Copied, String>> {
    if cfg!(test) {
        return None;
    }
    let mut line = super::read_in(from).ok().filter(|line| line.state.flag("follows"))?;
    let mut items = Vec::new();
    loop {
        match line.ask(J::obj().with("do", "copy").with("at", at).with("from", items.len() as f64)) {
            Ok(part) => {
                items.extend(part.arr("items").iter().cloned());
                match part.get("copy") {
                    Some(rest) => return Some(Copied::of(rest, items).ok_or_else(|| "That conversation could not be read.".to_owned())),
                    None if part.arr("items").is_empty() => return Some(Err("That conversation could not be read.".into())),
                    None => {}
                }
            }
            Err(why) if why.contains("does not know") => return None,
            Err(why) => return Some(Err(why)),
        }
    }
}

/// Whether a chat can begin as `copied`, as `of` begins one with the same
/// agent: asked before its tab opens, so that one that cannot is refused
/// where it was asked (`{"do":"fork-check"}`, 0.29). `home` is where the
/// agent keeps its records there, where that may be another account's.
pub fn check(copied: &Copied, kind: Option<&str>, home: Option<&std::path::Path>) -> Result<(), String> {
    let agent = copied.head.str("agent").unwrap_or_default().to_owned();
    let name = copied.head.str("name").unwrap_or(&agent).to_owned();
    fork_of(copied, kind.unwrap_or("fork"), &agent, &name, home).map(|_| ())
}

/// Where `agent` goes on from for a copy of `copied` of kind `kind`: none
/// for another agent, which gets a brief.
fn fork_of(copied: &Copied, kind: &str, agent: &str, name: &str, home: Option<&std::path::Path>) -> Result<Option<Fork>, String> {
    let session = copied.head.str("session").unwrap_or_default().to_owned();
    match (kind, agent) {
        ("continue" | HERE, _) => Ok(None),
        (_, "claude") => claude_fork(copied, |head, sessions, next| super::drive::back::claude_copy(home, head, sessions, next)).map(Some),
        (_, "codex") => {
            // The conversation the answer's turn was told in, which has it
            // whatever began since. After a going back, until the next
            // message, the one its copy comes from: whole, with that turn.
            let from = match (&copied.within, Fork::of(copied.head.get("fork"))) {
                (Some(within), _) => within.clone(),
                (None, Some(fork)) if session.is_empty() => fork.from,
                _ => session,
            };
            if from.is_empty() {
                return Err("That conversation has not begun at Codex yet.".into());
            }
            let turn = copied.turn.strip_prefix("t-").ok_or("Codex has no record of that turn.")?.to_owned();
            Ok(Some(Fork { from, at: Some(turn), whole: false }))
        }
        (_, "pi") => super::drive::pi::copy::place(copied).map(Some),
        _ => Err(format!("{name} cannot fork a conversation.")),
    }
}

/// Where Claude Code goes on from for a copy of `copied`: after the answer
/// it ends with, found by `find` (`back::claude_copy`) above the record of
/// the message after it. A message typed in the agent's Terminal, or a turn
/// begun there, is named by that record (`u-`, `t-`); where the next is
/// named by nothing, it is not known which answer comes before it.
fn claude_fork(copied: &Copied, find: impl Fn(&J, &[String], Option<&str>) -> Result<Fork, String>) -> Result<Fork, String> {
    let next = match (&copied.next, &copied.after) {
        (Some(key), _) => Some(super::drive::claude::uuid_of(key)),
        (None, Some(id)) => {
            let record = id.strip_prefix("u-").or_else(|| id.strip_prefix("t-")).filter(|uuid| crate::resume::uuid(uuid));
            Some(record.ok_or(super::drive::back::NO_ANSWER)?.to_ascii_lowercase())
        }
        (None, None) => None,
    };
    find(&copied.head, &copied.sessions, next.as_deref())
}

const NO_FILES: &str = "That turn has no checkpoint of its files.";

/// A workspace of its own for a fork of the conversation whose checkpoints
/// are kept as `from`: a work tree on a new branch at the commit of the end
/// of its turn, with its files as the checkpoint kept them then; one of each
/// repository where the project has several. Its folder and branch.
fn own_workspace(from: &str, copied: &Copied, place: &str, chat: &str) -> Result<(String, String), String> {
    let turn = copied.items.iter().find(|i| i.str("id") == Some(copied.turn.as_str())).ok_or("That turn is not kept.")?;
    let label = format!("fork-{}", chat.get(..8).unwrap_or(chat));
    let (inside, branch) = match turn.get(talk::CHECKPOINT).map(|checkpoint| work::make(from, checkpoint, place, &label)).transpose()?.flatten() {
        Some(made) => made,
        None => {
            let repo = Repo::of(std::path::Path::new(place)).ok_or("That conversation's folder is not in a Git repository.")?;
            let checkpoint = turn.get(talk::CHECKPOINT).ok_or(NO_FILES)?;
            let tree = checkpoint.str("after").ok_or(NO_FILES)?;
            let head = checkpoint.str("then").ok_or("The repository had no commit at that turn, so a branch cannot begin there.")?;
            let target = repo.own_place(&label)?;
            let branch = format!("ms/{label}");
            (repo.branch_at(from, &target, &branch, head, tree)?, branch)
        }
    };
    // As a folder is named everywhere else: with no slash at its end.
    let inside: std::path::PathBuf = inside.components().collect();
    std::env::set_current_dir(&inside).map_err(|e| format!("The new workspace could not be opened ({e})."))?;
    Ok((inside.display().to_string(), branch))
}

#[cfg(test)]
mod tests {
    use super::super::drive::back;
    use super::super::drive::claude::uuid_of;
    use super::*;

    const BEFORE: &str = "ff23b1e0-d7dd-4d69-8522-9e47431abb38";
    const COPY: &str = "306505f1-ed48-4685-bd9d-5cff75e4f1e3";
    const TYPED: &str = "cb5146a0-4882-4553-91cf-7b5b38d4dbd0";

    /// A transcript as Claude Code writes one: a message of the person, an
    /// answer with a tool, its result, the answer's last words; lines that
    /// are no record between them.
    fn transcript(session: &str, turns: &[(&str, &str)]) -> Vec<u8> {
        let mut lines = vec![format!(r#"{{"type":"permission-mode","sessionId":"{session}"}}"#)];
        let mut parent: Option<String> = None;
        for (message, end) in turns {
            let record = |kind: &str, uuid: &str, parent: &Option<String>| {
                let parent = parent.as_ref().map_or("null".to_owned(), |p| format!("\"{p}\""));
                format!(r#"{{"type":"{kind}","uuid":"{uuid}","parentUuid":{parent},"sessionId":"{session}","message":{{"content":[]}}}}"#)
            };
            lines.push(r#"{"type":"file-history-snapshot","snapshot":{}}"#.to_owned());
            lines.push(record("user", message, &parent));
            let (tool, result) = (format!("{end}-tool"), format!("{end}-result"));
            lines.push(record("assistant", &tool, &Some((*message).to_owned())));
            lines.push(record("user", &result, &Some(tool)));
            lines.push(record("assistant", end, &Some(result)));
            lines.push(format!(r#"{{"type":"system","uuid":"{end}-system","parentUuid":"{end}","sessionId":"{session}"}}"#));
            parent = Some(format!("{end}-system"));
        }
        lines.join("\n").into_bytes()
    }

    fn find<'a>(transcripts: &'a [(&'a str, Vec<u8>)]) -> impl Fn(&J, &[String], Option<&str>) -> Result<Fork, String> + 'a {
        move |head: &J, sessions: &[String], next: Option<&str>| back::copy_in(head, sessions, next, &|session| transcripts.iter().find(|(s, _)| *s == session).map(|(_, bytes)| back::parse(bytes)))
    }

    /// Three turns, the last two gone back from with the files: the
    /// journal names a copy of the conversation that is not made until
    /// the next message, as Moonship writes it.
    fn went_back() -> Vec<u8> {
        let lines = [
            format!(r#"{{"chat":"9589f30a032635c2f587d6c0f2866404","agent":"claude","name":"Claude Code","folder":"/tmp/orbit","session":"{BEFORE}","version":"0.29.0","created":1}}"#),
            r#"{"id":"i1","kind":"user","at":1,"text":"write notes/a.txt: one","files":[],"key":"w1-27","state":"sent"}"#.to_owned(),
            r#"{"id":"i2","kind":"turn","at":2,"began":1,"end":"done","ms":5,"checkpoint":{"before":"aa","head":"hh","after":"bb","then":"hh"}}"#.to_owned(),
            r#"{"id":"msg_1.0","kind":"text","at":3,"turn":"i2","text":"Done."}"#.to_owned(),
            r#"{"begun":"yes"}"#.to_owned(),
            r#"{"id":"i3","kind":"user","at":4,"text":"edit notes/a.txt","files":[],"key":"w1-28","state":"sent"}"#.to_owned(),
            r#"{"id":"i4","kind":"turn","at":5,"began":2,"end":"done","ms":5,"checkpoint":{"before":"bb","head":"hh","after":"cc","then":"hh"}}"#.to_owned(),
            r#"{"id":"msg_2.0","kind":"text","at":6,"turn":"i4","text":"Done."}"#.to_owned(),
            r#"{"id":"i5","kind":"user","at":7,"text":"write notes/b.txt: bee","files":[],"key":"w1-29","state":"sent"}"#.to_owned(),
            r#"{"id":"i6","kind":"turn","at":8,"began":3,"end":"done","ms":5,"checkpoint":{"before":"cc","head":"hh","after":"dd","then":"hh"}}"#.to_owned(),
            r#"{"id":"msg_3.0","kind":"text","at":9,"turn":"i6","text":"Done."}"#.to_owned(),
            r#"{"id":"i5","kind":"gone"}"#.to_owned(),
            r#"{"id":"i6","kind":"gone"}"#.to_owned(),
            r#"{"id":"msg_3.0","kind":"gone"}"#.to_owned(),
            r#"{"id":"back-i7","kind":"note","at":10,"tone":"plain","text":"Went back to before “write notes/b.txt: bee”. The files were taken back too.","action":{"id":"undo","name":"Undo"}}"#.to_owned(),
            format!(r#"{{"rewound":{{"message":"i5","note":"back-i7","items":[],"was":{{"session":"{BEFORE}","begun":"yes","fork":null}},"files":"dd","to":"cc"}}}}"#),
            format!(r#"{{"session":"{COPY}"}}"#),
            r#"{"begun":"no"}"#.to_owned(),
            format!(r#"{{"fork":{{"from":"{BEFORE}","at":"a4"}}}}"#),
        ];
        lines.join("\n").into_bytes()
    }

    #[test]
    fn a_fork_after_a_going_back_goes_on_from_the_answer_in_the_conversation_before_where_the_copy_is_not_made_yet() {
        let before = transcript(BEFORE, &[(&uuid_of("w1-27"), "a2"), (&uuid_of("w1-28"), "a4"), (&uuid_of("w1-29"), "a6")]);
        let transcripts = [(BEFORE, before)];
        let journal = went_back();
        // An earlier answer: the one above the message after it.
        let copied = talk::copied(&journal, "msg_1.0").unwrap();
        assert_eq!(claude_fork(&copied, find(&transcripts)), Ok(Fork { from: BEFORE.into(), at: Some("a2".into()), whole: false }));
        // The last one left: where the copy not made yet is cut, not the
        // last answer of the transcript, which was gone back from. Undo is
        // that chat's alone.
        let copied = talk::copied(&journal, "msg_2.0").unwrap();
        assert!(!copied.items.iter().any(|item| item.str("kind") == Some("note")), "{:?}", copied.items);
        assert_eq!(claude_fork(&copied, find(&transcripts)), Ok(Fork { from: BEFORE.into(), at: Some("a4".into()), whole: false }));
        // Where no transcript has the message after it, none is guessed.
        let copied = talk::copied(&journal, "msg_1.0").unwrap();
        assert_eq!(claude_fork(&copied, find(&[])), Err(back::NO_ANSWER.to_owned()));
    }

    /// Gone back in, and then another conversation begun before a message
    /// went, as New Conversation does and `/clear` in the Terminal: the record
    /// of the one before has the third turn still, and the chat shows none.
    #[test]
    fn a_fork_from_above_a_new_conversation_has_nothing_of_what_was_gone_back_from() {
        let another = "0b7f2c1e-54a8-4e0a-9f59-6d1c5a0f7b11";
        let ours = String::from_utf8(went_back()).unwrap() + &format!(
            r#"
{{"session":"{another}"}}
{{"begun":"no"}}
{{"fork":null}}
{{"id":"note-1-abc","kind":"note","at":11,"tone":"plain","text":"{}"}}"#,
            talk::anew("Claude Code")
        );
        let typed = |line: String| line.replace("\"i5\"", &format!("\"u-{TYPED}\"")).replace("\"i6\"", &format!("\"t-{TYPED}\"")).replace(r#""key":"w1-29","#, "");
        let theirs = typed(ours.split(r#"{"rewound""#).next().unwrap().to_owned()) + &format!(
            r#"{{"id":"note-{another}","kind":"note","at":11,"tone":"plain","text":"{}"}}
{{"session":"{another}"}}"#,
            talk::BEGAN
        );
        for (journal, third) in [(ours, uuid_of("w1-29")), (theirs, TYPED.to_owned())] {
            let before = transcript(BEFORE, &[(&uuid_of("w1-27"), "a2"), (&uuid_of("w1-28"), "a4"), (&third, "a6")]);
            let transcripts = [(BEFORE, before)];
            for (at, end) in [("msg_1.0", "a2"), ("msg_2.0", "a4")] {
                let copied = talk::copied(journal.as_bytes(), at).unwrap();
                assert_eq!(claude_fork(&copied, find(&transcripts)), Ok(Fork { from: BEFORE.into(), at: Some(end.into()), whole: false }), "{at} of {journal}");
            }
        }
    }

    /// New Conversation began another one after the second answer, and a
    /// message went in it: each answer is forked from the one it is in.
    #[test]
    fn an_answer_from_before_a_new_conversation_is_forked_without_the_line_under_which_that_began() {
        let line = |id: &str, at: u32| format!(r#"{{"id":"{id}","kind":"user","at":{at},"text":"{id}","files":[],"key":"k-{id}","state":"sent"}}"#);
        let turn = |id: &str, at: u32| format!(r#"{{"id":"{id}","kind":"turn","at":{at},"began":{at},"end":"done","ms":5}}"#);
        let journal = [
            format!(r#"{{"chat":"9589f30a032635c2f587d6c0f2866404","agent":"claude","name":"Claude Code","folder":"/tmp/orbit","session":"{BEFORE}","version":"0.39.0","created":1,"begun":"yes","thinking":"off"}}"#),
            line("one", 1),
            turn("i2", 2),
            line("two", 3),
            turn("i4", 4),
            format!(r#"{{"session":"{COPY}"}}"#),
            r#"{"begun":"no"}"#.to_owned(),
            format!(r#"{{"id":"note-1-abc","kind":"note","at":5,"tone":"plain","text":"{}"}}"#, talk::anew("Claude Code")),
            line("three", 6),
            r#"{"begun":"yes"}"#.to_owned(),
            turn("i8", 7),
        ]
        .join("\n");
        let transcripts = [
            (BEFORE, transcript(BEFORE, &[(&uuid_of("k-one"), "a1"), (&uuid_of("k-two"), "a2")])),
            (COPY, transcript(COPY, &[(&uuid_of("k-three"), "a3")])),
        ];
        for (at, from, end, says) in [("i2", BEFORE, "a1", 0), ("i4", BEFORE, "a2", 0), ("i8", COPY, "a3", 1)] {
            let copied = talk::copied(journal.as_bytes(), at).unwrap();
            assert_eq!(claude_fork(&copied, find(&transcripts)), Ok(Fork { from: from.into(), at: Some(end.into()), whole: false }), "{at}");
            assert_eq!(copied.items.iter().filter(|item| item.str("kind") == Some("note")).count(), says, "{at}");
            // What was chosen for the conversation goes along.
            let mut head = J::obj();
            Copy::fork(copied).mark(&mut head);
            assert_eq!(head.str("thinking"), Some("off"));
        }
    }

    #[test]
    fn a_codex_fork_after_a_going_back_goes_on_from_the_conversation_its_copy_not_made_yet_comes_from() {
        let thread = "01a28d51-b9cd-7cb1-a9a9-1d8fa89d98b7";
        let lines = [
            r#"{"chat":"965b41c5078331b5e549e4c2b4089ed1","agent":"codex","name":"Codex","folder":"/tmp/orbit","session":"","version":"0.29.0","created":1}"#.to_owned(),
            format!(r#"{{"session":"{thread}"}}"#),
            r#"{"id":"i1","kind":"user","at":1,"text":"one","files":[],"key":"k1","state":"sent"}"#.to_owned(),
            r#"{"id":"t-01a28d55-fa3d-7a10-b8f7-65d16407b2ae","kind":"turn","at":2,"began":1,"end":"done","ms":5}"#.to_owned(),
            r#"{"id":"msg_1","kind":"text","at":3,"turn":"t-01a28d55-fa3d-7a10-b8f7-65d16407b2ae","text":"Done."}"#.to_owned(),
            r#"{"id":"i3","kind":"user","at":4,"text":"two","files":[],"key":"k3","state":"sent"}"#.to_owned(),
            r#"{"id":"t-01a28d56-12c0-77a0-b767-2aa82ef1fd46","kind":"turn","at":5,"began":2,"end":"done","ms":5}"#.to_owned(),
            r#"{"id":"msg_2","kind":"text","at":6,"turn":"t-01a28d56-12c0-77a0-b767-2aa82ef1fd46","text":"Done."}"#.to_owned(),
            r#"{"id":"i3","kind":"gone"}"#.to_owned(),
            r#"{"id":"t-01a28d56-12c0-77a0-b767-2aa82ef1fd46","kind":"gone"}"#.to_owned(),
            r#"{"id":"msg_2","kind":"gone"}"#.to_owned(),
            // Gone back to before the second: no conversation of its own
            // until the next message, which makes the copy.
            r#"{"session":""}"#.to_owned(),
            format!(r#"{{"fork":{{"from":"{thread}","at":"01a28d55-fa3d-7a10-b8f7-65d16407b2ae"}}}}"#),
        ];
        let copied = talk::copied(lines.join("\n").as_bytes(), "msg_1").unwrap();
        assert_eq!(fork_of(&copied, "fork", "codex", "Codex", None), Ok(Some(Fork { from: thread.into(), at: Some("01a28d55-fa3d-7a10-b8f7-65d16407b2ae".into()), whole: false })));
    }

    #[test]
    fn a_fork_from_before_a_message_typed_in_the_terminal_goes_on_from_the_answer_above_its_record() {
        let typed = TYPED.to_owned();
        let lines = [
            format!(r#"{{"chat":"9589f30a032635c2f587d6c0f2866404","agent":"claude","name":"Claude Code","folder":"/tmp/orbit","session":"{BEFORE}","version":"0.29.0","created":1}}"#),
            r#"{"id":"i1","kind":"user","at":1,"text":"one","files":[],"key":"w1-27","state":"sent"}"#.to_owned(),
            r#"{"id":"i2","kind":"turn","at":2,"began":1,"end":"done","ms":5}"#.to_owned(),
            r#"{"id":"msg_1.0","kind":"text","at":3,"turn":"i2","text":"Done."}"#.to_owned(),
            format!(r#"{{"id":"u-{typed}","kind":"user","at":4,"text":"write notes/d.txt: dee","files":[],"state":"sent","by":"Terminal"}}"#),
            format!(r#"{{"id":"t-{typed}","kind":"turn","at":5,"began":2,"end":"done","ms":5}}"#),
            format!(r#"{{"id":"r-x.0","kind":"text","at":6,"turn":"t-{typed}","text":"Done."}}"#),
            // A new conversation begun in the Terminal since.
            r#"{"id":"note-e7d16489","kind":"note","at":7,"tone":"plain","text":"A new conversation began in the Terminal."}"#.to_owned(),
            r#"{"session":"e7d16489-cea3-4a44-bf75-4c905c767d90"}"#.to_owned(),
        ];
        let journal = lines.join("\n").into_bytes();
        let transcripts = [(BEFORE, transcript(BEFORE, &[(&uuid_of("w1-27"), "a2"), (TYPED, "a3")]))];
        let copied = talk::copied(&journal, "msg_1.0").unwrap();
        assert_eq!(claude_fork(&copied, find(&transcripts)), Ok(Fork { from: BEFORE.into(), at: Some("a2".into()), whole: false }));
    }
}

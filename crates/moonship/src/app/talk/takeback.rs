//! Taking an agent's work back, as a chat offers it (0.29): "Edit from
//! Here" beside a message of the person, "Fork from Here" and what the turn
//! changed under an answer, "Add to the Chat" under an answer of a side
//! question. Each is offered only where its program says it can be done
//! now; what the window does with a press is in `window/takeback.rs`.

use super::feed::{self, changed::File};
use super::model::{Conversation, Item};
use super::of_turn::files_of;
use super::several::{self, CHECKPOINT, Part};
use super::under::{Action, Under};
use super::chips::Fill;
use super::view::{Talk, Want};
use crate::app::icons::Icon;
use crate::chat::open::{self, Refusal};
use crate::chat::js::J;

pub const EDIT: &str = "edit";
/// What the field says where its words could not be put aside before going
/// back.
pub const NOT_ASIDE: &str = "The words in the field could not be put aside, so nothing was taken back.";
pub const FORK: &str = "fork";
pub const ADD: &str = "add-to-chat";

/// What a press asks of the window, with the chat's Terminal.
#[derive(Debug, Clone)]
pub enum Ask {
    /// Back to before the person's message `item`: the question first.
    Edit { terminal: u32, item: String },
    /// A new chat that goes on from answer `item`.
    Fork { terminal: u32, item: String },
    /// What turn number `n` changed, in each repository; at one file of it.
    Turn { terminal: u32, parts: Vec<Part>, n: usize, at: Option<File> },
    /// What turn `turn` changed in one file, to be read under it.
    File { terminal: u32, turn: String, file: File },
    /// An answer of a side question, into the field of the chat it was
    /// asked beside: chat `chat`.
    Add { terminal: u32, chat: String, text: String },
    /// Another conversation this one has to do with comes in front (0.52).
    Go { other: super::kin::Other },
    /// What was said in the copy in `terminal`, which was asked for, into the
    /// field of chat `chat`, headed `from`.
    Brought { terminal: u32, chat: String, from: String, text: String },
}

/// Whether the chat's program says it can do `what` now.
pub fn can(conv: &Conversation, what: &str) -> bool {
    conv.state.arr("can").iter().any(|c| c.as_str() == Some(what))
}

/// Whether a person's message can be gone back to: any that went to the
/// agent (0.55), where its program says so. That of an older one goes back
/// only to one that began a turn, that it sent itself, and while nothing runs
/// and nothing is asked. The chat of a Terminal has a word of its own for it,
/// and says it also where a press tells why not. What was said before another
/// conversation began is not in the one the agent has. One that it has not
/// read is taken back instead (`below::comes_back`).
pub fn editable(conv: &Conversation, item: &Item) -> bool {
    let known = item.j.get("key").is_some() || conv.state.flag("follows") || can(conv, "typed");
    item.kind == "user"
        && known
        && (item.j.get("turn").is_none() || can(conv, "midturn"))
        && !item.j.flag("unread")
        && matches!(item.str("state"), "sent" | "unsure")
        && (can(conv, "rewind") || can(conv, open::BACK))
        && (is_still(conv) || can(conv, "anytime"))
        && conv.state.str("going").is_none()
        && !conv.begun_after(item)
}

/// Whether nothing runs there and nothing is asked: else its agent is stopped
/// first.
fn is_still(conv: &Conversation) -> bool {
    conv.running().is_none() && conv.state.arr("asks").is_empty()
}

/// The turn a person's message began: the first after it.
pub fn turn_after<'a>(conv: &'a Conversation, item: &Item) -> Option<&'a Item> {
    conv.items.iter().find(|i| i.kind == "turn" && i.at > item.at)
}

/// The turn an answer ends, once it has ended.
fn ended_turn<'a>(conv: &'a Conversation, item: &Item) -> Option<&'a Item> {
    conv.get(item.turn.as_deref()?).filter(|turn| turn.j.get("end").is_some())
}

/// What `turns` changed in each repository whose checkpoints kept both their
/// ends: those where they changed any file, or, where they changed none, all.
fn shown_in<'a>(turns: impl IntoIterator<Item = &'a Item>) -> Vec<Part> {
    let mut parts = several::over(turns.into_iter().map(|turn| &turn.j));
    parts.retain(|part| part.trees.is_some());
    if parts.iter().any(|part| part.files != Some(0)) {
        parts.retain(|part| part.files != Some(0));
    }
    parts
}

/// Which turn of the conversation it is, from one.
fn number(conv: &Conversation, turn: &Item) -> usize {
    conv.items.iter().filter(|i| i.kind == "turn" && i.at <= turn.at).count()
}

/// Whether the conversation is a side question, and of which chat.
pub fn side_of(conv: &Conversation) -> Option<&str> {
    let from = conv.hello.get("from")?;
    (from.str("as") == Some("side")).then(|| from.str("chat")).flatten()
}

/// Whether `item` came with a side question or a continuation from the
/// chat it began as a copy of: its agent never had it as its own, so it
/// is not gone back to nor forked from here.
fn copied(conv: &Conversation, item: &Item) -> bool {
    let Some(from) = conv.hello.get("from") else { return false };
    matches!(from.str("as"), Some("side" | "continue")) && conv.over_copy(item)
}

/// The actions takeback adds to `item`'s row, after Copy.
pub fn actions(conv: &Conversation, item: &Item, under: Under) -> Vec<Action> {
    let mut all = Vec::new();
    if copied(conv, item) {
        return all;
    }
    match under {
        Under::Said if editable(conv, item) => {
            all.push(Action { id: EDIT.into(), icon: Icon::Pencil, words: Some("Edit from Here".into()), tip: "Edit this message and go on from it".into() });
        }
        Under::Said => {}
        Under::Answer => {
            if ended_turn(conv, item).is_none() {
                return all;
            }
            if side_of(conv).is_some() && !super::visual::said(item).trim().is_empty() {
                all.push(Action { id: ADD.into(), icon: Icon::Chat, words: Some("Add to the Chat".into()), tip: "Quote this answer in the field of the chat it was asked beside".into() });
            }
            if can(conv, "fork") && side_of(conv).is_none() {
                all.push(Action { id: FORK.into(), icon: Icon::Fork, words: Some("Fork".into()), tip: "Go on from this answer in a new chat".into() });
            }
            if super::kin::under(conv, item) {
                all.push(Action { id: super::kin::BRING.into(), icon: Icon::Reply, words: Some("Bring Back".into()), tip: "Quote what was said in this fork in the field of the chat it came from".into() });
            }
        }
    }
    all
}

/// A press on one of takeback's actions of message `item`.
pub fn press(talk: &mut Talk, item: &str, id: &str) {
    let terminal = talk.terminal;
    let Some(it) = talk.conv.get(item) else { return };
    let ask = match id {
        EDIT => {
            // Why no message of the conversation can be gone back to.
            if let Some(refusal) = talk.conv.state.get(open::BACK).and_then(Refusal::told) {
                return talk.refuse(refusal);
            }
            Ask::Edit { terminal, item: item.to_owned() }
        }
        FORK => Ask::Fork { terminal, item: item.to_owned() },
        super::kin::BRING => return talk.bring_words(None),
        ADD => {
            let Some(chat) = side_of(&talk.conv) else { return };
            Ask::Add { terminal, chat: chat.to_owned(), text: super::visual::said(it).into_owned() }
        }
        _ => return,
    };
    talk.wants.push(Want::Takeback(ask));
}

/// A press on what turn `turn` changed ("4 files +42 −7" under it): Changes
/// opens on that turn alone where its checkpoints kept both ends. Whether
/// it did; else Changes opens on the workspace as before.
pub fn changes(talk: &mut Talk, turn: &str) -> bool {
    show(talk, turn, None)
}

/// The same at file `n` of those named under it.
pub fn changed(talk: &mut Talk, turn: &str, n: usize) {
    if let Some(file) = files_of(&talk.conv, turn).and_then(|files| files.named.into_iter().nth(n)) {
        changed_in(talk, turn, file);
    }
}

pub fn changed_in(talk: &mut Talk, turn: &str, file: File) {
    if !show(talk, turn, Some(file)) {
        talk.wants.push(Want::Changes);
    }
}

fn show(talk: &mut Talk, turn: &str, at: Option<File>) -> bool {
    let Some(item) = talk.conv.get(turn).filter(|item| item.kind == "turn") else { return false };
    // Those that are shown as one and name their files have one button.
    let turns = feed::together(&talk.conv, turn);
    let turns = turns.iter().filter(|_| files_of(&talk.conv, turn).is_some()).filter_map(|id| talk.conv.get(id));
    let mut parts = shown_in(turns);
    if parts.is_empty() {
        parts = shown_in([item]);
    }
    if parts.is_empty() {
        return false;
    }
    let n = number(&talk.conv, item);
    talk.wants.push(Want::Takeback(Ask::Turn { terminal: talk.terminal, parts, n, at }));
    true
}

/// Words marked as a quote, each line, under where they are from.
pub fn quoted(from: &str, text: &str) -> String {
    let mut quoted = if from.is_empty() { String::new() } else { format!("> {from}:\n") };
    for line in text.trim().lines() {
        quoted.push_str(&format!("> {line}\n"));
    }
    quoted
}

/// What the words of a message gone back to were, kept to take them out of
/// the field again should Undo bring the message back.
#[derive(Debug, Default)]
pub struct Kept {
    words: Option<String>,
    /// The chat whose draft was put in the field.
    drafted: Option<String>,
    /// The field's words put aside for a going back not yet answered, by
    /// when they were put aside: back in the field where it is refused.
    aside: Option<f64>,
    /// What answers asked of the window since it last looked.
    answered: Vec<Answered>,
}

/// What an answer of the chat's program asks of the window, taken after
/// each look at the chats (`Talks::take_answered`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answered {
    /// Whether a copy can begin after answer `at`, and why not.
    Fork { at: String, result: Result<(), String> },
    /// The files were taken back, or put back by an Undo: Changes is read
    /// again, as at a turn's end.
    Files,
    /// All of it goes on in this Terminal, under another account (0.52).
    Carried(u32, String),
}

impl Kept {
    /// Has the window asked for what `answered` says.
    pub(super) fn answer(&mut self, answered: Answered) {
        self.answered.push(answered);
    }
}

/// When the field's words were put aside just now in its project's list:
/// the last of this chat's there.
fn put_aside_last(talk: &Talk) -> Option<f64> {
    let (computer, project) = talk.composer.project.as_ref()?;
    let chat = talk.conv.hello.str("chat").unwrap_or_default();
    let parked = super::chips::Parked::of(computer, project);
    parked.drafts.iter().rev().find(|d| d.str("chat").unwrap_or_default() == chat)?.num("parked")
}

/// Takes the words put aside at `at` up into the field again, where it is
/// still empty and only while the project's list still has them: whether
/// they are in the field. They leave the list once the field kept them
/// (`Talk::take_parked`); where either fails, both copies stay and the
/// field's warning says which.
fn give_back(talk: &mut Talk, at: f64) -> bool {
    let Some((computer, project)) = talk.composer.project.clone() else { return false };
    if !talk.composer.empty() || talk.composer.editing.is_some() {
        return false;
    }
    let parked = super::chips::Parked::of(&computer, &project);
    let Some(place) = parked.drafts.iter().position(|d| d.num("parked") == Some(at)) else { return false };
    talk.take_parked(place);
    !talk.composer.empty()
}

/// The answer to a request of takeback's, if `request` was one: whether it
/// changed what is drawn. Every other answer is the chat's own.
pub fn answered(talk: &mut Talk, request: &J, answer: &J) -> Option<bool> {
    let error = answer.str("error").map(str::to_owned);
    match request.str("do")? {
        "fork-check" => {
            let at = request.str("at").unwrap_or_default().to_owned();
            // An answer of none of the two is no answer: not knowing refuses.
            let result = match error {
                Some(why) => Err(why),
                None if answer.flag("ok") => Ok(()),
                None => Err("This chat's program did not say whether it can go on from there.".to_owned()),
            };
            talk.takeback.answered.push(Answered::Fork { at, result });
            Some(false)
        }
        "rewind" => {
            if error.is_none() && request.flag("files") {
                talk.takeback.answered.push(Answered::Files);
            }
            let aside = talk.takeback.aside.take();
            match error {
                // Refused at any step (the other agents, the conversation,
                // the files): the words put aside come back into the field,
                // as everything else stays as it was.
                Some(why) => {
                    // Taking them up says what of it failed (write's road):
                    // said after why nothing went back.
                    talk.composer.warning = None;
                    let back = aside.is_some_and(|at| give_back(talk, at));
                    let also = talk.composer.warning.take().map(|also| format!(" {also}")).unwrap_or_default();
                    talk.composer.warning = Some(match aside {
                        Some(_) if !back => format!("{why} The words that were in the field stay put aside in this project's drafts.{also}"),
                        _ => format!("{why}{also}"),
                    });
                }
                None => {
                    // It is kept by the name of the conversation shown now.
                    talk.answered_there(answer);
                    // In place of what stood in the field, which is parked
                    // first; its files come with it as the program keeps
                    // them, on the chat's computer.
                    let text = answer.str("text").unwrap_or_default().to_owned();
                    talk.fill(&Fill { text: text.clone(), kept: answer.arr("files").to_vec(), replace: true, ..Fill::default() });
                    talk.takeback.words = Some(text);
                    talk.follow = true;
                }
            }
            Some(true)
        }
        // The note's Undo: the message is back where it was, and its words
        // leave the field where they still stand as they were put there.
        "act" if request.str("action") == Some("undo") && request.str("id").is_some_and(|id| id.starts_with("back-")) => {
            match error {
                Some(why) => talk.composer.warning = Some(why),
                None => {
                    talk.answered_there(answer);
                    talk.takeback.answered.push(Answered::Files);
                    if let Some(words) = talk.takeback.words.take()
                        && talk.composer.text().trim() == words.trim()
                    {
                        talk.composer.set("");
                        talk.composer.keep();
                    }
                }
            }
            Some(true)
        }
        "carry" => Some(super::carried::answered(talk, request, answer)),
        _ => None,
    }
}

/// Why the files of `turn` cannot be taken back where no checkpoint of
/// before it was kept: as the turn itself says, or the note under it, or the
/// conversation's, or, where its program told that the folder is in no Git
/// repository, that. Never a reason not known to be the one.
fn unkept(conv: &Conversation, turn: Option<&Item>) -> String {
    const NONE: &str = "The files cannot be taken back: no checkpoint of them was kept when it was sent.";
    let told = turn.and_then(|turn| turn.j.get(CHECKPOINT));
    let noted = || turn.and_then(|turn| conv.get(&format!("unrecorded-{}", turn.id))).and_then(|note| note.j.str("why"));
    if let Some(why) = told.and_then(|told| told.str("why")).or_else(noted).filter(|why| !why.trim().is_empty()) {
        return crate::chat::several::not_back(told.unwrap_or(&J::Null), why.trim());
    }
    if let Some(off) = conv.get("checkpoints-off").map(|note| note.str("text")).filter(|text| !text.is_empty()) {
        return off.to_owned();
    }
    if conv.hello.get("git") == Some(&J::Bool(false)) {
        return format!("{NONE} A checkpoint needs the folder to be in a Git repository.");
    }
    NONE.to_owned()
}

/// Why the files stay where a message was sent into a turn.
const MIDWAY: &str = "The files stay as they are: this was sent while the agent worked, and how they were just then was not kept.";

/// What the window asks before going back to a message, as the chat knows
/// it now.
pub struct Edit {
    /// The first words of the message, for the question.
    pub words: String,
    /// Whether the files can be taken back too, or why not; and, where the
    /// project has several repositories, the names of those they go back in,
    /// and of those they stay in, each with why.
    pub files: Result<(), String>,
    pub within: Vec<String>,
    pub stays: Vec<(String, String)>,
    /// The one of these the chat is in: there what the person changed goes
    /// back too, in the others only what the turns did.
    pub own: Option<String>,
    /// It goes on in the agent's own program in its Terminal, which shows
    /// the conversation as it was before the message, too.
    pub there: bool,
    /// The agent that works now, and is stopped first.
    pub stops: Option<String>,
}

/// What a new chat that goes on from this one starts with: the chat's id,
/// its agent, and the turn or answer it goes on from.
pub struct From {
    pub chat: String,
    pub agent: String,
    pub at: String,
}

impl super::Talks {
    /// Every turn of the chat of `terminal` whose checkpoints kept both its
    /// ends, newest first (0.31, the diff's source menu): its number, what
    /// the message before it began with, how many files it changed, and
    /// each repository it is to be seen in.
    pub fn turns_of(&self, route: &crate::app::connection::Connection, terminal: u32) -> Vec<(usize, String, Option<usize>, Vec<Part>)> {
        let Some(talk) = self.talk_of(route, terminal) else { return Vec::new() };
        let conv = &talk.conv;
        let mut turns: Vec<_> = conv
            .items
            .iter()
            .filter(|item| item.kind == "turn" && item.j.get("end").is_some())
            .filter_map(|turn| {
                let parts = shown_in([turn]);
                if parts.is_empty() {
                    return None;
                }
                let asked = conv.items.iter().rfind(|item| item.kind == "user" && item.at < turn.at);
                let words: String = asked.map(|item| item.str("text").split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default().chars().take(40).collect();
                let files = several::sum(&turn.j).map(|sum| sum.files).or(turn.j.num("files").map(|files| files as u64));
                Some((number(conv, turn), words, files.map(|files| files as usize), parts))
            })
            .collect();
        turns.reverse();
        turns
    }

    pub(super) fn talk_of(&self, route: &crate::app::connection::Connection, terminal: u32) -> Option<std::cell::Ref<'_, Talk>> {
        std::cell::Ref::filter_map(self.talks.borrow(), |talks| talks.iter().find(|t| t.terminal == terminal && t.route.same(route))).ok()
    }

    /// What going back to message `item` of the chat of `terminal` would
    /// be: none where it cannot be done now.
    pub fn edit_of(&self, route: &crate::app::connection::Connection, terminal: u32, item: &str) -> Option<Edit> {
        let talks = self.talks.borrow();
        let talk = talks.iter().find(|t| t.terminal == terminal && t.route.same(route))?;
        let message = talk.conv.get(item).filter(|message| editable(&talk.conv, message))?;
        let words = message.str("text").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect::<String>();
        let folder = |t: &Talk| t.conv.folder().trim_end_matches('/').to_owned();
        let here = folder(talk);
        let turn = turn_after(&talk.conv, message);
        let goes = several::goes(&talk.conv, message);
        let named = goes.len() > 1;
        // Each folder files go back in: that of the chat, where it has no
        // name to tell it by.
        let back: Vec<(&str, &str)> = goes.iter().filter(|goes| goes.stays.is_none()).map(|goes| if named { (goes.name.as_str(), goes.folder.as_str()) } else { ("this folder", here.as_str()) }).collect();
        let within = |a: &str, b: &str| a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"));
        let works = |place: &str| talks.iter().any(|other| other.terminal != terminal && other.route.same(route) && other.conv.running().is_some() && !place.is_empty() && within(&folder(other), place));
        let files = match back.iter().find(|(_, place)| works(place)) {
            _ if message.j.get("turn").is_some() => Err(MIDWAY.to_owned()),
            Some((name, _)) => Err(format!("Another chat works in {name} now: the files can be taken back once it stops.")),
            None if back.is_empty() => Err(unkept(&talk.conv, turn)),
            None => Ok(()),
        };
        let several = named && files.is_ok();
        Some(Edit {
            words,
            files,
            own: several::own(&goes, &here).filter(|_| several).map(str::to_owned),
            within: back.iter().filter(|_| several).map(|(name, _)| (*name).to_owned()).collect(),
            stays: goes.iter().filter(|_| several).filter_map(|goes| Some((goes.name.clone(), goes.stays.clone()?))).collect(),
            there: talk.followed,
            stops: (!is_still(&talk.conv)).then(|| talk.conv.agent_name().to_owned()),
        })
    }

    /// Goes back to before message `item`, the files too where `files`.
    /// Nothing is half done: what stands in the field is put aside first,
    /// by write's road (`Talk::park`), and where it cannot be (the list
    /// cannot be read or written, the field edits a message, anything),
    /// nothing goes back and the field says so. Then the chat's program
    /// asks the other agents, goes back and mends (`chat/host/takeback.rs`);
    /// where it refuses, the words come back (`answered`).
    pub fn rewind(&mut self, route: &crate::app::connection::Connection, terminal: u32, item: &str, files: bool) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            let had = !talk.composer.empty();
            if talk.composer.editing.is_none() && had {
                talk.park();
            }
            if talk.composer.editing.is_some() || !talk.composer.empty() {
                talk.composer.warning = Some(NOT_ASIDE.to_owned());
                return;
            }
            talk.takeback.aside = if had { put_aside_last(talk) } else { None };
            // What was said of an earlier try is over.
            talk.composer.warning = None;
            let mut request = J::obj().with("do", "rewind").with("id", item);
            // Whatever it does by now: the question said that it is stopped.
            if can(&talk.conv, "anytime") {
                request.set("stop", true);
            }
            if files {
                request.set("files", true);
                // In every repository or in none: the question named them.
                if talk.conv.get(item).is_some_and(|message| several::goes(&talk.conv, message).len() > 1) {
                    request.set("all", true);
                }
            }
            talk.ask(request);
        }
    }

    /// What the agent of the chat of `terminal` needs of Moonship's to go
    /// back there: its name, and the file that goes to it.
    pub fn needs(&self, route: &crate::app::connection::Connection, terminal: u32) -> Option<(String, String)> {
        let talk = self.talk_of(route, terminal)?;
        let file = talk.conv.state.get(open::BACK)?.str("file")?.to_owned();
        Some((talk.conv.agent_name().to_owned(), file))
    }

    /// Has the program of the chat of `terminal` put it there.
    pub fn set_up(&mut self, route: &crate::app::connection::Connection, terminal: u32) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.ask(J::obj().with("do", "set-up"));
        }
    }

    /// Asks the program of the chat of `terminal` whether a copy can begin
    /// after `at` (as a side question where `side`): whether it was asked.
    /// A program that cannot tell is not asked.
    pub fn check_fork(&mut self, route: &crate::app::connection::Connection, terminal: u32, at: &str, side: bool) -> bool {
        let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) else { return false };
        if !can(&talk.conv, "fork-check") {
            return false;
        }
        let mut request = J::obj().with("do", "fork-check").with("at", at);
        if side {
            request.set("as", "side");
        }
        talk.ask(request);
        true
    }

    /// What answers of the chats' programs asked of the window since it
    /// last looked, with each chat's computer and Terminal.
    pub fn take_answered(&mut self) -> Vec<(crate::app::connection::Connection, u32, Answered)> {
        let mut all = Vec::new();
        for talk in self.talks.get_mut().iter_mut() {
            for answered in std::mem::take(&mut talk.takeback.answered) {
                all.push((talk.route.clone(), talk.terminal, answered));
            }
        }
        all
    }

    /// Where a chat that goes on from the chat of `terminal` starts: at
    /// `item`, or after its last whole turn. Why not where it cannot.
    pub fn start_of(&self, route: &crate::app::connection::Connection, terminal: u32, item: Option<&str>) -> Result<From, String> {
        let talk = self.talk_of(route, terminal).ok_or("That chat is not open.")?;
        let conv = &talk.conv;
        let chat = conv.hello.str("chat").filter(|chat| !chat.is_empty()).ok_or("This chat's computer runs an older Moonship: update it first.")?;
        let at = match item {
            Some(item) => item.to_owned(),
            None => conv.items.iter().rev().find(|i| i.kind == "turn" && i.j.get("end").is_some()).map(|turn| turn.id.clone()).ok_or("Available after the first answer.")?,
        };
        Ok(From { chat: chat.to_owned(), agent: conv.hello.str("agent").unwrap_or_default().to_owned(), at })
    }

    /// The window begins to sign in to the account `profile`, which the turn
    /// told of in `note` failed for.
    pub fn signs_in(&mut self, route: &crate::app::connection::Connection, terminal: u32, note: &str, profile: &str) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.signs_in(note, profile);
        }
    }

    /// Whether the chat of `terminal` is a side question.
    pub fn is_side(&self, route: &crate::app::connection::Connection, terminal: u32) -> bool {
        self.talk_of(route, terminal).is_some_and(|talk| side_of(&talk.conv).is_some())
    }

    /// Whether the chat of `terminal` has a whole turn to go on from.
    pub fn has_answer(&self, route: &crate::app::connection::Connection, terminal: u32) -> bool {
        self.talk_of(route, terminal).is_some_and(|talk| talk.conv.items.iter().any(|i| i.kind == "turn" && i.j.get("end").is_some()))
    }

    /// Says why something of taking back cannot be done, on the field of
    /// the chat of `terminal`.
    pub fn takeback_refused(&mut self, route: &crate::app::connection::Connection, terminal: u32, why: &str) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.composer.warning = Some(why.to_owned());
        }
    }

    /// The same of a question asked with `command` that no side question
    /// began for: it is in the field again, as it was written.
    pub fn side_refused(&mut self, route: &crate::app::connection::Connection, terminal: u32, command: &str, why: &str) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.back_in_the_field(&J::obj().with("text", command));
            talk.composer.warning = Some(why.to_owned());
        }
    }

    /// The Terminal of the chat whose program is chat `chat`, where one of
    /// this window shows it.
    pub fn terminal_of_chat(&self, route: &crate::app::connection::Connection, chat: &str) -> Option<u32> {
        self.talks.borrow().iter().find(|t| t.route.same(route) && t.conv.hello.str("chat") == Some(chat)).map(|t| t.terminal)
    }
}

/// A chat's program said hello anew: words a copy's field begins with go
/// there, once, where nothing is written.
pub fn opened(talk: &mut Talk) {
    let Some(draft) = talk.conv.hello.str("draft").map(str::to_owned) else { return };
    let chat = talk.conv.hello.str("chat").unwrap_or_default().to_owned();
    if talk.takeback.drafted.as_deref() == Some(chat.as_str()) {
        return;
    }
    talk.takeback.drafted = Some(chat);
    if talk.composer.text().trim().is_empty() {
        talk.composer.set(&draft);
        talk.composer.keep();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conversation(lines: &[&str]) -> Conversation {
        let mut c = Conversation::default();
        for line in lines {
            c.apply(&J::parse(line).unwrap());
        }
        c
    }

    const SAID: &str = r#"{"set":[{"id":"i1","kind":"user","at":1,"key":"k1","text":"Make it faster","state":"sent"},{"id":"i2","kind":"turn","at":2,"end":"done"},{"id":"i3","kind":"text","at":3,"turn":"i2","text":"It is faster."}]}"#;

    /// A message can be gone back to where its program says so: `rewind` for
    /// a chat of its own, `back` for that of a Terminal, also where a press
    /// says why not; and never while anything goes on there.
    #[test]
    fn a_message_has_its_pencil_by_what_the_program_says_and_only_while_it_is_quiet() {
        let has = |state: &str| {
            let c = conversation(&[SAID, state]);
            editable(&c, c.get("i1").unwrap())
        };
        assert!(has(r#"{"state":{"can":["rewind"]}}"#) && has(r#"{"state":{"can":["back"]}}"#));
        assert!(has(r#"{"state":{"can":["back"],"back":{"why":"Going back in Pi needs Moonship's extension.","offer":"set-up"}}}"#));
        assert!(!has(r#"{"state":{"can":["queue"]}}"#));
        assert!(!has(r#"{"state":{"can":["back"],"going":"back"}}"#) && !has(r#"{"state":{"can":["back"],"asks":["i9"]}}"#));
        let c = conversation(&[SAID, r#"{"state":{"can":["back"]}}"#, r#"{"set":[{"id":"i4","kind":"turn","at":4}]}"#]);
        assert!(!editable(&c, c.get("i1").unwrap()), "it works");
        // Said into a turn, it began none.
        let c = conversation(&[SAID, r#"{"state":{"can":["back"]}}"#, r#"{"set":[{"id":"i5","kind":"user","at":3,"turn":"i2","text":"and this","state":"sent"}]}"#]);
        assert!(!editable(&c, c.get("i5").unwrap()));
        // Another conversation began since, here or in the Terminal: what
        // was said in it can be gone back to, what was said before cannot.
        for began in ["A new conversation begins here: Claude Code no longer has what was said above in mind.", "A new conversation began in the Terminal."] {
            let note = format!(r#"{{"set":[{{"id":"i6","kind":"note","at":6,"tone":"plain","text":"{began}"}},{{"id":"i7","kind":"user","at":7,"key":"k7","text":"Anew","state":"sent"}}]}}"#);
            let c = conversation(&[SAID, r#"{"state":{"can":["rewind"]}}"#, &note]);
            assert!(!editable(&c, c.get("i1").unwrap()) && editable(&c, c.get("i7").unwrap()), "{began}");
        }
    }

    /// Any message the agent has can be gone back to where its program says
    /// so (0.55): one sent into a turn, one typed in the Terminal, and while
    /// it works. One that it has not read is taken back in another way.
    #[test]
    fn every_message_the_agent_has_can_be_gone_back_to() {
        let has = |can: &str, item: &str, state: &str| {
            let c = conversation(&[
                SAID,
                r#"{"set":[{"id":"i5","kind":"user","at":3,"key":"k5","turn":"i2","text":"and this","state":"sent"},{"id":"i6","kind":"user","at":3,"key":"k6","turn":"i2","text":"and that","state":"sent","unread":true},{"id":"u-9","kind":"user","at":3,"text":"typed there","state":"sent","by":"Terminal"}]}"#,
                &format!(r#"{{"state":{{"can":[{can}]{state}}}}}"#),
            ]);
            editable(&c, c.get(item).unwrap())
        };
        let (old, new) = (r#""rewind""#, r#""rewind","midturn","typed","anytime""#);
        assert_eq!(["i1", "i5", "i6", "u-9"].map(|item| has(old, item, "")), [true, false, false, false]);
        assert_eq!(["i1", "i5", "i6", "u-9"].map(|item| has(new, item, "")), [true, true, false, true]);
        // In a Terminal each is known.
        assert!(has(r#""back""#, "u-9", r#","follows":true"#));
        let asks = r#","asks":["a1"]"#;
        assert!(!has(old, "i1", asks) && has(new, "i1", asks) && has(new, "i5", asks));
        assert!(!has(new, "i1", r#","going":"back""#));
    }

    /// Why the files stay is the turn's own word first, then the note's
    /// under it, then the conversation's.
    #[test]
    fn why_the_files_stay_is_the_turns_own_word() {
        let why = |lines: &[&str]| {
            let c = conversation(&[&[SAID], lines].concat());
            unkept(&c, c.get("i2"))
        };
        let none = "The files cannot be taken back: no checkpoint of them was kept when it was sent.";
        assert_eq!(why(&[]), none);
        let noted = r#"{"set":[{"id":"unrecorded-i2","kind":"note","at":4,"turn":"i2","text":"…","why":"the disk was full."}]}"#;
        assert_eq!(why(&[noted]), "The files cannot be taken back: the disk was full.");
        let own = r#"{"set":[{"id":"i2","kind":"turn","at":2,"end":"done","checkpoint":{"why":"another agent worked in this folder at the same time."}}]}"#;
        assert_eq!(why(&[noted, own]), "The files cannot be taken back: another agent worked in this folder at the same time.");
        // Where the project has several repositories, with the name of the
        // one it is said of.
        let web = r#"{"set":[{"id":"i2","kind":"turn","at":2,"end":"done","checkpoint":{"name":"web","why":"another agent worked in it at the same time."}}]}"#;
        assert_eq!(why(&[web]), "The files cannot be taken back in web: another agent worked in it at the same time.");
    }
}

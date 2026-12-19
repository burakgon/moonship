//! Taking an agent's work back, as a chat offers it (0.29): "Edit from
//! Here" beside a message of the person, "Fork from Here" and what the turn
//! changed under an answer, "Add to the Chat" under an answer of a side
//! question. Each is offered only where its program says it can be done
//! now; what the window does with a press is in `window/takeback.rs`.

use super::model::{Conversation, Item};
use super::under::{Action, Under};
use super::view::{Talk, Want};
use crate::app::icons::Icon;
use crate::chat::js::J;

pub const EDIT: &str = "edit";
pub const FORK: &str = "fork";
pub const ADD: &str = "add-to-chat";

/// Where a turn item keeps its checkpoints, as the chat program writes it.
const CHECKPOINT: &str = "checkpoint";

/// What a press asks of the window, with the chat's Terminal.
#[derive(Debug, Clone)]
pub enum Ask {
    /// Back to before the person's message `item`: the question first.
    Edit { terminal: u32, item: String },
    /// A new chat that goes on from answer `item`.
    Fork { terminal: u32, item: String },
    /// What turn number `n` changed, between the two trees.
    Turn { terminal: u32, from: String, to: String, n: usize },
    /// An answer of a side question, into the field of the chat it was
    /// asked beside: chat `chat`.
    Add { terminal: u32, chat: String, text: String },
    /// `/btw` or `/side`, and the question after it.
    Side { terminal: u32, question: String },
    /// `/fork`: a fork from the last answer.
    ForkLast { terminal: u32 },
}

/// Whether the chat's program says it can do `what` now.
pub fn can(conv: &Conversation, what: &str) -> bool {
    conv.state.arr("can").iter().any(|c| c.as_str() == Some(what))
}

/// Whether a person's message can be gone back to: it began a turn that
/// went to the agent, nothing runs, nothing is asked.
pub fn editable(conv: &Conversation, item: &Item) -> bool {
    item.kind == "user"
        && item.j.get("turn").is_none()
        && matches!(item.str("state"), "sent" | "unsure")
        && can(conv, "rewind")
        && conv.running().is_none()
        && conv.state.arr("asks").is_empty()
}

/// The turn a person's message began: the first after it.
pub fn turn_after<'a>(conv: &'a Conversation, item: &Item) -> Option<&'a Item> {
    conv.items.iter().find(|i| i.kind == "turn" && i.at > item.at)
}

/// The turn an answer ends, once it has ended.
fn ended_turn<'a>(conv: &'a Conversation, item: &Item) -> Option<&'a Item> {
    conv.get(item.turn.as_deref()?).filter(|turn| turn.j.get("end").is_some())
}

/// The trees a turn's changes lie between: what it began with, with what a
/// pull brought in laid over, and what it ended with.
pub fn trees(turn: &Item) -> Option<(String, String)> {
    let checkpoint = turn.j.get(CHECKPOINT)?;
    let from = checkpoint.str("base").or_else(|| checkpoint.str("before"))?;
    Some((from.to_owned(), checkpoint.str("after")?.to_owned()))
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
    if !matches!(from.str("as"), Some("side" | "continue")) {
        return false;
    }
    conv.items.iter().any(|note| note.kind == "note" && note.id.starts_with("from-") && note.at > item.at)
}

/// The actions takeback adds to `item`'s row, after Copy.
pub fn actions(conv: &Conversation, item: &Item, under: Under) -> Vec<Action> {
    let mut all = Vec::new();
    if copied(conv, item) {
        return all;
    }
    match under {
        Under::Said if editable(conv, item) => {
            all.push(Action { id: EDIT.into(), icon: Icon::Pencil, words: None, tip: "Edit from Here".into() });
        }
        Under::Said => {}
        Under::Answer => {
            if ended_turn(conv, item).is_none() {
                return all;
            }
            if side_of(conv).is_some() && !item.str("text").trim().is_empty() {
                all.push(Action { id: ADD.into(), icon: Icon::Chat, words: Some("Add to the Chat".into()), tip: "Quote this answer in the field of the chat it was asked beside".into() });
            }
            if can(conv, "fork") && side_of(conv).is_none() {
                all.push(Action { id: FORK.into(), icon: Icon::Fork, words: None, tip: "Fork from Here".into() });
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
        EDIT => Ask::Edit { terminal, item: item.to_owned() },
        FORK => Ask::Fork { terminal, item: item.to_owned() },
        ADD => {
            let Some(chat) = side_of(&talk.conv) else { return };
            Ask::Add { terminal, chat: chat.to_owned(), text: it.str("text").to_owned() }
        }
        _ => return,
    };
    talk.wants.push(Want::Takeback(ask));
}

/// A command typed in the field that the window does: `/btw` and `/side`
/// with a question, `/fork`. Whether it was one; it is then not sent, and
/// the field is empty. Where the write part's `/` list is joined, its
/// `window/slash.rs` arm calls `side_question` and `fork_conversation`
/// instead, and this goes.
pub fn slash(talk: &mut Talk) -> bool {
    let text = talk.composer.text().trim().to_owned();
    let (name, rest) = text.split_once(char::is_whitespace).unwrap_or((text.as_str(), ""));
    let terminal = talk.terminal;
    let ask = match name {
        "/btw" | "/side" if can(&talk.conv, "side") => Ask::Side { terminal, question: rest.trim().to_owned() },
        "/fork" if can(&talk.conv, "fork") && rest.trim().is_empty() => Ask::ForkLast { terminal },
        _ => return false,
    };
    if !talk.composer.files.is_empty() {
        talk.composer.warning = Some(format!("{name} takes words alone: send the files in a message of their own."));
        return true;
    }
    talk.composer.set("");
    talk.composer.keep();
    talk.wants.push(Want::Takeback(ask));
    true
}

/// A press on what turn `turn` changed ("4 files +42 −7" under it): Changes
/// opens on that turn alone where its checkpoints kept both ends. Whether
/// it did; else Changes opens on the workspace as before.
pub fn changes(talk: &mut Talk, turn: &str) -> bool {
    let Some(item) = talk.conv.get(turn).filter(|item| item.kind == "turn") else { return false };
    let Some((from, to)) = trees(item) else { return false };
    let n = number(&talk.conv, item);
    talk.wants.push(Want::Takeback(Ask::Turn { terminal: talk.terminal, from, to, n }));
    true
}

/// Words put in the field from outside: what stood there stays after them,
/// a blank line between, and is never lost. Where the write part is joined,
/// its `Talk::fill` with `Fill { text, kept: files, replace: true, .. }`
/// takes this one's place, and the message's files come along as kept.
pub fn fill(talk: &mut Talk, text: &str) {
    let since = talk.composer.text().trim().to_owned();
    let both = if since.is_empty() || since == text.trim() { text.to_owned() } else { format!("{text}\n\n{since}") };
    talk.composer.set(&both);
    talk.composer.keep();
    talk.composer.warning = None;
}

/// A quote of words from elsewhere, in the field: each line marked, as a
/// message quotes. Where the write part is joined, its `Fill::quote` (a
/// chip) takes this one's place.
pub fn quote(talk: &mut Talk, from: &str, text: &str) {
    let quoted = quoted(from, text);
    let since = talk.composer.text().trim_end().to_owned();
    let both = if since.is_empty() { format!("{quoted}\n") } else { format!("{since}\n\n{quoted}\n") };
    talk.composer.set(&both);
    talk.composer.keep();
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
}

/// The answer to a request of takeback's, if `request` was one: whether it
/// changed what is drawn. Every other answer is the chat's own.
pub fn answered(talk: &mut Talk, request: &J, answer: &J) -> Option<bool> {
    let error = answer.str("error").map(str::to_owned);
    match request.str("do")? {
        "rewind" => {
            match error {
                Some(why) => talk.composer.warning = Some(why),
                None => {
                    let text = answer.str("text").unwrap_or_default().to_owned();
                    fill(talk, &text);
                    talk.takeback.words = Some(text);
                    // Its files come with it, where they are on this
                    // computer; the program's copy of each is kept there.
                    let paths: Vec<String> = answer.arr("files").iter().filter_map(|file| file.str("path")).map(str::to_owned).collect();
                    if !paths.is_empty() {
                        if talk.route.name() == "local" {
                            talk.attach(&paths);
                        } else {
                            talk.composer.warning = Some(format!("The files of that message are on {}: add them again.", talk.route.name()));
                        }
                    }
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
        _ => None,
    }
}

/// What the window asks before going back to a message, as the chat knows
/// it now.
pub struct Edit {
    /// The first words of the message, for the question.
    pub words: String,
    /// Whether the files can be taken back too, or why not.
    pub files: Result<(), String>,
}

/// What a new chat that goes on from this one starts with: the chat's id,
/// its agent, and the turn or answer it goes on from.
pub struct From {
    pub chat: String,
    pub agent: String,
    pub at: String,
}

impl super::Talks {
    fn talk_of(&self, route: &crate::app::connection::Connection, terminal: u32) -> Option<std::cell::Ref<'_, Talk>> {
        std::cell::Ref::filter_map(self.talks.borrow(), |talks| talks.iter().find(|t| t.terminal == terminal && t.route.same(route))).ok()
    }

    /// What going back to message `item` of the chat of `terminal` would
    /// be: none where it cannot be done now.
    pub fn edit_of(&self, route: &crate::app::connection::Connection, terminal: u32, item: &str) -> Option<Edit> {
        let talks = self.talks.borrow();
        let talk = talks.iter().find(|t| t.terminal == terminal && t.route.same(route))?;
        let message = talk.conv.get(item).filter(|message| editable(&talk.conv, message))?;
        let words = message.str("text").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect::<String>();
        let folder = |t: &Talk| t.conv.hello.str("folder").unwrap_or_default().trim_end_matches('/').to_owned();
        let here = folder(talk);
        let within = |a: &str, b: &str| a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"));
        let busy = talks.iter().any(|other| other.terminal != terminal && other.route.same(route) && other.conv.running().is_some() && !here.is_empty() && within(&folder(other), &here));
        let checkpoint = turn_after(&talk.conv, message).and_then(|turn| turn.j.get(CHECKPOINT)?.str("before").map(str::to_owned));
        let files = match checkpoint {
            _ if busy => Err("Another chat works in this folder now: the files can be taken back once it stops.".to_owned()),
            Some(_) => Ok(()),
            None => Err("The files cannot be taken back: no checkpoint of them was kept when it was sent. A checkpoint needs the folder to be in a Git repository.".to_owned()),
        };
        Some(Edit { words, files })
    }

    /// Goes back to before message `item`, the files too where `files`.
    pub fn rewind(&mut self, route: &crate::app::connection::Connection, terminal: u32, item: &str, files: bool) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            let mut request = J::obj().with("do", "rewind").with("id", item);
            if files {
                request.set("files", true);
            }
            talk.ask(request);
        }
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

    /// Whether the chat of `terminal` is a side question.
    pub fn is_side(&self, route: &crate::app::connection::Connection, terminal: u32) -> bool {
        self.talk_of(route, terminal).is_some_and(|talk| side_of(&talk.conv).is_some())
    }

    /// Whether the chat of `terminal` has a whole turn to go on from.
    pub fn has_answer(&self, route: &crate::app::connection::Connection, terminal: u32) -> bool {
        self.talk_of(route, terminal).is_some_and(|talk| talk.conv.items.iter().any(|i| i.kind == "turn" && i.j.get("end").is_some()))
    }

    /// The words selected in the chat of `terminal`, as they were written.
    pub fn chosen_words(&mut self, route: &crate::app::connection::Connection, terminal: u32) -> Option<String> {
        let talk = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route))?;
        talk.copied().filter(|text| !text.trim().is_empty())
    }

    /// Says why something of taking back cannot be done, on the field of
    /// the chat of `terminal`.
    pub fn takeback_refused(&mut self, route: &crate::app::connection::Connection, terminal: u32, why: &str) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.composer.warning = Some(why.to_owned());
        }
    }

    /// Quotes `text` in the field of the chat whose program is chat `chat`:
    /// the Terminal it is in, where one of this computer shows it.
    pub fn quote_into(&mut self, route: &crate::app::connection::Connection, chat: &str, from: &str, text: &str) -> Option<u32> {
        let talk = self.talks.get_mut().iter_mut().find(|t| t.route.same(route) && t.conv.hello.str("chat") == Some(chat))?;
        quote(talk, from, text);
        Some(talk.terminal)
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

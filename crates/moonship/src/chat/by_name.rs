//! A conversation by its name, `AGENT:SESSION` (0.52): as a message names one
//! to the agent that is to read it, and as any command that takes a chat is
//! told which. It is one of this computer or, after `--on`, of another, open in
//! a tab, asleep or closed. To read it asks nobody: no agent starts for it, and
//! nothing of it changes.

use super::drive::asleep::whole::{EARLIER, LEFT_OUT};
use super::js::J;
use super::{drive, journal, pictures, printed, show, whole};
use crate::conversations::{self, Conversation, look::shell};
use crate::projects::resuming::Here;
use std::borrow::Cow;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// As much of a long one as one look tells, in bytes: what the tool that runs
/// a command for an agent takes in at once.
const ENOUGH: usize = 24 << 10;
/// The fewest letters of what its agent calls it that name one.
const FEWEST: usize = 8;
/// How much later than the journal of its chat an agent may have used one, in
/// milliseconds, for that journal to have all of it still.
const SINCE: u64 = 60_000;
/// As much as one answer to another computer tells, in bytes as JSON has them.
const PART: usize = 2 << 20;
/// How many are named where the letters given are those of several.
const SEVERAL: usize = 3;

/// The word another computer is asked by.
pub(crate) const ASKED: &str = "conversation-read";
/// What stands for the rest of its turn where only the end of that is told.
const BETWEEN: &str = "note-between";

/// An agent, and what it calls a conversation of its own, or how that begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Name<'a> {
    agent: &'static str,
    id: &'a str,
}

/// The conversation `word` names, where it is such a name.
pub fn named(word: &str) -> Option<Name<'_>> {
    let (agent, id) = word.split_once(':')?;
    let agent = conversations::named(agent).or_else(|| conversations::named(crate::agents::Agent::offered(agent)?.chat_name()))?;
    Some(Name { agent, id })
}

/// What of a conversation is told, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct How {
    /// All of it, however long it is.
    all: bool,
    /// Only what was said since it began as a copy of another.
    since: bool,
    /// Its items as they are, one a line.
    json: bool,
}

impl How {
    fn takes(&mut self, word: &str) -> bool {
        match word {
            "--all" => self.all = true,
            "--since" => self.since = true,
            "--json" => self.json = true,
            _ => return false,
        }
        true
    }

    fn words(self) -> impl Iterator<Item = &'static str> {
        [(self.all, "--all"), (self.since, "--since"), (self.json, "--json")].into_iter().filter(|(asked, _)| *asked).map(|(_, word)| word)
    }

    /// An item as it is told: none where there is nothing to show of it.
    fn line(self, item: &J) -> Option<String> {
        if self.json { Some(item.text()) } else { show::render(item) }
    }
}

/// `moonship chat read ID|AGENT:SESSION [--all] [--since] [--json]`, the words
/// in any order. A chat that is named by its Terminal or its id is told whole,
/// as ever.
pub fn read(args: &[&str]) -> Result<(), String> {
    let (which, how) = asked(args).ok_or(super::USAGE)?;
    let text = match named(which) {
        Some(name) => match crate::bridge::selected() {
            Some(there) => over(there, which, how)?,
            None => name.told(how, "moonship", &Here::look())?,
        },
        None => {
            let (line, items) = super::everything(which)?;
            let items = if how.since { since(items)? } else { items };
            let held = held(&line.state, which, "moonship").filter(|_| !how.json);
            lines(items.iter().filter_map(|item| how.line(item)).chain(held))
        }
    };
    // Into a file or a pipe, without the marks of a terminal.
    let text = if how.json || std::io::stdout().is_terminal() { text } else { printed::words(&text) };
    let _ = std::io::stdout().lock().write_all(text.as_bytes());
    Ok(())
}

fn asked<'a>(args: &[&'a str]) -> Option<(&'a str, How)> {
    let (mut how, mut which) = (How::default(), None);
    for word in args {
        if !how.takes(word) && (word.starts_with("--") || which.replace(*word).is_some()) {
            return None;
        }
    }
    Some((which?, how))
}

fn lines(all: impl Iterator<Item = String>) -> String {
    all.map(|line| line + "\n").collect()
}

/// Why what waits there does not go by itself, and how it goes on.
fn held(state: &J, which: &str, command: &str) -> Option<String> {
    let held = state.str("held").filter(|_| !state.arr("queue").is_empty())?;
    Some(format!("\n{held} `{command} chat resume {which}` sends what waits."))
}

/// What was said in `items` since they are a copy of another conversation.
fn since(mut items: Vec<J>) -> Result<Vec<J>, String> {
    let began = items.iter().rposition(|item| item.str("id").is_some_and(super::began_at)).ok_or("This conversation did not begin from another one.")?;
    Ok(items.split_off(began + 1))
}

/// Whether a follower says by `item` that it did not read what was before.
fn left_out(item: &J) -> bool {
    matches!(item.str("id"), Some(EARLIER | LEFT_OUT))
}

/// Which one is meant, on this computer.
struct There {
    /// What its agent calls it.
    id: String,
    /// The Terminal that has it, also where its agent sleeps there.
    terminal: Option<u32>,
    /// What is known of it as its agent keeps it.
    kept: Option<Conversation>,
}

impl Name<'_> {
    fn there(&self, here: &Here) -> Result<There, String> {
        let there = |id: &str| {
            let terminal = here.terminal(self.agent, id);
            // One that is open tells all of it itself.
            let kept = here.kept(self.agent, id).or_else(|why| if terminal.is_some() { Ok(None) } else { Err(why) })?;
            Ok::<_, String>(There { id: id.to_owned(), terminal, kept })
        };
        if super::session_id(self.agent, self.id) || journal::valid(self.id) {
            let whole = there(conversations::moved::now(self.agent, self.id).as_deref().unwrap_or(self.id))?;
            if whole.terminal.is_some() || whole.kept.is_some() {
                return Ok(whole);
            }
        }
        if self.id.len() < FEWEST {
            return Err(format!("Name it by at least the first {FEWEST} letters of its id: {}:3f2a9c1e.", self.agent));
        }
        let mut all: Vec<(String, String)> = conversations::beginning(self.agent, self.id, &here.others).into_iter().map(|c| (c.id, c.title)).collect();
        for id in here.beginning(self.agent, self.id) {
            if !all.iter().any(|(known, _)| known == id) {
                all.push((id.to_owned(), String::new()));
            }
        }
        match &all[..] {
            [] => Err(self.none()),
            [(id, _)] => there(id),
            several => Err(self.several(several)),
        }
    }

    fn none(&self) -> String {
        let id: String = self.id.chars().filter(|c| !c.is_control()).take(64).collect();
        format!("No conversation of {} begins with {id}.", conversations::title(self.agent))
    }

    /// Why it is none of `all`, which begin alike. Another computer passes on
    /// no more than a few lines of a refusal: a long one goes by the ids alone.
    fn several(&self, all: &[(String, String)]) -> String {
        let told = |titles: bool| {
            let one = |(id, title): &(String, String)| {
                let title: String = title.chars().take(40).collect();
                if titles && !title.is_empty() { format!("“{title}” ({}:{id})", self.agent) } else { format!("{}:{id}", self.agent) }
            };
            let named = all.iter().take(SEVERAL).map(one).collect::<Vec<_>>().join(", ");
            let more = all.len().checked_sub(SEVERAL).filter(|more| *more > 0).map(|more| format!(" and {more} more")).unwrap_or_default();
            format!("{} conversations of {} begin so: {named}{more}. Name one whole.", all.len(), conversations::title(self.agent))
        };
        Some(told(true)).filter(|text| text.len() <= 480).unwrap_or_else(|| told(false))
    }

    /// It, as lines that each tell an item. `command` is how whoever asks runs
    /// a command for this computer.
    fn told(&self, how: How, command: &str, here: &Here) -> Result<String, String> {
        let there = self.there(here)?;
        let (state, mut items) = there.items(how.all)?;
        // What was said to its agent before that one began is of another.
        if let Some(from) = items.iter().rposition(super::begins) {
            items.drain(..from);
        }
        let items = if how.since { since(items)? } else { items };
        if !items.iter().any(|item| matches!(item.str("kind"), Some("user" | "text" | "step" | "turn"))) {
            return Err(NOTHING_SAID.into());
        }
        let since = if how.since { " --since" } else { "" };
        let all = format!("{command} chat read --all{since} {}:{}", self.agent, self.id);
        let room = if how.all { usize::MAX } else { ENOUGH };
        let told = end_of(items, room, how, &all);
        if how.json {
            return Ok(lines(told.into_iter()));
        }
        let over = format!("\x1b[2m{}\x1b[0m", there.head(self.agent, &state));
        let held = there.terminal.and_then(|terminal| held(&state, &terminal.to_string(), command));
        Ok(lines(std::iter::once(over).chain(told).chain(held)))
    }

    /// The Terminal that has it, for a command that has something done there.
    fn open(&self, here: &Here) -> Result<u32, String> {
        let there = self.there(here)?;
        there.terminal.ok_or_else(|| {
            let title: String = there.kept.map(|kept| kept.title).unwrap_or_default().chars().take(80).collect();
            let chat = if super::resumes_as_chat(self.agent) { " chat" } else { "" };
            format!("“{title}” is closed. `moonship projects resume {} {}{chat}` opens it again.", self.agent, there.id)
        })
    }
}

/// Why there is nothing to read.
const NOTHING_SAID: &str = "Nothing was said in this conversation yet.";

impl There {
    /// How its chat stands, where it is open, and all that was said and done in
    /// it, as far as anything on this computer knows.
    fn items(&self, all: bool) -> Result<(J, Vec<J>), String> {
        if let Some(terminal) = self.terminal
            && let Ok((line, items)) = super::everything(&terminal.to_string())
        {
            let cut = all && items.iter().any(left_out);
            let items = if cut { whole::read_there(terminal).unwrap_or(items) } else { items };
            let folder = line.state.str("folder").or(line.hello.str("folder")).unwrap_or_default().to_owned();
            return Ok((line.state.with("folder", folder), items));
        }
        let kept = self.kept.as_ref().ok_or(NOTHING_SAID)?;
        let chat = chat_of(kept).and_then(|path| whole::Whole::at(&path).ok()).map(|whole| whole.items).filter(|items| !items.is_empty());
        Ok((J::obj(), chat.map_or_else(|| recorded(kept), Ok)?))
    }

    /// What it is, in a line over it.
    fn head(&self, agent: &str, state: &J) -> String {
        let kept = self.kept.as_ref();
        let title = state.str("title").filter(|title| !title.is_empty()).or(kept.map(|kept| kept.title.as_str()));
        let folder = state.str("folder").filter(|folder| !folder.is_empty()).or(kept.map(|kept| kept.folder.as_str())).unwrap_or_default();
        let stands = match self.terminal {
            Some(terminal) => {
                let doing = match state.str("phase") {
                    Some("starting" | "working" | "compacting" | "stopping") => ", at work",
                    Some("asking") => ", waits for an answer",
                    _ => "",
                };
                format!("open in Terminal {terminal}{doing}")
            }
            None if kept.is_some_and(|kept| kept.running) => "runs outside Moonship".to_owned(),
            None => "closed".to_owned(),
        };
        let words = [title.unwrap_or_default(), conversations::title(agent), folder, &stands];
        words.into_iter().filter(|words| !words.is_empty()).map(|words| words.replace(char::is_control, " ")).collect::<Vec<_>>().join(" · ")
    }
}

/// The journal of the chat that one was here last, where its agent was not used
/// in it since: all that was done in it is there, as its chat told it.
fn chat_of(c: &Conversation) -> Option<PathBuf> {
    if c.only_here() {
        return c.journal.clone();
    }
    let written = |path: &Path| Some(path.metadata().and_then(|meta| meta.modified()).ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64);
    let chats = journal::of_sessions(c.agent, std::slice::from_ref(&c.id)).into_iter().filter_map(|(_, path)| Some((written(&path)?, path)));
    chats.max_by_key(|(at, _)| *at).filter(|(at, _)| c.used <= at + SINCE).map(|(_, path)| path)
}

/// What its agent's own record has of one: all of it where a chat reads such a
/// record as well, else its words alone, which is said over them.
fn recorded(c: &Conversation) -> Result<Vec<J>, String> {
    let read = match c.agent {
        "claude" => drive::claude::items_of(&c.file, &c.folder),
        "pi" => Some(drive::pi::file::said_from(&c.file, 0, &c.folder)),
        _ => None,
    };
    let said = || conversations::said::all(c).map(|said| words(c.agent, said)).map_err(|e| conversations::unread(&crate::store::words(&e)));
    let mut items = read.filter(|items| !items.is_empty()).map_or_else(said, Ok)?;
    for item in &mut items {
        item.remove(pictures::FROM);
    }
    Ok(items)
}

/// Words alone as items, with what says so over them.
fn words(agent: &str, said: Vec<conversations::said::Said>) -> Vec<J> {
    if said.is_empty() {
        return Vec::new();
    }
    let title = conversations::title(agent);
    let only = if said.iter().all(|said| said.you) { format!("Only what was said to {title} is told here, not its answers.") } else { format!("Only what was said is told here, not what {title} did.") };
    let over = J::obj().with("id", "note-words").with("kind", "note").with("at", 0u64).with("tone", "plain").with("text", only);
    let item = |(at, said): (usize, conversations::said::Said)| J::obj().with("id", format!("w{}", at + 1)).with("kind", if said.you { "user" } else { "text" }).with("at", at + 1).with("text", said.text);
    std::iter::once(over).chain(said.into_iter().enumerate().map(item)).collect()
}

/// As much of `items` as `room` has, from the last on, each as `how` tells it:
/// from a message on that began a turn, where not much of the room stays empty
/// so; else with the message that they answer before them. What is left out is
/// said over them, with how `all` of it is read.
fn end_of(items: Vec<J>, room: usize, how: How, all: &str) -> Vec<String> {
    // What a follower did not read is said by that then, not by its own note.
    let unread = items.iter().any(left_out);
    let told: Vec<(J, String)> = items.into_iter().filter(|item| !left_out(item)).filter_map(|item| how.line(&item).map(|line| (item, line))).collect();
    let (mut from, mut size) = (told.len(), 0usize);
    while let Some(at) = from.checked_sub(1) {
        size = size.saturating_add(told[at].1.len() + 1);
        if size > room && from < told.len() {
            break;
        }
        from = at;
    }
    let mut before = None;
    if from > 0 {
        let message = |at: &usize| told[*at].0.str("kind") == Some("user") && told[*at].0.get("in").is_none() && told[*at].0.str("state") != Some("waiting");
        let opens = |at: &usize| message(at) && told[*at].0.get("turn").is_none();
        let holds = |at: &usize| told[*at..].iter().map(|(_, line)| line.len() + 1).sum::<usize>() >= room / 4;
        match (from..told.len()).find(opens).filter(holds) {
            Some(at) => from = at,
            None => before = (0..from).rev().find(message),
        }
    }
    let note = |id: &str, text: String| how.line(&J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", text)).unwrap_or_default();
    let mut shown = Vec::new();
    let over = unread || before.unwrap_or(from) > 0;
    if over {
        let words = |(at, (item, _)): &(usize, &(J, String))| Some(*at) != before && item.get("in").is_none() && matches!(item.str("kind"), Some("user" | "text"));
        let left = match told[..from].iter().enumerate().filter(words).count() {
            1 if !unread => ": 1 message".to_owned(),
            count if count > 0 && !unread => format!(": {count} messages"),
            _ => String::new(),
        };
        shown.push(note(EARLIER, format!("What was said before this is left out{left}. `{all}` prints all of it.")));
    }
    if let Some(before) = before {
        shown.push(told[before].1.clone());
        if before + 1 < from {
            shown.push(note(BETWEEN, format!("What came right after this is left out.{}", if over { String::new() } else { format!(" `{all}` prints all of it.") })));
        }
    }
    shown.extend(told.into_iter().skip(from).map(|(_, line)| line));
    shown
}

/// `word` as a command that takes a chat goes by it: the Terminal that has the
/// conversation it names, or as it is.
pub fn terminal(word: &str) -> Result<Cow<'_, str>, String> {
    let Some(name) = named(word) else { return Ok(Cow::Borrowed(word)) };
    let terminal = match crate::bridge::selected() {
        Some(there) => {
            let told = ask(there, &[ASKED, word, "--where"])?;
            told.num("terminal").filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).ok_or(UNREADABLE)? as u32
        }
        None => name.open(&Here::look())?,
    };
    Ok(Cow::Owned(terminal.to_string()))
}

const UNREADABLE: &str = "The other computer said something unreadable.";
/// Why one of a computer with a Moonship of before is not read from here.
const OLDER: &str = "Update Moonship on the computer that has this conversation to reach it by its name.";

fn ask(there: &crate::bridge::Destination, words: &[&str]) -> Result<J, String> {
    let stream = there.stream().map_err(|e| e.to_string())?;
    let text = crate::projects::run(stream, true, words).map_err(|why| if why == crate::projects::UNKNOWN { OLDER.to_owned() } else { why })?;
    J::parse(&text).ok_or_else(|| UNREADABLE.into())
}

/// One of another computer, read there and told here, in as many parts as it
/// takes.
fn over(there: &crate::bridge::Destination, which: &str, how: How) -> Result<String, String> {
    let (mut text, mut stamp) = (String::new(), String::new());
    loop {
        let from = text.len().to_string();
        let mut words = vec![ASKED, which, "--on", &there.name, "--from", &from];
        if !stamp.is_empty() {
            words.extend(["--stamp", &stamp]);
        }
        for word in how.words() {
            words.push(word);
        }
        let told = ask(there, &words)?;
        let part = told.str("text").ok_or(UNREADABLE)?;
        text += part;
        if !told.flag("more") {
            return Ok(text);
        }
        if part.is_empty() {
            return Err(UNREADABLE.into());
        }
        stamp = told.str("stamp").ok_or(UNREADABLE)?.to_owned();
    }
}

/// `projects conversation-read AGENT:SESSION`, as another computer asks for one
/// of this one: `--where` for the Terminal that has it; else what `read` prints,
/// with `--on NAME` as that computer calls this one, `--from N` for the part from
/// there on, and `--stamp` of the part before, so that no two are of what was
/// said at different times.
pub(crate) fn answer(args: &[&str], here: &Here) -> Result<String, String> {
    const USE: &str = "Use projects conversation-read AGENT:SESSION [--all] [--since] [--json].";
    let [which, rest @ ..] = args else { return Err(USE.into()) };
    let name = named(which).ok_or(USE)?;
    if rest == ["--where"] {
        return Ok(J::obj().with("version", 1u64).with("terminal", u64::from(name.open(here)?)).text());
    }
    let (mut how, mut command, mut from, mut stamp) = (How::default(), "moonship".to_owned(), 0, None);
    let mut rest = rest.iter();
    while let Some(word) = rest.next() {
        match *word {
            "--on" => command = format!("moonship --on {}", shell(rest.next().ok_or(USE)?)),
            "--from" => from = rest.next().and_then(|n| n.parse::<usize>().ok()).ok_or(USE)?,
            "--stamp" => stamp = Some(*rest.next().ok_or(USE)?),
            word if how.takes(word) => {}
            _ => return Err(USE.into()),
        }
    }
    let text = name.told(how, &command, here)?;
    let now: String = crate::sys::sha256(text.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    if stamp.is_some_and(|stamp| stamp != now) {
        return Err("Something was said in it meanwhile. Read it again.".into());
    }
    let part = part(text.get(from..).ok_or(USE)?);
    let more = from + part.len() < text.len();
    let told = J::obj().with("version", 1u64).with("text", part);
    Ok(if more { told.with("more", true).with("stamp", now) } else { told }.text())
}

/// As much of `text` as one answer holds once it is written as JSON.
fn part(text: &str) -> &str {
    let mut size = 0;
    let end = text.char_indices().find(|(_, c)| {
        size += match c {
            '"' | '\\' => 2,
            c if c.is_control() => 6,
            c => c.len_utf8(),
        };
        size > PART
    });
    &text[..end.map_or(text.len(), |(at, _)| at)]
}

#[cfg(test)]
mod tests;

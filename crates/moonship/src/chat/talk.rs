//! The conversation: its items in order, the numbers its clients count by,
//! the turn that runs, the queue, the cards that wait, and the rules that
//! keep trust, whichever agent speaks (CONTRACT.md, section 4). Memory
//! holds the items since the last turn began and an index of the rest;
//! older items are read from the journal when asked for.

use super::drive::follow::{WITH, said_with};
use super::drive::{Driver, ELSEWHERE, Event, Message, Withdrawn};
use super::journal::{self, Journal, Seen};
use super::js::{self, J};
use super::pictures::{self, Shelf};
use super::printed::Printed;
use super::{several, unseen};
use crate::store::{New, Store, Trouble};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

mod agents;
mod anew;
pub use anew::{BY_A_PERSON, NEW, OTHER};
mod back;
mod before;
mod begins;
mod beside;
mod called;
mod carry_on;
mod cold;
mod carried;
mod find;
pub use back::{ACCESS, BEGAN, Back, CARRY, CHECKPOINT, Copied, Files, Mark, NO_FILES, RAN, READ, RECORD, Stay, anew, begins, up_to};
pub use ran::width;
#[cfg(test)]
pub(crate) use back::copied;
mod folded;
mod goes_with;
mod gives;
mod going_on;
mod handed;
mod helpers;
pub(in crate::chat) mod keys;
mod kin;
mod joins;
mod listed;
mod lost;
mod moved;
pub use moved::{LEFT, ON_ITS_WAY, files_then};
mod not_sent;
#[cfg(test)]
pub use going_on::reset_came;
pub use going_on::WORDS;
pub mod now;
mod plan_file;
mod pulls;
mod ran;
mod remembers;
mod replies;
mod repositories;
mod page_tools;
pub use page_tools::is_full;
mod secret;
mod serving;
pub use secret::{LONGEST, STANDS};
mod shown;
mod sight;
mod signing;
mod stands;
mod stopped;
mod subagents;
mod switched;
mod tasks;
pub use switched::{Next, UNDO, line as goes_on_line, took_over};
mod there;
pub use there::STAYED;
pub use unread::WAITED;
mod times;
mod todos;
mod unplanned;
mod unread;
mod within;
mod worked;

/// Why something else waits for a message whose files are being kept: a
/// moment, as a rule.
pub const KEEPING: &str = "A moment: the files are being kept for the message before it.";

/// How long growth is gathered before it goes out.
pub const GATHER: Duration = Duration::from_millis(50);
/// After a stop is asked, how long before `can` offers a hard one; and its
/// word there, which a follower's own says all the time where it can.
pub const STOP_GRACE: Duration = Duration::from_secs(10);
pub const HARD: &str = "hard";
/// The most of a command's output a client is sent with its item, and the
/// most of it kept.
pub const OUT_SHOWN: usize = 4 << 10;
pub const OUT_KEPT: usize = 1 << 20;
pub const DIFF_SHOWN: usize = 64 << 10;
/// The most a message may say, and the most a line of `set` should carry.
pub const TEXT_MAX: usize = 1 << 20;
const SET_BYTES: usize = 1 << 20;
const TOO_MUCH: &str = "A message says at most 1 MB.";
/// The most a page gives at once.
pub const PAGE_MAX: usize = 200;
/// About how much one page of items may say.
const PAGE_BYTES: usize = 1 << 20;
/// What one item may say, in a line of at most 4 MB.
const ITEM_BYTES: usize = (4 << 20) - 1024;
/// Request keys remembered for their answers.
const KEYS: usize = 1024;
/// The answer to a message with no words and no files whose key is not
/// known: a window asks so whether one it sent before was taken.
pub const NO_WORDS: &str = "Write something to send.";
/// The item a new one comes right before, in a driver's own: what the agent
/// wrote down of what stands after it is read only later.
pub const AHEAD_OF: &str = "ahead-of";
/// What a program in a Terminal is told that asks for more than it may.
pub const A_PERSONS: &str = "Moonship cannot tell a person from a program inside a Terminal, so a client there may read, send and stop. The rest is the person's, from a window or a phone.";
/// Uploads: the most a file holds, and how many may be under way.
pub const FILE_MAX: u64 = 50 << 20;
const UPLOADS: usize = 64;

/// The most a draft says as it is told to every client (0.29).
const DRAFT_LINE: usize = 3 << 20;

/// Why the queue is held after a person stopped the turn.
pub const PAUSED: &str = "Paused since you stopped it.";
/// Why the queue is held after a turn failed (rule 4), until a later turn
/// ends well or Resume sends it.
pub const FAILED: &str = "The last turn failed.";
/// How many of the last turns are looked at, as a conversation is opened
/// again, for something that went on in the background as it closed.
const BEHIND: usize = 64;
/// Why the queue is held after a restart while messages waited, until
/// Resume sends them or the person dealt with each of them.
pub const RESTARTED: &str = "Moonship was restarted.";
/// Where an answer was cut short by a message sent into its turn (0.29).
pub const CUT: &str = "Cut short by the message you sent.";

/// How long the project's repositories are taken for those that were found:
/// the steps of a long conversation come all at once.
const FOUND: Duration = Duration::from_secs(1);

/// How the chat itself is named on the message it sends at its plan's
/// reset: the phones say so under it.
const AT_RESET: &str = "Moonship at the reset";

/// Who sent a message the person did not write, as its row in the queue
/// names them: a scheduled task, a part of Moonship or a program in a
/// Terminal by the name its words carry ("Pull requests", "Terminal 4"),
/// or the chat itself at its plan's reset. None for the person's own, also
/// for words typed into the agent's own Terminal, which a follower reads
/// as the Terminal's.
pub fn sender(item: &J) -> Option<String> {
    if item.str("kind") != Some("user") {
        return None;
    }
    if let Some(name) = item.get("task").and_then(|task| task.str("name")) {
        return Some(format!("Scheduled task “{name}”"));
    }
    let by = item.str("by").map(str::trim).filter(|by| !by.is_empty() && *by != "Terminal")?;
    Some(by.to_owned())
}

/// The parts of Moonship that give a conversation words of their own (the
/// pull request watcher's, `moonship chat give --by "Pull requests"`): a
/// window draws theirs as Moonship's, never as the person's (0.30).
const PARTS: &[&str] = &["Pull requests"];

/// The part of Moonship that gave these words, where one did.
pub fn part_of(item: &J) -> Option<&'static str> {
    if item.str("kind") != Some("user") || item.get("task").is_some() {
        return None;
    }
    let by = item.str("by")?;
    PARTS.iter().copied().find(|part| *part == by)
}

/// The note over such a message once it goes: "Pull requests sent this."
/// One to a Helper that lets it change files says so, whoever sent it.
fn sent_by(item: &J) -> Option<String> {
    let edits = item.str("access") == Some("edits");
    match sender(item) {
        Some(who) if who == AT_RESET => Some("Moonship sent this at the plan's reset.".to_owned()),
        Some(who) if edits => Some(format!("{who} sent this. Edits allowed.")),
        Some(who) => Some(format!("{who} sent this.")),
        None => edits.then(|| "Edits allowed.".to_owned()),
    }
}

/// The id of the note over a message that says who sent it: named for the
/// scheduled task, whose note came first, and the same for every sender.
fn mark_of(id: &str) -> String {
    format!("{id}-task")
}

/// A scheduled task's mark on the words of `request`, as its run tells
/// them: never a program's in a Terminal.
fn task_of(who: &Who, request: &J) -> Option<J> {
    let task = request.get("task").filter(|_| !who.inside)?;
    let id = task.str("id").filter(|id| crate::projects::valid_id(id))?;
    let name = task.str("name").filter(|n| n.len() <= 300 && !n.chars().any(char::is_control))?;
    let mut marked = J::obj().with("id", id).with("name", name);
    // The run's process, while its words wait.
    if let Some(run) = task.num("run").filter(|n| *n >= 1.0 && *n <= f64::from(i32::MAX)) {
        marked.set("run", run.floor());
    }
    Some(marked)
}

/// Whether `request` is what the person writes: a message of theirs, or
/// their answer to a question, an approval or a plan. Not what a program
/// says, a scheduled task or the chat itself at its plan's reset, nor a
/// message that only goes back to its place.
fn by_the_person(who: &Who, request: &J) -> bool {
    !who.inside && !who.at_reset() && match request.str("do") {
        Some("send") => task_of(who, request).is_none() && !request.flag("scheduled") && !request.flag("hold"),
        Some("answer") => true,
        _ => false,
    }
}

/// Who asks: a program in one of the person's Terminals, or the person
/// from a window, a phone or a shell outside Moonship.
#[derive(Debug, Clone, Default)]
pub struct Who {
    pub inside: bool,
    /// How an answer names them: "Ada's iPhone".
    pub by: String,
}

impl Who {
    /// The chat itself at its plan's reset, going on as it was asked to:
    /// no person's new message.
    pub fn reset() -> Who {
        Who { inside: false, by: RESET.to_owned() }
    }

    /// What a turn says of them that they stopped: none of the person, who
    /// knows. A program in a Terminal is named by that.
    fn stopper(&self) -> Option<J> {
        if !self.inside {
            return None;
        }
        let told = J::obj().with("as", "agent");
        Some(match self.by.strip_prefix("Terminal ").and_then(|number| number.parse::<u32>().ok()) {
            Some(number) => told.with("terminal", f64::from(number)),
            None if self.by.is_empty() => told,
            None => told.with("name", self.by.as_str()),
        })
    }

    /// Whether it is the chat itself at its plan's reset.
    pub fn at_reset(&self) -> bool {
        !self.inside && self.by == RESET
    }
}

/// How the chat itself is named at its plan's reset: no client is ever
/// named so, as a client's name holds no control character.
const RESET: &str = "\u{1}reset";

#[derive(Debug)]
struct Entry {
    id: String,
    kind: String,
    at: f64,
    turn: Option<String>,
    /// The `n` of its last change in this epoch.
    n: u64,
    /// In memory: since the last turn began, or not yet written.
    item: Option<J>,
    /// Its last line in the journal.
    place: Option<(u64, u32)>,
    /// The item in memory says more than its last line.
    dirty: bool,
    /// What it is to its turn, once that was looked at.
    marks: std::cell::Cell<Option<sight::Marks>>,
    /// The end of what it prints in colours, as clients are shown it, and how
    /// much was left out before that: read on with each piece, where all of
    /// it was gone through again.
    prints: Option<(Printed, f64)>,
}

#[derive(Debug)]
struct Growth {
    id: String,
    field: &'static str,
    /// Length of the field before, in UTF-16 units, as the client has it.
    from: usize,
    text: String,
}

#[derive(Debug)]
struct Upload {
    id: String,
    name: String,
    kind: String,
    bytes: u64,
    got: u64,
    path: std::path::PathBuf,
    /// A message took it: it is the conversation's from then on.
    sent: bool,
}

#[derive(Debug)]
pub struct Talk {
    pub chat: String,
    pub epoch: String,
    pub head: J,
    n: u64,
    journal: Journal,
    entries: Vec<Entry>,
    ids: HashMap<String, usize>,
    gone: Vec<(String, u64)>,
    /// The disk did not take an item that is shown: it is written again once
    /// the disk takes one ([`Talk::writes_again`]).
    unwritten: bool,
    next_id: u64,
    /// What its own ids begin with: "i", and for a conversation that is kept
    /// nowhere its epoch, too. The next one to follow it counts anew, and
    /// what a client keeps by an id, such as a picture, is not that one's.
    own: String,
    /// What a chat of before could not type, taken in here: kept again, as
    /// what is its own, while it is still not sent.
    taken: Vec<String>,
    /// The files it took them from, removed once it has them kept.
    claims: super::unsent::Claims,
    /// When what was kept there and could not be read is asked for again.
    unread_again: Option<Instant>,
    /// The conversation it took them in for: one known later, as a chat
    /// resumed or begun anew, takes in its own then.
    unsent_for: String,
    /// What a chat that follows has of the person's and the agent has not,
    /// on the disk as it changes ([`Talk::hold_unsent`]).
    holds: super::unsent::Holds,
    /// The keys of those the agent has, which the next chat that follows its
    /// Terminal is to know, too.
    typed: super::typed::Typed,
    /// Of the messages on their way, those the driver has not typed yet
    /// (`Driver::types`).
    untyped: Vec<String>,
    /// Of those taken in, the ones that may have gone, each with how many of
    /// the same words the agent's record had without it.
    doubts: Vec<(String, usize)>,
    /// Those that may have arrived and were put away (`not_sent`).
    let_go: Vec<J>,
    next_at: f64,
    out: Vec<String>,
    growth: Vec<Growth>,
    gathering: Option<Instant>,
    running: Option<String>,
    held: Option<String>,
    /// Why what waited was held until the last of it was taken away.
    was_held: Option<String>,
    /// The message typed in the agent's own program that waited there last,
    /// and begins a turn: said before that, whatever happened meanwhile.
    waited: Option<String>,
    /// What the driver told of the state.
    told: J,
    state_text: String,
    stopping: Option<Instant>,
    /// The stop asked has not ended the turn in `STOP_GRACE`.
    stuck: bool,
    /// What waits stays there after that stop, for the person's word.
    stop_holds: bool,
    /// Who asked for it first.
    stopper: Option<Who>,
    /// The words that are to come back from the agent.
    returns: stopped::Returns,
    /// The person has the words back that were said first, before what waits
    /// (0.55): what they send next goes before that, too.
    goes_first: bool,
    /// What works in the background, and what became of it where the agent's
    /// program is gone.
    lost: lost::Lost,
    /// The note that has the button to go on.
    carries: Option<String>,
    /// The failures that still have what helps.
    helps: Vec<String>,
    /// When a long conversation has to be looked at again: it may have been
    /// left for an hour then.
    cools: Option<Instant>,
    /// What is told of one that is, and what was chosen for it.
    cold: cold::Cold,
    /// The servers it started.
    serving: serving::Serving,
    tasks: tasks::Tasks,
    /// That the disk is nearly full was said.
    said_full: bool,
    /// When one that is left alone is compacted by itself, and the turn after
    /// which that was done last.
    idles: Option<Instant>,
    idled: Option<String>,
    /// Whether that is wanted, as a test has it; else as the settings say.
    idles_wanted: Option<bool>,
    keys: VecDeque<(String, String)>,
    /// The last request to plan first, for the words sent right behind it.
    plan: Option<unplanned::PlanAsked>,
    /// Each send's key, by the user item it made.
    sends: HashMap<String, String>,
    uploads: Vec<Upload>,
    /// Where files uploaded come, when not beside the journal: those of a
    /// conversation kept nowhere, and not sent, go with its program.
    files: Option<std::path::PathBuf>,
    /// Items as they became whole, for the transcript in the Terminal.
    shown: Vec<J>,
    pictures: Shelf,
    /// What stands in the field of every client, unsent (0.29): its words,
    /// quotes and files, who wrote it last and when.
    draft: Option<J>,
    /// Why the one that is kept could not be read: nothing is written in its
    /// place before it was seen.
    draft_unseen: Option<String>,
    /// What the chat's panels asked that is answered later (0.29).
    later: super::asked::Later,
    /// Turns that began or ended, for their checkpoints.
    marks: Vec<Mark>,
    /// The key of the message the brief of a conversation went with.
    carrying: Option<String>,
    /// The files are being kept before a turn begins: a message that would
    /// begin one is written as sending, and goes to the agent once they are.
    pub gate: bool,
    gated: Option<J>,
    /// The agent's own program in the Terminal is asked for another
    /// conversation, and what is sent waits for that: with what waited its
    /// turn as it was asked (`there`).
    changing: Option<there::Waited>,
    /// It is on its way to another folder, or back ([`moved`]), and whether
    /// one it went to is where it stays since that was asked last.
    leaving: Option<moved::Leaving>,
    settled: bool,
    /// It goes on under another account, or went ([`carried`]).
    onward: carried::Onward,
    /// The turns that ended and were not looked at yet for what was made in
    /// them ([`Talk::take_ended`]).
    ended: Vec<String>,
    /// The place from which on the conversation is the one the Terminal
    /// shows: what stands before was said in another.
    since: f64,
    /// When its turns ran, where the files of them are kept beside the
    /// Core.
    times: Option<times::Times>,
    /// What is noted of the steps for what ran in each turn.
    ran: ran::Notes,
    /// The files of the project by their names, for a minute.
    names: super::paths::Kept,
    /// And for what stays in sight of each and is counted of it, and which of
    /// them belong together.
    sight: sight::Sight,
    joins: joins::Joins,
    /// The agent's list of what it does that stands over the field.
    list: Option<todos::List>,
    /// What the agent does now, and what each of its sub-agents.
    now: now::Now,
    subagents: subagents::Subagents,
    /// The conversations of sub-agents that clients have open.
    within: within::Within,
    /// What the agent changed in its list last.
    listed: listed::Listed,
    /// When the folders of the project's repositories were found, for the
    /// lines of commands, and which they are.
    repositories: Option<(Instant, Vec<String>)>,
    /// What a new chat that goes on from an answer of it is told in parts,
    /// until the last: the item it asked for, and the copy up to there.
    copying: Option<(String, Copied)>,
    /// Whether the files are kept before a waiting message goes by itself
    /// (0.29): the program sends it then (`send_next`), once they are, and
    /// never while it takes in what the agent tells.
    pub keeps_first: bool,
    /// Whether it goes on when its plan starts anew.
    going: going_on::GoingOn,
    /// The pull requests it opened, and those linked to it.
    pulls: pulls::Pulls,
    /// parity: how many messages went to the agent, and whether they wait
    /// for the chat to go on in the conversation its Terminal form held.
    sent_count: u64,
    taking_up: bool,
    /// The profile its agent is had through, where nothing can go through that
    /// now (`switched`).
    profile_away: Option<crate::profiles::Away>,
    /// Whether the folder is in a Git repository, as found at the start:
    /// told in the hello where it is not, for a window to say why no
    /// checkpoint was kept (0.29).
    pub outside_git: bool,
    /// Whether it is a Helper's: what waits its turn is in the Core's
    /// record and goes from there (`Driver::helper`).
    pub helper: bool,
    /// The pictures each answer shows and names, by its text, as last looked
    /// at.
    named: HashMap<String, Named>,
    /// The names given to an agent that has not answered yet, by the request.
    naming: Vec<(String, String)>,
    /// What came from this conversation (`kin`).
    kin: kin::Kin,
    /// Of what waits, the messages sent since the queue is held, which wait
    /// for the agent alone: what holds the others does not hold these.
    past: Vec<String>,
    /// The person wrote or answered since that was asked last.
    wrote: bool,
    /// Of what waits, the messages that somebody has in their field to change;
    /// and whether one came back from there since the agent was last told of
    /// what waits.
    edited: Vec<before::Edited>,
    edited_since: bool,
    /// The conversation the Terminal's own program is asked for with a
    /// message.
    asked_anew: Option<anew::Begins>,
    /// The cards of keys the agent needs, and where what was given lies.
    secrets: secret::Secrets,
    /// What the pages of MCP servers ask of those.
    page_tools: page_tools::PageTools,
    /// Its agent signs in from here.
    signing: signing::Signing,
    /// How far the agent is with what the next message goes with.
    goes: goes_with::GoesWith,
}

/// What an answer's text named, by a mark of the text: where its pictures
/// are and what it says of them, or none.
type Named = ([u8; 8], Option<(J, J)>);

/// What a person reads where the disk does not take what they asked for:
/// nothing was changed, and what they wrote is still theirs.
pub const UNKEPT: &str = "Could not keep it on disk.";
/// Why what waits is held, where the next of it could not be kept as it was to
/// go.
const UNWRITTEN: &str = "The next message could not be kept on disk.";

/// Why a message is `unsure`.
const MAY_HAVE: &str = "It may have arrived.";
/// And of one that no agent was given.
const NOT_SENT: &str = "It was not sent.";

/// Of a message kept that may have gone: how many of its words the agent's
/// record had without it.
const SAID: &str = "said";

/// Where a conversation's draft is kept: in its own folder, beside the
/// files sent in it, which go with it. A test keeps none but in its own
/// folder.
fn draft_path(chat: &str) -> Option<std::path::PathBuf> {
    #[cfg(test)]
    std::env::var_os("MOONSHIP_RESTORE")?;
    journal::valid(chat).then(|| journal::folder().map(|folder| folder.join(chat).join("draft.json")))?
}

/// The draft kept at `path`: none where there is none, or where it says
/// nothing that is one.
fn draft_at(path: &std::path::Path) -> Result<Option<J>, Trouble> {
    let kept = Store::new(path).read()?;
    Ok(kept.and_then(|kept| draft_of(&kept)))
}

fn draft_of(kept: &[u8]) -> Option<J> {
    J::parse(&String::from_utf8_lossy(kept)).filter(|draft| matches!(draft, J::Obj(_)))
}

/// Whether there is something in a draft to lose.
fn says_something(draft: &J) -> bool {
    draft.str("text").is_some_and(|text| !text.trim().is_empty()) || !draft.arr("quotes").is_empty()
}

/// The same where its files are still there for it: they may be all of it.
fn has_something(draft: &J) -> bool {
    says_something(draft) || !draft.arr("files").is_empty()
}

/// Two drafts for one field as one: what stood there first, then the other, an
/// empty line between their words. Where they say the same it is said once, with
/// the files of both.
fn joined(first: &J, then: &J) -> J {
    let words = |draft: &J| draft.str("text").unwrap_or_default().trim().to_owned();
    if words(first) == words(then) && first.arr("quotes") == then.arr("quotes") {
        let there = |file: &&J| then.arr("files").iter().any(|one| one == *file || one.str("path").is_some() && one.str("path") == file.str("path"));
        let more: Vec<J> = first.arr("files").iter().filter(|file| !there(file)).chain(then.arr("files")).cloned().collect();
        return if more.is_empty() { then.clone() } else { then.clone().with("files", J::Arr(more)) };
    }
    let both = crate::app::talk::chips::together(first, then);
    both.members().iter().fold(then.clone(), |joined, (key, value)| joined.with(key, value.clone()))
}

/// The line that says that the item `id` is in the conversation no more.
fn gone_line(id: &str) -> String {
    J::obj().with("id", id).with("kind", "gone").with("at", -1.0).text()
}

/// Whether an item still comes: it is written once it is whole.
fn streams(item: &J) -> bool {
    match item.str("kind") {
        Some("text" | "thought") => item.flag("open"),
        Some("step") => item.str("state") == Some("doing"),
        _ => false,
    }
}

/// Whether a person's message says what a kept draft says: the words
/// either went or wait their turn to go.
fn says(message: &J, words: &str) -> bool {
    matches!(message.str("state"), Some("sent" | "sending" | "waiting" | "unsure")) && message.str("text").map(str::trim) == Some(words)
}

/// Whether the message `other` says what `item` does, with its files. An agent
/// has both as one: a file by its path behind the words, or a picture, which
/// many a record has without its name. Pictures alone are then not enough to
/// know a message by: any other with one would be taken for it.
fn says_the_same(item: &J, other: &J) -> bool {
    let (words, text) = (item.str("text").unwrap_or_default(), other.str("text").unwrap_or_default());
    let (files, there) = (item.arr("files"), other.arr("files"));
    let mut said = text.split_whitespace();
    if !words.split_whitespace().all(|word| said.next() == Some(word)) {
        return false;
    }
    let more = said.next();
    if files.is_empty() {
        return more.is_none();
    }
    let named = |file: &&J| file.str("path").is_some_and(|path| !path.is_empty() && text.contains(path));
    let known = |file: &&J| there.iter().any(|one| one.str("path").is_some() && one.str("path") == file.str("path") || one.str("name") == file.str("name") && one.num("bytes") == file.num("bytes"));
    let unnamed: Vec<&J> = files.iter().filter(|file| !named(file)).collect();
    let pictures = !words.trim().is_empty() && unnamed.iter().all(|file| file.str("type").is_some_and(|kind| kind.starts_with("image/"))) && there.len() >= unnamed.len();
    // What Moonship and the agents say of a file stands in brackets.
    (unnamed.len() < files.len() || more.is_none_or(|more| more.starts_with('['))) && (pictures || unnamed.iter().all(known))
}

fn io(e: std::io::Error) -> String {
    format!("could not keep the conversation ({e})")
}

/// So long until what could not be read is asked for again.
const UNREAD: Duration = Duration::from_secs(30);

/// With so many bytes left a disk is nearly full.
const FULL: u64 = 2_000_000_000;

/// What is said of a disk with `free` bytes left.
fn nearly_full(free: u64) -> Option<String> {
    let left = if free >= 1_000_000_000 { format!("{:.1} GB", free as f64 / 1e9) } else { format!("{} MB", free / 1_000_000) };
    (free < FULL).then(|| format!("The disk is nearly full: {left} left. What the agent writes and builds fails once it is."))
}

impl Talk {
    /// A new conversation, its journal begun with `head`.
    pub fn create(chat: &str, head: J) -> Result<Talk, String> {
        let path = journal::path(chat).ok_or("no state folder for conversations")?;
        let journal = Journal::create(&path, &head).map_err(io)?;
        Ok(Self::with(chat, head, journal, Vec::new()))
    }

    /// A conversation kept nowhere: its journal, at `path`, is unlinked as
    /// soon as it is made, so that nothing of it stays, after a crash too.
    pub fn fleeting(chat: &str, head: J, path: &std::path::Path) -> Result<Talk, String> {
        let journal = Journal::fleeting(path, &head).map_err(io)?;
        let mut talk = Self::with(chat, head, journal, Vec::new());
        talk.own = format!("i{}-", talk.epoch.get(..6).unwrap_or_default());
        talk.files = Some(path.with_extension("files"));
        talk.pictures = Shelf::loose(path.with_extension("pictures"));
        Ok(talk)
    }

    /// The conversation `chat` of this computer, as its journal left it:
    /// what was being sent is `unsure`, a turn that never ended ended
    /// `unknown`, a card that waited is gone. Nothing is sent again. `first`
    /// is done to it before what was left open is ended.
    pub fn open_then(chat: &str, first: impl FnOnce(&mut Talk)) -> Result<Talk, String> {
        let path = journal::path(chat).ok_or("no state folder for conversations")?;
        let opened = match Journal::open(&path) {
            // One that goes on says in which Terminal. Any other is the program
            // before this one, which ends: without its conversation this one
            // would end as well, and its tab be gone.
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && super::holder(chat).is_none() && journal::let_go_within(&path, journal::GOES) => Journal::open(&path),
            opened => opened,
        };
        let (journal, head, seen) = opened.map_err(|e| match e.kind() {
            // One program to a conversation: it says where the other is.
            std::io::ErrorKind::WouldBlock => match super::holder(chat) {
                Some(terminal) => format!("This conversation is open in Terminal {terminal} already."),
                None => "This conversation is open in another Terminal already.".to_owned(),
            },
            _ => format!("no conversation {chat} here ({e})"),
        })?;
        journal::in_a_tab(&path);
        let mut talk = Self::with(chat, head, journal, seen);
        first(&mut talk);
        talk.settle_after_open();
        Ok(talk)
    }

    /// The turn that was open when the program went, the key of the message
    /// that opened it, and what is known of it, before `open` ends it.
    pub fn lost_turn(&self) -> Option<(J, String, Vec<J>)> {
        let talk = self;
        let turn = talk.entries.iter().rev().find(|e| e.kind == "turn")?.item.clone()?;
        if turn.get("end").is_some() {
            return None;
        }
        let id = turn.str("id")?.to_owned();
        let at = turn.num("at")?;
        // The message just before it, if one opened it: a turn the agent
        // began by itself has none, and the one before belongs to another.
        let before = talk.entries.iter().rev().filter(|e| e.at < at).find(|e| e.kind == "user" || e.kind == "turn")?;
        if before.kind != "user" {
            return None;
        }
        let opener = before.item.as_ref()?.str("key").map(str::to_owned)?;
        let items = talk.entries.iter().filter(|e| e.turn.as_deref() == Some(id.as_str())).filter_map(|e| talk.item(&e.id)).collect();
        Some((turn, opener, items))
    }

    /// Finishes a turn the program lost from what the agent's own
    /// transcript tells: its items, and how it ended (rule 8).
    pub fn finish_lost(&mut self, turn: &J, items: Vec<J>, end: Option<&'static str>) {
        self.takes_past(|talk| {
            for item in items {
                talk.put(item);
            }
        });
        self.pictures.fill();
        if let Some(end) = end {
            let mut done = turn.clone().with("end", end);
            done.remove("ms");
            self.put(done);
        }
    }

    fn with(chat: &str, head: J, journal: Journal, seen: Vec<Seen>) -> Talk {
        let draft = draft_path(chat).map_or(Ok(None), |path| draft_at(&path));
        let draft_unseen = draft.as_ref().err().map(Trouble::reason);
        let mut talk = Talk {
            chat: chat.to_owned(),
            epoch: journal::new_id().map_or_else(|_| "0".into(), |id| id[..16].to_owned()),
            head,
            n: 0,
            journal,
            entries: Vec::with_capacity(seen.len()),
            ids: HashMap::with_capacity(seen.len()),
            gone: Vec::new(),
            unwritten: false,
            next_id: 1,
            own: "i".into(),
            taken: Vec::new(),
            claims: super::unsent::Claims::default(),
            unread_again: draft_unseen.as_ref().map(|_| Instant::now()),
            unsent_for: String::new(),
            holds: super::unsent::Holds::default(),
            typed: super::typed::Typed::default(),
            untyped: Vec::new(),
            doubts: Vec::new(),
            let_go: Vec::new(),
            next_at: 1.0,
            out: Vec::new(),
            growth: Vec::new(),
            gathering: None,
            running: None,
            held: None,
            // As it may have been before this program began.
            was_held: Some(RESTARTED.into()),
            waited: None,
            told: J::obj(),
            state_text: String::new(),
            stopping: None,
            stuck: false,
            stop_holds: false,
            stopper: None,
            returns: Default::default(),
            goes_first: false,
            lost: lost::Lost::default(),
            carries: None,
            helps: Vec::new(),
            cools: None,
            cold: Default::default(),
            serving: Default::default(),
            tasks: Default::default(),
            said_full: false,
            idles: None,
            idled: None,
            idles_wanted: None,
            keys: VecDeque::new(),
            plan: None,
            sends: HashMap::new(),
            uploads: Vec::new(),
            files: None,
            shown: Vec::new(),
            pictures: Shelf::keeps(journal::folder().map(|folder| folder.join(chat))),
            draft: draft.unwrap_or_default(),
            draft_unseen,
            later: super::asked::Later::default(),
            marks: Vec::new(),
            carrying: None,
            gate: false,
            gated: None,
            changing: None,
            leaving: None,
            settled: false,
            onward: carried::Onward::default(),
            ended: Vec::new(),
            since: f64::NEG_INFINITY,
            times: None,
            ran: ran::Notes::default(),
            names: super::paths::Kept::default(),
            sight: sight::Sight::default(),
            joins: joins::Joins::default(),
            list: None,
            now: now::Now::default(),
            subagents: subagents::Subagents::default(),
            within: within::Within::default(),
            listed: listed::Listed::default(),
            repositories: None,
            copying: None,
            keeps_first: false,
            going: going_on::GoingOn::default(),
            pulls: pulls::Pulls::default(),
            sent_count: 0,
            taking_up: false,
            profile_away: None,
            outside_git: false,
            helper: false,
            named: HashMap::new(),
            naming: Vec::new(),
            kin: kin::Kin::default(),
            past: Vec::new(),
            wrote: false,
            edited: Vec::new(),
            edited_since: false,
            asked_anew: None,
            secrets: secret::Secrets::default(),
            page_tools: page_tools::PageTools::default(),
            signing: signing::Signing::default(),
            goes: goes_with::GoesWith::default(),
        };
        let mut seen = seen;
        seen.sort_by(|a, b| a.at.total_cmp(&b.at));
        for s in seen {
            // Of one that is gone too: a client may still ask for something
            // by its id, which is never another item's.
            talk.note_id(&s.id, s.at);
            if s.kind != "gone" {
                talk.entries.push(Entry { id: s.id, kind: s.kind, at: s.at, turn: s.turn, n: 0, item: None, place: Some(s.place), dirty: false, prints: None, marks: Default::default() });
            }
        }
        // Nor is the number of a file again that was sent for the draft.
        let after = talk.draft.as_ref().and_then(|draft| draft.num("after")).unwrap_or(0.0);
        talk.next_id = talk.next_id.max(after as u64);
        talk.reindex();
        // Memory holds the last turn; what waits, sends or asks is read
        // whole, as the rules need it.
        let last_turn = talk.entries.iter().rposition(|e| e.kind == "turn").unwrap_or(0);
        let kept = talk.draft_words();
        let mut spent = None;
        for index in 0..talk.entries.len() {
            let entry = &talk.entries[index];
            if index >= last_turn.saturating_sub(1) || matches!(entry.kind.as_str(), "user" | "ask") {
                let item = entry.place.and_then(|place| talk.journal.read(place));
                // A message of the person's that this chat sent after the
                // draft was kept, saying its words: the draft went, from a
                // program that keeps none (0.28).
                if let (Some((after, words)), Some(message)) = (&kept, &item)
                    && entry.kind == "user"
                    && talk.sent_after(message, *after)
                    && says(message, words)
                {
                    spent = Some(message.str("by").unwrap_or("someone").to_owned());
                }
                if let Some(item) = &item
                    && let (Some(key), "user") = (item.str("key"), entry.kind.as_str())
                {
                    // Several that waited together are one, by each one's key.
                    let with = item.arr("with").iter().filter_map(J::as_str).map(|key| (key.to_owned(), entry.id.clone()));
                    talk.sends.extend(with.chain([(key.to_owned(), entry.id.clone())]));
                }
                let keep = index >= last_turn.saturating_sub(1)
                    || item.as_ref().is_some_and(|i| matches!(i.str("state"), Some("waiting" | "sending" | "open")));
                if keep {
                    talk.entries[index].item = item;
                }
            }
        }
        talk.joins.rests = talk.rewound().is_some();
        talk.going_kept();
        if let Some(by) = spent {
            talk.spend_draft(&by, false);
        }
        talk
    }

    /// The kept draft's words, trimmed, and the number of the first
    /// message this chat sent after it: where it has both, and nothing else
    /// that a message of the same words may not have taken along (quotes,
    /// files).
    fn draft_words(&self) -> Option<(f64, String)> {
        let draft = self.draft.as_ref()?;
        let words = draft.str("text")?.trim();
        let alone = !words.is_empty() && draft.arr("quotes").is_empty() && draft.arr("files").is_empty();
        alone.then(|| Some((draft.num("after")?, words.to_owned())))?
    }

    /// Whether this chat sent `message` itself, at a client's word (it has
    /// the request's key), after a draft kept when its next message was to
    /// be number `after`. History a follower reads back has no key, and a
    /// message moved behind the draft keeps its number: neither went after
    /// it. Where this cannot be told, it did not.
    fn sent_after(&self, message: &J, after: f64) -> bool {
        let ours = message.str("id").and_then(|id| id.strip_prefix(self.own.as_str())).and_then(|n| n.parse::<u64>().ok());
        message.str("key").is_some_and(|key| !key.is_empty()) && ours.is_some_and(|n| n as f64 >= after)
    }

    /// The kept draft went as a message: an empty one stands in its place,
    /// told to every client where `tell`. Words that did not go are never
    /// let go of here. Where the disk does not take that, the message says it
    /// to the next program.
    fn spend_draft(&mut self, by: &str, tell: bool) {
        let draft = J::obj().with("text", "").with("at", js::now_ms()).with("by", by).with("after", self.next_id as f64);
        if self.keep_draft(draft.clone(), tell).is_err() {
            self.draft = Some(draft.clone());
            if tell {
                self.line(J::obj().with("draft", draft));
            }
        }
    }

    /// Keeps a draft beside the conversation, whole or not at all, and on the
    /// disk by the time it is answered: a window tells one once a second at
    /// most, and keeps its own copy without waiting for the disk. That of a
    /// chat that follows is kept for the next chat of its conversation. One
    /// that is there and was never seen, as it could not be read, is not
    /// written over: it stands above this one.
    fn keep_draft(&mut self, draft: J, tell: bool) -> Result<(), String> {
        let path = self.draft_place();
        if self.files.is_some() {
            path.as_deref().and_then(std::path::Path::parent).into_iter().for_each(super::unsent::forget_old);
        }
        let unseen = self.draft_unseen.is_some();
        let draft = match path {
            None => draft,
            Some(path) => Store::new(path).change(
                |bytes| draft_of(bytes).is_some(),
                |held| {
                    let before = held.filter(|_| unseen).and_then(draft_of).filter(has_something);
                    let draft = before.map_or_else(|| draft.clone(), |before| joined(&before, &draft));
                    Ok((New::Bytes(draft.text().into_bytes()), draft))
                },
            )?,
        };
        self.draft_unseen = None;
        self.draft = Some(draft.clone());
        if tell {
            self.line(J::obj().with("draft", draft));
        }
        Ok(())
    }

    /// Where the draft is kept: that of a chat that follows a Terminal by the
    /// conversation there.
    fn draft_place(&self) -> Option<std::path::PathBuf> {
        if self.files.is_some() { self.draft_beside(&self.unsent_for) } else { draft_path(&self.chat) }
    }

    /// Looks again at a draft that is kept and could not be read: it stands in
    /// the field once it can be, unless there are words by then.
    fn see_draft(&mut self) {
        let Some(path) = self.draft_place().filter(|_| self.draft_unseen.is_some()) else { return };
        match draft_at(&path) {
            Ok(draft) => {
                self.draft_unseen = None;
                if let Some(draft) = draft.filter(has_something).filter(|_| !self.draft.as_ref().is_some_and(has_something)) {
                    self.draft = Some(draft.clone());
                    self.line(J::obj().with("draft", draft));
                }
            }
            Err(trouble) => self.draft_unseen = Some(trouble.reason()),
        }
    }

    /// Several that waited were made one (`as_one`), and the program ended
    /// before those were taken out that are in it: each is said once.
    fn finish_one(&mut self) {
        let mut users: Vec<(String, J)> = self.entries.iter().filter(|entry| entry.kind == "user").filter_map(|entry| Some((entry.id.clone(), entry.item.clone()?))).collect();
        users.retain(|(_, item)| item.str("state") == Some("waiting"));
        let mut twice = Vec::new();
        for (id, item) in users {
            let Some(key) = item.str("key").filter(|key| !key.is_empty()) else { continue };
            let within = |entry: &&Entry| entry.kind == "user" && entry.id != id && self.item(&entry.id).is_some_and(|one| one.arr("with").iter().any(|with| with.as_str() == Some(key)));
            if let Some(one) = self.entries.iter().find(within) {
                twice.push((id, key.to_owned(), one.id.clone()));
            }
        }
        self.remove(&twice.iter().map(|(id, ..)| id.clone()).collect::<Vec<_>>());
        self.sends.extend(twice.into_iter().map(|(_, key, one)| (key, one)));
    }

    fn settle_after_open(&mut self) {
        self.goes_back_whole();
        self.find_carried();
        self.finish_one();
        let mut cut = None;
        let (mut changes, mut over) = (Vec::new(), Vec::new());
        for entry in &self.entries {
            let Some(item) = &entry.item else { continue };
            match (entry.kind.as_str(), item.str("state")) {
                ("user", Some("sending")) => changes.push(unread::read_by_now(item.clone()).with("state", "unsure").with("why", MAY_HAVE)),
                ("user", _) if item.flag("unread") => changes.push(unread::read_by_now(item.clone())),
                // Whoever changed it is gone from here.
                ("user", _) if item.get("changing").is_some() => {
                    let mut item = item.clone();
                    item.remove("changing");
                    changes.push(item);
                }
                // Nobody hears the answer to a sign-in's any more.
                ("ask", Some("open")) if item.get("signs").is_some() => over.push(entry.id.clone()),
                ("ask", Some("open")) => changes.push(item.clone().with("state", "gone")),
                ("turn", _) if item.get("end").is_none() => {
                    cut = item.num("began").or(cut);
                    changes.push(item.clone().with("end", "unknown"));
                }
                _ => {}
            }
        }
        // Its agent is gone, with what went on in the background.
        let turns = self.entries.iter().rev().filter(|entry| entry.kind == "turn").take(BEHIND);
        changes.extend(turns.filter_map(|entry| super::ran::unheard(&self.item(&entry.id)?)));
        let waited = self.waited();
        if !over.is_empty() {
            self.remove(&over);
        }
        for item in changes {
            self.put(item);
        }
        if let Some(turn) = waited {
            self.put_made(turn);
        }
        self.find_lost(cut);
        if !self.lined().is_empty() {
            self.hold(RESTARTED);
        }
    }

    /// What waits now is held, for the reason `why`.
    fn hold(&mut self, why: &str) {
        self.held = Some(why.into());
        self.was_held = None;
        self.past.clear();
    }

    /// The hold of a stop or a restart is about what waited then: once each
    /// of those is sent or taken away, nothing is held (0.29).
    fn hold_ends(&mut self) {
        if self.lined().is_empty() && matches!(self.held.as_deref(), Some(PAUSED | RESTARTED)) {
            self.was_held = self.held.take();
        }
    }

    fn note_id(&mut self, id: &str, at: f64) {
        // A note may have its number behind its name: `back-i7`.
        // An agent may call its own whatever it likes: none so high is ours.
        if let Some(n) = id.rsplit('-').next().and_then(|last| last.strip_prefix('i')?.parse::<u64>().ok()).filter(|n| *n < 1 << 48) {
            self.next_id = self.next_id.max(n + 1);
        }
        if at.is_finite() {
            self.next_at = self.next_at.max(at.floor() + 1.0);
        }
    }

    fn reindex(&mut self) {
        self.ids.clear();
        for (index, entry) in self.entries.iter().enumerate() {
            self.ids.insert(entry.id.clone(), index);
        }
        self.find_list();
    }

    pub fn new_id(&mut self) -> String {
        let id = format!("{}{}", self.own, self.next_id);
        self.next_id += 1;
        id
    }

    fn new_at(&mut self) -> f64 {
        let at = self.next_at;
        self.next_at += 1.0;
        at
    }

    /// The items of the conversation this one is a copy of. Nobody will tell
    /// here how what ran on in the background there ends.
    pub fn copies(&mut self, items: Vec<J>) {
        let items = items.into_iter().map(|item| super::ran::unheard(&item).unwrap_or(item)).collect();
        self.takes_whole(|talk| talk.import(items));
    }

    /// Items said elsewhere, in a Terminal, taken in as they are: turns
    /// that ended there end here too.
    pub fn import(&mut self, items: Vec<J>) {
        self.takes_past(|talk| {
            for item in items {
                let ended = item.str("kind") == Some("turn") && item.get("end").is_some();
                talk.put(item);
                if ended {
                    talk.running = None;
                }
            }
        });
        self.pictures.fill();
    }

    /// What the agent has of the conversation by its own ids, as the
    /// journal has it: each message that went, with its key, and each turn.
    pub fn known(&self) -> Vec<J> {
        self.entries.iter().filter(|e| matches!(e.kind.as_str(), "user" | "turn")).filter_map(|e| self.item(&e.id)).collect()
    }

    /// Waits until the pictures of a conversation that came from a Terminal
    /// are kept.
    pub fn kept(&mut self) {
        self.pictures.filled();
    }

    /// The key of the last message that went to the agent.
    pub fn last_key(&self) -> Option<String> {
        self.entries.iter().rev().filter(|e| e.kind == "user").find_map(|e| {
            let item = e.item.clone().or_else(|| self.journal.read(e.place?))?;
            (item.str("state") == Some("sent")).then(|| item.str("key").map(str::to_owned)).flatten()
        })
    }

    /// The branch its folder was on as its last turn ended (0.53).
    pub fn last_branch(&self) -> Option<String> {
        let last = self.entries.iter().rfind(|e| e.kind == "turn")?;
        let item = last.item.clone().or_else(|| self.journal.read(last.place?))?;
        item.get(CHECKPOINT)?.str("branch").filter(|branch| !branch.is_empty()).map(str::to_owned)
    }

    /// The agent goes on as its own program in the Terminal.
    fn in_terminal(&self) -> bool {
        self.told.str("form") == Some("terminal")
    }

    /// Messages wait while the agent's own program has the conversation,
    /// whichever agent it is: it may hold another by the time the chat is
    /// back (parity). And while the chat waits to go on in that one.
    fn holds(&self) -> bool {
        self.in_terminal() || self.taking_up || self.cold.compacts() || self.profile_away.is_some()
    }

    /// Nobody here sent what runs: it began by itself as work in the
    /// background was over.
    fn held_by_return(&self) -> Option<String> {
        let name = if self.head.str("agent") == Some("claude") { "Claude" } else { self.head.str("name").unwrap_or("the agent") };
        (self.running.is_some() && self.told.flag("woken")).then(|| format!("They go once {name} is done with what its work in the background brought back."))
    }

    /// Why waiting messages wait, where the form holds them: in one line
    /// with the turn under way where that holds them too, the nearer first.
    /// Back from the Terminal they still wait for the turn; the chat goes
    /// on in the conversation the Terminal began only once it is over.
    fn held_by_form(&self) -> Option<String> {
        if let Some(away) = &self.profile_away {
            return Some(format!("They wait until its profile {} is there again.", away.id));
        }
        let turn = self.running.is_some();
        let why = match (self.in_terminal(), self.taking_up) {
            (true, _) if turn => Some("They go once the chat is back from the Terminal and the turn under way is over."),
            (true, _) => Some("They go once the chat is back from the Terminal."),
            (false, true) if turn => Some("They go once the turn under way is over and the chat goes on in the conversation the Terminal began."),
            (false, true) => Some("They go once the chat goes on in the conversation the Terminal began."),
            (false, false) => None,
        };
        why.map(str::to_owned)
    }

    /// Messages wait for the chat to go on in the conversation its
    /// Terminal form held, while its agent finishes in the one before.
    pub fn taking_up(&mut self, on: bool) {
        self.taking_up = on;
    }

    /// How many messages went to the agent.
    pub fn sent(&self) -> u64 {
        self.sent_count
    }

    /// Whether a turn runs.
    pub fn working(&self) -> bool {
        self.running.is_some()
    }

    /// Whether a message was given and goes to the agent as soon as its files
    /// are kept: it is none of those that wait any more.
    pub fn on_its_way(&self) -> bool {
        self.gated.is_some()
    }

    /// Whether one goes next: such a one, or the first of those that wait,
    /// with nothing before it but its files and the last agent's end.
    pub fn one_goes(&self) -> bool {
        self.on_its_way() || self.due().is_some()
    }

    /// The turn that runs, by its id.
    pub fn running_turn(&self) -> Option<&str> {
        self.running.as_deref()
    }

    #[cfg(test)]
    fn n(&self) -> u64 {
        self.n
    }

    /// The end of the last turn, if it ended.
    pub fn last_end(&self) -> Option<String> {
        let turn = self.entries.iter().rev().find(|e| e.kind == "turn")?;
        turn.item.as_ref()?.str("end").map(str::to_owned)
    }

    /// How many commands the agent began in the background go on, which it waits
    /// for: none once its person went back to before a message, or stopped it
    /// and has the words again (0.55). Those of its sub-agents are theirs.
    pub fn left_running(&self) -> usize {
        if self.joins.rests {
            return 0;
        }
        let left = |item: &J| item.str("verb") == Some("run") && item.flag("background") && item.str("state") == Some("doing") && item.str("by") != Some("you") && item.get("in").is_none();
        self.now.at_work().filter_map(|step| self.memory(step)).filter(|step| left(step)).count()
    }

    /// What the last turn came to, for the row of the list: done, the
    /// first sentence of its last answer; failed, the reason it was told.
    pub fn last_words(&self) -> Option<String> {
        let turn = self.entries.iter().rev().find(|e| e.kind == "turn")?;
        let item = turn.item.as_ref()?;
        let (kind, field) = match item.str("end")? {
            "done" => ("text", "text"),
            "failed" => ("note", "text"),
            _ => return None,
        };
        // The main agent's words: a sub-agent's report is not the answer.
        let said = self.entries.iter().rev().take_while(|e| e.id != turn.id).filter(|e| e.kind == kind && e.turn.as_deref() == Some(turn.id.as_str())).find_map(|e| {
            let item = e.item.as_ref().filter(|i| i.get("in").is_none())?;
            (kind == "text" || item.str("tone") == Some("bad")).then(|| item.str(field).map(str::to_owned)).flatten()
        })?;
        let line = super::show::sentence(&if kind == "text" { super::visuals::line::without(&said) } else { said.into() });
        (!line.is_empty()).then_some(line)
    }

    /// The last `count` items, oldest first.
    pub fn recent(&self, count: usize) -> Vec<J> {
        let start = self.entries.len().saturating_sub(count);
        self.entries[start..].iter().filter_map(|e| self.item(&e.id)).collect()
    }

    /// How many items it has.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// What the conversation is called: as its agent names it, or a person
    /// did, else by the first thing a person said in it, which is kept until
    /// another begins in this chat. Nothing before that.
    pub fn title(&mut self) -> Option<&str> {
        self.named_aside();
        if self.head.str("title").is_none()
            && let Some(said) = self.first_said()
        {
            self.chosen("title", &J::Str(said));
        }
        self.head.str("title")
    }

    /// The item `id` as it is now, from memory or the journal.
    pub fn item(&self, id: &str) -> Option<J> {
        let entry = &self.entries[*self.ids.get(id)?];
        entry.item.clone().or_else(|| self.journal.read(entry.place?))
    }

    fn memory(&self, id: &str) -> Option<&J> {
        self.entries[*self.ids.get(id)?].item.as_ref()
    }

    pub fn take_out(&mut self) -> Vec<String> {
        self.opens_now();
        self.waits_still();
        self.counts_again();
        std::mem::take(&mut self.out)
    }

    pub fn take_shown(&mut self) -> Vec<J> {
        std::mem::take(&mut self.shown)
    }

    fn line(&mut self, body: J) {
        self.n += 1;
        let mut line = J::obj().with("n", self.n);
        if let (J::Obj(members), J::Obj(all)) = (body, &mut line) {
            all.extend(members);
        }
        self.out.push(line.text());
    }

    /// Makes an item new or whole again: in order, numbered, written to
    /// the journal unless it still streams, and told to every client.
    /// Whether it is on the disk (one still streaming is told only). What
    /// came about is so and is shown, whatever the disk does; what a person
    /// asks for is not (`keep`).
    pub fn put(&mut self, item: J) -> bool {
        self.takes_in(item, false)
    }

    /// The same for what a person wrote or changed, which is done once it is
    /// on the disk. Where that does not take it nothing is changed and nobody
    /// is told: whoever asked has what they wrote still, and hears why.
    fn keep(&mut self, item: J) -> Result<(), String> {
        if self.takes_in(item, true) { Ok(()) } else { Err(UNKEPT.to_owned()) }
    }

    fn takes_in(&mut self, item: J, asked: bool) -> bool {
        self.flush_growth();
        let item = if std::mem::take(&mut self.sight.made) { item } else { self.carry(item) };
        let item = self.accessed(item);
        let item = self.without_keys(item);
        let item = self.printed_still(item);
        let mut item = self.name_pictures(item);
        super::media::give(&mut item, self.folder());
        let listed = listed::Beside::of(&item);
        let Some(item) = self.normalize(item) else { return false };
        let item = self.remembers(item);
        let item = self.finds(item, None);
        let item = self.joined(self.helped(item));
        let item = self.subagents.keeps(item);
        let item = self.knows_still(item);
        let item = self.came(item);
        let item = self.in_sight(item);
        let id = item.str("id").unwrap_or_default().to_owned();
        self.growth.retain(|g| g.id != id);
        let kind = item.str("kind").unwrap_or_default().to_owned();
        let at = item.num("at").unwrap_or(0.0);
        let turn = item.str("turn").map(str::to_owned);
        let streams = streams(&item);
        // What works in the background is kept as it begins: the program may
        // end before anybody tells how it went.
        let place = if streams && !self.begins_to_work(&item) {
            None
        } else {
            // What a person said is nowhere else once the field is empty.
            let sync = kind == "user" && matches!(item.str("state"), Some("sending" | "waiting"));
            self.journal.append(&item.text(), sync).ok()
        };
        if asked {
            // What waits is on the disk of a chat that follows, too; what is
            // to be typed there now does not wait for it ([`Holds`]).
            let waits = item.str("state") == Some("waiting");
            if place.is_none() || !self.holds_with(&[(id.clone(), Some(item.clone()))], waits) {
                return false;
            }
        }
        // Once the disk takes something again it takes what it owes as well.
        self.unwritten |= place.is_none() && !streams;
        if place.is_some() {
            self.writes_again();
        }
        if !streams {
            self.shown.push(item.clone());
        }
        let wire = wire(&item);
        self.line(J::obj().with("set", J::Arr(vec![wire])));
        let n = self.n;
        let entry = Entry { id: id.clone(), kind: kind.clone(), at, turn, n, item: Some(item.clone()), place, dirty: streams || place.is_none(), prints: None, marks: Some(sight::Marks::of(&item)).into() };
        let new = !self.ids.contains_key(&id);
        let (mut before, mut was) = (None, None);
        match self.ids.get(&id).copied() {
            Some(index) => {
                let moved = self.entries[index].at != at;
                let old = std::mem::replace(&mut self.entries[index], entry);
                if place.is_none() {
                    self.entries[index].place = old.place;
                }
                was = old.marks.get();
                before = old.item.or_else(|| old.place.filter(|_| matches!(kind.as_str(), "turn" | "plan")).and_then(|place| self.journal.read(place)));
                if moved {
                    let entry = self.entries.remove(index);
                    let to = self.entries.partition_point(|e| e.at <= entry.at);
                    self.entries.insert(to, entry);
                    self.reindex();
                }
            }
            None => {
                let to = self.entries.partition_point(|e| e.at <= at);
                if to == self.entries.len() {
                    self.ids.insert(id.clone(), to);
                    self.entries.push(entry);
                } else {
                    self.entries.insert(to, entry);
                    self.reindex();
                }
            }
        }
        self.gone.retain(|(g, _)| *g != id);
        self.after_put(&item, new);
        self.ran_note(&item, before.as_ref(), new);
        self.sight_note(&item, was, before.as_ref());
        self.joins_note(&item, was, before.as_ref());
        self.within_note(&item, new);
        self.pulls_note(&item);
        self.serving_note(&item);
        if let Some(from) = listed {
            self.list_note(&item, before.as_ref(), from);
        }
        let held = kind != "user" || self.message_is(&item);
        let kept = held && (streams || place.is_some());
        if kept {
            self.draft_went(&item);
        }
        kept
    }

    /// A message of the person's that this chat sent after the draft was kept,
    /// saying its words, took the draft along: once it is on the disk, for the
    /// words are nowhere else from then on.
    fn draft_went(&mut self, item: &J) {
        if item.str("kind") == Some("user")
            && let Some((after, words)) = self.draft_words()
            && self.sent_after(item, after)
            && says(item, &words)
        {
            self.spend_draft(item.str("by").unwrap_or("someone"), true);
        }
    }

    /// What the disk did not take as it came about is written once it takes
    /// something again. Whether all that is shown is there.
    fn writes_again(&mut self) -> bool {
        if !self.unwritten {
            return true;
        }
        for entry in self.entries.iter_mut().filter(|entry| entry.dirty) {
            let Some(item) = entry.item.as_ref().filter(|item| !streams(item)) else { continue };
            let Ok(place) = self.journal.append(&item.text(), false) else { return false };
            (entry.place, entry.dirty) = (Some(place), false);
        }
        self.unwritten = false;
        true
    }

    /// Whether all that is said here is on the disk, and will be read by the
    /// next program of this conversation.
    pub fn is_written(&mut self) -> bool {
        self.writes_again() && self.journal.flush().is_ok()
    }

    /// Whether another program can go on with this conversation from what is on
    /// the disk: that has all of it, what it took in of a chat before, too.
    pub fn hands_over(&mut self) -> bool {
        self.let_go_unsent();
        self.claims.is_empty() && self.is_written()
    }

    /// Has a chat that follows hold what it would with these items, each as it
    /// is to be, and where, or gone, before anybody is told of them: whether it
    /// does, on the disk where `flushed`. What it holds is as it was where not.
    fn holds_with(&mut self, items: &[(String, Option<J>)], flushed: bool) -> bool {
        if self.files.is_none() {
            return true;
        }
        let mut was = Vec::new();
        for (id, item) in items {
            let before = self.ids.get(id).map(|&index| (index, self.entries.remove(index)));
            let at = item.as_ref().and_then(|item| item.num("at")).or(before.as_ref().map(|(_, entry)| entry.at)).unwrap_or(f64::MAX);
            let to = self.entries.partition_point(|entry| entry.at <= at);
            let item = Some(item.clone().unwrap_or_default());
            self.entries.insert(to, Entry { id: id.clone(), kind: "user".into(), at, turn: None, n: 0, item, place: None, dirty: true, prints: None, marks: Default::default() });
            self.reindex();
            was.push((to, before));
        }
        let held = self.hold_unsent() && (!flushed || self.holds.settle());
        for (to, before) in was.into_iter().rev() {
            self.entries.remove(to);
            if let Some((index, entry)) = before {
                self.entries.insert(index, entry);
            }
        }
        self.reindex();
        if !held {
            self.hold_unsent();
        }
        held
    }

    /// A message of the person's is new, or another than it was: one taken
    /// in that may have gone is looked for, and what a chat that follows
    /// holds is kept with it. Whether it is.
    fn message_is(&mut self, item: &J) -> bool {
        let (id, state) = (item.str("id").unwrap_or_default(), item.str("state"));
        if state != Some("sending") {
            self.untyped.retain(|untyped| untyped != id);
        }
        if state == Some("sent") && self.files.is_some() && self.of_the_person(id) {
            self.is_typed(id);
        }
        if state == Some("sent") && !self.doubts.is_empty() {
            let doubts = std::mem::take(&mut self.doubts);
            let (went, left): (Vec<_>, Vec<_>) = doubts.into_iter().partition(|(id, said)| self.item(id).is_some_and(|item| self.said(&item) > *said));
            self.doubts = left;
            let went: Vec<String> = went.into_iter().map(|(id, _)| id).collect();
            went.iter().for_each(|id| self.is_typed(id));
            self.remove(&went);
        }
        !self.of_the_person(id) || self.hold_unsent()
    }

    /// The agent has the message `id`. Whoever says it again by a key it was
    /// sent with is told so, also by the next program.
    fn is_typed(&mut self, id: &str) {
        let keys = self.sends.iter().filter(|(_, of)| *of == id).map(|(key, _)| key.clone()).collect();
        self.typed.has(id, keys);
    }

    /// Whether the message `id` was given here, or taken in from a chat
    /// before: none that the agent's record alone tells of.
    fn of_the_person(&self, id: &str) -> bool {
        id.starts_with(&self.own) || id.ends_with(WITH) || self.taken.iter().any(|taken| taken == id)
    }

    /// The other messages that say what `item` does: where each stands among
    /// all, before it or after, and its state.
    fn same(&self, item: &J) -> Vec<(std::cmp::Ordering, String)> {
        let id = item.str("id");
        let says = |other: &J| says_the_same(item, other);
        let place = id.and_then(|id| self.ids.get(id)).copied().unwrap_or(usize::MAX);
        let others = self.entries.iter().enumerate().filter(|(_, e)| e.kind == "user" && Some(e.id.as_str()) != id);
        others.filter_map(|(at, e)| self.item(&e.id).filter(says).map(|other| (at.cmp(&place), other.str("state").unwrap_or_default().to_owned()))).collect()
    }

    /// How many other messages say what `item` does and went to the agent.
    fn said(&self, item: &J) -> usize {
        self.same(item).iter().filter(|(_, state)| state == "sent").count()
    }

    /// An answer that names pictures' files shows them (0.31), and so does a
    /// command that saved some of Moonship's browser (0.39): looked at once
    /// for each of its texts, as its program has them on this computer.
    fn name_pictures(&mut self, mut item: J) -> J {
        // An answer, or what a tool of the agent's said it saved (a
        // screenshot): not a command's output, which may list many.
        let field = match (item.str("kind"), item.str("verb")) {
            (Some("text"), _) if item.get("pictures").is_none() || self.ends(&item) => return self.shows(item),
            (Some("step"), Some("tool")) if item.str("state") != Some("doing") => "out",
            (Some("step"), Some("run")) if item.str("state") == Some("done") => "what",
            _ => return item,
        };
        if item.get("pictures").is_some() {
            return item;
        }
        let names = |text: &&str| if field == "what" { text.contains("moonship") } else { text.contains('/') };
        let (Some(id), Some(text)) = (item.str("id").map(str::to_owned), item.str(field).filter(names).map(str::to_owned)) else { return item };
        let mark: [u8; 8] = crate::sys::sha256(text.as_bytes())[..8].try_into().unwrap_or_default();
        if let Some((known, got)) = self.named.get(&id)
            && *known == mark
        {
            if let Some((from, pictures)) = got {
                item.set(pictures::FROM, from.clone());
                item.set("pictures", pictures.clone());
            }
            return item;
        }
        let folder = self.head.str("folder").unwrap_or_default();
        if field == "what" {
            let paths: Vec<_> = super::ran::left(&item, item.str(super::ran::HERE), folder).into_iter().filter(|left| !left.clip).map(|left| left.path).collect();
            if paths.is_empty() {
                return item;
            }
            // Written as it ran, which nobody knows of one read later that
            // tells no time.
            let Some(ended) = item.num(super::ran::ENDED).or_else(|| self.ran.now()) else { return item };
            let from = ended - item.num("ms").unwrap_or(10.0 * 60_000.0) - 2000.0;
            pictures::files_of(&mut item, &paths, Some((from, ended + 2000.0)));
        } else {
            let home = std::env::var("HOME").ok();
            pictures::files(&mut item, &pictures::named_in(&text, folder, home.as_deref()));
        }
        if self.named.len() >= 512 {
            self.named.clear();
        }
        let got = item.get(pictures::FROM).cloned().zip(item.get("pictures").cloned());
        self.named.insert(id, (mark, got));
        item
    }

    /// An item with `id`, `kind` and `at` first, then `turn`, then the
    /// rest; `at` and `turn` given where it has none.
    fn normalize(&mut self, item: J) -> Option<J> {
        let J::Obj(mut members) = item else { return None };
        // What is inside a step belongs to that step's turn.
        let parent = members.iter().find(|(k, _)| k == "in").and_then(|(_, v)| v.as_str()).and_then(|step| self.ids.get(step)).and_then(|&i| self.entries[i].turn.clone());
        let mut take = |name: &str| members.iter().position(|(k, _)| k == name).map(|at| members.remove(at).1);
        let id = take("id").and_then(|v| v.as_str().map(str::to_owned)).filter(|id| !id.is_empty() && id.len() <= 64 && !id.contains(['"', '\\']))?;
        let kind = take("kind").and_then(|v| v.as_str().map(str::to_owned)).filter(|k| !k.is_empty() && !k.contains(['"', '\\']))?;
        let ahead = take(AHEAD_OF);
        let known = self.ids.get(&id).map(|&i| (self.entries[i].at, self.entries[i].turn.clone()));
        let at = match take("at").and_then(|v| v.as_num()).filter(|n| n.is_finite()) {
            Some(at) => at,
            None => match &known {
                Some((at, _)) => *at,
                None => ahead.as_ref().and_then(J::as_str).and_then(|id| self.ahead(id)).unwrap_or_else(|| self.new_at()),
            },
        };
        // Where its pictures are is for this program alone.
        if let Some(from) = take(pictures::FROM) {
            self.pictures.take(&id, &from);
        }
        let noted = [super::ran::PART, super::ran::TAME, super::ran::ENDED, super::ran::HERE].map(&mut take);
        self.ran.told(&id, noted);
        let wrote = take(now::WROTE);
        if take(unread::WAITED).is_some() {
            self.waited = Some(id.clone());
        }
        let turn = match take("turn") {
            Some(J::Str(turn)) => Some(turn),
            Some(_) => None,
            None if kind == "turn" || kind == "user" => None,
            None => known.and_then(|k| k.1).or(parent).or_else(|| self.running.clone()),
        };
        if kind != "turn" && !members.iter().any(|(key, _)| key == "when") {
            let state = members.iter().find(|(key, _)| key == "state").and_then(|(_, state)| state.as_str());
            if let Some(when) = self.came_about(&id, &kind, state, wrote.as_ref().and_then(J::as_num)) {
                members.push(("when".to_owned(), J::Num(when.round())));
            }
        }
        self.now.wrote(wrote);
        self.note_id(&id, at);
        let mut first = vec![("id".to_owned(), J::Str(id)), ("kind".to_owned(), J::Str(kind)), ("at".to_owned(), J::Num(at))];
        if let Some(turn) = turn {
            first.push(("turn".to_owned(), J::Str(turn)));
        }
        first.extend(members);
        let mut item = J::Obj(first);
        // What shows the choices of a question is of use while it is open.
        if item.str("kind") == Some("ask") && item.str("state") != Some("open") {
            unshown(&mut item);
        }
        // A step that did not get through is not called done.
        if let Some(title) = super::tried::title(&item) {
            item.set("title", title);
        }
        // What a program printed is kept as a Terminal shows it, its colours
        // the only codes in it (0.51), and as its last megabyte, as one that
        // grows is: what `item` gives, and no more on the disk.
        if let Some(settled) = item.str("out").and_then(super::printed::settled) {
            item.set("out", settled);
        }
        if let Some(out) = item.str("out").filter(|out| out.len() > OUT_KEPT).map(str::to_owned) {
            let (kept, dropped) = tail(&out, OUT_KEPT);
            let cut = item.num("cut").unwrap_or(0.0) + dropped as f64;
            item.set("out", kept);
            item.set("cut", cut);
        }
        Some(self.in_short(item))
    }

    /// When an item came about that is told without that: as it was told
    /// first, else when its agent wrote it down, else now, where it is said or
    /// done now. A message that waited, when it goes.
    fn came_about(&self, id: &str, kind: &str, state: Option<&str>, wrote: Option<f64>) -> Option<f64> {
        let wrote = wrote.filter(|when| *when > 0.0);
        // What a client sends is said now, also where the rest is read back.
        let now = || if kind == "user" && matches!(state, Some("waiting" | "sending")) { Some(js::now_ms()) } else { self.ran.now() };
        let Some(entry) = self.ids.get(id).map(|&index| &self.entries[index]) else { return wrote.or_else(now) };
        let goes = |old: &J| kind == "user" && old.str("state") == Some("waiting") && state != Some("waiting");
        match &entry.item {
            Some(old) if goes(old) => wrote.or_else(now),
            Some(old) => old.num("when").or(wrote),
            None => wrote.or_else(|| self.journal.read(entry.place?)?.num("when")),
        }
    }

    /// An item with its command as a line has it.
    fn in_short(&mut self, mut item: J) -> J {
        // A command that first goes into the chat's own folder is named
        // without that in a step's line, and one that goes into another
        // repository of the project with the way there; `what` stays whole.
        // So is a command asked to run, in the row of the list only: the
        // card shows `code` whole.
        let field = match (item.str("kind"), item.str("verb"), item.str("title")) {
            (Some("step"), Some("run"), _) => Some("what"),
            (Some("ask"), _, Some("Run this command?")) => Some("code"),
            _ => None,
        };
        // What its agent wrote over a command says what it is for.
        if field == Some("what")
            && item.get("about").is_none()
            && let Some(over) = item.str("what").and_then(super::drive::claude::tools::written_over)
        {
            item.set("about", over);
        }
        if let Some(field) = field {
            match item.str(field).and_then(|command| self.short(command)) {
                Some(short) => item.set("short", short),
                None => drop(item.remove("short")),
            }
        }
        item
    }

    /// `command` as a line has it, where that is shorter.
    fn short(&mut self, command: &str) -> Option<String> {
        let folder = self.head.str("folder").unwrap_or_default();
        let known = &mut self.repositories;
        let mut rest = super::drive::prepared(command);
        while let Some(then) = super::drive::short(rest, folder) {
            rest = super::drive::prepared(then);
        }
        let beside = super::drive::beside(rest, folder, || {
            known.take_if(|(found, _)| found.elapsed() >= FOUND);
            let found = || several::of(std::path::Path::new(folder)).into_iter().map(|place| place.folder.display().to_string()).collect();
            &known.get_or_insert_with(|| (Instant::now(), found())).1
        });
        beside.or_else(|| (rest.len() < command.trim_start().len()).then(|| rest.to_owned()))
    }

    /// What follows an item: a turn that begins, or ends. A new turn lets
    /// memory go of what came before it.
    fn after_put(&mut self, item: &J, new: bool) {
        if let Some(times) = self.times.as_mut() {
            times.note(item);
        }
        let when = self.now.note(item);
        self.subagents.note(item, when);
        self.note_list(item, new);
        self.may_have_ended(item);
        self.went_on(item);
        // Typed there since the stop, as the agent went on with another.
        if new && item.flag("unread") && self.running.is_some() && self.held.as_deref() == Some(PAUSED) && self.typed_there() {
            self.held = None;
        }
        if item.str("kind") != Some("turn") {
            return;
        }
        let id = item.str("id").unwrap_or_default().to_owned();
        if new {
            self.forget_before(item.num("at").unwrap_or(0.0));
        }
        match item.str("end") {
            None if self.running.as_deref() != Some(&id) => {
                if new {
                    self.marks.push(Mark::Began { turn: id.clone() });
                }
                self.running = Some(id.clone());
                self.stopping = None;
                self.stuck = false;
                // What ended the program before this one ends nothing of this.
                self.lost.cause = None;
                // The person went on there: what waited goes after it.
                if self.held.as_deref() == Some(PAUSED) && self.typed_there() {
                    self.held = None;
                }
            }
            Some(end) if self.running.as_deref() == Some(&id) => {
                let end = end.to_owned();
                self.settle(&end);
            }
            _ => {}
        }
    }

    /// Lets go of what memory holds of every item that is on the disk as
    /// it is, older than `at`, and waits for nothing.
    fn forget_before(&mut self, at: f64) {
        for entry in &mut self.entries {
            if entry.at >= at || entry.dirty || entry.place.is_none() {
                continue;
            }
            let waits = entry.item.as_ref().is_some_and(|i| matches!(i.str("state"), Some("waiting" | "sending" | "open")));
            if !waits {
                entry.item = None;
            }
        }
    }

    /// However the running turn ends, everything open in it ends with it
    /// (rule 3); after a failed one the queue is held (rule 4), until one
    /// ends well, and after one the person stopped in the agent's own
    /// program as after Stop here; else the next waiting message goes.
    fn settle(&mut self, end: &str) {
        let Some(turn) = self.running.take() else { return };
        // Claude Code tells that nobody is signed in, and never that somebody
        // is.
        if end == "done" {
            self.told.remove("signin");
        }
        if let Some(item) = self.item(&turn) {
            let checkpoint = item.get(CHECKPOINT).cloned().unwrap_or_default();
            self.marks.push(Mark::Ended { turn: turn.clone(), checkpoint, began: item.num("began").unwrap_or(0.0) });
            self.ended.push(turn.clone());
            self.ran_waits(&turn);
        }
        let stopped_here = self.stopping.take().is_some();
        let stopper = self.stopper.take().filter(|_| end == "stopped").and_then(|who| who.stopper());
        self.stuck = false;
        // The turn itself last: what was open in it closes first.
        let mut open: Vec<J> = self
            .entries
            .iter()
            .filter(|e| e.turn.as_deref() == Some(turn.as_str()))
            .filter_map(|e| e.item.clone())
            .collect();
        open.extend(self.memory(&turn).cloned());
        for mut item in open {
            let changed = match item.str("kind") {
                // What goes on in the background goes on past its turn, and
                // what is inside it, a card too: the agent says how it ends.
                Some("text" | "thought" | "step" | "ask") if self.behind(&item) => false,
                Some("text" | "thought") if item.flag("open") => {
                    item.remove("open");
                    true
                }
                // Its turn ended with it at work, however that was: nothing
                // says that this step failed.
                Some("step") if item.str("state") == Some("doing") => {
                    item.set("state", "stopped");
                    true
                }
                // A request still open when the turn is done belongs to work
                // in the background: its card stays, and is answered like
                // any other; it goes when the agent cancels it or ends.
                Some("ask") if item.str("state") == Some("open") && end != "done" => {
                    item.set("state", "gone");
                    true
                }
                // A turn that ended by itself leaves the agent what it was
                // given meanwhile: it may read it next. Any other end may
                // have lost it.
                // One being typed into a Terminal goes on by itself.
                Some("user") if item.str("state") == Some("sending") && end != "done" && !self.told.flag("follows") => {
                    item = unread::read_by_now(item);
                    item.set("state", "unsure");
                    item.set("why", "It may have arrived.");
                    true
                }
                Some("turn") if item.get("end").is_none() => {
                    item.set("end", end);
                    if let Some(stopper) = &stopper {
                        item.set("stopper", stopper.clone());
                    }
                    match (end, item.num("began")) {
                        ("unknown", _) => {
                            item.remove("ms");
                        }
                        (_, Some(began)) if item.get("ms").is_none() => item.set("ms", (js::now_ms() - began).max(0.0)),
                        _ => {}
                    }
                    true
                }
                _ => false,
            };
            if changed {
                self.put(item);
            }
        }
        self.made_since(&turn);
        self.going_ended(&turn, end);
        // A turn its plan stopped is no failure: what waits says so as the
        // plan's words do, its fold and the line over the field (0.29).
        let by_plan = self.item(&turn).is_some_and(|item| item.str("by") == Some("plan"));
        let shortened = self.cold.over();
        match (end, self.held.as_deref()) {
            // What waits for a Helper is held where it is kept.
            _ if self.helper => {}
            // A message goes also where the conversation could not be
            // compacted for it, but for one its person stopped.
            ("failed", _) if shortened && !by_plan => {}
            ("failed", _) => self.hold(if by_plan { going_on::WAITS } else { FAILED }),
            // A later turn that ended well makes those words untrue: what
            // waited goes on in its order, as after Resume (0.29). A line
            // the person ran says nothing of whether the agent takes words
            // again, nor of the plan.
            ("done", Some(FAILED | UNWRITTEN | going_on::WAITS)) if !self.ran_only(&turn) => self.held = None,
            // Stopped in the Terminal, with Esc (0.48).
            ("stopped", None) if !stopped_here && self.told.flag("follows") && !self.lined().is_empty() && !self.said_no(&turn) => self.hold(PAUSED),
            _ => {}
        }
    }

    /// Whether the person ended turn `turn` with a No to what its agent asked:
    /// nothing was done or said in it since. The next message is what they
    /// want instead, and is not held.
    fn said_no(&self, turn: &str) -> bool {
        for entry in self.entries.iter().rev().filter(|e| e.turn.as_deref() == Some(turn)) {
            let Some(item) = entry.item.as_ref() else { return false };
            match (entry.kind.as_str(), item.str("state")) {
                // By the person's settings it was refused as it was asked for:
                // their Esc after that is a stop.
                ("step", Some("refused")) => return item.str("by") != Some("settings"),
                // Asked for beside it, and given up with it.
                ("step", Some("stopped")) => {}
                ("step" | "text" | "thought", _) => return false,
                ("ask", Some("answered")) => {
                    let choice = item.get("answer").and_then(|answer| answer.str("choice"));
                    if item.arr("choices").iter().any(|c| c.flag("no") && c.str("id") == choice) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Whether the last that was said is a message the person typed in the
    /// Terminal this chat follows, and none of the chat's; nor one that
    /// waited there, which they may have typed before they stopped the agent.
    fn typed_there(&self) -> bool {
        let last = self.entries.iter().rev().find(|e| e.kind != "turn");
        self.told.flag("follows") && last.is_some_and(|e| e.kind == "user" && !self.of_the_person(&e.id) && self.waited.as_ref() != Some(&e.id))
    }

    /// Whether turn `turn` held only a line the person ran, as Codex and
    /// Pi run a `!` line in a turn of its own: nothing the model said or
    /// did.
    fn ran_only(&self, turn: &str) -> bool {
        let mut ran = false;
        for entry in self.entries.iter().filter(|e| e.turn.as_deref() == Some(turn)) {
            if entry.kind != "step" || !self.item(&entry.id).is_some_and(|item| item.str("by") == Some("you")) {
                return false;
            }
            ran = true;
        }
        ran
    }

    /// The agent took up messages sent into the running turn as a turn of
    /// their own, as its record has them (0.29): that turn ends there, and
    /// says so under what it said where they cut it short; they stand as
    /// messages sent while nothing ran, each where it can be gone back to,
    /// and the turn they begin runs, its files as they were kept before
    /// they went.
    fn anew(&mut self, cut: bool, sent: &[String]) {
        let Some(turn) = self.running.clone() else { return };
        let moved: Vec<J> = sent.iter().filter_map(|id| self.memory(id).cloned()).filter(|i| i.str("kind") == Some("user") && i.str("turn") == Some(turn.as_str())).collect();
        if moved.is_empty() {
            return;
        }
        if cut {
            self.put(J::obj().with("id", format!("cut-{turn}")).with("kind", "note").with("turn", turn.as_str()).with("tone", "plain").with("of", "cut").with("text", CUT));
            // Its fold says so too: a field a reader of before passes by,
            // which sees it stopped.
            if let Some(item) = self.item(&turn) {
                self.put(item.with("by", "message"));
            }
        }
        for item in moved {
            self.stands_last(item);
        }
        self.settle(if cut { "stopped" } else { "done" });
        let id = self.new_id();
        self.put(J::obj().with("id", id).with("kind", "turn").with("began", js::now_ms()));
    }

    /// Whether a step goes on in the background, or is inside one that
    /// does, however deep.
    fn behind(&self, step: &J) -> bool {
        let mut step = Some(step);
        for _ in 0..16 {
            let Some(item) = step else { return false };
            if item.flag("background") && item.str("state") == Some("doing") {
                return true;
            }
            step = item.str("in").and_then(|parent| self.memory(parent));
        }
        false
    }

    /// What goes on in the background while no turn runs, in a few words:
    /// the sub-agent that began last ("Asking a sub-agent: Report
    /// repository contents").
    pub fn behind_words(&self) -> Option<String> {
        let step = self.entries.iter().rev().filter(|e| e.kind == "step").filter_map(|e| e.item.as_ref()).find(|i| i.flag("background") && i.str("state") == Some("doing") && i.str("verb") == Some("agent"))?;
        Some(step_words(step))
    }

    /// The waiting messages, oldest first.
    fn queue(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.kind == "user" && e.item.as_ref().and_then(|i| i.str("state")) == Some("waiting"))
            .map(|e| e.id.clone())
            .collect()
    }

    /// What is asked of the person now, the oldest first: a key after all
    /// others, as finding one takes a while and what the agent does goes on.
    pub fn asks(&self) -> Vec<String> {
        let open = || self.entries.iter().filter(|e| e.kind == "ask").filter(|e| e.item.as_ref().and_then(|i| i.str("state")) == Some("open"));
        let (keys, others): (Vec<_>, Vec<_>) = open().partition(|e| e.item.as_ref().is_some_and(secret::is));
        others.into_iter().chain(keys).map(|e| e.id.clone()).collect()
    }

    /// The next waiting message goes, unless the queue is held or a turn
    /// runs; where its files are kept first, the program sends it once they
    /// are.
    pub fn next(&mut self, driver: &mut dyn Driver) {
        self.go_on_if_due(driver);
        if !self.keeps_first {
            self.send_next(driver);
        }
    }

    /// The next waiting message goes now, unless the queue is held, a turn
    /// runs or its files are being kept.
    pub fn send_next(&mut self, driver: &mut dyn Driver) {
        self.choose_for_next(driver);
        // A message waits while the last agent process is not proven gone.
        if !self.next_goes(driver) || self.gate {
            return;
        }
        driver.about();
        if driver.blocked() {
            return driver.waiting();
        }
        while let Some(id) = self.due() {
            let Some(mut item) = self.memory(&id).cloned() else { return };
            // The words of a scheduled run that is gone never go by
            // themselves: the person may send them again.
            if item.get("task").and_then(|task| task.num("run")).is_some_and(|run| crate::sys::process(run as i32).is_none()) {
                item.set("state", "failed");
                item.set("why", "Its scheduled run ended before its turn came, so it was not sent.");
                self.put(item);
                continue;
            }
            let at = self.new_at();
            item.set("at", at);
            match self.dispatch(item, false, driver) {
                Ok(()) => self.hold_ends(),
                // It waits as it did, and those behind it with it: none goes
                // in the place of one that could not.
                Err(_) => self.hold(UNWRITTEN),
            }
            return;
        }
    }

    /// The waiting messages that wait for the agent, or for a turn, alone:
    /// none while somebody changes one of them.
    fn unheld(&self) -> impl Iterator<Item = String> {
        let lined = if self.leaves() || self.is_edited() || self.crosses() || self.profile_away.is_some() { Vec::new() } else { self.lined() };
        lined.into_iter().filter(|id| self.held.is_none() || self.past.contains(id))
    }

    /// The waiting message that would go now if the agent takes one, and has
    /// what it goes with: none goes, and nothing holds it.
    fn due(&self) -> Option<String> {
        self.next_up().filter(|id| self.has_its_choices(id))
    }

    /// The same, whatever it goes with.
    fn next_up(&self) -> Option<String> {
        if self.helper || self.running.is_some() || self.gated.is_some() || self.holds() {
            return None;
        }
        self.unheld().next()
    }

    /// Whether a waiting message would go now. The files are kept first.
    pub fn next_goes(&self, driver: &dyn Driver) -> bool {
        self.due().is_some() && !driver.blocked() && !self.takes_back()
    }

    /// An agent that sleeps is woken for a message that nothing else keeps
    /// back, whatever way it came to wait. One that is held wakes nothing,
    /// and what the agent's chat says of the next message goes by that.
    /// Asked once all that the agent told is taken in: what waited for one
    /// that did not wake is not sent then, and waits no more.
    pub fn rouse(&mut self, driver: &mut dyn Driver) {
        driver.stays(self.goes_on_later() || self.signs_in());
        driver.minds(self.subagents.count() > 0);
        driver.holds(self.held.is_some() && !self.queue().is_empty() || self.held_by_folder() && self.lined().is_empty());
        // One that is changed, or put back, waits as one that was sent now.
        let edited = std::mem::take(&mut self.edited_since) && driver.blocked();
        if (driver.asleep() || edited) && self.unheld().next().is_some() {
            driver.waiting();
        }
    }

    /// `item` goes as soon as the agent takes a message, past what holds the
    /// others that wait: it stands before those, after such as it.
    fn goes_past(&mut self, item: &mut J) {
        let id = item.str("id").unwrap_or_default().to_owned();
        self.past.retain(|past| *past != id);
        let others = self.queue().into_iter().filter(|other| *other != id);
        let place = others.collect::<Vec<_>>().iter().rposition(|other| self.past.contains(other)).map_or(0, |last| last + 1);
        if let Some(at) = self.place_at(place, Some(&id)) {
            item.set("at", at);
        }
        self.past.push(id);
    }

    /// The files are kept: the message that waited for them goes, sent or
    /// waiting. Left to the next look, a waiting one would have the files
    /// kept for it again, and so on for ever.
    pub fn open_gate(&mut self, driver: &mut dyn Driver) {
        self.gate = false;
        let Some(mut item) = self.gated.take() else { return self.send_next(driver) };
        let was = item.clone();
        let steer = match self.running.clone() {
            // One sent into a turn goes into the one that runs now. So does
            // one sent as nothing ran, where a turn began meanwhile: one of
            // the agent's own, as something it left running came back.
            Some(turn) if item.get("turn").is_some() || self.steerable() => {
                item.set("turn", turn);
                true
            }
            // Into that none can go: it is the first of what waits for its end.
            Some(_) => return self.apply(Event::Unread(item.str("id").unwrap_or_default().to_owned()), driver),
            // The one it was sent into ended: it begins its own.
            None => {
                item.remove("turn");
                false
            }
        };
        if item != was {
            self.put(item.clone());
        }
        self.deliver(item, steer, driver);
    }

    /// Writes a message as `sending`, on the disk before the agent has it
    /// (rule 1), and gives it to the agent. Where the disk does not take it,
    /// it goes nowhere and is as it was.
    fn dispatch(&mut self, mut item: J, steer: bool, driver: &mut dyn Driver) -> Result<(), String> {
        let id = item.str("id").unwrap_or_default().to_owned();
        item.remove("for");
        // The conversation has what it goes with by now.
        let chosen = item.remove("options").is_some();
        item.set("state", "sending");
        if steer && let Some(turn) = self.running.clone() {
            item.set("turn", turn);
        }
        // One the person did not write says who sent it where it goes,
        // over it: a scheduled task, a part of Moonship, a program in a
        // Terminal, the chat itself at its plan's reset.
        let over = sent_by(&item).map(|said| (said, self.new_at()));
        if over.is_some() {
            let at = self.new_at();
            item.set("at", at);
        }
        if driver.types() {
            self.untyped.push(id.clone());
        }
        if let Err(why) = self.keep(item.clone()) {
            self.untyped.retain(|untyped| *untyped != id);
            return Err(why);
        }
        if let Some((said, at)) = over {
            self.put(J::obj().with("id", mark_of(&id)).with("kind", "note").with("at", at).with("tone", "plain").with("text", said));
        }
        self.sent_count += 1;
        // One that waited as the conversation went back makes that final as
        // it goes, as one sent since does (`send`).
        if self.changing.is_none() {
            self.settle_back();
        }
        self.settle_moved();
        if chosen {
            self.chosen_anew(&id);
        }
        // Its files are being kept: it goes once they are. One sent into a
        // turn waits for them only where the program kept them for it.
        if self.gate && self.gated.is_none() {
            self.gated = Some(item);
            return Ok(());
        }
        self.deliver(item, steer, driver);
        Ok(())
    }

    /// The message `item` with a note of what is `said` over it, both after
    /// everything before them.
    fn under_note(&mut self, item: J, said: &str) -> J {
        let note = mark_of(item.str("id").unwrap_or_default());
        self.put(J::obj().with("id", note).with("kind", "note").with("tone", "plain").with("text", said));
        let at = self.new_at();
        item.with("at", at)
    }

    fn deliver(&mut self, mut item: J, steer: bool, driver: &mut dyn Driver) {
        let id = item.str("id").unwrap_or_default().to_owned();
        let key = item.str("key").unwrap_or_default().to_owned();
        let text = item.str("text").unwrap_or_default().to_owned();
        let text = match self.says_where(&item, text) {
            Ok(text) => text,
            Err(why) => {
                self.put(item.with("state", "failed").with("why", why));
                return;
            }
        };
        let text = self.carried(&key, &text);
        if self.carrying.is_some() && let Some(name) = self.title() {
            driver.goes_by(name);
        }
        let files = item.arr("files").to_vec();
        // A file gone or closed to it since it waited: the message does not
        // go, and says why.
        if let Err(why) = super::drive::readable(&files) {
            item.set("state", "failed");
            item.set("why", why);
            self.put(item);
            return;
        }
        let message = Message { id: &id, key: &key, text: &text, files: &files, steer, person: sender(&item).is_none() };
        let sent = driver.send(&message);
        // A picture larger than an agent is given whole goes by its path:
        // the person reads so where the agent does (`drive::given`).
        let mut said: Vec<String> = files.iter().filter_map(super::drive::by_its_path).collect();
        // Nor does it go with what the person could not see in it.
        if let Some(unseen) = item.num("unseen") {
            item.remove("unseen");
            said.push(if unseen > 1.0 { format!("{unseen} characters nobody sees were left out of the message.") } else { "A character nobody sees was left out of the message.".to_owned() });
        }
        if sent.is_ok() && !said.is_empty() {
            self.put(J::obj().with("id", format!("bypath-{id}")).with("kind", "note").with("tone", "plain").with("text", said.join(" ")));
        }
        match sent {
            Ok(true) => {
                let turn = self.new_id();
                let began = js::now_ms();
                self.put(J::obj().with("id", turn).with("kind", "turn").with("began", began));
                self.fills_up();
            }
            Ok(false) => {}
            Err(why) => {
                item.set("state", "failed");
                item.set("why", why);
                self.put(item);
            }
        }
    }

    /// Says once that the disk the agent works on is nearly full, as a turn
    /// begins: what it does fails there in ways that do not name it.
    fn fills_up(&mut self) {
        let Ok(free) = crate::sys::free_bytes(std::path::Path::new(self.head.str("folder").unwrap_or("/"))) else { return };
        let said = nearly_full(free);
        if said.is_some() && !std::mem::replace(&mut self.said_full, said.is_some()) {
            let id = self.new_id();
            self.put(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", said.unwrap_or_default()));
        }
        self.said_full &= free < 2 * FULL;
    }

    /// What a driver tells, taken in.
    pub fn apply(&mut self, event: Event, driver: &mut dyn Driver) {
        match event {
            Event::Set(mut item) => {
                // Another conversation begins: an undo would go on in the
                // one before, under the note that says it does not.
                if begins(&item) {
                    self.begins_at(&mut item);
                }
                // A scheduled task's mark is the chat's own: a driver's
                // copy of the message keeps it.
                if item.get("task").is_none()
                    && let Some(task) = item.str("id").and_then(|id| self.memory(id)).and_then(|old| old.get("task")).cloned()
                {
                    item.set("task", task);
                }
                // A Helper's message goes once the record says so: after
                // everything before it, under the note of who sent it and
                // that it may change files.
                let goes = self.helper && item.str("kind") == Some("user") && item.str("state") == Some("sent");
                if goes && item.str("id").and_then(|id| self.item(id)).is_none_or(|old| old.str("state") != Some("sent")) {
                    item = match sent_by(&item) {
                        Some(said) => self.under_note(item, &said),
                        None => {
                            let at = self.new_at();
                            item.with("at", at)
                        }
                    };
                }
                self.put(item);
            }
            Event::Above(item, id) => {
                let at = self.above(&id).unwrap_or_else(|| self.new_at());
                self.put(item.with("at", at).with("turn", J::Null));
            }
            Event::Grow { id, field, text } => self.grow(&id, field, &text),
            Event::App { step, call } => {
                let (agent, session) = (self.head.str("agent").unwrap_or_default(), driver.conversation());
                let session = session.as_deref().or(self.head.str("session")).unwrap_or_default();
                let turn = self.item(&step).and_then(|step| step.get("turn").cloned());
                if let (Some(turn), Some(line)) = (turn, call.shown(agent, session)) {
                    let mut item = call.item(&step, &line).with("turn", turn);
                    // Right under its step, also where the agent went on
                    // before that was told.
                    if !item.str("id").is_some_and(|id| self.ids.contains_key(id))
                        && let Some(at) = self.under(&step)
                    {
                        item.set("at", at);
                    }
                    self.apply(Event::Set(item), driver);
                }
            }
            Event::Prints { step, text, before } => self.prints(&step, &text, before),
            Event::Gone(ids) => {
                self.outlives(&ids);
                self.remove(&ids);
            }
            Event::Sent(id) => {
                self.came_after_all(&id);
                self.went_with(&id);
                self.user_state(&id, "sent", None);
            }
            Event::Goes(id) => {
                self.untyped.retain(|untyped| *untyped != id);
                self.hold_unsent();
            }
            Event::Unsure(id) => self.user_state(&id, "unsure", Some(MAY_HAVE)),
            Event::NotSent(id) => self.user_state(&id, "failed", Some(NOT_SENT)),
            Event::NotStarted => {
                self.going_stopped();
                // What something else holds did not wait for the agent.
                for id in self.unheld().collect::<Vec<_>>() {
                    self.user_state(&id, "failed", Some(NOT_SENT));
                }
            }
            Event::WaitsAgain => self.waits_again(),
            Event::Waits(id, waits) => self.waits_there(&id, waits),
            Event::Begins { id, again: false } => self.begins_next(&id),
            Event::Begins { .. } => {}
            Event::Inside { step, own, last } => self.is_inside(&step, own, last),
            Event::Agent { step, more } => self.learns_of(&step, more),
            Event::Unread(id) if self.came_back(&id) => {}
            Event::Kept(id) => self.kept_it(&id),
            Event::Unread(id) => {
                let first = self.queue().first().and_then(|q| self.entries.get(self.ids[q]).map(|e| e.at));
                if let Some(mut item) = self.memory(&id).cloned() {
                    item.set("state", "waiting");
                    item.remove("turn");
                    item.set("at", first.map_or(self.next_at, |at| at - 1.0));
                    self.put(unread::read_by_now(item));
                    // On its way as the agent fell asleep, it goes once
                    // that is awake.
                    if driver.asleep() {
                        self.past.push(id);
                    }
                    // Sent into a turn the person then stopped: it waits as
                    // whatever waited at that moment does.
                    if self.stopping.is_some() && self.stop_holds && self.held.is_none() {
                        self.hold(PAUSED);
                    }
                }
            }
            Event::Ended(end) => self.settle(end),
            // As one whose turn says so (`settle`).
            Event::Stopped => {
                if self.stopping.is_none() && self.held.is_none() && self.told.flag("follows") && !self.lined().is_empty() {
                    self.hold(PAUSED);
                }
            }
            Event::Lost(steps) => self.lose(&steps, false),
            Event::Anew { cut, sent } => self.anew(cut, &sent),
            Event::State(change) => {
                for (key, value) in change.members() {
                    match value {
                        J::Null => {
                            self.told.remove(key);
                        }
                        value => self.told.set(key, value.clone()),
                    }
                }
                self.limit_told();
                if change.get("options").is_some() {
                    self.tells_begins();
                }
                self.access_told();
                if change.str("phase") == Some("starting") {
                    self.starts_anew();
                }
            }
            Event::Session(session) => {
                if self.head.str("session") != Some(&session) {
                    self.head.set("session", session.as_str());
                    self.journal.note(&[J::obj().with("session", session.as_str()).text()], true);
                }
                // What was kept unsent for it, once it is known: in a chat
                // that follows after what was said there, which comes next
                // (`Host::settle`).
                if !driver.follows() {
                    self.take_unsent_anew();
                    self.let_go_unsent();
                }
            }
            Event::Chosen(id, value) => self.chosen(id, &J::Str(value)),
            Event::Head(change) => {
                let change = self.but_its_name(change);
                // An agent that went on from where it went back to cannot
                // undo that any more, whatever it went on with.
                let over = self.head.str("before").is_some() && change.get("before") == Some(&J::Null);
                for (key, value) in change.members() {
                    self.head.set(key, value.clone());
                }
                self.journal.note(&[change.text()], true);
                if over {
                    self.settle_back();
                }
            }
            Event::Answer(key, result) => {
                if let Err(refusal) = &result {
                    self.plan_refused(&key, &refusal.why);
                }
                if !self.cold_came(&key, result.is_ok())
                    && let Some(result) = self.choice_came(&key, result)
                {
                    let result = self.named_there(&key, result);
                    self.later.answer(&key, result, driver.given());
                }
            }
            // The program's own, which asked for it (`host::takeback`).
            Event::Copied(_) | Event::Opened(_) => {}
        }
        self.next(driver);
    }

    fn user_state(&mut self, id: &str, state: &str, why: Option<&str>) {
        if let Some(mut item) = self.memory(id).cloned() {
            if item.str("kind") != Some("user") || item.str("state") == Some(state) {
                return;
            }
            item.set("state", state);
            match why {
                Some(why) => item.set("why", why),
                None => {
                    item.remove("why");
                }
            }
            self.put(unread::read_by_now(item));
        }
    }

    fn remove(&mut self, ids: &[String]) {
        self.forget(ids, false);
    }

    /// The same as a person asks for it, which is done once the disk has it:
    /// else they stay as they are, and whoever asked hears why.
    fn let_out(&mut self, ids: &[String]) -> Result<(), String> {
        let gone = self.going(ids);
        if gone.is_empty() {
            return Ok(());
        }
        let without: Vec<(String, Option<J>)> = gone.iter().map(|id| (id.clone(), None)).collect();
        if !self.holds_with(&without, true) {
            return Err(UNKEPT.into());
        }
        if self.journal.append_all(&gone.iter().map(|id| gone_line(id)).collect::<Vec<_>>(), true).is_err() {
            self.hold_unsent();
            return Err(UNKEPT.into());
        }
        self.forget(ids, true);
        Ok(())
    }

    /// What goes with these: a turn with all that came in it.
    fn going(&self, ids: &[String]) -> Vec<String> {
        let goes = |entry: &&Entry| ids.contains(&entry.id) || entry.turn.as_ref().is_some_and(|turn| ids.contains(turn));
        self.entries.iter().filter(goes).map(|entry| entry.id.clone()).collect()
    }

    fn forget(&mut self, ids: &[String], noted: bool) {
        let gone = self.take_out_of_it(ids, noted);
        self.ran.gone(&gone);
        self.works_no_more(&gone);
    }

    /// The same, but what is known of what ran in it stays: all that went.
    /// `noted` is whether the journal says so already.
    fn take_out_of_it(&mut self, ids: &[String], noted: bool) -> Vec<String> {
        self.flush_growth();
        // A turn goes with all that came in it.
        let is = |id: &String| ids.contains(id);
        let (gone, left): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut self.entries).into_iter().partition(|entry| is(&entry.id) || entry.turn.as_ref().is_some_and(is));
        self.entries = left;
        let all: Vec<String> = gone.iter().map(|entry| entry.id.clone()).collect();
        if gone.is_empty() {
            return all;
        }
        self.reindex();
        // One that was over went, by whichever way: its person went back.
        self.joins.rests |= gone.iter().any(|entry| entry.kind == "turn" && entry.item.as_ref().is_none_or(|turn| turn.get("end").is_some()));
        let edited = self.edited.len();
        self.edited.retain(|edited| !all.contains(edited.id()));
        self.edited_since |= self.edited.len() < edited;
        if self.running.take_if(|turn| is(turn)).is_some() {
            // A stop that was on its way is over with it.
            (self.stopping, self.stuck) = (None, false);
        }
        if let Some(times) = self.times.as_mut() {
            times.gone(&all);
        }
        if !noted {
            self.journal.note(&all.iter().map(|id| gone_line(id)).collect::<Vec<_>>(), false);
        }
        self.line(J::obj().with("gone", J::Arr(gone.iter().map(|entry| J::Str(entry.id.clone())).collect())));
        let n = self.n;
        self.sight_gone(&gone.iter().map(|entry| (entry.id.clone(), entry.turn.clone())).collect::<Vec<_>>());
        self.gone.extend(gone.into_iter().map(|entry| (entry.id, n)));
        self.hold_unsent();
        all
    }

    /// A step under way that is told anew without what it printed has that
    /// still (0.52).
    fn printed_still(&self, mut item: J) -> J {
        let goes = item.str("kind") == Some("step") && item.str("state") == Some("doing") && item.get("out").is_none();
        let Some(before) = item.str("id").filter(|_| goes).and_then(|id| self.memory(id)).filter(|before| before.str("state") == Some("doing")) else { return item };
        for key in ["out", "cut"] {
            if let Some(told) = before.get(key).cloned() {
                item.set(key, told);
            }
        }
        item
    }

    /// Text added to an item that streams; told to clients after `GATHER`.
    pub fn grow(&mut self, id: &str, field: &'static str, text: &str) {
        if text.is_empty() {
            return;
        }
        let Some(&index) = self.ids.get(id) else { return };
        let Entry { item: Some(item), prints, .. } = &mut self.entries[index] else { return };
        let before = item.str(field).unwrap_or_default().to_owned();
        let mut after = before.clone();
        after.push_str(text);
        if field == "out"
            && let Some((end, _)) = prints.as_mut()
        {
            end.add(text);
        }
        // To find in which colours its last megabyte begins, all of it is
        // read: not with each piece.
        if field == "out" && after.len() > OUT_KEPT + OUT_KEPT / 4 {
            let mut printed = Printed::new(OUT_KEPT);
            printed.add(&after);
            let cut = item.num("cut").unwrap_or(0.0) + printed.left_out() as f64;
            after = printed.going_on();
            item.set("cut", cut);
        }
        item.set(field, after);
        self.entries[index].dirty = true;
        match self.growth.iter_mut().find(|g| g.id == id && g.field == field) {
            Some(g) => g.text.push_str(text),
            None => self.growth.push(Growth { id: id.to_owned(), field, from: js::utf16(&before), text: text.to_owned() }),
        }
        self.gathering.get_or_insert_with(Instant::now);
    }

    /// Tells clients what grew since the last time.
    pub fn flush_growth(&mut self) {
        self.gathering = None;
        let all = std::mem::take(&mut self.growth);
        let grown: Vec<(String, usize)> = all.iter().filter(|g| g.field == "text").map(|g| (g.id.clone(), g.text.len())).collect();
        for g in all {
            let Some(&index) = self.ids.get(&g.id) else { continue };
            let Entry { item: Some(item), prints, .. } = &mut self.entries[index] else { continue };
            let out = item.str("out").filter(|_| g.field == "out").unwrap_or_default();
            if out.len() > OUT_SHOWN || g.field == "out" && item.get("cut").is_some() {
                if prints.is_none() && out.contains('\x1b') {
                    let mut end = Printed::new(OUT_SHOWN);
                    end.add(out);
                    *prints = Some((end, item.num("cut").unwrap_or(0.0)));
                }
                let set = match prints {
                    Some((end, before)) => item.clone().with("out", end.text()).with("cut", *before + end.left_out() as f64),
                    None => wire(item),
                };
                self.line(J::obj().with("set", J::Arr(vec![set])));
            } else {
                self.line(J::obj().with("grow", J::obj().with("id", g.id.as_str()).with("from", g.from).with(g.field, g.text)));
            }
            self.entries[index].n = self.n;
        }
        for (id, new) in grown {
            self.grew(&id, new);
        }
    }

    /// When `tick` is next due.
    pub fn wake(&self) -> Option<Instant> {
        let grow = self.gathering.map(|at| at + GATHER);
        let stop = self.stopping.filter(|_| !self.stuck).map(|at| at + STOP_GRACE);
        let own = grow.into_iter().chain(stop).chain(self.later.wake()).chain(self.going_wake()).chain(self.cools).chain(self.cold.wake()).chain(self.serving_wake()).chain(self.tasks_wake()).chain(self.idles).chain(self.names.wake()).chain(self.joins.wake()).chain(self.goes.wake()).chain(self.returns_wake()).chain(self.unread_again);
        own.chain(self.within.wake()).chain(self.pulls_wake()).chain(self.secrets_wake()).chain(self.pages_wake()).chain(self.signing_wake()).chain(self.kin_wake()).min()
    }

    /// The answers to the panels' requests that came since (0.29): each
    /// key with its line. A change's is kept for its key, as any other.
    pub fn take_later(&mut self) -> Vec<(String, String)> {
        let mut lines = Vec::new();
        for (key, line, keep) in self.later.take() {
            if keep {
                self.remember(key.clone(), line.clone());
            }
            lines.push((key, line));
        }
        lines
    }

    /// Answers a request that this computer's Core had to take first.
    pub fn answers_later(&mut self, key: &str, came: Result<J, String>) {
        self.later.tell(key, came.map_err(Into::into));
    }

    pub fn tick(&mut self, now: Instant) {
        let agent = match self.head.str("agent") {
            Some("claude") => "Claude Code",
            Some("codex") => "Codex",
            Some("antigravity") => "Antigravity",
            _ => "The agent",
        };
        self.later.tick(now, agent);
        self.names.tick(now);
        self.joins.tick(now);
        self.kin_tick();
        self.choosing(now);
        if self.gathering.is_some_and(|at| now >= at + GATHER) {
            self.flush_growth();
        }
        if self.stopping.is_some_and(|at| now >= at + STOP_GRACE) {
            self.stuck = true;
        }
        self.cold_tick(now);
        if self.cools.is_some_and(|at| now >= at) {
            self.look_to_carry_on();
        }
        self.pulls_tick(now);
        self.secrets_due();
        self.pages_due();
    }

    /// The state as it is: `phase` from what runs and waits, unless the
    /// driver tells one only it knows.
    pub fn state(&self) -> J {
        let asks = self.asks();
        let queue = self.queue();
        let stuck = self.stuck && self.stopping.is_some();
        let mut state = J::obj().with("phase", self.phase());
        if let Some(turn) = self.running.as_deref().and_then(|id| self.memory(id)) {
            let doing = self.told.str("doing").map(str::to_owned).or_else(|| self.doing());
            // A Helper's record tells no times.
            let mut t = J::obj();
            if let Some(began) = turn.num("began") {
                t.set("began", began);
            }
            if let Some(doing) = doing {
                t.set("doing", doing);
            }
            state.set("turn", t);
        }
        if let Some(now) = self.now.told() {
            state.set("now", now.clone());
        }
        if let Some(since) = self.now.compacts() {
            state.set("compacting", since);
        }
        if let Some(todos) = self.todos() {
            state.set("todos", todos.clone());
        }
        if let Some(options) = self.told.get("options") {
            state.set("options", options.clone());
        }
        state.set("asks", J::Arr(asks.into_iter().map(J::Str).collect()));
        state.set("queue", J::Arr(queue.into_iter().map(J::Str).collect()));
        // Held is told only while something waits to go. What waits for its
        // folder says so where nothing else holds the others.
        let held = match self.told.str("held") {
            // A Helper's record says it, or what its start waits for first.
            told if self.helper || told.is_some() => told.map(str::to_owned),
            // Nothing that is pressed has them go before that.
            _ if self.profile_away.is_some() => self.held_by_form(),
            _ => self.held.clone().or_else(|| self.held_by_form()).or_else(|| self.is_edited().then(|| "edit".to_owned())).or_else(|| self.awaited()).or_else(|| self.held_by_return()),
        };
        if let Some(held) = held.filter(|_| !self.lined().is_empty()).or_else(|| self.held_by_folder().then(|| moved::FOLDER.to_owned())) {
            state.set("held", held);
        }
        self.tell_moved(&mut state);
        let mut can = self.told.arr("can").to_vec();
        if self.in_terminal() {
            can.retain(|c| !matches!(c.as_str(), Some("compact" | "clear" | "rewind")));
        }
        // A message can begin the new conversation itself (0.51).
        if can.iter().any(|c| c.as_str() == Some("clear")) {
            can.push(J::from("anew"));
        }
        // A fork goes on from the agent's own conversation: none before it
        // has one (0.29); after a going back, the one its copy not made yet
        // comes from.
        if self.head.str("session").is_none_or(str::is_empty) && super::drive::back::Fork::of(self.head.get("fork")).is_none() {
            can.retain(|c| !matches!(c.as_str(), Some("fork" | "side")));
        }
        // A conversation followed in a Terminal is stopped with Esc, and there
        // another Stop presses it once more, but for the agents whose program
        // can be ended and brought back: those say so.
        let ends = !self.told.flag("follows") || can.iter().any(|c| c.as_str() == Some(HARD));
        can.retain(|c| c.as_str() != Some(HARD));
        if stuck && self.running.is_some() && ends {
            can.push(J::from(HARD));
        }
        // A new workspace's setup under way, or the clone of its repository,
        // is stopped as a turn is, before the agent has said what it can.
        if self.prepares() && !self.told.get("clone").is_some_and(|clone| clone.flag("stopping")) && !can.iter().any(|c| c.as_str() == Some("stop")) {
            can.push(J::from("stop"));
        }
        // What this program does with the queue and the field (0.29): the
        // record a Helper's waits in has no other places.
        if !self.helper {
            can.push(J::from("move"));
            // One of them is changed where it stands, and none goes meanwhile
            // (0.50); and all go as one message (0.51).
            can.push(J::from("change"));
            can.push(J::from("together"));
        }
        // One that waits goes with a model, an effort or permissions of its
        // own, where its person chose them for it (0.52).
        if self.goes_with_its_own() {
            can.push(J::from("options"));
        }
        can.push(J::from("draft"));
        can.push(J::from("media"));
        // It goes back while the agent works, which is stopped first, and a
        // Stop gives back what was not processed (0.55).
        if can.iter().any(|c| matches!(c.as_str(), Some("rewind" | super::drive::open::BACK))) {
            can.push(J::from("anytime"));
        }
        if !self.helper {
            can.push(J::from("recall"));
        }
        if !self.helper {
            can.push(J::from("task"));
        }
        if self.keeps_keys() {
            can.push(J::from(keys::SECRETS));
        }
        // Edit, Dismiss and one that goes again in its own place (0.48).
        can.push(J::from("instead"));
        // It tells whether a copy can begin before its tab opens (0.29).
        if can.iter().any(|c| matches!(c.as_str(), Some("fork" | "side"))) {
            can.push(J::from("fork-check"));
        }
        // What the chat's panels read from the agent's files, and what
        // every chat tells of itself (0.29, `asked`). A Helper's agent is
        // told what it reads by Moonship, anew for each message.
        if !self.helper {
            can.extend(["status", "kin", "brief", "export", plan_file::SAVE].map(J::from));
        }
        let files = matches!(self.head.str("agent").filter(|_| !self.helper), Some("claude" | "codex"));
        if files {
            can.push(J::from("memory"));
        }
        if !self.helper {
            super::telling::offer(&self.head, &self.told, &mut can);
        }
        if files {
            can.push(J::from("rules"));
        }
        if self.can_be_named() {
            can.push(J::from("name"));
        }
        if self.can_switch() {
            can.push(J::from("agent"));
        }
        if self.has_several() {
            can.push(J::from(repositories::ASKED));
        }
        self.tell_had(&mut state);
        can.dedup_by(|a, b| a == b);
        self.tell_going(&mut state, &mut can);
        self.tell_cold(&mut state, &mut can);
        self.tell_serving(&mut state);
        self.tell_tasks(&mut state);
        state.set("can", J::Arr(can));
        // Of a conversation that goes on in its Terminal: why its program
        // cannot go back here, what it is asked to show now, and what stands
        // in its own prompt.
        for key in ["context", "limit", "signin", "setup", "background", "follows", "usage", "back", "going", "unsent", "proposes", "clone", "wants", "then", "waits", "helpers", "status", "memory", "goal"] {
            // What comes next is asked once nothing runs: a turn that begins
            // shows no guess of the one before.
            if let Some(value) = self.told.get(key).filter(|_| key != "proposes" || self.running.is_none()) {
                state.set(key, value.clone());
            }
        }
        if let Some(pulls) = self.pulls_state() {
            state.set(pulls::PULLS, pulls);
        }
        if let Some(came) = self.kin_state() {
            state.set("came", came);
        }
        if self.helper {
            state.set("helper", true);
        } else if let Some(title) = self.head.str("title") {
            state.set("title", title);
        }
        state.set("form", self.told.str("form").unwrap_or("chat"));
        self.tell_onward(&mut state);
        self.tell_signing(&mut state);
        state
    }

    /// Whether what comes before the agent goes on: the setup of its
    /// workspace, or the clone of its repository.
    fn prepares(&self) -> bool {
        self.told.get("setup").is_some_and(|setup| setup.get("doing").is_some()) || self.told.get("clone").is_some()
    }

    fn phase(&self) -> &str {
        match self.told.str("phase") {
            Some(phase @ ("starting" | "compacting" | "ended")) => phase,
            // The card of a sign-in holds up no turn, and what is written goes
            // as ever.
            _ if self.asks().iter().any(|id| self.memory(id).is_none_or(|ask| ask.get("signs").is_none())) => "asking",
            _ if self.stopping.is_some() && self.running.is_some() => "stopping",
            // A conversation followed in its Terminal works as its Status says.
            Some(phase @ ("working" | "asking" | "quiet")) if self.told.flag("follows") => phase,
            _ if self.running.is_some() => "working",
            _ => "quiet",
        }
    }

    /// What the running turn does now, in a few words: its step under
    /// way, else the one it did last ("Running python3 -m unittest", "Ran
    /// …"); none before the first.
    fn doing(&self) -> Option<String> {
        let turn = self.running.as_deref()?;
        // The main agent's own steps: one inside a sub-agent's is told as
        // that sub-agent's.
        let steps = || self.entries.iter().rev().filter(|e| e.kind == "step" && e.turn.as_deref() == Some(turn)).filter_map(|e| e.item.as_ref()).filter(|i| i.get("in").is_none());
        let step = steps().find(|item| item.str("state") == Some("doing")).or_else(|| steps().next())?;
        Some(step_words(step))
    }

    /// Tells clients the state when it changed.
    pub fn publish_state(&mut self) {
        self.keep_works();
        self.opens_now();
        self.secrets_due();
        self.look_to_carry_on();
        self.look_inside();
        self.look_now();
        self.pulls_told();
        self.kin_goes_on();
        self.tells_kin();
        let state = self.state();
        let text = state.text();
        if text != self.state_text {
            self.flush_growth();
            self.state_text = text;
            self.line(J::obj().with("state", state));
        }
    }

    /// The first part a client is told: who this is, then what changed
    /// since `since` in the same epoch, or else the last `last` items and
    /// whatever the state names, with the turns and the sub-agents' steps
    /// they came in where it asks for what is `around` them; then `ready`.
    /// One that asks for finished turns `folded` gets about as many items as
    /// it shows of them, and the first line says which `part` that is; and,
    /// alone, each step at work that began before it: how many work is said
    /// over the field, however long ago they began.
    /// Every line of it carries the `n` it brings the client to.
    pub fn hello(&mut self, since: Option<(&str, u64)>, last: usize, around: bool, folded: bool) -> Vec<String> {
        self.flush_growth();
        // Whoever only asks which chat this is sees none of it.
        if last > 0 {
            self.looks_for_kin();
        }
        self.publish_state();
        let n = self.n;
        let head = J::obj()
            .with("hello", 1u64)
            .with("version", told_version())
            .with("chat", self.chat.as_str())
            .with("epoch", self.epoch.as_str())
            .with("agent", self.head.str("agent").unwrap_or_default())
            .with("name", self.head.str("name").unwrap_or_default())
            .with("folder", self.head.str("folder").unwrap_or_default())
            .with("clock", js::now_ms())
            .with("paths", true)
            .with("visuals", true)
            .with("pulls", true)
            .with("find", true);
        // A copy of another chat says of which, and how (0.29).
        let mut head = head;
        if let Some(from) = self.head.get("from").filter(|from| matches!(from, J::Obj(_))) {
            head.set("from", from.clone());
        }
        if head.get("from").is_some() || self.head.get("agents").is_some() {
            // Words for its field, until a message of the person went.
            let since = self.entries.iter().rev().find(|e| super::kin::began_at(&e.id) || e.id.starts_with("agent-")).map_or(f64::MAX, |e| e.at);
            if let Some(draft) = self.head.str("draft")
                && !self.entries.iter().any(|e| e.kind == "user" && e.at > since)
            {
                head.set("draft", draft);
            }
        }
        // No checkpoint is kept outside Git: said, for the window to tell
        // why (0.29).
        if self.outside_git {
            head.set("git", false);
        }
        // One that was cut off before it got any of them is told the last
        // ones, too.
        let since = since.filter(|(epoch, seen)| *epoch == self.epoch && (1..=n).contains(seen));
        let part = (folded && since.is_none()).then(|| self.shown_before(self.entries.len(), last));
        if let Some(part) = &part {
            head.set("part", self.part_told(part.start, part.left.clone()));
        }
        let mut lines = vec![head.text()];
        let wanted: Vec<usize> = match since {
            Some((_, seen)) => {
                let gone: Vec<J> = self.gone.iter().filter(|(_, at)| *at > seen).map(|(id, _)| J::from(id.as_str())).collect();
                if !gone.is_empty() {
                    lines.push(J::obj().with("n", seen).with("gone", J::Arr(gone)).text());
                }
                (0..self.entries.len()).filter(|&index| self.entries[index].n > seen).collect()
            }
            None => {
                let last = || (self.entries.len().saturating_sub(last)..self.entries.len()).collect();
                let at_work = part.as_ref().map(|part| self.at_work_before(part.start));
                let mut wanted: Vec<usize> = part.map_or_else(last, |part| part.wanted);
                let list = self.todos().and_then(|todos| todos.str("item").map(str::to_owned));
                for id in self.asks().into_iter().chain(self.queue()).chain(list) {
                    if let Some(&index) = self.ids.get(&id) {
                        wanted.push(index);
                    }
                }
                if around {
                    wanted.extend(self.around(&wanted));
                }
                wanted.extend(at_work.unwrap_or_default());
                wanted.sort_unstable();
                wanted.dedup();
                wanted
            }
        };
        // The connection may end between two lines, and the client asks then
        // for what changed since the last it got: so no line brings it beyond
        // any that is still to come. They go as they stand in the
        // conversation, whenever each last changed.
        let mut to = vec![n; wanted.len()];
        for k in (1..wanted.len()).rev() {
            to[k - 1] = to[k].min(self.entries[wanted[k]].n.saturating_sub(1));
        }
        let mut batch = Vec::new();
        let mut bytes = 0;
        for (k, (&index, &to)) in wanted.iter().zip(&to).enumerate() {
            if let Some(item) = self.item(&self.entries[index].id) {
                let item = wire(&self.as_counted(item));
                bytes += item.text().len();
                batch.push(item);
            }
            if !batch.is_empty() && (bytes >= SET_BYTES || k + 1 == wanted.len()) {
                lines.push(J::obj().with("n", to).with("set", J::Arr(std::mem::take(&mut batch))).text());
                bytes = 0;
            }
        }
        if let Some(draft) = &self.draft {
            lines.push(J::obj().with("n", n).with("draft", draft.clone()).text());
        }
        lines.push(J::obj().with("n", n).with("state", self.state()).text());
        lines.push(J::obj().with("ready", true).with("n", n).text());
        lines
    }

    /// Where the turns are that the entries at `these` came in, with the first
    /// of those they belong to, and the steps of the sub-agents they are
    /// inside of, each in its turn: without them a client cannot tell what
    /// belongs together, and they may be far before.
    fn around(&self, these: &[usize]) -> Vec<usize> {
        let mut found = Vec::new();
        let mut look = these.to_vec();
        while let Some(index) = look.pop() {
            let entry = &self.entries[index];
            let parent = self.item(&entry.id).and_then(|item| item.str("in").and_then(|step| self.ids.get(step).copied()));
            let turn = entry.turn.as_ref().and_then(|turn| self.ids.get(turn).copied());
            let first = (entry.kind == "turn" && self.marks_of(index).joins).then(|| self.ids.get(&self.first_of(&entry.id)).copied()).flatten();
            for index in parent.into_iter().chain(turn).chain(first) {
                if !found.contains(&index) {
                    found.push(index);
                    look.push(index);
                }
            }
        }
        found
    }

    /// What stands in the field, as a client wrote it (0.29): kept beside
    /// the conversation and told to every client. Nothing in it lets the
    /// draft go.
    fn draft(&mut self, who: &Who, request: &J) -> Result<J, String> {
        let text = request.str("text").unwrap_or_default();
        let quotes = request.arr("quotes");
        let files = request.arr("files");
        if text.len() > TEXT_MAX || quotes.iter().map(|q| q.str("text").map_or(0, str::len)).sum::<usize>() > TEXT_MAX || files.len() > crate::uploads::MOST {
            return Err("A draft says at most 1 MB.".into());
        }
        // With the number of the next message this chat sends: one sent
        // after it that says it took it along (`after_put`).
        let mut draft = J::obj().with("text", text).with("at", js::now_ms()).with("by", if who.by.is_empty() { "someone" } else { who.by.as_str() }).with("after", self.next_id as f64);
        if !quotes.is_empty() {
            draft.set("quotes", J::Arr(quotes.to_vec()));
        }
        if !files.is_empty() {
            draft.set("files", J::Arr(files.to_vec()));
        }
        let keys = keys::of_draft(request);
        if !keys.is_empty() {
            draft.set(keys::SECRETS, J::Arr(keys));
        }
        // It is to begin a new conversation once it goes (0.51).
        if request.flag("anew") {
            draft.set("anew", true);
        }
        // As it is told, escaped: a phone of 0.28 drops a line of 4 MB.
        if draft.text().len() > DRAFT_LINE {
            return Err(format!("A draft says at most {} MB as it is shared.", DRAFT_LINE >> 20));
        }
        // One emptied is kept too, with when: a window that comes back with
        // older words does not bring them back.
        self.keep_draft(draft, true).map_err(|_| UNKEPT)?;
        Ok(J::obj())
    }

    /// A client's request, answered: the same key again gives the same
    /// answer and does nothing twice. Empty where it is answered later, by
    /// its key (`take_later`).
    pub fn request(&mut self, who: &Who, request: &J, driver: &mut dyn Driver) -> String {
        let key = request.str("key").unwrap_or_default().to_owned();
        if !valid_key(&key) {
            return J::obj().with("re", key.as_str()).with("error", "A request needs a key: 1 to 96 letters, digits, dots, dashes or underscores.").text();
        }
        if let Some((_, answer)) = self.keys.iter().find(|(k, _)| *k == key) {
            return answer.clone();
        }
        let instead = match self.carries_on(who, request, driver) {
            Some(Ok(asks)) => Some(asks),
            Some(Err(why)) => return J::obj().with("re", key.as_str()).with("error", why).text(),
            None => None,
        };
        let request = instead.as_ref().unwrap_or(request);
        let what = request.str("do").unwrap_or_default();
        let reads = matches!(what, "page" | "item" | "agents" | "find" | "commands" | "picture" | "media" | "visual" | "look" | "kin" | "brief" | "export");
        if what == "option" {
            self.asked_to_plan(who, &key, request);
        }
        let result = if who.inside && !matches!(what, "send" | "stop" | "page" | "item" | "agents" | "find" | "commands" | "picture" | "media" | "visual" | "file" | "part" | "secret" | "kin" | "brief" | "export") {
            Err(if what == "task" { "Only a person changes a task here." } else { A_PERSONS }.to_owned())
        } else if request.str("for").is_some_and(|session| !driver.serves(session)) {
            Err(ELSEWHERE.to_owned())
        } else if let Some(why) = driver.refuses(who.inside, what, request) {
            Err(why)
        } else {
            match what {
                "send" if request.flag("anew") => self.send_anew(who, &key, request, driver),
                "send" => self.send_instead(who, &key, request, driver),
                // Set, or ended by an empty one: a message as its person would
                // type it (0.53).
                "goal" if self.told.arr("can").iter().any(|can| can.as_str() == Some("goal")) => {
                    let asks = J::obj().with("text", super::drive::goal::message(request.str("text").unwrap_or_default())).with("files", J::Arr(vec![]));
                    self.send(who, &key, &asks, driver)
                }
                "goal" => Err("This agent takes no goal here.".into()),
                // A scheduled run that stops its own turn at its time limit
                // leaves the queue to go on, as an ended turn does.
                // One of a person's gives back what was not processed.
                "stop" if !who.inside && !self.helper && !request.flag("goOn") && matches!(request.str("take"), Some("all" | "unread")) => {
                    match self.stop_and_take(who, &key, request, request.str("take") == Some("all"), driver) {
                        Some(stopped) => stopped,
                        None => return String::new(),
                    }
                }
                "stop" => {
                    let stopped = self.stop(request.flag("hard"), request.flag("goOn"), driver);
                    if stopped.is_ok() && self.stopping.is_some() {
                        self.stopper.get_or_insert_with(|| who.clone());
                    }
                    stopped
                }
                "answer" => self.answer(who, &key, request, driver),
                // A program asks for a key: answered once the person has.
                "secret" => match self.ask_secret(who, &key, request) {
                    Some(answer) => answer,
                    None => return String::new(),
                },
                // A page of an MCP server calls a tool of that.
                "page-tool" if !self.helper => match self.page_tool(&key, request) {
                    Some(answer) => answer,
                    None => return String::new(),
                },
                // Through the agent's own program in its Terminal: answered
                // once that has it.
                "option" | "compact" | "take" if driver.takes_a_moment(what) => {
                    if self.later.waits(&key) {
                        return String::new();
                    }
                    let may = if what == "option" { self.may_choose(request) } else { Ok(()) };
                    match may.and_then(|()| driver.asks(&key, what, request)) {
                        Ok(Some(answer)) => Ok(answer),
                        Ok(None) => {
                            self.later.wait(&key, true);
                            return String::new();
                        }
                        Err(why) => Err(why),
                    }
                }
                "option" => self.option(request, driver),
                // What the chats of its profile begin with (0.54).
                "begins" => self.begin_with(request),
                "name" => match self.name(&key, request, driver) {
                    Some(result) => result,
                    None => return String::new(),
                },
                "kin" if !self.helper => {
                    self.kin(&key);
                    return String::new();
                }
                "brief" if !self.helper => {
                    self.brief(&key, request);
                    return String::new();
                }
                plan_file::SAVE if !self.helper => self.save_plan(request),
                "export" if !self.helper => match self.export(&key, request) {
                    Some(result) => result,
                    None => return String::new(),
                },
                // One for another folder is not in the record yet.
                "now" if self.helper && request.str("id").is_some_and(|id| self.for_another(id)) => self.send_now(request, driver),
                // Its place and its words are the record's: taken out of it,
                // a message is sent anew.
                "edit" | "move" | "now" | "change" if self.helper => Err("A message that waits for a Helper can only be taken back.".into()),
                "change" => self.change(who, request),
                "edit" => self.edit(who, request),
                "drop" => match self.drop_queued(&key, request, driver) {
                    Some(result) => result,
                    None => return String::new(),
                },
                "move" => self.move_queued(request),
                "now" => self.send_now(request, driver),
                "draft" => self.draft(who, request),
                "go" if self.helper => driver.go_on().map(|()| J::obj()),
                "go" => self.go(request, driver),
                "page" if request.str("in").is_some() => {
                    if self.later.waits(&key) {
                        return String::new();
                    }
                    match self.page_in(&key, request, driver) {
                        Some(result) => result,
                        None => return String::new(),
                    }
                }
                "page" => self.page(request),
                "agents" => {
                    if self.later.waits(&key) {
                        return String::new();
                    }
                    match self.agents(&key, driver) {
                        Some(result) => result,
                        None => return String::new(),
                    }
                }
                "find" => self.find(request),
                "item" => {
                    if self.later.waits(&key) {
                        return String::new();
                    }
                    match self.whole_item(&key, request, driver) {
                        Some(result) => result,
                        None => return String::new(),
                    }
                }
                "picture" => self.picture(request),
                "media" => {
                    if self.later.waits(&key) {
                        return String::new();
                    }
                    let item = self.item_or_within(request.str("id").unwrap_or_default());
                    match item.ok_or_else(|| "There is no such item.".to_owned()).and_then(|item| super::media::asked(&item, request)) {
                        Ok((still, work)) => {
                            if still {
                                self.later.long("still", &key, Duration::from_secs(16), work);
                            } else {
                                self.later.job("media", &key, false, work);
                            }
                            return String::new();
                        }
                        Err(why) => Err(why),
                    }
                }
                "paths" => {
                    if !self.later.waits(&key) {
                        let (mut later, mut made) = (std::mem::take(&mut self.later), HashMap::new());
                        super::paths::ask(&mut later, &key, request, self.journal.beside(), &self.names, |id| self.named_in(id, &mut made));
                        self.later = later;
                    }
                    return String::new();
                }
                "visual" => {
                    if !self.later.waits(&key) {
                        let (agent, session) = (self.head.str("agent").unwrap_or_default(), driver.conversation());
                        let session = session.as_deref().or(self.head.str("session")).unwrap_or_default();
                        super::visuals::ask(&mut self.later, &key, request, agent, session, self.journal.so_far().ok());
                    }
                    return String::new();
                }
                "pull" => {
                    if self.later.waits(&key) {
                        return String::new();
                    }
                    match self.pull(&key, request) {
                        Some(result) => result,
                        None => return String::new(),
                    }
                }
                "commands" if self.helper => Ok(J::obj().with("commands", J::Arr(Vec::new()))),
                "commands" => {
                    if self.later.waits(&key) {
                        return String::new();
                    }
                    let follows = self.told.flag("follows");
                    let result = match request.str("path") {
                        Some(path) => super::asked::said_in(&mut self.later, &self.head, &key, driver.commands(), path),
                        None => super::asked::commands(&mut self.later, &self.head, follows, &key, driver.commands()),
                    };
                    match result {
                        Some(result) => result,
                        None => return String::new(),
                    }
                }
                repositories::ASKED => {
                    if !self.later.waits(&key) {
                        self.repositories(&key);
                    }
                    return String::new();
                }
                "task" => {
                    if self.later.waits(&key) {
                        return String::new();
                    }
                    match self.acts_on_task(&key, request) {
                        Some(result) => result,
                        None => return String::new(),
                    }
                }
                "end-server" => {
                    if self.later.waits(&key) {
                        return String::new();
                    }
                    match self.end_server(&key, request) {
                        Some(result) => result,
                        None => return String::new(),
                    }
                }
                "shorten" => self.shorten(who, request),
                "file" => self.file(request),
                "part" => self.part(request),
                "go-on" => self.go_on(request),
                "act" if matches!(request.str("action"), Some(super::failed::AT_RESET | super::failed::GO_ON)) => self.go_on(&J::obj()),
                "act" if request.str("action") == Some(super::failed::SIGN_IN_HERE) => self.sign_in_here(who, request, driver),
                "act" => match (request.str("id").and_then(|id| self.item_or_within(id)), request.str("action").unwrap_or_default()) {
                    (Some(item), action) => match super::failed::pressed(action, self.head.str("agent").unwrap_or_default()) {
                        Some(instead) => Err(instead),
                        None => driver.act(&item, action).map(|()| J::obj()),
                    },
                    (None, _) => Err("There is no such item.".into()),
                },
                // The agent's own program has the conversation meanwhile.
                "compact" | "clear" if self.in_terminal() => Err("It goes on in the Terminal now: bring the chat back first.".into()),
                // It would go into the conversation that comes.
                "clear" if self.on_its_way() => Err(KEEPING.into()),
                "compact" | "clear" | "form" => driver.control(what, request).map(|()| {
                    self.settle_moved();
                    J::obj()
                }),
                // What stayed behind on another computer, where it is wanted.
                "bring" if self.told.get("wants").is_some() => driver.control(what, request).map(|()| J::obj()),
                "bring" => Err("Nothing waits for that file here.".into()),
                _ if let Some(total) = super::telling::total(&self.head, &self.told, request).filter(|_| !self.helper) => Ok(total),
                // Nor is the chat's own program asked, which would start a
                // second beside it (parity): what is read from files is.
                what if super::asked::ours(what) && self.in_terminal() && super::asked::of_the_agent(&self.head, request) => Err("It goes on in the Terminal now: bring the chat back first.".into()),
                // What the chat's panels ask (0.29): later by its key, or now.
                what if super::asked::ours(what) => {
                    if self.later.waits(&key) {
                        return String::new();
                    }
                    let follows = self.told.flag("follows");
                    match super::asked::ask(&mut self.later, &self.head, follows, &key, request, driver) {
                        Some(result) => result,
                        None => return String::new(),
                    }
                }
                _ => Err(format!("Moonship {} does not know “{what}”.", version!())),
            }
        };
        self.wrote |= result.is_ok() && by_the_person(who, request);
        let unkept = result.as_ref().is_err_and(|why| why == UNKEPT);
        let answer = match result {
            Ok(J::Obj(members)) => {
                let mut answer = J::obj().with("re", key.as_str()).with("ok", true);
                if let J::Obj(all) = &mut answer {
                    all.extend(members);
                }
                answer
            }
            Ok(_) => J::obj().with("re", key.as_str()).with("ok", true),
            Err(error) => {
                self.plan_refused(&key, &error);
                J::obj().with("re", key.as_str()).with("error", error)
            }
        }
        .text();
        // What the disk did not take then it may take the next time.
        if reads || unkept { answer } else { self.remember(key, answer) }
    }

    /// Whether the person wrote or answered here since this was asked last.
    pub fn take_wrote(&mut self) -> bool {
        std::mem::take(&mut self.wrote)
    }

    /// Keeps `answer` for the request with `key`, should it be asked again.
    fn remember(&mut self, key: String, answer: String) -> String {
        self.keys.push_back((key, answer.clone()));
        if self.keys.len() > KEYS {
            self.keys.pop_front();
        }
        answer
    }

    /// The words of the message `request` sends, how many characters nobody
    /// sees were in them, and its files.
    fn said_in(&mut self, who: &Who, request: &J) -> Result<(String, usize, Vec<J>), String> {
        let (text, unseen) = unseen::without(request.str("text").unwrap_or_default());
        let ids = request.arr("files");
        if text.trim().is_empty() && ids.is_empty() {
            return Err(NO_WORDS.into());
        }
        if text.len() > TEXT_MAX {
            return Err(TOO_MUCH.into());
        }
        let files = self.files_of(who, ids)?;
        if !matches!(request.str("when").unwrap_or("now"), "now" | "after") {
            return Err("Send now or after.".into());
        }
        Ok((text, unseen, files))
    }

    /// Does `what` with the messages that wait. Where it comes to nothing, what
    /// holds them is as it was.
    fn or_as_it_was<T>(&mut self, what: impl FnOnce(&mut Talk) -> Result<T, String>) -> Result<T, String> {
        let was = (self.held.clone(), self.was_held.clone(), self.past.clone(), self.goes_first, self.stop_holds);
        let done = what(self);
        if done.is_err() {
            (self.held, self.was_held, self.past, self.goes_first, self.stop_holds) = was;
        }
        done
    }

    /// Takes a message: it goes, or waits its turn, and is on the disk either
    /// way before this says so. Where it comes to nothing it is the person's
    /// again, and all else is as it was.
    fn send(&mut self, who: &Who, key: &str, request: &J, driver: &mut dyn Driver) -> Result<J, String> {
        if let Some(id) = self.sends.get(key) {
            return Ok(J::obj().with("id", id.as_str()));
        }
        // One for another folder goes nowhere yet: it makes nothing final.
        let here = self.waits_for(request).is_none();
        let sent = self.or_as_it_was(|talk| talk.send_new(who, key, request, driver));
        if sent.is_err() {
            self.sends.remove(key);
        } else if here {
            // A message after a going back makes it final; one sent while it, or
            // its undo, is under way does once that is over.
            if self.changing.is_none() {
                self.settle_back();
            }
            self.settle_moved();
        }
        sent
    }

    fn send_new(&mut self, who: &Who, key: &str, request: &J, driver: &mut dyn Driver) -> Result<J, String> {
        let (text, unseen, files) = self.said_in(who, request)?;
        let options = self.choices_of(who, request)?;
        let when = request.str("when").unwrap_or("now");
        let elsewhere = self.waits_for(request);
        let id = self.new_id();
        let mut item = J::obj().with("id", id.as_str()).with("kind", "user").with("text", text).with("files", J::Arr(files)).with("key", key);
        if unseen > 0 {
            item.set("unseen", unseen);
        }
        self.takes_keys(who.inside, &mut item, request)?;
        if !options.is_empty() {
            item.set("options", J::Arr(options));
        }
        if who.inside {
            item.set("by", who.by.as_str());
        } else if who.at_reset() {
            // The phones say whose a message is: this one nobody wrote.
            item.set("by", AT_RESET);
        }
        // A scheduled task's words wait their turn behind all else, and
        // never go into one that runs.
        let task = task_of(who, request);
        let when = if task.is_some() { "after" } else { when };
        let of_task = task.is_some();
        if let Some(task) = task {
            item.set("task", task);
        }
        self.sends.insert(key.to_owned(), id.clone());
        if let Some(folder) = elsewhere {
            return self.wait_for_word(item, folder);
        }
        // Whether it goes now or waits is the record's to say.
        if self.helper {
            self.dispatch(item, false, driver)?;
            return Ok(J::obj().with("id", id));
        }
        // One taken out of what was held goes back as it was (0.48): it
        // waits at its place, held, and lifts no pause. Where the others
        // went on meanwhile, so does it.
        if request.flag("hold") && (self.held.is_some() || self.was_held.is_some()) {
            if self.held.is_none() && let Some(why) = self.was_held.take() {
                self.hold(&why);
            }
            item.set("state", "waiting");
            if let Some(at) = request.num("place").and_then(|place| self.place_at(place.max(0.0) as usize, None)) {
                item.set("at", at);
            }
            self.keep(item)?;
            return Ok(J::obj().with("id", id));
        }
        let waiting = !self.lined().is_empty();
        // A person's new message lifts the pause a stop began (0.29), as in
        // T3 Code and Orca: what waited goes first, in its order, then it.
        // The chat's own "continue" at its plan's reset is no person's, and
        // a scheduled task's words are not the person's either; and one that
        // goes back to its place is no new one.
        let new_word = !who.inside && !who.at_reset() && !of_task && request.num("place").is_none();
        // But for one that was said before all that waits, and changed.
        let first = new_word && std::mem::take(&mut self.goes_first);
        if new_word {
            // So does one while the stop is on its way, for what that has
            // yet to take back.
            self.stop_holds = false;
        }
        if self.held.as_deref() == Some(PAUSED) && new_word {
            self.held = None;
            if self.running.is_none() && waiting && !first && !self.holds() {
                item.set("state", "waiting");
                self.keep(item)?;
                self.next(driver);
                return Ok(J::obj().with("id", id));
            }
        }
        let steer = when == "now" && self.steerable() && Self::goes_into_a_turn(&item, driver);
        let back = request.num("place").and_then(|place| self.place_at(place.max(0.0) as usize, None));
        if self.running.is_none() {
            driver.about();
        }
        if steer {
            self.goes(item, true, driver)?;
        } else if self.shortens_first(request, driver) {
            item.set("state", "waiting");
            self.keep(item)?;
        } else if self.running.is_some() || self.gated.is_some() || self.holds() || self.is_edited() || self.goes.busy() || (when == "after" && (waiting || self.held.is_some())) {
            item.set("state", "waiting");
            // A message changed out of the queue goes back to its place.
            if let Some(at) = back {
                item.set("at", at);
            }
            self.keep(item)?;
        } else if driver.blocked() {
            // It waits for the agent, which may not start yet: it asks.
            // For nothing else: not for the word of the person that a turn
            // which failed has the others wait for, as one that an agent
            // takes at once goes past them.
            if !waiting {
                self.held = None;
            }
            if self.held.is_some() {
                self.goes_past(&mut item);
            } else if let Some(at) = back {
                item.set("at", at);
            }
            item.set("state", "waiting");
            self.keep(item)?;
            driver.waiting();
        } else {
            self.goes(item, false, driver)?;
        }
        Ok(J::obj().with("id", id))
    }

    fn stop(&mut self, hard: bool, go_on: bool, driver: &mut dyn Driver) -> Result<J, String> {
        self.going_stopped();
        if self.running.is_none() {
            // What comes before the agent, or a Terminal's program at work
            // with no turn written down: Stop ends it.
            if self.prepares() || (self.told.flag("follows") && self.told.str("phase") == Some("working")) {
                driver.stop(hard)?;
            }
            return Ok(J::obj());
        }
        self.stop_holds = !self.helper && !go_on;
        driver.stop(hard)?;
        // In a Terminal Esc was pressed once more: it has its time anew.
        let again = self.stuck && self.told.flag("follows");
        if self.stopping.is_none() || hard || again {
            self.stopping = Some(Instant::now());
            self.stuck &= !again;
        }
        // One whose files are still being kept never went, into this turn or
        // before it began: it waits as those do that the stop takes back from
        // the agent, which come before it.
        if let Some(item) = self.gated.take() {
            self.apply(Event::Unread(item.str("id").unwrap_or_default().to_owned()), driver);
        }
        // What waits does not go on by itself once a person stopped the
        // turn: Resume sends it.
        if self.stop_holds && !self.lined().is_empty() {
            let why = self.held.take().unwrap_or_else(|| PAUSED.into());
            self.hold(&why);
        }
        Ok(J::obj())
    }

    /// The first answer counts (rule 2); the second is told whose did.
    fn answer(&mut self, who: &Who, key: &str, request: &J, driver: &mut dyn Driver) -> Result<J, String> {
        let id = request.str("ask").unwrap_or_default();
        if let Some(over) = self.helper_answered_already(id, key) {
            return over;
        }
        let mut ask = self.memory(id).filter(|i| i.str("kind") == Some("ask")).cloned().ok_or("There is no such question.")?;
        match ask.str("state") {
            Some("answered") => {
                // The same request again, once the keys' memory forgot it
                // (it holds the last few, and none after a renewal): the
                // card keeps the key it was answered with.
                let answer = ask.get("answer").cloned().unwrap_or_default();
                if answer.str("key") == Some(key) {
                    return Ok(J::obj());
                }
                let by = answer.str("by").unwrap_or("someone");
                return Err(format!("{by} answered it already."));
            }
            Some("open") => {}
            _ => return Err("It was withdrawn.".into()),
        }
        if ask.get("signs").is_some() {
            return self.answer_sign_in(who, &ask, request, driver);
        }
        if secret::is(&ask) {
            return self.answer_secret(if who.by.is_empty() { "someone" } else { &who.by }, key, ask, request);
        }
        // Words too long for a message, before anything of it counts: the
        // answer would go, and be told with words the agent never got.
        let words = request.str("words").filter(|w| !w.trim().is_empty());
        if words.is_some_and(|words| words.len() > TEXT_MAX) {
            return Err(TOO_MUCH.into());
        }
        // A card of the Terminal's with nothing to choose here.
        if ask.get("action").is_some_and(|a| a.str("id") == Some("terminal")) && ask.arr("choices").is_empty() && ask.arr("questions").is_empty() {
            return Err("Answer it in the Terminal.".into());
        }
        let mut answer = J::obj().with("by", if who.by.is_empty() { "someone" } else { who.by.as_str() });
        if ask.str("of") == Some("choose") {
            let given = request.get("answers").filter(|a| matches!(a, J::Obj(_))).ok_or("Answer each question.")?;
            for (question, values) in given.members() {
                let q = ask.arr("questions").iter().find(|q| q.str("id") == Some(question)).ok_or("There is no such question.")?;
                for value in values.as_arr() {
                    let value = value.as_str().ok_or("An answer is words.")?;
                    if !q.arr("choices").iter().any(|c| c.str("id") == Some(value)) && !q.flag("own") {
                        return Err("That is not one of the choices.".into());
                    }
                }
            }
            answer.set("answers", given.clone());
            for (what, given) in self.beside(who, &ask, request)? {
                answer.set(what, given);
            }
        } else if ask.str("of") == Some(super::form::FORM) && request.get("form").is_some() {
            // Looked over here: what its agent is told of it is final.
            let filled = super::form::content(&ask, request.get("form").unwrap_or(&J::Null))?;
            if filled.text().len() > TEXT_MAX {
                return Err(TOO_MUCH.into());
            }
            answer.set("form", filled);
        } else {
            let choice = request.str("choice").unwrap_or_default();
            if !ask.arr("choices").iter().any(|c| c.str("id") == Some(choice)) {
                return Err("That is not one of the choices.".into());
            }
            answer.set("choice", choice);
        }
        if let Some(words) = words {
            answer.set("words", words);
        }
        // Of what stayed behind on another computer, what is to come along.
        if ask.get("private").is_some() && !request.arr("copy").is_empty() {
            answer.set("copy", J::Arr(request.arr("copy").iter().filter(|path| path.as_str().is_some()).cloned().collect()));
        }
        answer.set("key", key);
        // Words that go to the agent after the answer are on the disk before
        // it: it would act on a yes whose "but" nobody has any more. What ends
        // this program in between leaves them as a message that may have gone.
        let words = words.filter(|_| !driver.follows());
        if let Some(words) = words {
            let said = said_with(&ask, words, "sending").with("at", self.next_at);
            self.journal.append(&said.text(), true).map_err(|_| UNKEPT)?;
        }
        // The card of its going to another folder is none of the agent's, nor
        // is one of a page.
        let told = self.said_first(id, answer.str("choice")) || self.page_answered(id, answer.str("choice"));
        let told = if told { Ok(true) } else { driver.answer(&ask, &answer) };
        let not_said = gone_line(&format!("{id}{WITH}"));
        let told = match told {
            Ok(told) => told,
            Err(why) => {
                if words.is_some() {
                    self.journal.note(&[not_said], true);
                }
                return Err(why);
            }
        };
        ask.set("state", "answered");
        ask.set("answer", answer);
        self.put(ask.clone());
        // Words with an answer are the person's, as any message of theirs:
        // what the agent did not get with it goes to it next.
        match words {
            Some(words) if told => {
                let mut said = said_with(&ask, words, "sent");
                for (key, value) in [("turn", ask.str("turn")), ("by", who.inside.then_some(who.by.as_str()))] {
                    if let Some(value) = value {
                        said.set(key, value);
                    }
                }
                self.put(said);
            }
            Some(words) => {
                let mut said = J::obj().with("text", words);
                if let Some(folder) = request.get("in") {
                    said.set("in", folder.clone());
                }
                match self.send(who, &format!("{key}-words"), &said, driver) {
                    Ok(_) => drop(self.journal.note(&[not_said], true)),
                    // The answer counts, and cannot be taken back: the words
                    // stand under it as not sent.
                    Err(why) => drop(self.put(said_with(&ask, words, "failed").with("why", why))),
                }
            }
            None => {}
        }
        Ok(J::obj())
    }

    fn option(&mut self, request: &J, driver: &mut dyn Driver) -> Result<J, String> {
        self.may_choose(request)?;
        let id = request.str("id").unwrap_or_default();
        let value = request.get("value").cloned().unwrap_or_default();
        driver.option(id, &value)?;
        if let Some(id) = ["model", "effort", "mode", "thinking", "fast", "ultracode"].into_iter().find(|known| *known == id) {
            self.chosen(id, &value);
        }
        Ok(J::obj())
    }

    /// Whether the option and the choice that `request` names can be taken
    /// now, else why not: also a choice that is shown with why it cannot be.
    fn may_choose(&self, request: &J) -> Result<(), String> {
        let id = request.str("id").unwrap_or_default();
        let value = request.get("value").cloned().unwrap_or_default();
        let option = self.told.arr("options").iter().find(|o| o.str("id") == Some(id)).cloned().ok_or("This agent has no such option.")?;
        if option.flag("locked") && self.helper {
            return Err("A Helper keeps the model it was opened with.".into());
        }
        if option.flag("locked") && self.told.flag("follows") {
            return Err("Choose it in the Terminal.".into());
        }
        if option.flag("locked") {
            return Err("It can't change while it works.".into());
        }
        let choices = option.arr("choices");
        let choice = choices.iter().find(|c| c.get("id") == Some(&value));
        if !choices.is_empty() && choice.is_none() {
            return Err("That is not one of the choices.".into());
        }
        choice.and_then(|c| c.str("why")).map_or(Ok(()), |why| Err(why.to_owned()))
    }

    /// What a chat that followed a Terminal ends with of the person's that
    /// did not reach the agent, kept by `session` for the next chat of that
    /// conversation on this computer. One on its way (`sending`) the driver
    /// ends first.
    pub fn keep_unsent(&mut self, session: &str) -> Result<(), String> {
        let agent = self.head.str("agent").unwrap_or_default().to_owned();
        self.typed.keep(&agent, session);
        super::unsent::keep(&agent, session, self.unsent())?;
        std::mem::take(&mut self.claims).let_go();
        self.holds.keep(&agent, session, Vec::new())
    }

    /// Keeps on the disk, as it changes, what a chat that follows has of the
    /// person's and the agent has not, for the next chat of the conversation
    /// where this one ends without a word: by a kill, or with the computer.
    /// Its own journal is nowhere by then. Whether it is kept. One that the
    /// agent has is let go of once its key is there for the next (`typed`).
    fn hold_unsent(&mut self) -> bool {
        let of = |key: &str| self.head.str(key).unwrap_or_default().to_owned();
        let (agent, session) = (of("agent"), of("session"));
        self.typed.keep(&agent, &session);
        if self.files.is_none() {
            return true;
        }
        let items = self.unsent();
        self.holds.keep(&agent, &session, items).is_ok()
    }

    /// What this chat has of the person's and the agent has not, as the next
    /// chat of the conversation shows it: each message it took that failed,
    /// still waits or is not typed yet as not sent with its words, those given
    /// with an answer too, and what it took in of a chat before that is still
    /// not sent. One that may have gone says so, and goes by what the agent's
    /// record has then (`said`).
    fn unsent(&self) -> Vec<J> {
        self.entries
            .iter()
            .filter(|e| e.kind == "user" && self.of_the_person(&e.id))
            .filter_map(|e| self.item(&e.id))
            // A scheduled task's words are its run's, never the person's to
            // send again: they go with this chat.
            .filter(|item| item.get("task").is_none())
            .filter_map(|item| {
                let untyped = item.str("id").is_some_and(|id| self.untyped.iter().any(|untyped| untyped == id));
                let mut item = match item.str("state") {
                    // The person sent its words again, and they went.
                    Some("failed") if self.same(&item).iter().any(|(at, state)| at.is_gt() && state == "sent") => return None,
                    Some("failed") => item,
                    // One that waits for a Helper waits on in the record.
                    Some("waiting" | "sending" | "unsure") if self.helper => return None,
                    // One for another folder waits for the person alone.
                    Some("waiting") if item.str("id").is_some_and(|id| self.for_another(id)) => item,
                    Some("waiting") => item.with("state", "failed").with("why", super::unsent::NOT_TYPED),
                    Some("sending") if untyped => item.with("state", "failed").with("why", super::unsent::NOT_TYPED),
                    Some("sent") if self.helper || !item.str("id").is_some_and(|id| self.typed.owes(id)) => return None,
                    Some("sending" | "unsure" | "sent") => {
                        // Those before it that may have gone, too, count as said.
                        let said = self.same(&item).iter().filter(|(at, state)| state == "sent" || at.is_lt() && matches!(state.as_str(), "sending" | "unsure")).count();
                        item.with("state", "unsure").with("why", MAY_HAVE).with(SAID, said as f64)
                    }
                    _ => return None,
                };
                item.remove("at");
                item.remove("turn");
                item.remove("changing");
                // Words with an answer go by what was asked, which the next
                // chat may count the same way.
                if let Some(id) = item.str("id").filter(|id| !id.starts_with(&self.own) && !self.taken.iter().any(|taken| taken == id)) {
                    item.set("id", format!("{}{id}", self.own));
                }
                Some(item)
            })
            .collect()
    }

    /// Takes in what a chat that followed this conversation in a Terminal
    /// could not type there before it ended: shown after what is here, not
    /// sent, with its words, and kept here from now on. One that may have
    /// gone did if the agent's record has its words once more than then.
    pub fn take_unsent(&mut self) {
        let (agent, session) = (self.head.str("agent").unwrap_or_default().to_owned(), self.head.str("session").unwrap_or_default().to_owned());
        // And what it left by the name it had in the folder it was in before.
        let others = crate::conversations::moved::before(&agent, &session);
        let taken = others.iter().fold(super::unsent::take(&agent, &session), |taken, before| taken.with(super::unsent::take(&agent, before)));
        // What the agent has is not sent again, whoever says it again.
        let mut unknown = false;
        self.typed.keep(&agent, &session);
        for name in std::iter::once(&session).chain(&others) {
            match super::typed::read(&agent, name) {
                Ok(typed) => typed.into_iter().for_each(|(key, id)| {
                    self.sends.entry(key).or_insert(id);
                }),
                Err(_) => unknown = true,
            }
        }
        let before = std::mem::replace(&mut self.unsent_for, session);
        for mut item in taken.items.into_iter().filter(|item| item.get("task").is_none()) {
            let said = item.remove(SAID).and_then(|said| said.as_num()).unwrap_or(0.0) as usize;
            let doubt = item.str("state") == Some("unsure");
            if item.str("state") == Some("waiting") && !item.str("for").is_some_and(|folder| self.elsewhere(folder)) {
                item = item.with("state", "failed").with("why", super::unsent::NOT_TYPED);
            }
            // One that was not typed for sure goes once it is said again
            // (`not_typed`).
            if let Some(id) = item.str("id").filter(|_| item.str("why") != Some(super::unsent::NOT_TYPED)) {
                for key in item.str("key").into_iter().chain(item.arr("with").iter().filter_map(J::as_str)) {
                    self.sends.entry(key.to_owned()).or_insert_with(|| id.to_owned());
                }
            }
            if doubt && self.said(&item) > said {
                self.is_typed(item.str("id").unwrap_or_default());
                continue;
            }
            if let Some(id) = item.str("id").filter(|id| !self.ids.contains_key(*id)).map(str::to_owned) {
                if doubt {
                    self.doubts.push((id.clone(), said));
                }
                self.put(item);
                self.taken.push(id);
            }
        }
        self.claims = std::mem::take(&mut self.claims).and(taken.claims);
        self.let_go_unsent();
        self.see_draft();
        self.take_draft(&before);
        self.tell_unread(taken.unread.or(self.draft_unseen.clone()), taken.damaged);
        if unknown {
            self.unread_again.get_or_insert_with(|| Instant::now() + UNREAD);
        }
    }

    /// As `take_unsent`, where the conversation is another than the one that
    /// was done for last.
    pub fn take_unsent_anew(&mut self) {
        if self.head.str("session").is_some_and(|session| !session.is_empty() && session != self.unsent_for) {
            self.take_unsent();
        }
    }

    /// Asks again for what was kept and could not be read, and has what was
    /// taken in kept where the disk did not take it, each after a while.
    pub fn take_unsent_again(&mut self) {
        if self.unread_again.take_if(|at| Instant::now() >= *at).is_some() {
            self.take_unsent();
        }
        self.let_go_unsent();
    }

    /// Says what of the person's words is kept and cannot be read: in the way
    /// of it is `why` for now, or it lies there `damaged` for good.
    fn tell_unread(&mut self, why: Option<String>, damaged: Option<std::path::PathBuf>) {
        const ID: &str = "unsent-unread";
        self.unread_again = why.as_ref().map(|_| Instant::now() + UNREAD);
        let text = why.map(|why| format!("Something you wrote here before was not sent, and cannot be read now: {why}. Moonship looks for it again."));
        let said = self.item(ID).and_then(|note| note.str("text").map(str::to_owned));
        let bad = |id: &str, text: String| J::obj().with("id", id).with("kind", "note").with("tone", "bad").with("text", text);
        match text {
            Some(text) if said.as_ref() != Some(&text) => drop(self.put(bad(ID, text))),
            None if said.is_some() => self.remove(&[ID.to_owned()]),
            _ => {}
        }
        if let Some(at) = damaged {
            let id = format!("unsent-damaged-{}", self.new_id());
            let at = crate::projects::tools::tilde(&at);
            self.put(bad(&id, format!("Something you wrote here before was not sent, and its file is damaged. It is kept as {at}.")));
        }
    }

    /// Where a chat that follows keeps its draft, as its own folder goes with
    /// it: by the agent's conversation `session`.
    fn draft_beside(&self, session: &str) -> Option<std::path::PathBuf> {
        super::unsent::place("draft", self.head.str("agent").unwrap_or_default(), session).filter(|_| !self.helper)
    }

    /// What stood in the field of the last chat that followed this
    /// conversation in a Terminal stands in this one's. Where a chat that
    /// follows goes on in this conversation from the one `before` it, its
    /// words go along, behind those that were left here: nobody chose between
    /// them. The files sent for them went with that chat. One that is not
    /// followed and has words already leaves them where they are.
    fn take_draft(&mut self, before: &str) {
        let (own, follows) = (self.draft.clone().filter(says_something), self.files.is_some());
        if own.is_some() && !follows {
            return;
        }
        let beside = self.draft_beside(&self.unsent_for);
        // Where it had another name in the folder it was in before, by that.
        let others: Vec<std::path::PathBuf> = crate::conversations::moved::before(self.head.str("agent").unwrap_or_default(), &self.unsent_for).iter().filter_map(|before| self.draft_beside(before)).collect();
        let mut kept = None;
        for place in beside.iter().chain(&others) {
            match draft_at(place) {
                // It is there as that message, which was not sent.
                Ok(Some(draft)) if self.is_shown(&draft) => drop(std::fs::remove_file(place)),
                Ok(draft) => kept = draft.filter(says_something),
                // It is not written over, and comes back once it is seen.
                Err(trouble) if follows => self.draft_unseen = Some(trouble.reason()),
                Err(_) => {}
            }
            if kept.is_some() {
                break;
            }
        }
        let kept = kept.map(|mut kept| {
            kept.remove("files");
            kept.with("after", self.next_id as f64)
        });
        let draft = match (kept, own) {
            (Some(kept), Some(own)) => joined(&kept, &own),
            (Some(draft), None) | (None, Some(draft)) => draft,
            (None, None) => return,
        };
        let left = if follows { self.draft_beside(before).filter(|left| beside.as_ref() != Some(left)) } else { beside };
        if self.keep_draft(draft.clone(), true).is_ok() {
            left.into_iter().chain(others).for_each(|left| drop(std::fs::remove_file(left)));
        } else {
            self.draft = Some(draft.clone());
            self.line(J::obj().with("draft", draft));
        }
    }

    /// Whether what stood in the field of the chat before is a message that was
    /// taken in from it: one of the same words, sent after that was written.
    fn is_shown(&self, draft: &J) -> bool {
        let (Some(after), Some(words)) = (draft.num("after"), draft.str("text").map(str::trim)) else { return false };
        let sent_after = |id: &str| id.rsplit(['-', 'i']).next().and_then(|n| n.parse::<u64>().ok()).is_some_and(|n| n as f64 >= after);
        let alone = !words.is_empty() && draft.arr("quotes").is_empty() && draft.arr("files").is_empty();
        alone && self.taken.iter().filter(|id| sent_after(id)).any(|id| self.item(id).is_some_and(|item| item.str("text").map(str::trim) == Some(words)))
    }

    /// What it took in is kept: in its journal, or for the next chat with what
    /// one that follows holds. Till then the files it came from wait, for the
    /// next chat if this one ends before.
    pub fn let_go_unsent(&mut self) {
        if self.claims.is_empty() {
            return;
        }
        let kept = self.hold_unsent() && if self.files.is_some() { self.holds.settle() } else { self.is_written() };
        if kept && self.typed.is_kept() {
            std::mem::take(&mut self.claims).let_go();
        }
    }

    /// The program ends: files uploaded for a message that never went are
    /// let go.
    pub fn forget_unsent(&mut self) {
        for upload in self.uploads.drain(..).filter(|u| !u.sent) {
            let _ = std::fs::remove_file(&upload.path);
        }
        if let Some(folder) = &self.files {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    /// The model, effort or mode the person chose, kept in the journal's
    /// head: a renewal goes on with all three, a reboot with the first two.
    fn chosen(&mut self, id: &'static str, value: &J) {
        if self.head.get(id) != Some(value) {
            self.head.set(id, value.clone());
            self.journal.note(&[J::obj().with(id, value.clone()).text()], true);
        }
    }

    /// Other words for a waiting message, at its place; its files are the ones
    /// named, where any are, and it awaits those still on their way unless
    /// `awaits` leaves them out. Whoever had it in their field is done.
    fn edit(&mut self, who: &Who, request: &J) -> Result<J, String> {
        let (text, unseen) = unseen::without(request.str("text").unwrap_or_default());
        let mut item = self.waiting(request)?;
        let id = item.str("id").unwrap_or_default().to_owned();
        self.edited_elsewhere(who, &id)?;
        if unseen > 0 {
            item.set("unseen", unseen);
        }
        if request.get("files").is_some() {
            let files = self.files_of(who, request.arr("files"))?;
            item.set("files", J::Arr(files));
        }
        if request.get("awaits").is_some() {
            let kept = |one: &&J| request.arr("awaits").iter().any(|kept| kept.str("name") == one.str("name"));
            let awaits: Vec<J> = item.arr("awaits").iter().filter(kept).cloned().collect();
            if awaits.is_empty() { drop(item.remove("awaits")) } else { item.set("awaits", J::Arr(awaits)) }
        }
        // With what it goes with, where that is named: with nothing of its
        // own where that is none.
        if request.get("options").is_some() {
            let options = self.choices_of(who, request)?;
            if options.is_empty() { drop(item.remove("options")) } else { item.set("options", J::Arr(options)) }
        }
        let bare = text.trim().is_empty() && item.arr("files").is_empty() && item.arr("awaits").is_empty();
        if bare || text.len() > TEXT_MAX {
            return Err("Write something, at most 1 MB.".into());
        }
        item.set("text", text);
        self.takes_keys(who.inside, &mut item, request)?;
        item.remove("changing");
        self.keep(item)?;
        self.chosen_anew(&id);
        self.put_back(&id);
        Ok(J::obj())
    }

    /// The files a message names, as its item keeps them: uploads by their
    /// ids, and, from a person, files already on this computer by their
    /// `path`, as an earlier message or a draft names them (0.29).
    fn files_of(&mut self, who: &Who, ids: &[J]) -> Result<Vec<J>, String> {
        let mut files = Vec::new();
        for id in ids {
            if let Some(path) = id.str("path") {
                if who.inside {
                    return Err("Moonship cannot tell a person from a program inside a Terminal, so one there sends only files it uploads.".into());
                }
                let meta = std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file).ok_or_else(|| format!("{} is no longer there.", id.str("name").unwrap_or(path)))?;
                if meta.len() > FILE_MAX {
                    return Err(format!("{} is larger than {} MB.", id.str("name").unwrap_or(path), FILE_MAX >> 20));
                }
                let name = crate::uploads::clean_name(id.str("name").unwrap_or_default()).or_else(|| std::path::Path::new(path).file_name().and_then(|n| crate::uploads::clean_name(&n.to_string_lossy()))).unwrap_or_else(|| "file".into());
                let kind: String = id.str("type").unwrap_or("application/octet-stream").chars().take(100).collect();
                let mut file = J::obj().with("name", name).with("type", kind).with("bytes", meta.len()).with("path", path);
                if let Some(facts) = pictures::of_file(std::path::Path::new(path)) {
                    file.set("type", facts.kind);
                    file.set("w", u64::from(facts.width));
                    file.set("h", u64::from(facts.height));
                } else if let Some(kind) = pictures::unshown_of_file(std::path::Path::new(path)) {
                    file.set("type", kind);
                }
                // One its agent could not read is refused before it is sent.
                super::drive::readable(std::slice::from_ref(&file))?;
                files.push(file);
                continue;
            }
            let upload = id.as_str().and_then(|id| self.uploads.iter_mut().find(|u| u.id == id)).ok_or("A file is not uploaded.")?;
            if upload.got < upload.bytes {
                return Err(format!("{} is not uploaded whole.", upload.name));
            }
            // The agent may read it long after this program has ended.
            if self.files.is_some() && !upload.sent {
                upload.path = crate::uploads::keep(&upload.path, &upload.name)?;
            }
            upload.sent = true;
            let mut file = J::obj().with("name", upload.name.as_str()).with("type", upload.kind.as_str()).with("bytes", upload.bytes).with("path", upload.path.display().to_string());
            // Of a picture, how large it is: a client may ask for it.
            if let Some(facts) = pictures::of_file(&upload.path) {
                file.set("type", facts.kind);
                file.set("w", u64::from(facts.width));
                file.set("h", u64::from(facts.height));
            } else if let Some(kind) = pictures::unshown_of_file(&upload.path) {
                file.set("type", kind);
            }
            files.push(file);
        }
        if files.len() > crate::uploads::MOST {
            return Err(format!("A message takes at most {} files.", crate::uploads::MOST));
        }
        Ok(files)
    }

    /// Where a waiting message goes to stand at `place` in the queue, from
    /// 0, the message `except` left out: its `at`, between the one before
    /// and the one there. None past the end: it goes last.
    fn place_at(&self, place: usize, except: Option<&str>) -> Option<f64> {
        let queue: Vec<String> = self.queue().into_iter().filter(|id| Some(id.as_str()) != except).collect();
        self.above(queue.get(place)?)
    }

    /// The `at` right above item `id`: between the one before it and its own.
    fn above(&self, id: &str) -> Option<f64> {
        let there = self.ids.get(id).copied()?;
        let at = self.entries.get(there)?.at;
        let before = there.checked_sub(1).and_then(|i| self.entries.get(i)).map_or(at - 1.0, |e| e.at);
        Some(if before < at { before + (at - before) / 2.0 } else { at })
    }

    /// The place right before the item `id`, with room between for all that
    /// may come there yet: each comes after those before it.
    fn ahead(&self, id: &str) -> Option<f64> {
        let there = self.ids.get(id).copied()?;
        let at = self.entries.get(there)?.at;
        let before = there.checked_sub(1).and_then(|i| self.entries.get(i)).map_or(at - 1.0, |e| e.at);
        Some(before + (at - before) / 64.0).filter(|place| before < *place && *place < at)
    }

    /// A waiting message goes to another place in the queue (0.29).
    fn move_queued(&mut self, request: &J) -> Result<J, String> {
        let item = self.waiting(request)?;
        let id = item.str("id").unwrap_or_default().to_owned();
        let place = request.num("place").ok_or("Say where it goes.")?.max(0.0) as usize;
        let at = match self.place_at(place, Some(&id)) {
            Some(at) => at,
            None => self.new_at(),
        };
        self.keep(item.with("at", at))?;
        Ok(J::obj())
    }

    /// Whether a message sent now goes into the turn that runs: the agent
    /// reads one meanwhile, nothing holds the queue, no other waits for its
    /// files to be kept, and nobody has stopped that turn.
    fn steerable(&self) -> bool {
        self.running.is_some() && !self.stops() && !self.holds() && self.gated.is_none() && self.told.arr("can").iter().any(|c| c.as_str() == Some("steer"))
    }

    /// Whether the turn that runs is about to end, as the person stopped it:
    /// what is said now goes after it, and after what the stop takes back.
    fn stops(&self) -> bool {
        self.stopping.is_some() && !self.stuck
    }

    /// Whether `request`, a client's, sends a message into the turn that
    /// runs (0.29): for the program to keep its files first, where the
    /// agent takes it up as a turn of its own.
    pub fn steers(&self, who: &Who, request: &J) -> bool {
        match request.str("do") {
            Some("send") => request.str("when").unwrap_or("now") == "now" && task_of(who, request).is_none() && !request.str("key").is_some_and(|key| self.sends.contains_key(key)) && self.steerable(),
            Some("now") => self.waiting(request).is_ok() && self.held_by_form().is_none() && !self.is_edited() && self.steerable(),
            _ => false,
        }
    }

    /// A waiting message goes now (0.29): into the turn that runs where the
    /// agent reads one meanwhile, else as the next turn, past a held queue.
    /// An agent that sleeps is woken for it.
    fn send_now(&mut self, request: &J, driver: &mut dyn Driver) -> Result<J, String> {
        self.or_as_it_was(|talk| talk.goes_now(request, driver))
    }

    fn goes_now(&mut self, request: &J, driver: &mut dyn Driver) -> Result<J, String> {
        let mut item = self.waiting(request)?;
        if self.leaves() {
            return Err(moved::ON_ITS_WAY.into());
        }
        if let Some(away) = &self.profile_away {
            return Err(away.why.clone());
        }
        if self.is_edited() {
            return Err(before::CHANGED.into());
        }
        let steer = self.told.arr("can").iter().any(|c| c.as_str() == Some("steer"));
        let another = self.sent_there(&mut item, request)?;
        if another {
            // The Helper's record says whether it goes now or waits.
            if self.helper {
                self.dispatch(item, false, driver)?;
                return Ok(J::obj());
            }
            // It has its turn from now on, before what is held.
            if self.holds() || self.running.is_some() && !steer || self.gated.is_some() || self.running.is_none() && driver.blocked() {
                self.goes_past(&mut item);
                self.keep(item)?;
                self.settle_moved();
                if self.running.is_none() {
                    driver.waiting();
                }
                return Ok(J::obj());
            }
        }
        let name = self.head.str("name").filter(|n| !n.is_empty()).unwrap_or("The agent").to_owned();
        if let Some(why) = self.held_by_form() {
            return Err(why.replace("They go", "It goes"));
        }
        // It goes as soon as the turn is over, which it is in a moment.
        if self.running.is_some() && self.stops() {
            self.goes_past(&mut item);
            self.keep(item)?;
            self.settle_moved();
            return Ok(J::obj());
        }
        if self.running.is_some() && !steer {
            return Err(format!("{name} reads no message while it works: this one goes next."));
        }
        // Another goes once its files are kept, in a moment.
        if self.gated.is_some() {
            return Err(KEEPING.into());
        }
        if self.running.is_none() && driver.asleep() {
            self.goes_past(&mut item);
            self.keep(item)?;
            self.settle_moved();
            driver.waiting();
            return Ok(J::obj());
        }
        driver.about();
        if self.running.is_none() && driver.blocked() {
            driver.waiting();
            return Err(format!("{name} can't take it yet."));
        }
        let at = self.new_at();
        let running = self.running.is_some();
        self.goes(item.with("at", at), running, driver)?;
        self.hold_ends();
        Ok(J::obj())
    }

    /// Takes a message back that waits, was not sent, or that the agent has
    /// and has not read (0.55): that one is asked for it, and the answer comes
    /// as it says (none).
    fn drop_queued(&mut self, key: &str, request: &J, driver: &mut dyn Driver) -> Option<Result<J, String>> {
        let id = request.str("id").unwrap_or_default();
        let words = |taken: Option<J>| taken.unwrap_or_else(J::obj);
        if self.not_sent(id).is_some() {
            return Some(self.takes_out(id).map(words));
        }
        let given = self.item(id).filter(|i| i.str("kind") == Some("user") && (i.str("state") == Some("sending") || unread::is(i)));
        // Its files are being kept: it has not gone.
        if given.is_some() && self.gated.as_ref().is_some_and(|gated| gated.str("id") == Some(id)) {
            let taken = self.takes_out(id);
            self.gated.take_if(|_| taken.is_ok());
            return Some(taken.map(words));
        }
        match given.map(|item| (item, driver.withdraw(id))) {
            Some((_, Withdrawn::Done)) => return Some(self.takes_back_out(id).map(words)),
            Some((_, Withdrawn::Asked)) => {
                self.wants_back(id, key);
                return None;
            }
            Some((item, Withdrawn::No)) if unread::is(&item) => return Some(Err(self.has_it())),
            Some((_, Withdrawn::Not(why))) => return Some(Err(why.to_owned())),
            _ => {}
        }
        if let Err(why) = self.waiting(request) {
            return Some(Err(why));
        }
        if !self.helper || self.for_another(id) {
            return Some(self.takes_out(id).map(words));
        }
        Some(driver.take_back(id).and_then(|()| self.takes_back_out(id)).map(words))
    }

    fn waiting(&self, request: &J) -> Result<J, String> {
        let id = request.str("id").unwrap_or_default();
        match self.memory(id).filter(|i| i.str("kind") == Some("user")) {
            Some(item) if item.str("state") == Some("waiting") => Ok(item.clone()),
            // Sent, and so in the journal alone, it is one all the same.
            None if !self.ids.contains_key(id) => Err("There is no such message.".into()),
            _ => Err("It is not waiting any more.".into()),
        }
    }

    fn page(&self, request: &J) -> Result<J, String> {
        let end = match request.str("before") {
            Some(id) => *self.ids.get(id).ok_or("There is no such item.")?,
            None => self.entries.len(),
        };
        let count = request.num("count").map_or(40, |c| c.max(0.0) as usize).min(PAGE_MAX);
        if let Some(turn) = request.str("turn") {
            return self.whole_turn(turn, request.flag("group"), end, count);
        }
        if request.flag("folded") {
            return Ok(self.folded_page(end, count));
        }
        let start = end.saturating_sub(count);
        // A page stops at about a megabyte of items, the newest kept: the
        // next page asks from the oldest it got.
        let (items, out) = self.fitting(&(start..end).collect::<Vec<_>>());
        Ok(J::obj().with("items", J::Arr(items)).with("more", start + out > 0))
    }

    /// A part of a picture of an item, by its number among them.
    fn picture(&mut self, request: &J) -> Result<J, String> {
        let number = |name: &str| request.num(name).unwrap_or(0.0).max(0.0) as usize;
        let id = request.str("id").unwrap_or_default();
        let item = self.item_or_within(id).ok_or("There is no such item.")?;
        let told = match item.str("kind") {
            Some("user") => item.arr("files").get(number("n")),
            // Those that went with an answer, one after the other.
            Some("ask") => super::beside::files(&item).get(number("n")).copied(),
            _ => item.arr("pictures").get(number("n")),
        };
        let told = told.filter(|told| told.num("w").is_some()).ok_or(pictures::GONE)?;
        let from = number("from");
        let (part, bytes) = self.pictures.part(id, number("n"), told.str("path"), from)?;
        Ok(J::obj().with("type", told.str("type").unwrap_or_default()).with("bytes", bytes).with("from", from.min(bytes)).with("data", crate::resume::encoded(&part)))
    }

    fn file(&mut self, request: &J) -> Result<J, String> {
        let bytes = request.num("bytes").unwrap_or(-1.0);
        let name = crate::uploads::clean_name(request.str("name").unwrap_or_default()).filter(|_| (0.0..=FILE_MAX as f64).contains(&bytes)).ok_or("A file needs a name and is at most 50 MB.")?;
        if self.uploads.iter().filter(|u| u.got < u.bytes).count() >= UPLOADS {
            return Err("Too many files are under way.".into());
        }
        let folder = match &self.files {
            Some(folder) => folder.clone(),
            None => journal::folder().ok_or("no state folder")?.join(&self.chat),
        };
        {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).map_err(crate::uploads::io)?;
        }
        // Never in the place of another, which a message or the draft names.
        let (id, path) = loop {
            let id = self.new_id().replacen('i', "f", 1);
            let path = folder.join(format!("{id}-{name}"));
            match std::fs::File::options().write(true).create_new(true).open(&path) {
                Ok(_) => break (id, path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(crate::uploads::io(e)),
            }
        };
        let kind = request.str("type").unwrap_or("application/octet-stream").chars().take(100).collect();
        self.uploads.push(Upload { id: id.clone(), name, kind, bytes: bytes as u64, got: 0, path, sent: false });
        Ok(J::obj().with("file", id))
    }

    fn part(&mut self, request: &J) -> Result<J, String> {
        let id = request.str("file").unwrap_or_default();
        let upload = self.uploads.iter_mut().find(|u| u.id == id).ok_or("There is no such file.")?;
        let data = crate::resume::base64(request.str("data").unwrap_or_default().as_bytes()).ok_or("A part is base64.")?;
        if upload.got + data.len() as u64 > upload.bytes {
            return Err("The file is longer than it said.".into());
        }
        // Behind what came whole: of a part that a full disk took the half of
        // the rest comes again. All of it is there before a message names it.
        use std::os::unix::fs::FileExt as _;
        let whole = upload.got + data.len() as u64 == upload.bytes;
        let written = std::fs::OpenOptions::new().write(true).open(&upload.path).and_then(|f| {
            f.write_all_at(&data, upload.got)?;
            if whole { f.sync_all() } else { Ok(()) }
        });
        written.map_err(crate::uploads::io)?;
        upload.got += data.len() as u64;
        Ok(J::obj().with("got", upload.got))
    }
}

/// An item as a client is sent it: the end of a command's output, a diff
/// of at most 64 KB, and of a card what it asks to do as its beginning,
/// with `"cut":true`, past 64 KB. `{"do":"item"}` gives it whole.
/// A step in a few words: "Running cargo bench", "Asking a sub-agent:
/// Report repository contents".
fn step_words(step: &J) -> String {
    let what = step.str("short").or_else(|| step.str("what")).unwrap_or_default();
    let what = what.lines().next().unwrap_or_default();
    let title = step.str("title").unwrap_or_default();
    let words = if step.str("verb") == Some("agent") && !what.is_empty() { format!("{title}: {what}") } else { format!("{title} {what}") };
    words.trim().chars().take(120).collect()
}

pub fn wire(item: &J) -> J {
    if item.str("kind") == Some("ask") {
        let mut item = item.clone();
        for field in ["code", "diff"] {
            let Some(text) = item.str(field).filter(|text| text.len() > DIFF_SHOWN) else { continue };
            let mut end = DIFF_SHOWN;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            let begun = text[..end].to_owned();
            item.set(field, begun);
            item.set("cut", true);
        }
        return item;
    }
    if item.str("kind") != Some("step") {
        return item.clone();
    }
    let mut item = gives::told(listed::told(within::told(item.clone())));
    if let Some(out) = item.str("out").filter(|out| out.len() > OUT_SHOWN).map(str::to_owned) {
        let (kept, dropped) = tail(&out, OUT_SHOWN);
        let cut = item.num("cut").unwrap_or(0.0) + dropped as f64;
        item.set("out", kept);
        item.set("cut", cut);
    }
    if let Some(diff) = item.str("diff").filter(|diff| diff.len() > DIFF_SHOWN).map(str::to_owned) {
        let mut end = DIFF_SHOWN;
        while !diff.is_char_boundary(end) {
            end -= 1;
        }
        let end = diff[..end].rfind('\n').map_or(end, |at| at + 1);
        item.set("diff", &diff[..end]);
    }
    item
}

/// An item that fits a line of 4 MB: its longest parts cut where it is
/// longer (an output keeps its end, anything else its beginning), and
/// `cut` says so: how much an output misses, else true.
fn bounded(mut item: J, max: usize) -> J {
    for _ in 0..8 {
        let over = item.text().len().saturating_sub(max);
        if over == 0 {
            break;
        }
        let Some((field, len)) = ["out", "text", "code", "diff", "what", "why"].into_iter().filter_map(|f| item.str(f).map(|v| (f, v.len()))).max_by_key(|&(_, len)| len) else { break };
        let keep = len.saturating_sub(over + 1024);
        let value = item.str(field).unwrap_or_default().to_owned();
        if field == "out" {
            let (kept, dropped) = tail(&value, keep);
            let cut = item.num("cut").unwrap_or(0.0) + dropped as f64;
            item.set("out", kept);
            item.set("cut", cut);
        } else {
            let mut end = keep;
            while !value.is_char_boundary(end) {
                end -= 1;
            }
            item.set(field, &value[..end]);
            if item.str("kind") != Some("step") {
                item.set("cut", true);
            }
        }
    }
    item
}

/// The last `max` bytes of `text`, from a whole character on, and how many
/// bytes are left out. Of one in colours, in those that held where it begins.
fn tail(text: &str, max: usize) -> (String, usize) {
    if text.len() > max && text.contains('\x1b') {
        let mut printed = Printed::new(max);
        printed.add(text);
        let left = printed.left_out();
        return (printed.into_text(), left);
    }
    let mut start = text.len().saturating_sub(max);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    (text[start..].to_owned(), start)
}

pub fn valid_key(key: &str) -> bool {
    (1..=96).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// The version a chat tells its clients: a lab's debug build may say
/// another, to stand for a program of another Moonship.
fn told_version() -> String {
    #[cfg(debug_assertions)]
    if let Ok(version) = std::env::var("MOONSHIP_CHAT_VERSION") {
        return version;
    }
    version!().to_owned()
}

/// The questions of a card without the previews of their choices.
fn unshown(ask: &mut J) {
    let J::Obj(members) = ask else { return };
    let Some((_, J::Arr(questions))) = members.iter_mut().find(|(name, _)| name == "questions") else { return };
    for question in questions {
        let J::Obj(members) = question else { continue };
        let Some((_, J::Arr(choices))) = members.iter_mut().find(|(name, _)| name == "choices") else { continue };
        choices.iter_mut().for_each(|choice| drop(choice.remove("preview")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod on_the_disk;

    /// A driver that takes everything and remembers what it was given.
    #[derive(Default)]
    pub(in crate::chat::talk) struct Taker {
        pub told_to: Vec<String>,
        pub(in crate::chat::talk) sent: Vec<String>,
        /// Whether a person wrote each.
        persons: Vec<bool>,
        pub(in crate::chat::talk) answered: Vec<J>,
        pub(in crate::chat::talk) turns: bool,
        /// Words go along with an answer.
        told: bool,
        /// Why it takes none.
        refuses: Option<String>,
        /// A choice takes a moment, as in a Terminal: the keys asked.
        moment: bool,
        asked: Vec<String>,
        /// Its last program still ends.
        leaves: bool,
        /// It sleeps, and how often it was asked for.
        sleeps: bool,
        pub(in crate::chat::talk) woken: usize,
        /// It types in a Terminal, and tells as a message goes.
        types: bool,
        /// It keeps names of its conversations.
        pub(in crate::chat::talk) names: bool,
        /// How often its program ended, to begin again with the next message.
        pub(in crate::chat::talk) rested: usize,
    }

    impl Taker {
        /// It takes no message from here on, or takes them again.
        pub(in crate::chat::talk) fn leaves(&mut self) {
            self.leaves = true;
        }
        pub(in crate::chat::talk) fn takes(&mut self) {
            self.leaves = false;
        }
    }

    impl Driver for Taker {
        fn blocked(&self) -> bool {
            self.leaves || self.sleeps
        }
        fn asleep(&self) -> bool {
            self.sleeps
        }
        fn types(&self) -> bool {
            self.types
        }
        fn waiting(&mut self) {
            self.woken += 1;
        }
        fn rest(&mut self) -> bool {
            self.rested += 1;
            true
        }
        fn takes_a_moment(&self, _what: &str) -> bool {
            self.moment
        }
        fn asks(&mut self, key: &str, what: &str, _request: &J) -> Result<Option<J>, String> {
            if what == "name" && !self.names {
                return Err(super::super::asked::NOT_HERE.into());
            }
            self.asked.push(key.to_owned());
            Ok(None)
        }
        fn events(&mut self) -> Vec<Event> {
            Vec::new()
        }
        fn send(&mut self, message: &Message) -> Result<bool, String> {
            self.sent.push(message.text.to_owned());
            self.persons.push(message.person);
            Ok(self.turns && !message.steer)
        }
        fn answer(&mut self, _ask: &J, answer: &J) -> Result<bool, String> {
            if let Some(why) = &self.refuses {
                return Err(why.clone());
            }
            self.answered.push(answer.clone());
            Ok(self.told)
        }
        fn stop(&mut self, _hard: bool) -> Result<(), String> {
            Ok(())
        }
        fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
            Ok(())
        }
        fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
            Ok(())
        }
        fn control(&mut self, what: &str, request: &J) -> Result<(), String> {
            self.told_to.push(format!("{what} {}", request.text()));
            Ok(())
        }
        fn serves(&mut self, session: &str) -> bool {
            session == "this"
        }
    }

    /// A conversation with a journal in a folder of its own, which goes
    /// with it.
    pub(in crate::chat::talk) struct Tried(Talk, pub(in crate::chat::talk) std::path::PathBuf);

    impl std::ops::Deref for Tried {
        type Target = Talk;
        fn deref(&self) -> &Talk {
            &self.0
        }
    }

    impl std::ops::DerefMut for Tried {
        fn deref_mut(&mut self) -> &mut Talk {
            &mut self.0
        }
    }

    impl Drop for Tried {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }

    impl Tried {
        /// The same conversation in another program, as after one that did
        /// not end by itself.
        pub(in crate::chat::talk) fn again(mut self) -> Tried {
            let (chat, dir) = (self.chat.clone(), std::mem::take(&mut self.1));
            drop(self);
            let (journal, head, seen) = Journal::open(&dir.join("c.jsonl")).unwrap();
            let mut talk = Talk::with(&chat, head, journal, seen);
            talk.settle_after_open();
            talk.publish_state();
            Tried(talk, dir)
        }
    }

    pub(in crate::chat::talk) fn talk(name: &str) -> Tried {
        let dir = std::env::temp_dir().join(format!("ms-talk-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let journal = Journal::create(&dir.join("c.jsonl"), &J::obj().with("agent", "test")).unwrap();
        // An id of its own: a chat reads the draft that is kept by it, and
        // where these tests have a folder to keep one in, all of them have
        // the same.
        let chat: String = crate::sys::sha256(name.as_bytes())[..16].iter().map(|byte| format!("{byte:02x}")).collect();
        let mut talk = Talk::with(&chat, J::obj().with("agent", "test"), journal, Vec::new());
        talk.told.set("can", J::Arr(vec![J::from("steer")]));
        Tried(talk, dir)
    }

    pub(in crate::chat::talk) fn request(text: &str) -> J {
        J::parse(text).unwrap()
    }

    pub(in crate::chat::talk) fn person() -> Who {
        Who { inside: false, by: "Ada's iPhone".into() }
    }

    fn last_state(talk: &Talk) -> J {
        talk.state()
    }

    #[test]
    fn a_disk_is_nearly_full_with_less_than_two_gigabytes() {
        assert_eq!(nearly_full(2_000_000_000), None);
        assert!(nearly_full(1_940_000_000).unwrap().contains(" 1.9 GB left"));
        assert!(nearly_full(64_000_000).unwrap().contains(" 64 MB left"));
    }

    #[test]
    fn what_is_said_to_a_conversation_kept_nowhere_never_has_an_id_of_one_before() {
        let begin = || {
            let path = std::env::temp_dir().join(format!("ms-fleeting-{}", journal::new_id().unwrap()));
            Talk::fleeting("0123456789abcdef0123456789abcdef", J::obj(), &path).unwrap()
        };
        let (mut one, mut next) = (begin(), begin());
        let ids = [one.new_id(), one.new_id(), next.new_id(), next.new_id()];
        assert!(ids.iter().all(|id| id.starts_with('i') && ids.iter().filter(|other| *other == id).count() == 1), "{ids:?}");
    }

    /// The next turn begins before its agent takes the guess back.
    #[test]
    fn what_an_agent_guesses_comes_next_is_told_while_nothing_runs() {
        let (mut t, mut d) = (talk("proposes"), Taker::default());
        d.turns = true;
        t.apply(Event::State(J::obj().with("proposes", "run the tests")), &mut d);
        assert_eq!(last_state(&t).str("proposes"), Some("run the tests"));
        t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Go on"}"#), &mut d);
        assert_eq!((last_state(&t).str("phase"), last_state(&t).get("proposes")), (Some("working"), None));
        t.apply(Event::Ended("done"), &mut d);
        assert_eq!(last_state(&t).str("proposes"), Some("run the tests"));
    }

    /// Words given with an answer, as the notes on a plan with a yes, are a
    /// message of the person's as any other: those that could not be typed
    /// are there in the next chat, beside words of its own answers, however
    /// often a chat ends with them.
    #[test]
    fn words_given_with_an_answer_that_did_not_go_are_there_in_the_next_chat() {
        let begin = |name: &str| {
            let mut talk = talk(&format!("with-an-answer-{name}"));
            (talk.own, talk.head) = (format!("i{name}-"), J::obj().with("agent", "claude").with("session", "with-an-answer"));
            talk
        };
        let with = |words: &str, state: &str| said_with(&J::obj().with("id", "ask-4-1"), words, state);
        let shown = |talk: &Talk| talk.entries.iter().filter_map(|e| talk.item(&e.id)).map(|item| ["text", "state", "why"].map(|of| item.str(of).unwrap_or_default().to_owned())).collect::<Vec<_>>();
        let notes = ["My notes on your plan.", "failed", "There is unsent text in the Terminal's own prompt."].map(str::to_owned);
        let mut first = begin("1");
        first.put(with(&notes[0], &notes[1]).with("why", notes[2].as_str()));
        first.keep_unsent("with-an-answer").unwrap();
        let of_its_own = ["And log it.", "sent", ""].map(str::to_owned);
        for name in ["2", "3"] {
            let mut next = begin(name);
            next.put(with(&of_its_own[0], &of_its_own[1]));
            next.take_unsent();
            assert_eq!(shown(&next), [of_its_own.clone(), notes.clone()]);
            next.put(with("And test it.", "sent"));
            assert_eq!(shown(&next)[1], notes);
            next.keep_unsent("with-an-answer").unwrap();
            next.let_go_unsent();
        }
    }

    /// The next program that shows the conversation `session` in a Terminal,
    /// whose record has the person's messages `record`.
    fn beside(session: &str, record: &[&str]) -> Talk {
        let path = std::env::temp_dir().join(format!("ms-holds-{}", journal::new_id().unwrap()));
        let mut talk = Talk::fleeting("0123456789abcdef0123456789abcdef", J::obj().with("agent", "claude").with("session", session), &path).unwrap();
        for (n, words) in record.iter().enumerate() {
            talk.put(J::obj().with("id", format!("u-{n}")).with("kind", "user").with("text", *words).with("state", "sent"));
        }
        talk.take_unsent();
        talk
    }

    /// What `talk` has of the person's: the words, how each stands and why.
    fn messages(talk: &Talk) -> Vec<[String; 3]> {
        talk.entries.iter().filter(|e| e.kind == "user").filter_map(|e| talk.item(&e.id)).map(|item| ["text", "state", "why"].map(|of| item.str(of).unwrap_or_default().to_owned())).collect()
    }

    /// What is on the disk for the next chat of the conversation `session`.
    fn on_the_disk(session: &str) -> Vec<std::path::PathBuf> {
        let folder = crate::chat::unsent::state().unwrap().join("chats/unsent");
        let of = format!("claude-{session}.");
        std::fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path()).filter(|path| path.file_name().unwrap().to_str().unwrap().starts_with(&of)).collect()
    }

    /// The program of `talk` is gone without a word, as in a power cut, and
    /// after the restart another has its number: this one.
    fn cut_off(talk: Talk) {
        let session = talk.head.str("session").unwrap().to_owned();
        drop(talk);
        let began = crate::sys::process(std::process::id() as i32).unwrap().started;
        for file in on_the_disk(&session) {
            let file = std::fs::File::options().write(true).open(file).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_micros(began - 10_000_000)).unwrap();
        }
    }

    /// What a chat beside a Terminal has of the person's is on the disk as it
    /// changes. What waits its turn there, and what was not typed yet, is not
    /// sent; what the program was about to send may have gone.
    #[test]
    fn what_waits_beside_a_terminal_is_there_in_the_next_chat_whatever_ended_this_one() {
        let send = |talk: &mut Talk, driver: &mut Taker, words: &str, when: &str| {
            let key = journal::new_id().unwrap();
            let answer = talk.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"send","text":"{words}","when":"{when}"}}"#)), driver);
            J::parse(&answer).unwrap().str("id").unwrap_or_else(|| panic!("{answer}")).to_owned()
        };
        let not_sent = |words: &str| [words, "failed", crate::chat::unsent::NOT_TYPED].map(str::to_owned);
        let may_have = |words: &str| [words, "unsure", MAY_HAVE].map(str::to_owned);
        let sent = |words: &str| [words, "sent", ""].map(str::to_owned);
        let mut types = Taker { types: true, ..Taker::default() };

        // Its turn has not come.
        let mut talk = beside("waits", &[]);
        talk.put(request(r#"{"id":"t1","kind":"turn","began":1}"#));
        send(&mut talk, &mut types, "after the tests", "after");
        assert_eq!(messages(&talk)[0][1], "waiting");
        cut_off(talk);
        // Nor did it for two programs more, and it is kept once.
        for _ in 0..2 {
            let next = beside("waits", &[]);
            assert_eq!(messages(&next), [not_sent("after the tests")]);
            assert_eq!(on_the_disk("waits").len(), 1);
            cut_off(next);
        }
        // Its words sent again, and gone, it is not told of any more.
        let mut next = beside("waits", &[]);
        let id = send(&mut next, &mut types, "after the tests", "now");
        next.apply(Event::Sent(id), &mut types);
        assert!(on_the_disk("waits").is_empty());
        // Nor is one that was taken away as it waited.
        let mut talk = beside("waits", &[]);
        talk.put(request(r#"{"id":"t1","kind":"turn","began":1}"#));
        let id = send(&mut talk, &mut types, "after the tests", "after");
        assert_eq!(on_the_disk("waits").len(), 1);
        talk.remove(&[id]);
        assert!(on_the_disk("waits").is_empty());
        types.sent.clear();

        // Given to the program that types, which has not typed it.
        let mut talk = beside("typed", &[]);
        let id = send(&mut talk, &mut types, "say this", "now");
        assert_eq!((messages(&talk)[0][1].as_str(), types.sent.len()), ("sending", 1));
        cut_off(talk);
        let mut next = beside("typed", &[]);
        assert_eq!(messages(&next), [not_sent("say this")]);
        // It has, and Return is next.
        let again = send(&mut next, &mut types, "say this as well", "now");
        assert_ne!(id, again);
        next.apply(Event::Goes(again.clone()), &mut types);
        cut_off(next);
        let mut next = beside("typed", &[]);
        assert_eq!(messages(&next), [not_sent("say this"), may_have("say this as well")]);
        // The agent's record has it a moment later: it went, and is there once.
        next.put(request(r#"{"id":"u-9","kind":"user","text":"say this as well","state":"sent"}"#));
        assert_eq!(messages(&next), [not_sent("say this"), sent("say this as well")]);
        cut_off(next);
        assert_eq!(messages(&beside("typed", &[])), [not_sent("say this")]);

        // Words said before are not taken for it, and it is not for them.
        for (record, shown) in [(&["go on"][..], vec![sent("go on"), may_have("go on")]), (&["go on", "go on"], vec![sent("go on"), sent("go on")])] {
            let mut talk = beside("again", &["go on"]);
            let id = send(&mut talk, &mut types, "go on", "now");
            talk.apply(Event::Goes(id), &mut types);
            cut_off(talk);
            let next = beside("again", record);
            assert_eq!(messages(&next), shown);
            for file in on_the_disk("again") {
                std::fs::remove_file(file).unwrap();
            }
        }

        // One the agent has is nobody's to keep, and one that tells nothing
        // as it gives a message may have given it from the first.
        let (mut talk, mut gives) = (beside("given", &[]), Taker::default());
        let id = send(&mut talk, &mut gives, "at once", "now");
        assert!(std::fs::read_to_string(&on_the_disk("given")[0]).unwrap().contains(r#""state":"unsure""#));
        talk.apply(Event::Sent(id), &mut gives);
        assert!(on_the_disk("given").is_empty());
    }

    /// Words a part of Moonship gives wait for the turn under way, also
    /// where the agent could be steered: only the person's Send Now puts
    /// them into it.
    #[test]
    fn words_given_by_a_part_wait_for_the_turn_under_way_and_are_never_steered_into_it() {
        let (mut t, mut d) = (talk("given"), Taker { turns: true, ..Taker::default() });
        t.put(request(r#"{"id":"t1","kind":"turn","began":1}"#));
        assert!(t.working() && t.told.arr("can").iter().any(|c| c.as_str() == Some("steer")));
        let part = Who { inside: true, by: "Pull requests".into() };
        let answer = t.request(&part, &super::super::giving("give-1", "The checks failed."), &mut d);
        let id = J::parse(&answer).and_then(|a| a.str("id").map(str::to_owned)).unwrap_or_else(|| panic!("{answer}"));
        let item = t.item(&id).unwrap();
        assert_eq!((item.str("state"), item.str("by")), (Some("waiting"), Some("Pull requests")), "{}", item.text());
        assert!(d.sent.is_empty(), "{:?}", d.sent);
    }

    #[test]
    fn an_agent_is_told_whether_a_person_wrote_what_it_is_given() {
        let (mut t, mut d) = (talk("persons"), Taker::default());
        let sends = |n: u32, more: &str| request(&format!(r#"{{"key":"k{n}","do":"send","text":"{n}"{more}}}"#));
        t.request(&person(), &sends(1, ""), &mut d);
        t.request(&Who { inside: true, by: "Pull requests".into() }, &sends(2, ""), &mut d);
        t.request(&person(), &sends(3, r#","task":{"id":"0123456789abcdef0123456789abcdef","name":"Morning check"}"#), &mut d);
        t.request(&Who::reset(), &sends(4, ""), &mut d);
        assert_eq!((d.sent.join(" "), d.persons), ("1 2 3 4".to_owned(), vec![true, false, false, false]));
    }

    /// What goes through the agent's own program in its Terminal is answered
    /// once that has it, a refusal with the button beside it; and a choice
    /// shown with why it cannot be taken is never asked for.
    #[test]
    fn a_choice_that_takes_a_moment_is_answered_once_the_program_has_it_and_a_refusal_with_its_button() {
        let (mut t, mut d) = (talk("moment"), Taker { moment: true, ..Taker::default() });
        t.told.set("options", request(r#"[{"id":"mode","choices":[{"id":"plan"},{"id":"full","why":"Only where Claude Code was started with it."}]}]"#));
        let choose = |t: &mut Tried, d: &mut Taker, key: &str, value: &str| t.request(&person(), &J::obj().with("key", key).with("do", "option").with("id", "mode").with("value", value), d);
        assert_eq!((choose(&mut t, &mut d, "k1", "plan"), choose(&mut t, &mut d, "k1", "plan")), (String::new(), String::new()));
        assert_eq!(d.asked, ["k1"], "asked once");
        t.apply(Event::Answer("k1".into(), Err(super::super::drive::open::in_the_terminal())), &mut d);
        let refused = r#"{"re":"k1","error":"Do it in the Terminal.","offer":"terminal"}"#.to_owned();
        assert_eq!(t.take_later(), [("k1".to_owned(), refused.clone())]);
        assert_eq!(choose(&mut t, &mut d, "k1", "plan"), refused, "the same key gets the same answer");
        assert_eq!(choose(&mut t, &mut d, "k2", "full"), r#"{"re":"k2","error":"Only where Claude Code was started with it."}"#);
        assert_eq!(t.request(&person(), &request(r#"{"key":"k3","do":"compact"}"#), &mut d), "");
        t.apply(Event::Answer("k3".into(), Ok(J::obj())), &mut d);
        assert_eq!((t.take_later(), d.asked.len()), (vec![("k3".to_owned(), r#"{"re":"k3","ok":true}"#.to_owned())], 2));
    }

    /// A window of before has the agent plan and says the words to plan right
    /// behind: refused the first, they would be worked on as they stand.
    #[test]
    fn a_message_right_behind_a_refused_plan_is_refused_for_the_same_reason() {
        const WORKS: &str = "It works now: stop it first.";
        // As the host does for a window.
        let ask = |t: &mut Tried, d: &mut Taker, who: &Who, line: &str| {
            let line = request(line);
            let behind = (line.str("do") == Some("send")).then(|| t.unplanned(who, line.str("key").unwrap())).flatten();
            J::parse(&behind.unwrap_or_else(|| t.request(who, &line, d)))
        };
        let plan = r#"{"key":"k1","do":"option","id":"mode","value":"plan"}"#;
        let send = |n: u32| format!(r#"{{"key":"s{n}","do":"send","text":"fix the tests"}}"#);
        // Refused at once, and by the program a moment later.
        for moment in [false, true] {
            let begin = || {
                let (mut t, d) = (talk("unplanned"), Taker { moment, ..Taker::default() });
                t.told.set("options", request(&format!(r#"[{{"id":"mode","choices":[{{"id":"plan","plan":true{}}},{{"id":"full"}}]}}]"#, if moment { String::new() } else { format!(r#","why":"{WORKS}""#) })));
                (t, d)
            };
            let refuse = |t: &mut Tried, d: &mut Taker, line: &str| {
                ask(t, d, &person(), line);
                if moment {
                    t.apply(Event::Answer("k1".into(), Err(WORKS.into())), d);
                    t.take_later();
                }
            };
            let (mut t, mut d) = begin();
            refuse(&mut t, &mut d, plan);
            // Another's message is none of it.
            let other = Who { inside: false, by: "studio".into() };
            assert!(ask(&mut t, &mut d, &other, &send(1)).unwrap().flag("ok"), "{moment}");
            let refused = ask(&mut t, &mut d, &person(), &send(2)).unwrap();
            assert_eq!((refused.str("error"), d.sent.len()), (Some(WORKS), 1), "{moment}");
            // The same key has the same answer, and the next message goes.
            assert_eq!(ask(&mut t, &mut d, &person(), &send(2)).unwrap().str("error"), Some(WORKS));
            assert!(ask(&mut t, &mut d, &person(), &send(3)).unwrap().flag("ok"));
            // One sent later is not the one it was for, and other choices have
            // none.
            let (mut t, mut d) = begin();
            refuse(&mut t, &mut d, plan);
            std::thread::sleep(Duration::from_millis(300));
            assert!(ask(&mut t, &mut d, &person(), &send(4)).unwrap().flag("ok"), "{moment}");
            if moment {
                refuse(&mut t, &mut d, &plan.replace("k1", "k2").replace(r#""plan""#, r#""full""#));
                t.apply(Event::Answer("k2".into(), Err(WORKS.into())), &mut d);
                assert!(ask(&mut t, &mut d, &person(), &send(5)).unwrap().flag("ok"));
            }
        }
    }

    /// Every message the person did not write says who sent it, and none
    /// of the person's does, also one typed into the agent's own Terminal.
    #[test]
    fn a_message_the_person_did_not_write_says_who_sent_it() {
        let user = |rest: &str| J::parse(&format!(r#"{{"id":"u","kind":"user","text":"hi"{rest}}}"#)).unwrap();
        for (rest, said) in [
            (r#","by":"Pull requests""#, "Pull requests sent this."),
            (r#","by":"Terminal 4""#, "Terminal 4 sent this."),
            (r#","by":"Moonship at the reset""#, "Moonship sent this at the plan's reset."),
            (r#","task":{"id":"t1","name":"Nightly"}"#, "Scheduled task “Nightly” sent this."),
        ] {
            assert_eq!(sent_by(&user(rest)).as_deref(), Some(said), "{rest}");
        }
        for person in ["", r#","by":"""#, r#","by":"Terminal""#] {
            assert_eq!(sent_by(&user(person)), None, "{person}");
        }
    }

    /// Lists go by when the person last wrote: their messages and answers are
    /// that, and nothing else is.
    #[test]
    fn a_message_and_an_answer_of_the_persons_are_what_they_wrote_and_nothing_else_is() {
        let (mut t, mut d) = (talk("wrote"), Taker::default());
        t.put(request(r#"{"id":"i3","kind":"ask","of":"allow","title":"Run?","choices":[{"id":"allow","name":"Allow"}],"state":"open"}"#));
        let mut says = |who: &Who, text: &str| {
            t.request(who, &request(text), &mut d);
            (t.take_wrote(), t.take_wrote())
        };
        let agent = Who { inside: true, by: "Terminal 4".into() };
        assert_eq!(says(&person(), r#"{"key":"1","do":"send","text":"Fix the tests"}"#), (true, false));
        // The same once more is no other message.
        assert!(!says(&person(), r#"{"key":"1","do":"send","text":"Fix the tests"}"#).0);
        assert!(says(&person(), r#"{"key":"2","do":"answer","ask":"i3","choice":"allow"}"#).0);
        for (who, nothing) in [
            (&agent, r#"{"key":"3","do":"send","text":"hi"}"#),
            (&Who::reset(), r#"{"key":"4","do":"send","text":"continue"}"#),
            (&person(), r#"{"key":"5","do":"send","text":"Look for news","task":{"id":"0123456789abcdef0123456789abcdef","name":"Nightly"}}"#),
            (&person(), r#"{"key":"6","do":"send","text":"back again","hold":true,"place":0}"#),
            (&person(), r#"{"key":"12","do":"send","text":"Look for news","when":"now","scheduled":true}"#),
            (&person(), r#"{"key":"7","do":"send","text":" "}"#),
            (&person(), r#"{"key":"8","do":"answer","ask":"i3","choice":"allow"}"#),
            (&person(), r#"{"key":"9","do":"page"}"#),
            (&person(), r#"{"key":"10","do":"draft","text":"Not yet"}"#),
            (&person(), r#"{"key":"11","do":"stop"}"#),
        ] {
            assert!(!says(who, nothing).0, "{nothing}");
        }
    }

    #[test]
    fn a_turn_taken_back_goes_with_all_that_came_in_it_and_runs_no_more() {
        let (mut t, mut d) = (talk("back"), Taker::default());
        for item in [
            r#"{"id":"u1","kind":"user","text":"One","state":"sent"}"#,
            r#"{"id":"t1","kind":"turn","began":1,"end":"done","ms":5}"#,
            r#"{"id":"r1","kind":"text","text":"First.","turn":"t1"}"#,
            r#"{"id":"u2","kind":"user","text":"Two","state":"sent"}"#,
            r#"{"id":"t2","kind":"turn","began":2}"#,
            r#"{"id":"a2","kind":"ask","of":"allow","title":"Run it?","state":"answered","turn":"t2"}"#,
        ] {
            t.put(request(item));
        }
        assert!(t.working());
        t.take_out();
        t.apply(Event::Gone(vec!["t2".into(), "u2".into(), "never".into()]), &mut d);
        assert!(!t.working());
        assert!(t.take_out().concat().contains(r#""gone":["u2","t2","a2"]"#));
        let left = t.hello(None, 40, false, false).concat();
        assert!(left.contains(r#""id":"r1""#) && ["u2", "t2", "a2"].iter().all(|id| !left.contains(&format!(r#""id":"{id}""#))), "{left}");
    }

    /// A kept draft whose words a message this chat sent after it says
    /// went with it: it is let go and clients are told. History read back
    /// (a `/resume` in the Terminal reads another conversation from its
    /// start), a message moved back behind it, and one with other words
    /// never spend it.
    #[test]
    fn a_kept_draft_goes_only_with_a_message_this_chat_sent_after_it() {
        let mut t = talk("spent");
        let mut d = Taker { turns: true, ..Taker::default() };
        let text = |t: &Talk| t.draft.as_ref().and_then(|d| d.str("text")).map(str::to_owned);
        let answer = t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"deploy it"}"#), &mut d);
        let sent = J::parse(&answer).and_then(|a| a.str("id").map(str::to_owned)).unwrap_or_else(|| panic!("{answer}"));
        t.request(&person(), &request(r#"{"key":"d1","do":"draft","text":"continue"}"#), &mut d);
        // A follower reads an older conversation from its start: its
        // "continue" was said long before, and the draft stays.
        for item in [
            r#"{"id":"h1","kind":"user","text":"continue","state":"sent"}"#,
            r#"{"id":"h2","kind":"turn","began":1,"end":"done","ms":5}"#,
            r#"{"id":"h3","kind":"text","text":"Went on.","turn":"h2"}"#,
        ] {
            t.apply(Event::Set(request(item)), &mut d);
        }
        assert_eq!(text(&t).as_deref(), Some("continue"));
        // The draft says what an earlier message said, which then comes
        // back to wait: it was not sent after the draft.
        t.request(&person(), &request(r#"{"key":"d2","do":"draft","text":"deploy it"}"#), &mut d);
        t.apply(Event::Unread(sent), &mut d);
        assert_eq!(text(&t).as_deref(), Some("deploy it"));
        t.request(&person(), &request(r#"{"key":"k2","do":"send","text":"deploy it to staging"}"#), &mut d);
        assert_eq!(text(&t).as_deref(), Some("deploy it"));
        // Sent from here after it, the same words take it along.
        t.take_out();
        t.request(&person(), &request(r#"{"key":"k3","do":"send","text":"deploy it\n"}"#), &mut d);
        assert_eq!(text(&t).as_deref(), Some(""));
        assert!(t.take_out().concat().contains(r#""draft":{"text":"","#));
    }

    #[test]
    fn the_same_key_sends_once_and_gets_the_same_answer() {
        let mut t = talk("key");
        let mut d = Taker { turns: true, ..Taker::default() };
        let first = t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"hello"}"#), &mut d);
        let again = t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"hello"}"#), &mut d);
        assert_eq!(first, again);
        assert_eq!(d.sent, ["hello"]);
        // Even once the answer is forgotten, the message keeps its key.
        t.keys.clear();
        let later = t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"hello"}"#), &mut d);
        assert_eq!(first, later);
        assert_eq!(d.sent, ["hello"]);
        assert!(first.contains(r#""ok":true"#), "{first}");
    }

    /// A picture past what an agent is given whole goes by its path, and
    /// the conversation says so; a file its agent cannot read is refused
    /// before the message is sent.
    #[test]
    fn a_large_picture_is_said_to_go_by_its_path_and_a_file_that_cannot_be_read_is_refused() {
        let mut t = talk("bypath");
        let mut d = Taker { turns: true, ..Taker::default() };
        let orbit = t.1.join("orbit.png");
        std::fs::File::create(&orbit).unwrap().set_len(12 << 20).unwrap();
        let send = |path: &std::path::Path, key: &str| {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            request(&J::obj().with("key", key).with("do", "send").with("text", "Look").with("files", J::Arr(vec![J::obj().with("path", path.display().to_string()).with("name", name).with("type", "image/png")])).text())
        };
        let answer = t.request(&person(), &send(&orbit, "k1"), &mut d);
        assert!(answer.contains(r#""ok":true"#), "{answer}");
        let id = J::parse(answer.trim()).and_then(|a| a.str("id").map(str::to_owned)).unwrap_or_default();
        let note = t.item(&format!("bypath-{id}"));
        assert_eq!(note.as_ref().and_then(|n| n.str("text")), Some("orbit.png, 12 MB, is given by its path."), "{note:?}");
        // So does one of a kind no model is shown, whatever it is said to be.
        let photo = t.1.join("photo.png");
        std::fs::write(&photo, b"\0\0\0\x18ftypheic\0\0\0\0mif1heic").unwrap();
        let answer = t.request(&person(), &send(&photo, "k0"), &mut d);
        let id = J::parse(answer.trim()).and_then(|a| a.str("id").map(str::to_owned)).unwrap_or_default();
        let (note, item) = (t.item(&format!("bypath-{id}")), t.item(&id));
        assert_eq!(note.as_ref().and_then(|n| n.str("text")), Some("photo.png is given by its path: no agent is shown a picture of its kind."), "{note:?}");
        assert_eq!(item.as_ref().and_then(|item| item.arr("files").first()?.str("type")), Some("image/heic"), "{item:?}");
        assert!(crate::chat::drive::given(item.unwrap().arr("files"), true).0.is_empty());
        // Closed to the agent: refused, and nothing more is sent.
        let closed = t.1.join("closed.png");
        std::fs::write(&closed, b"png").unwrap();
        std::fs::set_permissions(&closed, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
        if std::fs::File::open(&closed).is_err() {
            let answer = t.request(&person(), &send(&closed, "k2"), &mut d);
            assert!(answer.contains("closed.png cannot be read where the agent runs: it may not be read."), "{answer}");
            assert_eq!(d.sent.len(), 2);
        }
    }

    #[test]
    fn an_item_fits_a_line_of_four_megabytes_and_says_it_was_cut() {
        let mut t = talk("item");
        let mut d = Taker::default();
        let huge = "c".repeat(5 << 20);
        t.put(J::obj().with("id", "i1").with("kind", "ask").with("of", "allow").with("title", "Write this file?").with("code", huge.as_str()).with("state", "open"));
        let answer = t.request(&person(), &request(r#"{"key":"k","do":"item","id":"i1"}"#), &mut d);
        assert!(answer.len() <= 4 << 20, "{}", answer.len());
        assert!(answer.contains(r#""cut":true"#));
    }

    #[test]
    fn what_is_meant_for_another_conversation_does_nothing_here() {
        let mut t = talk("another");
        let mut d = Taker::default();
        t.put(request(r#"{"id":"i3","kind":"ask","of":"allow","title":"Run?","choices":[{"id":"allow","name":"Allow"}],"state":"open"}"#));
        for (key, what) in [("a", r#""do":"send","text":"hello""#), ("b", r#""do":"answer","ask":"i3","choice":"allow""#), ("c", r#""do":"stop""#)] {
            let answer = t.request(&person(), &request(&format!(r#"{{"key":"{key}",{what},"for":"another"}}"#)), &mut d);
            assert_eq!(answer, format!(r#"{{"re":"{key}","error":"The Terminal shows something else now."}}"#));
        }
        assert!(d.sent.is_empty() && d.answered.is_empty() && t.recent(5).len() == 1);
        for what in [r#"{"key":"d","do":"answer","ask":"i3","choice":"allow","for":"this"}"#, r#"{"key":"e","do":"send","text":"hello","for":"this"}"#] {
            assert!(t.request(&person(), &request(what), &mut d).contains(r#""ok":true"#));
        }
        assert_eq!((d.sent.len(), d.answered.len()), (1, 1));
    }

    /// It is the person's as it was, and goes with the same press once the
    /// disk takes it.
    #[test]
    fn a_message_the_disk_did_not_take_is_refused_and_never_goes_to_the_agent() {
        let mut t = talk("full");
        let mut d = Taker::default();
        let path = t.1.join("c.jsonl");
        let takes = t.journal.refuse_writes(&path);
        let message = request(r#"{"key":"k1","do":"send","text":"hello","when":"now"}"#);
        let answer = t.request(&person(), &message, &mut d);
        assert!(answer.contains(r#""error":"Could not keep it on disk.""#), "{answer}");
        assert!(d.sent.is_empty() && t.recent(5).is_empty());
        t.journal.take_writes(takes);
        let answer = t.request(&person(), &message, &mut d);
        assert!(answer.contains(r#""ok":true"#), "{answer}");
        assert_eq!((d.sent.len(), messages(&t)), (1, vec![["hello".into(), "sending".into(), String::new()]]));
    }

    /// What shows the choices of a question goes once that is answered.
    #[test]
    fn a_question_that_is_over_keeps_no_previews() {
        let mut t = talk("previews");
        let mut d = Taker::default();
        t.put(request(r#"{"id":"i40","kind":"ask","of":"choose","title":"Which?","questions":[{"id":"q1","title":"Which?","choices":[{"id":"a","name":"A","preview":"+--+"},{"id":"b","name":"B"}]}],"state":"open"}"#));
        assert!(t.item("i40").unwrap().text().contains(r#""preview":"+--+""#));
        t.request(&person(), &request(r#"{"key":"a","do":"answer","ask":"i40","answers":{"q1":["a"]}}"#), &mut d);
        let told = t.item("i40").unwrap().text();
        assert!(told.contains(r#""state":"answered""#) && !told.contains("preview"), "{told}");
    }

    #[test]
    fn an_answer_counts_once_and_the_second_is_told_whose_did() {
        let mut t = talk("answer");
        let mut d = Taker::default();
        t.put(request(r#"{"id":"i40","kind":"ask","of":"allow","title":"Run this command?","choices":[{"id":"allow","name":"Allow"},{"id":"deny","name":"Don't Allow","no":true}],"state":"open"}"#));
        assert_eq!(last_state(&t).arr("asks").len(), 1);
        let phone = t.request(&person(), &request(r#"{"key":"a","do":"answer","ask":"i40","choice":"allow"}"#), &mut d);
        let desk = t.request(&Who { inside: false, by: "MacBook".into() }, &request(r#"{"key":"b","do":"answer","ask":"i40","choice":"deny"}"#), &mut d);
        assert!(phone.contains(r#""ok":true"#), "{phone}");
        assert!(desk.contains("Ada's iPhone answered it already"), "{desk}");
        assert_eq!(d.answered.len(), 1);
        assert_eq!(t.item("i40").unwrap().str("state"), Some("answered"));
        assert!(last_state(&t).arr("asks").is_empty());
        // The phone asks again with its key, after the keys' memory let it
        // go (as after a renewal): the same answer, nothing twice.
        t.keys.clear();
        let again = t.request(&person(), &request(r#"{"key":"a","do":"answer","ask":"i40","choice":"allow"}"#), &mut d);
        assert!(again.contains(r#""ok":true"#), "{again}");
        assert_eq!(d.answered.len(), 1);
    }

    /// What is written with an answer is never lost, and never said to be
    /// with an agent that does not have it.
    #[test]
    fn words_with_an_answer_are_told_with_it_or_are_the_next_message() {
        for told in [true, false] {
            let mut t = talk(if told { "words-told" } else { "words-next" });
            let mut d = Taker { told, turns: true, ..Taker::default() };
            // An agent that reads nothing while it works, as Antigravity.
            t.apply(Event::State(request(r#"{"can":["stop","queue"]}"#)), &mut d);
            t.request(&person(), &request(r#"{"key":"s","do":"send","text":"Go"}"#), &mut d);
            t.put(request(r#"{"id":"i40","kind":"ask","of":"allow","title":"Run this command?","choices":[{"id":"allow","name":"Allow"},{"id":"deny","name":"Don't Allow","no":true}],"state":"open"}"#));
            let asked = request(r#"{"key":"a","do":"answer","ask":"i40","choice":"deny","words":"Use trash"}"#);
            for _ in 0..2 {
                assert!(t.request(&person(), &asked, &mut d).contains(r#""ok":true"#));
                t.keys.clear();
            }
            let said: Vec<J> = t.recent(9).into_iter().filter(|i| i.str("kind") == Some("user") && i.str("text") != Some("Go")).collect();
            assert_eq!(said.len(), 1, "{said:?}");
            assert_eq!((said[0].str("text"), said[0].str("state")), (Some("Use trash"), Some(if told { "sent" } else { "waiting" })));
            // After the turn it goes.
            assert_eq!(d.sent, ["Go"]);
            t.apply(Event::Ended("done"), &mut d);
            t.next(&mut d);
            assert_eq!(d.sent, if told { vec!["Go"] } else { vec!["Go", "Use trash"] });
        }
    }

    #[test]
    fn an_answer_with_more_words_than_a_message_has_does_not_count() {
        let mut t = talk("words-long");
        let mut d = Taker::default();
        t.put(request(r#"{"id":"i40","kind":"ask","of":"allow","title":"Start on this plan?","choices":[{"id":"allow","name":"Yes, Go Ahead"},{"id":"deny","name":"Keep Planning","no":true}],"state":"open"}"#));
        let asked = |key: &str, much: usize| J::obj().with("key", key).with("do", "answer").with("ask", "i40").with("choice", "allow").with("words", "a".repeat(much));
        let said = t.request(&person(), &asked("a", TEXT_MAX + 1), &mut d);
        assert!(said.contains(r#""error":"A message says at most 1 MB.""#), "{said}");
        // It is asked still, and the agent has heard of nothing.
        assert_eq!((t.item("i40").unwrap().str("state"), d.answered.len(), last_state(&t).arr("asks").len()), (Some("open"), 0, 1));
        assert!(t.request(&person(), &asked("b", TEXT_MAX), &mut d).contains(r#""ok":true"#));
        assert_eq!((d.answered.len(), d.sent.len()), (1, 1));
    }

    #[test]
    fn a_program_in_a_terminal_may_send_and_stop_but_never_answer_or_choose() {
        let mut t = talk("inside");
        let mut d = Taker::default();
        t.put(request(r#"{"id":"i3","kind":"ask","of":"allow","title":"Run?","choices":[{"id":"allow","name":"Allow"}],"state":"open"}"#));
        let agent = Who { inside: true, by: "Terminal 4".into() };
        for refused in [r#"{"key":"1","do":"answer","ask":"i3","choice":"allow"}"#, r#"{"key":"2","do":"option","id":"model","value":"opus"}"#, r#"{"key":"3","do":"form","form":"terminal"}"#] {
            let answer = t.request(&agent, &request(refused), &mut d);
            assert!(answer.contains("error"), "{answer}");
        }
        assert!(d.answered.is_empty());
        assert!(t.request(&agent, &request(r#"{"key":"4","do":"send","text":"hi"}"#), &mut d).contains(r#""ok":true"#));
        assert!(t.request(&agent, &request(r#"{"key":"5","do":"stop"}"#), &mut d).contains(r#""ok":true"#));
    }

    /// Who stopped a turn stands on it where that was no person: they know.
    #[test]
    fn a_turn_that_an_agent_stopped_names_it() {
        let stopped = |name: &str, who: Who| {
            let (mut t, mut d) = (talk(name), Taker { turns: true, ..Taker::default() });
            t.request(&person(), &request(r#"{"key":"1","do":"send","text":"Look at it all"}"#), &mut d);
            t.request(&who, &request(r#"{"key":"2","do":"stop"}"#), &mut d);
            t.apply(Event::Ended("stopped"), &mut d);
            t.recent(20).into_iter().rfind(|item| item.str("kind") == Some("turn")).unwrap().get("stopper").map(J::text)
        };
        let agent = |by: &str| Who { inside: true, by: by.into() };
        assert_eq!(stopped("stopper-terminal", agent("Terminal 7")).as_deref(), Some(r#"{"as":"agent","terminal":7}"#));
        assert_eq!(stopped("stopper-name", agent("Codex")).as_deref(), Some(r#"{"as":"agent","name":"Codex"}"#));
        assert_eq!(stopped("stopper-nobody", agent("")).as_deref(), Some(r#"{"as":"agent"}"#));
        assert_eq!(stopped("stopper-person", person()), None);
    }

    #[test]
    fn however_a_turn_ends_everything_open_in_it_ends_with_it() {
        let mut t = talk("settle");
        let mut d = Taker::default();
        for line in [
            r#"{"id":"i1","kind":"turn","began":1}"#,
            r#"{"id":"i2","kind":"text","text":"Let me","open":true}"#,
            r#"{"id":"i3","kind":"thought","text":"Hmm","open":true}"#,
            r#"{"id":"i4","kind":"step","verb":"run","title":"Running","what":"cargo bench","state":"doing"}"#,
            r#"{"id":"i5","kind":"ask","of":"allow","title":"Run?","choices":[{"id":"allow","name":"Allow"}],"state":"open"}"#,
        ] {
            t.put(request(line));
        }
        assert_eq!(t.state().str("phase"), Some("asking"));
        assert_eq!(t.item("i4").unwrap().str("turn"), Some("i1"));
        t.apply(Event::Ended("stopped"), &mut d);
        assert!(!t.item("i2").unwrap().flag("open"));
        assert!(!t.item("i3").unwrap().flag("open"));
        assert_eq!(t.item("i4").unwrap().str("state"), Some("stopped"));
        assert_eq!(t.item("i5").unwrap().str("state"), Some("gone"));
        assert_eq!(t.item("i1").unwrap().str("end"), Some("stopped"));
        assert_eq!(t.state().str("phase"), Some("quiet"));
    }

    #[test]
    fn the_list_says_what_an_answer_says_beside_its_page() {
        for (text, says) in [
            (r#"::moonship-visual{file=\"a.html\" title=\"Latency\"}\n\nThe north is slowest. The rest is fine."#, Some("The north is slowest.")),
            (r#"::moonship-visual{file=\"a.html\" title=\"Latency\"}"#, None),
        ] {
            let mut t = talk("page");
            t.put(request(r#"{"id":"i1","kind":"turn","began":1}"#));
            t.put(request(&format!(r#"{{"id":"i2","kind":"text","text":"{text}"}}"#)));
            t.apply(Event::Ended("done"), &mut Taker::default());
            assert_eq!(t.last_words().as_deref(), says, "{text}");
        }
    }

    #[test]
    fn a_sub_agent_in_the_background_outlives_its_turn_and_its_words_are_not_the_answer() {
        let mut t = talk("behind");
        let mut d = Taker::default();
        for line in [
            r#"{"id":"i1","kind":"turn","began":1}"#,
            r#"{"id":"a1","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"Survey the repository","state":"doing","background":true,"began":1}"#,
            r#"{"id":"r1","kind":"step","verb":"run","title":"Running","what":"ls","state":"doing","in":"a1"}"#,
            r#"{"id":"i2","kind":"text","text":"It runs in the background."}"#,
        ] {
            t.put(request(line));
        }
        t.apply(Event::Ended("done"), &mut d);
        // Its step and what it does go on; the rest of the turn ended.
        assert_eq!(t.item("a1").unwrap().str("state"), Some("doing"));
        assert_eq!(t.item("r1").unwrap().str("state"), Some("doing"));
        assert_eq!(t.state().str("phase"), Some("quiet"));
        // What it says later is in its step, in the turn that started it.
        t.put(request(r#"{"id":"i3","kind":"text","text":"This repository holds orbit.","in":"a1"}"#));
        assert_eq!(t.item("i3").unwrap().str("turn"), Some("i1"));
        assert_eq!(t.last_words().as_deref(), Some("It runs in the background."));
        assert_eq!(t.behind_words().as_deref(), Some("Asking a sub-agent: Survey the repository"));
        t.put(request(r#"{"id":"a1","kind":"step","verb":"agent","title":"Asked a sub-agent","what":"Survey the repository","state":"done","background":true,"began":1,"ms":5}"#));
        assert_eq!(t.behind_words(), None);
    }

    #[test]
    fn after_a_failed_turn_the_queue_is_held_until_told_to_go() {
        let mut t = talk("held");
        let mut d = Taker { turns: true, ..Taker::default() };
        t.told.set("can", J::Arr(Vec::new()));
        t.request(&person(), &request(r#"{"key":"a","do":"send","text":"first"}"#), &mut d);
        t.request(&person(), &request(r#"{"key":"b","do":"send","text":"second"}"#), &mut d);
        assert_eq!(d.sent, ["first"]);
        assert_eq!(t.state().arr("queue").len(), 1);
        t.apply(Event::Ended("failed"), &mut d);
        assert_eq!(d.sent, ["first"]);
        assert_eq!(t.state().str("held"), Some("The last turn failed."));
        t.request(&person(), &request(r#"{"key":"c","do":"go"}"#), &mut d);
        assert_eq!(d.sent, ["first", "second"]);
        t.apply(Event::Ended("done"), &mut d);
        assert!(t.state().get("held").is_none());
    }

    /// The person's message is none of what a failed turn holds, also where
    /// it waits a moment for the agent's last program to end.
    #[test]
    fn a_message_sent_after_a_failed_turn_waits_for_the_agent_alone() {
        let (mut t, mut d) = (talk("leaves"), Taker { turns: true, ..Taker::default() });
        t.request(&person(), &request(r#"{"key":"a","do":"send","text":"first"}"#), &mut d);
        t.apply(Event::Ended("failed"), &mut d);
        d.leaves = true;
        t.request(&person(), &request(r#"{"key":"b","do":"send","text":"again"}"#), &mut d);
        t.next(&mut d);
        assert_eq!((d.sent.len(), t.queue().len(), t.state().get("held")), (1, 1, None));
        d.leaves = false;
        t.next(&mut d);
        assert_eq!(d.sent, ["first", "again"]);
        // It goes past others which that turn holds.
        let (mut t, mut d) = failed_with_news("leaves-with-news");
        d.leaves = true;
        t.request(&person(), &request(r#"{"key":"b","do":"send","text":"again"}"#), &mut d);
        t.request(&person(), &request(r#"{"key":"c","do":"send","text":"and more"}"#), &mut d);
        d.leaves = false;
        t.next(&mut d);
        assert_eq!((d.sent.last().map(String::as_str), t.queue().len(), t.state().str("held")), (Some("again"), 3, Some(FAILED)));
        // Whatever waits as a person stops a turn waits for Resume.
        t.request(&person(), &request(r#"{"key":"e","do":"stop"}"#), &mut d);
        t.apply(Event::Ended("stopped"), &mut d);
        t.next(&mut d);
        assert_eq!((d.sent.len(), t.queue().len(), t.state().str("held")), (2, 3, Some(FAILED)));
    }

    /// What is held wakes no agent; one of those sent now does, and ends the
    /// hold as it goes where it was the last.
    #[test]
    fn a_held_message_sent_now_to_an_agent_that_sleeps_wakes_it_and_goes() {
        let (mut t, mut d) = (talk("sleeps"), Taker { sleeps: true, ..Taker::default() });
        t.put(request(r#"{"id":"u1","kind":"user","text":"One","state":"waiting"}"#));
        t.settle_after_open();
        t.rouse(&mut d);
        assert_eq!((d.woken, t.state().str("held")), (0, Some(RESTARTED)));
        assert!(t.request(&person(), &request(r#"{"key":"a","do":"now","id":"u1"}"#), &mut d).contains(r#""ok":true"#));
        t.next(&mut d);
        assert_eq!((d.woken, d.sent.len(), t.queue().len()), (1, 0, 1));
        d.sleeps = false;
        t.next(&mut d);
        assert!(d.sent == ["One"] && t.held.is_none(), "{:?} {:?}", d.sent, t.held);
    }

    /// The restart's hold is about what waited then (0.29): once the person
    /// sent or took away each of those by hand, nothing is held, and words
    /// a part gives after that wait only for the turn that runs.
    #[test]
    fn once_what_waited_at_a_restart_is_sent_or_taken_away_nothing_is_held() {
        // The last of them taken away, or the last of them sent now.
        for (first, last, went) in [("now", "drop", "One"), ("drop", "now", "Two")] {
            let (mut t, mut d) = (talk(&format!("restarted-{last}")), Taker { turns: true, ..Taker::default() });
            for item in [r#"{"id":"u1","kind":"user","text":"One","state":"waiting"}"#, r#"{"id":"u2","kind":"user","text":"Two","state":"waiting"}"#] {
                t.put(request(item));
            }
            t.settle_after_open();
            assert_eq!((t.state().str("held"), t.state().arr("queue").len()), (Some(RESTARTED), 2));
            t.request(&person(), &request(&format!(r#"{{"key":"a","do":"{first}","id":"u1"}}"#)), &mut d);
            t.request(&person(), &request(&format!(r#"{{"key":"b","do":"{last}","id":"u2"}}"#)), &mut d);
            assert_eq!(d.sent, [went]);
            assert!(t.held.is_none() && t.queue().is_empty(), "{last}: {:?}", t.held);
            let part = Who { inside: true, by: "Pull requests".into() };
            t.request(&part, &super::super::giving("give-1", "The checks failed."), &mut d);
            t.apply(Event::Ended("done"), &mut d);
            assert_eq!(d.sent, [went, "The checks failed."]);
        }
    }

    /// A failed turn and the words a part gave after it.
    fn failed_with_news(name: &str) -> (Tried, Taker) {
        let (mut t, mut d) = (talk(name), Taker { turns: true, ..Taker::default() });
        t.request(&person(), &request(r#"{"key":"a","do":"send","text":"first"}"#), &mut d);
        t.apply(Event::Ended("failed"), &mut d);
        let part = Who { inside: true, by: "Pull requests".into() };
        for (key, words) in [("give-1", "The checks failed."), ("give-2", "A review came.")] {
            t.request(&part, &super::super::giving(key, words), &mut d);
        }
        assert_eq!((t.state().str("held"), t.state().arr("queue").len()), (Some(FAILED), 2));
        (t, d)
    }

    /// "The last turn failed." is untrue once a later turn ended well
    /// (0.29): what waited goes on as after Resume, one turn after
    /// another. The person's message is not held, and does not lift the
    /// hold by being sent: its turn does, by going well.
    #[test]
    fn a_later_turn_that_ends_well_lets_what_waited_after_a_failed_one_go_in_its_order() {
        let (mut t, mut d) = failed_with_news("lifted");
        // A line the person ran says nothing of the agent.
        t.put(request(r#"{"id":"t9","kind":"turn","began":1}"#));
        t.put(request(r#"{"id":"s9","kind":"step","turn":"t9","verb":"run","by":"you","what":"ls","state":"done"}"#));
        t.apply(Event::Ended("done"), &mut d);
        assert_eq!((t.held.as_deref(), d.sent.len()), (Some(FAILED), 1));
        t.request(&person(), &request(r#"{"key":"b","do":"send","text":"again"}"#), &mut d);
        assert_eq!(d.sent, ["first", "again"]);
        assert_eq!(t.state().str("held"), Some(FAILED));
        t.apply(Event::Ended("done"), &mut d);
        assert_eq!(d.sent, ["first", "again", "The checks failed."]);
        assert!(t.held.is_none() && t.working(), "{:?}", t.held);
        t.apply(Event::Ended("done"), &mut d);
        assert_eq!(d.sent, ["first", "again", "The checks failed.", "A review came."]);
    }

    /// A turn that fails again leaves the hold as it was, and nothing goes
    /// after it, until one ends well.
    #[test]
    fn a_later_turn_that_fails_too_keeps_what_waits_held() {
        let (mut t, mut d) = failed_with_news("again");
        t.request(&person(), &request(r#"{"key":"b","do":"send","text":"again"}"#), &mut d);
        t.apply(Event::Ended("failed"), &mut d);
        t.next(&mut d);
        assert_eq!(d.sent, ["first", "again"]);
        assert_eq!((t.state().str("held"), t.state().arr("queue").len()), (Some(FAILED), 2));
        t.request(&person(), &request(r#"{"key":"c","do":"send","text":"once more"}"#), &mut d);
        t.apply(Event::Ended("done"), &mut d);
        assert_eq!(d.sent, ["first", "again", "once more", "The checks failed."]);
    }

    #[test]
    fn a_stop_pauses_what_waits_which_moves_goes_now_and_goes_on_with_the_next_message() {
        let mut t = talk("paused");
        let mut d = Taker { turns: true, ..Taker::default() };
        t.told.set("can", J::Arr(Vec::new()));
        t.request(&person(), &request(r#"{"key":"a","do":"send","text":"first"}"#), &mut d);
        for (key, text) in [("b", "second"), ("c", "third")] {
            t.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"send","text":"{text}","when":"after"}}"#)), &mut d);
        }
        let queue: Vec<String> = t.state().arr("queue").iter().filter_map(|id| id.as_str().map(str::to_owned)).collect();
        assert_eq!(queue.len(), 2);
        // The third goes before the second.
        t.request(&person(), &request(&format!(r#"{{"key":"d","do":"move","id":"{}","place":0}}"#, queue[1])), &mut d);
        let moved: Vec<String> = t.state().arr("queue").iter().filter_map(|id| id.as_str().map(str::to_owned)).collect();
        assert_eq!(moved, [queue[1].clone(), queue[0].clone()]);
        // Stopped: what waits waits for Resume, and says why.
        t.request(&person(), &request(r#"{"key":"e","do":"stop"}"#), &mut d);
        t.apply(Event::Ended("stopped"), &mut d);
        assert_eq!(t.state().str("held"), Some(PAUSED));
        assert_eq!(d.sent, ["first"]);
        // One sent now goes past the pause, which stays for the rest.
        t.request(&person(), &request(&format!(r#"{{"key":"f","do":"now","id":"{}"}}"#, moved[0])), &mut d);
        assert_eq!(d.sent, ["first", "third"]);
        t.apply(Event::Ended("done"), &mut d);
        assert_eq!(t.state().str("held"), Some(PAUSED));
        // A new message lifts it: what waited goes first, then it.
        t.request(&person(), &request(r#"{"key":"g","do":"send","text":"fourth"}"#), &mut d);
        assert!(t.state().get("held").is_none());
        assert_eq!(d.sent, ["first", "third", "second"]);
        t.apply(Event::Ended("done"), &mut d);
        assert_eq!(d.sent, ["first", "third", "second", "fourth"]);
    }

    /// Nothing goes into a turn that is about to end by a stop: a message
    /// sent then goes after what the stop takes back, whichever is told
    /// first, and neither is held; and Send Now goes as soon as it is over.
    #[test]
    fn a_message_sent_while_a_stop_is_on_its_way_goes_after_what_that_takes_back() {
        let ask = |t: &mut Talk, d: &mut Taker, text: &str| J::parse(&t.request(&person(), &request(text), d)).unwrap();
        let stopped = |name: &str| {
            let (mut t, mut d) = (talk(name), Taker { turns: true, ..Taker::default() });
            t.told.set("can", J::Arr(vec!["steer".into()]));
            ask(&mut t, &mut d, r#"{"key":"a","do":"send","text":"first"}"#);
            let unread = ask(&mut t, &mut d, r#"{"key":"b","do":"send","text":"second"}"#).str("id").unwrap().to_owned();
            assert_eq!(d.sent, ["first", "second"]);
            ask(&mut t, &mut d, r#"{"key":"c","do":"stop"}"#);
            (t, d, unread)
        };
        for late in [false, true] {
            let (mut t, mut d, unread) = stopped("stops");
            if !late {
                t.apply(Event::Unread(unread.clone()), &mut d);
            }
            ask(&mut t, &mut d, r#"{"key":"d","do":"send","text":"third"}"#);
            if late {
                t.apply(Event::Unread(unread), &mut d);
            }
            assert_eq!((d.sent.len(), t.state().get("held")), (2, None));
            t.apply(Event::Ended("stopped"), &mut d);
            t.apply(Event::Ended("done"), &mut d);
            assert_eq!(d.sent, ["first", "second", "second", "third"]);
        }

        let (mut t, mut d, unread) = stopped("stops-now");
        t.apply(Event::Unread(unread.clone()), &mut d);
        assert_eq!(t.state().str("held"), Some(PAUSED));
        assert!(ask(&mut t, &mut d, &format!(r#"{{"key":"d","do":"now","id":"{unread}"}}"#)).flag("ok"));
        assert_eq!(d.sent.len(), 2);
        t.apply(Event::Ended("stopped"), &mut d);
        assert_eq!(d.sent, ["first", "second", "second"]);
        // One that does not stop takes messages again.
        let (mut t, mut d, _) = stopped("stops-not");
        // By the clock the chat is looked after by.
        t.tick(Instant::now() + STOP_GRACE);
        ask(&mut t, &mut d, r#"{"key":"d","do":"send","text":"third"}"#);
        assert_eq!(d.sent, ["first", "second", "third"]);
    }

    /// The files are kept before a message goes into a turn: a stop meanwhile
    /// takes it back as well, behind what the agent had and did not read, and
    /// nothing of it goes by itself once they are.
    #[test]
    fn a_stop_takes_back_a_message_that_still_waits_for_its_files_behind_what_was_not_read() {
        let ask = |t: &mut Talk, d: &mut Taker, text: &str| J::parse(&t.request(&person(), &request(text), d)).unwrap();
        for (unread, stop) in [(false, r#"{"key":"s","do":"stop"}"#), (true, r#"{"key":"s","do":"stop"}"#), (true, r#"{"key":"s","do":"stop","goOn":true}"#)] {
            let (mut t, mut d) = (talk("gate-stop"), Taker { turns: true, ..Taker::default() });
            t.told.set("can", J::Arr(vec!["steer".into()]));
            let id = |answer: J| answer.str("id").unwrap().to_owned();
            ask(&mut t, &mut d, r#"{"key":"a","do":"send","text":"first"}"#);
            let had = unread.then(|| id(ask(&mut t, &mut d, r#"{"key":"b","do":"send","text":"second"}"#)));
            t.gate = true;
            let kept = id(ask(&mut t, &mut d, r#"{"key":"c","do":"send","text":"third"}"#));
            let went = d.sent.clone();
            assert!(!went.contains(&"third".to_owned()) && t.item(&kept).unwrap().get("turn").is_some());
            ask(&mut t, &mut d, stop);
            // What the agent gives back is told after that.
            if let Some(had) = &had {
                t.apply(Event::Unread(had.clone()), &mut d);
            }
            let waits: Vec<String> = had.into_iter().chain([kept.clone()]).collect();
            assert_eq!(t.state().arr("queue").iter().filter_map(J::as_str).collect::<Vec<_>>(), waits);
            assert_eq!((t.item(&kept).unwrap().str("state"), t.item(&kept).unwrap().get("turn")), (Some("waiting"), None));
            t.open_gate(&mut d);
            assert_eq!(d.sent, went);
            t.apply(Event::Ended("stopped"), &mut d);
            // A scheduled run that stops its own turn leaves what waits to go on.
            let goes_on = stop.contains("goOn");
            assert_eq!((t.state().str("held"), d.sent.len() > went.len()), ((!goes_on).then_some(PAUSED), goes_on));
            if !goes_on {
                ask(&mut t, &mut d, r#"{"key":"g","do":"go"}"#);
            }
            t.apply(Event::Ended("done"), &mut d);
            let again: &[&str] = if unread { &["second", "third"] } else { &["third"] };
            assert_eq!(d.sent[went.len()..], *again);
        }
    }

    /// A command that was left running ends while the files are kept for a
    /// message sent as nothing worked, and the agent goes on by itself: that is
    /// a turn already.
    #[test]
    fn a_message_whose_files_were_kept_as_the_agent_began_a_turn_by_itself_goes_into_that_or_after_it() {
        let ask = |t: &mut Talk, d: &mut Taker, text: &str| J::parse(&t.request(&person(), &request(text), d)).unwrap();
        for (steers, stops) in [(true, false), (false, false), (true, true)] {
            let (mut t, mut d) = (talk(&format!("gate-own-{steers}-{stops}")), Taker { turns: true, ..Taker::default() });
            t.told.set("can", J::Arr(steers.then(|| "steer".into()).into_iter().collect()));
            t.gate = true;
            let id = ask(&mut t, &mut d, r#"{"key":"a","do":"send","text":"What is left?"}"#).str("id").unwrap().to_owned();
            t.apply(Event::Set(request(r#"{"id":"t9","kind":"turn","began":1000}"#)), &mut d);
            // One conversation less for it to go into, too.
            assert_eq!(ask(&mut t, &mut d, r#"{"key":"n","do":"clear"}"#).str("error"), Some(KEEPING));
            if stops {
                ask(&mut t, &mut d, r#"{"key":"s","do":"stop"}"#);
            }
            t.open_gate(&mut d);
            let item = t.item(&id).unwrap();
            assert_eq!((t.running_turn(), d.sent.len()), (Some("t9"), usize::from(steers && !stops)));
            assert_eq!((item.str("turn"), item.str("state")), if steers && !stops { (Some("t9"), Some("sending")) } else { (None, Some("waiting")) });
            t.apply(Event::Ended(if stops { "stopped" } else { "done" }), &mut d);
            assert!(t.item("t9").unwrap().get("end").is_some());
            assert_eq!((t.state().str("held"), d.sent.len()), (stops.then_some(PAUSED), usize::from(!stops)));
        }
    }

    /// Esc in the Terminal is a stop as any other: what waits in the chat
    /// goes on Resume, or once the person said something there. A No to what
    /// the agent asked is none, and what waits goes as the turn ends.
    #[test]
    fn what_waits_is_held_as_the_person_stops_the_agent_in_its_terminal_and_not_as_they_say_no_there() {
        let begun = |name: &str| {
            let (mut t, mut d) = (talk(name), Taker { turns: true, ..Taker::default() });
            t.told.set("can", J::Arr(Vec::new()));
            t.told.set("follows", true);
            for (key, text) in [("a", "first"), ("b", "second")] {
                t.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"send","text":"{text}","when":"after"}}"#)), &mut d);
            }
            let turn = t.running.clone().unwrap();
            (t, d, turn)
        };
        let step = |turn: &str, state: &str| Event::Set(request(&format!(r#"{{"id":"s1","kind":"step","turn":"{turn}","verb":"run","title":"Ran","what":"make","state":"{state}"}}"#)));

        let (mut t, mut d, turn) = begun("esc");
        t.apply(step(&turn, "stopped"), &mut d);
        t.apply(Event::Ended("stopped"), &mut d);
        assert_eq!((t.state().str("held"), d.sent.as_slice()), (Some(PAUSED), &["first".to_owned()][..]));
        // What waited there since before the stop the agent goes on with by
        // itself.
        let typed = |id: &str, more: &str| Event::Set(request(&format!(r#"{{"id":"{id}","kind":"user","text":"Not that","state":"sent","by":"Terminal"{more}}}"#)));
        t.apply(typed("u-0", r#","waited":true"#), &mut d);
        t.apply(Event::Set(request(r#"{"id":"t-0","kind":"turn","began":2}"#)), &mut d);
        assert_eq!((t.state().str("held"), t.item("u-0").unwrap().get("waited")), (Some(PAUSED), None));
        t.apply(Event::Ended("done"), &mut d);
        assert_eq!((t.state().str("held"), d.sent.len()), (Some(PAUSED), 1));
        // Words typed there now are the person's next message.
        t.apply(typed("u-1", ""), &mut d);
        t.apply(Event::Set(request(r#"{"id":"t-1","kind":"turn","began":2}"#)), &mut d);
        assert_eq!((t.state().get("held"), d.sent.len()), (None, 1));
        t.apply(Event::Ended("done"), &mut d);
        assert_eq!(d.sent, ["first", "second"]);

        // So are those typed as the agent goes on with what waited there.
        let (mut t, mut d, _) = begun("esc-goes-on");
        t.apply(Event::Ended("stopped"), &mut d);
        t.apply(typed("u-0", r#","waited":true"#), &mut d);
        t.apply(Event::Set(request(r#"{"id":"t-0","kind":"turn","began":2}"#)), &mut d);
        assert_eq!(t.state().str("held"), Some(PAUSED));
        t.apply(typed("q-1", r#","turn":"t-0","unread":true"#), &mut d);
        assert_eq!((t.state().get("held"), d.sent.len()), (None, 1));

        for refused in [step(&turn, "refused"), Event::Set(request(&format!(r#"{{"id":"k1","kind":"ask","turn":"{turn}","of":"allow","title":"Start on this plan?","choices":[{{"id":"4","name":"Keep Planning","no":true}}],"state":"answered","answer":{{"by":"Mac","choice":"4"}}}}"#)))] {
            let (mut t, mut d, now) = begun("no");
            assert_eq!(now, turn);
            t.apply(refused, &mut d);
            t.apply(Event::Ended("stopped"), &mut d);
            assert_eq!((t.state().get("held"), d.sent.as_slice()), (None, &["first".to_owned(), "second".to_owned()][..]));
        }
        // What the settings refused for nobody was nobody's No.
        let (mut t, mut d, _) = begun("settings");
        t.apply(Event::Set(request(&format!(r#"{{"id":"r1","kind":"step","turn":"{turn}","verb":"run","title":"Not run","state":"refused","by":"settings"}}"#))), &mut d);
        t.apply(Event::Ended("stopped"), &mut d);
        assert_eq!((t.state().str("held"), d.sent.as_slice()), (Some(PAUSED), &["first".to_owned()][..]));
    }

    /// Stopped there before the agent said anything, what it was asked goes
    /// with its turn, and what waits is held all the same: but not where
    /// something of the person's own kept that back, nor as they stop it here
    /// to send what waits.
    #[test]
    fn what_waits_is_held_as_well_where_the_person_stops_the_agent_before_it_said_anything() {
        let begun = |name: &str| {
            let (mut t, mut d) = (talk(name), Taker { turns: true, ..Taker::default() });
            t.told.set("can", J::Arr(Vec::new()));
            t.told.set("follows", true);
            t.apply(Event::Set(request(r#"{"id":"typed-1","kind":"user","text":"Look","state":"sent","by":"Terminal"}"#)), &mut d);
            t.apply(Event::Set(request(r#"{"id":"t-1","kind":"turn","began":1}"#)), &mut d);
            t.request(&person(), &request(r#"{"key":"a","do":"send","text":"second","when":"after"}"#), &mut d);
            assert_eq!((t.queue().len(), d.sent.len()), (1, 0));
            (t, d)
        };
        let gone = || Event::Gone(vec!["t-1".into(), "typed-1".into()]);

        let (mut t, mut d) = begun("esc-at-once");
        t.apply(Event::Stopped, &mut d);
        t.apply(gone(), &mut d);
        assert_eq!((t.state().str("held"), d.sent.len(), t.working()), (Some(PAUSED), 0, false));
        t.request(&person(), &request(r#"{"key":"b","do":"go"}"#), &mut d);
        assert_eq!((t.state().get("held"), d.sent.as_slice()), (None, &["second".to_owned()][..]));

        let (mut t, mut d) = begun("kept-back");
        t.apply(gone(), &mut d);
        assert_eq!((t.state().get("held"), d.sent.as_slice()), (None, &["second".to_owned()][..]));

        // The stop is over with its turn.
        let (mut t, mut d) = begun("stopped-here");
        t.request(&person(), &request(r#"{"key":"b","do":"stop","goOn":true}"#), &mut d);
        t.tick(Instant::now() + STOP_GRACE);
        assert!(t.stopping.is_some() && t.stuck);
        t.apply(Event::Stopped, &mut d);
        t.apply(gone(), &mut d);
        assert_eq!((t.state().get("held"), d.sent.as_slice()), (None, &["second".to_owned()][..]));
        assert!(t.stopping.is_none() && !t.stuck);
    }

    /// Whether an agent in a Terminal can be ended and comes back is told by
    /// the one that follows it there, all the time; a client hears of it once a
    /// stop was not heard, and of no other than those.
    #[test]
    fn an_agent_in_its_terminal_is_offered_to_be_ended_only_once_it_heard_no_stop() {
        for ends in [true, false] {
            let (mut t, mut d) = (talk(&format!("ends-{ends}")), Taker { turns: true, ..Taker::default() });
            let can = if ends { vec![J::from("stop"), J::from(HARD)] } else { vec![J::from("stop")] };
            t.apply(Event::State(J::obj().with("follows", true).with("can", J::Arr(can))), &mut d);
            t.apply(Event::Set(request(r#"{"id":"t-1","kind":"turn","began":1}"#)), &mut d);
            let offered = |t: &Talk| t.state().arr("can").iter().any(|can| can.as_str() == Some(HARD));
            assert!(!offered(&t));
            t.request(&person(), &request(r#"{"key":"a","do":"stop"}"#), &mut d);
            assert!(!offered(&t) && t.stopping.is_some());
            t.tick(Instant::now() + STOP_GRACE);
            assert_eq!((t.stuck, offered(&t)), (true, ends));
            // It is on its way: no other goes meanwhile.
            t.request(&person(), &request(r#"{"key":"b","do":"stop","hard":true}"#), &mut d);
            assert!(!t.stuck && !offered(&t));
        }
    }

    /// One that the agent has and has not read says so, wherever it is on
    /// its way. As it begins the next turn it stands after the turn before.
    #[test]
    fn a_message_the_agent_has_not_read_says_so_and_stands_where_it_is_read() {
        let (mut t, mut d) = (talk("unread"), Taker { turns: true, ..Taker::default() });
        t.told.set("can", J::Arr(vec!["steer".into()]));
        let send = |t: &mut Talk, d: &mut Taker, text: &str| J::parse(&t.request(&person(), &request(&format!(r#"{{"key":"{text}","do":"send","text":"{text}"}}"#)), d)).unwrap().str("id").unwrap().to_owned();
        let first = send(&mut t, &mut d, "first");
        let turn = t.running.clone().unwrap();
        let second = send(&mut t, &mut d, "second");
        t.apply(Event::Waits(second.clone(), true), &mut d);
        assert_eq!((t.item(&second).unwrap().flag("unread"), t.item(&second).unwrap().str("turn")), (true, Some(&*turn)));
        // Read as it is told sent: a chat's own agent.
        t.apply(Event::Sent(second.clone()), &mut d);
        assert!(!t.item(&second).unwrap().flag("unread"));
        // Sent first, and read later: one in a Terminal.
        t.apply(Event::Waits(second.clone(), true), &mut d);
        t.apply(Event::Set(request(&format!(r#"{{"id":"w1","kind":"text","turn":"{turn}","text":"First."}}"#))), &mut d);
        let over = t.item(&turn).unwrap().with("end", "done");
        t.apply(Event::Set(over), &mut d);
        t.apply(Event::Begins { id: second.clone(), again: false }, &mut d);
        t.apply(Event::Set(request(r#"{"id":"t-2","kind":"turn","began":2}"#)), &mut d);
        assert_eq!(t.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), [&first, &turn, "w1", &second, "t-2"]);
        let read = t.item(&second).unwrap();
        assert!(read.get("turn").is_none() && read.get("unread").is_none(), "{read:?}");
        // Read again it stays; and of two sent one right after the other
        // while nothing ran the first stays before the second.
        t.apply(Event::Begins { id: second.clone(), again: true }, &mut d);
        t.apply(Event::Ended("done"), &mut d);
        for id in ["i8", "i9"] {
            t.put(J::obj().with("id", id).with("kind", "user").with("text", id).with("state", "sending"));
        }
        t.apply(Event::Begins { id: "i8".into(), again: false }, &mut d);
        assert_eq!(t.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), [&first, &turn, "w1", &second, "t-2", "i8", "i9"]);
    }

    /// One not sent goes again in its own place, once however often that is
    /// asked, or is put away; one that might have arrived, and did, is there
    /// again.
    #[test]
    fn a_message_not_sent_goes_again_in_its_place_or_is_put_away() {
        let (mut t, mut d) = (talk("instead"), Taker { turns: true, ..Taker::default() });
        let ask = |t: &mut Talk, d: &mut Taker, text: &str| J::parse(&t.request(&person(), &request(text), d)).unwrap();
        let first = ask(&mut t, &mut d, r#"{"key":"a","do":"send","text":"first"}"#).str("id").unwrap().to_owned();
        t.apply(Event::NotSent(first.clone()), &mut d);
        t.apply(Event::Ended("failed"), &mut d);
        let again = format!(r#"{{"key":"b","do":"send","text":"first","instead":"{first}"}}"#);
        let second = ask(&mut t, &mut d, &again).str("id").unwrap().to_owned();
        // Its words stand there once, and no empty turn is left of it.
        assert_eq!(t.entries.iter().map(|e| (e.kind.as_str(), e.id == second)).collect::<Vec<_>>(), [("user", true), ("turn", false)]);
        assert_eq!(ask(&mut t, &mut d, &again.replace(r#""b""#, r#""c""#)).str("error"), Some("It was sent again already, or dismissed."));
        // Nobody knows whether this one arrived: put away, it did.
        t.apply(Event::Unsure(second.clone()), &mut d);
        let drop = format!(r#"{{"key":"d","do":"drop","id":"{second}"}}"#);
        assert!(ask(&mut t, &mut d, &drop).flag("ok") && t.item(&second).is_none());
        t.apply(Event::Sent(second.clone()), &mut d);
        assert_eq!(t.item(&second).unwrap().str("state"), Some("sent"));
        assert_eq!(ask(&mut t, &mut d, &drop.replace(r#""d""#, r#""e""#)).str("error"), Some("It is not waiting any more."));
        assert_eq!(ask(&mut t, &mut d, &format!(r#"{{"key":"f","do":"send","text":"first","instead":"{second}"}}"#)).str("error"), Some("It arrived after all, and was not sent again."));
        assert_eq!(d.sent, ["first", "first"]);
    }

    /// What was taken out of a held queue goes back as it was: at its place,
    /// held again, and with nothing sent for it.
    #[test]
    fn what_was_taken_out_of_a_held_queue_goes_back_held() {
        let (mut t, mut d) = (talk("back-held"), Taker { turns: true, ..Taker::default() });
        t.told.set("can", J::Arr(vec!["queue".into()]));
        let ask = |t: &mut Talk, d: &mut Taker, text: &str| J::parse(&t.request(&person(), &request(text), d)).unwrap();
        for words in ["runs", "one", "two"] {
            ask(&mut t, &mut d, &format!(r#"{{"key":"{words}","do":"send","text":"{words}","when":"after"}}"#));
        }
        ask(&mut t, &mut d, r#"{"key":"s","do":"stop"}"#);
        t.apply(Event::Ended("stopped"), &mut d);
        let held = |t: &Talk| (t.state().str("held").map(str::to_owned), t.queue().iter().map(|id| t.item(id).unwrap().str("text").unwrap().to_owned()).collect::<Vec<_>>());
        assert_eq!(held(&t), (Some(PAUSED.to_owned()), vec!["one".to_owned(), "two".to_owned()]));
        for id in t.queue() {
            assert!(ask(&mut t, &mut d, &format!(r#"{{"key":"drop-{id}","do":"drop","id":"{id}"}}"#)).flag("ok"));
        }
        assert_eq!(held(&t), (None, vec![]));
        for (place, words) in ["two", "one"].into_iter().enumerate() {
            ask(&mut t, &mut d, &format!(r#"{{"key":"again-{place}","do":"send","text":"{words}","when":"after","place":0,"hold":true}}"#));
        }
        assert_eq!(held(&t), (Some(PAUSED.to_owned()), vec!["one".to_owned(), "two".to_owned()]));
        assert_eq!(d.sent, ["runs"]);
        // After Resume it goes on with the others, and holds none of them.
        let first = t.queue()[0].clone();
        ask(&mut t, &mut d, &format!(r#"{{"key":"drop-1","do":"drop","id":"{first}"}}"#));
        ask(&mut t, &mut d, r#"{"key":"g","do":"go"}"#);
        ask(&mut t, &mut d, r#"{"key":"back-1","do":"send","text":"one","when":"after","place":0,"hold":true}"#);
        assert_eq!((held(&t), d.sent.len()), ((None, vec!["one".to_owned()]), 2));
    }

    /// One taken out before a stop goes back into what the stop held, and
    /// sends none of that.
    #[test]
    fn what_was_taken_out_before_a_stop_goes_back_and_lifts_no_pause() {
        let (mut t, mut d) = (talk("back-paused"), Taker { turns: true, ..Taker::default() });
        t.told.set("can", J::Arr(vec!["queue".into()]));
        let ask = |t: &mut Talk, d: &mut Taker, text: &str| J::parse(&t.request(&person(), &request(text), d)).unwrap();
        for words in ["runs", "one", "two"] {
            ask(&mut t, &mut d, &format!(r#"{{"key":"{words}","do":"send","text":"{words}","when":"after"}}"#));
        }
        let first = t.queue()[0].clone();
        ask(&mut t, &mut d, &format!(r#"{{"key":"drop","do":"drop","id":"{first}"}}"#));
        ask(&mut t, &mut d, r#"{"key":"s","do":"stop"}"#);
        t.apply(Event::Ended("stopped"), &mut d);
        ask(&mut t, &mut d, r#"{"key":"back","do":"send","text":"one","when":"after","place":0}"#);
        let waits: Vec<_> = t.queue().iter().map(|id| t.item(id).unwrap().str("text").unwrap().to_owned()).collect();
        assert_eq!((t.state().str("held"), waits), (Some(PAUSED), vec!["one".to_owned(), "two".to_owned()]));
        assert_eq!(d.sent, ["runs"]);
    }

    /// What a message changes for its agent is told above it, though it is
    /// known only as it goes: after all that came before, and in no turn.
    #[test]
    fn a_note_above_a_message_stands_between_it_and_what_came_before() {
        let (mut t, mut d) = (talk("above"), Taker { turns: true, ..Taker::default() });
        let note = |id: &str| request(&format!(r#"{{"id":"{id}","kind":"note","tone":"plain","text":"server was added."}}"#));
        let mut ids = Vec::new();
        for (key, text) in [("a", "first"), ("b", "second")] {
            let answer = t.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"send","text":"{text}"}}"#)), &mut d);
            ids.push(J::parse(&answer).unwrap().str("id").unwrap().to_owned());
            t.apply(Event::Above(note(&format!("n-{key}")), ids.last().unwrap().clone()), &mut d);
            t.apply(Event::Ended("done"), &mut d);
        }
        t.apply(Event::Above(note("n-c"), "gone".into()), &mut d);
        let shown: Vec<&str> = t.entries.iter().filter(|e| e.kind != "turn").map(|e| e.id.as_str()).collect();
        assert_eq!(shown, ["n-a", &ids[0], "n-b", &ids[1], "n-c"]);
        assert!(["n-a", "n-b", "n-c"].iter().all(|id| t.item(id).unwrap().str("turn").is_none()));
    }

    /// What the agent wrote down is read later than what it says is told:
    /// it comes before that, each after those that came so already, and is
    /// told to the clients with its place. Where a known item comes again it
    /// stays, and one that nobody knows is no place.
    #[test]
    fn what_is_read_later_comes_right_before_what_stands_there_already() {
        let (mut t, mut d) = (talk("ahead"), Taker { turns: true, ..Taker::default() });
        t.request(&person(), &request(r#"{"key":"a","do":"send","text":"Go"}"#), &mut d);
        let step = |id: &str, more: &str| Event::Set(request(&format!(r#"{{"id":"{id}","kind":"step","verb":"run","title":"Ran","what":"make {id}","state":"done"{more}}}"#)));
        t.apply(step("first", ""), &mut d);
        t.apply(step("told", ""), &mut d);
        let ids: Vec<String> = (0..100).map(|n| format!("s{n}")).collect();
        for id in &ids {
            t.apply(step(id, r#","ahead-of":"told""#), &mut d);
        }
        t.apply(step("last", r#","ahead-of":"nobody""#), &mut d);
        t.apply(step("first", r#","ahead-of":"last""#), &mut d);
        let shown: Vec<&str> = t.entries.iter().map(|e| e.id.as_str()).skip(2).collect();
        let expected: Vec<&str> = ["first"].into_iter().chain(ids.iter().map(String::as_str)).chain(["told", "last"]).collect();
        assert_eq!(shown, expected);
        assert!(t.entries.is_sorted_by(|a, b| a.at < b.at));
        let out = t.take_out().concat();
        assert!(out.contains(r#""id":"s99""#) && !out.contains(AHEAD_OF));
    }

    #[test]
    fn a_message_that_waits_for_the_files_to_be_kept_goes_once_they_are_and_one_after_it_waits_its_turn() {
        let mut t = talk("gate");
        let mut d = Taker { turns: true, ..Taker::default() };
        t.told.set("can", J::Arr(Vec::new()));
        t.gate = true;
        let first = t.request(&person(), &request(r#"{"key":"a","do":"send","text":"first"}"#), &mut d);
        let first = J::parse(&first).unwrap().str("id").unwrap().to_owned();
        let second = t.request(&person(), &request(r#"{"key":"b","do":"send","text":"second"}"#), &mut d);
        let second = J::parse(&second).unwrap().str("id").unwrap().to_owned();
        assert!(d.sent.is_empty());
        assert_eq!(t.item(&first).unwrap().str("state"), Some("sending"));
        assert_eq!(t.item(&second).unwrap().str("state"), Some("waiting"));
        t.next(&mut d);
        assert!(d.sent.is_empty());
        t.open_gate(&mut d);
        assert_eq!(d.sent, ["first"]);
        t.apply(Event::Ended("done"), &mut d);
        t.next(&mut d);
        assert_eq!(d.sent, ["first", "second"]);
        // One that waited (for an agent to be gone, for a yes) and is due
        // goes as the files are kept for it.
        t.apply(Event::Ended("done"), &mut d);
        t.held = Some("held".into());
        let third = t.request(&person(), &request(r#"{"key":"c","do":"send","text":"third","when":"after"}"#), &mut d);
        let third = J::parse(&third).unwrap().str("id").unwrap().to_owned();
        assert_eq!(t.item(&third).unwrap().str("state"), Some("waiting"));
        t.held = None;
        t.gate = true;
        t.next(&mut d);
        assert_eq!(d.sent, ["first", "second"]);
        t.open_gate(&mut d);
        assert_eq!(d.sent, ["first", "second", "third"]);
    }

    /// The real lab of 0.29 (F): Claude Code took a message sent into a
    /// turn up as a turn of its own, after cutting the answer that streamed.
    #[test]
    fn a_message_the_agent_takes_up_as_a_turn_of_its_own_stands_as_one_sent_at_rest_under_the_answer_it_cut_short() {
        let mut t = talk("anew");
        let mut d = Taker { turns: true, ..Taker::default() };
        t.told.set("can", J::Arr(vec![J::from("steer")]));
        let id = |answer: String| J::parse(&answer).unwrap().str("id").unwrap().to_owned();
        id(t.request(&person(), &request(r#"{"key":"a","do":"send","text":"slow 25: counting"}"#), &mut d));
        let turn = t.running_turn().unwrap().to_owned();
        t.put(J::obj().with("id", "m1").with("kind", "text").with("text", "counting 1 2 3").with("open", true));
        let steer = id(t.request(&person(), &request(r#"{"key":"b","do":"send","text":"say: second","when":"now"}"#), &mut d));
        let third = id(t.request(&person(), &request(r#"{"key":"c","do":"send","text":"say: third","when":"after"}"#), &mut d));
        assert_eq!((t.item(&steer).unwrap().str("turn"), d.sent.len()), (Some(turn.as_str()), 2));
        t.take_marks();
        t.apply(Event::Anew { cut: true, sent: vec![steer.clone()] }, &mut d);
        // Where it was cut, it says so; its turn stopped for the message.
        let note = t.item(&format!("cut-{turn}")).unwrap();
        assert_eq!((note.str("text"), note.str("turn"), note.str("of")), (Some(CUT), Some(turn.as_str()), Some("cut")));
        let cut = t.item(&turn).unwrap();
        assert_eq!((cut.str("end"), cut.str("by")), (Some("stopped"), Some("message")));
        assert!(t.item("m1").unwrap().get("open").is_none());
        // The message stands after it as one sent while nothing ran, still
        // on its way, and the turn it begins runs after it.
        let message = t.item(&steer).unwrap();
        assert!(message.get("turn").is_none() && message.str("state") == Some("sending"), "{message:?}");
        assert!(message.num("at") > note.num("at"));
        let began = t.running_turn().unwrap().to_owned();
        assert!(began != turn && t.item(&began).unwrap().num("at") > message.num("at"));
        assert_eq!(t.take_marks().iter().map(|m| matches!(m, Mark::Began { turn } if *turn == began)).collect::<Vec<_>>(), [false, true]);
        // What waits goes once that one ends, as a turn of its own.
        assert_eq!(t.item(&third).unwrap().str("state"), Some("waiting"));
        t.apply(Event::Sent(steer.clone()), &mut d);
        t.apply(Event::Ended("done"), &mut d);
        assert_eq!(d.sent, ["slow 25: counting", "say: second", "say: third"]);
        assert_eq!((t.item(&steer).unwrap().str("state"), t.item(&began).unwrap().str("end")), (Some("sent"), Some("done")));
        // One that ended by itself as the message came is not said cut.
        let fourth = id(t.request(&person(), &request(r#"{"key":"d","do":"send","text":"say: fourth","when":"now"}"#), &mut d));
        let running = t.running_turn().unwrap().to_owned();
        t.apply(Event::Anew { cut: false, sent: vec![fourth.clone()] }, &mut d);
        assert!(t.item(&format!("cut-{running}")).is_none() && t.item(&running).unwrap().str("end") == Some("done"));
        assert!(t.item(&fourth).unwrap().get("turn").is_none() && t.running_turn() != Some(running.as_str()));
    }

    /// Where the program keeps the files before a waiting message goes, the
    /// end of a turn lets the next go only through it (0.29).
    #[test]
    fn a_waiting_message_goes_after_a_turn_only_once_its_files_are_kept_where_they_are() {
        let mut t = talk("first");
        let mut d = Taker { turns: true, ..Taker::default() };
        t.told.set("can", J::Arr(Vec::new()));
        t.keeps_first = true;
        t.request(&person(), &request(r#"{"key":"a","do":"send","text":"first"}"#), &mut d);
        t.request(&person(), &request(r#"{"key":"b","do":"send","text":"second"}"#), &mut d);
        t.apply(Event::Ended("done"), &mut d);
        assert_eq!(d.sent, ["first"]);
        // The program keeps them: the message waits, then goes.
        t.gate = true;
        t.send_next(&mut d);
        assert_eq!(d.sent, ["first"]);
        t.open_gate(&mut d);
        assert_eq!(d.sent, ["first", "second"]);
    }

    #[test]
    fn a_message_stays_sending_until_the_agent_has_it() {
        let mut t = talk("sent");
        let mut d = Taker { turns: true, ..Taker::default() };
        let answer = t.request(&person(), &request(r#"{"key":"a","do":"send","text":"go"}"#), &mut d);
        let id = J::parse(&answer).unwrap().str("id").unwrap().to_owned();
        assert_eq!(t.item(&id).unwrap().str("state"), Some("sending"));
        t.apply(Event::Sent(id.clone()), &mut d);
        assert_eq!(t.item(&id).unwrap().str("state"), Some("sent"));
        // A steer lost with its turn may have arrived: never sent again.
        let steer = t.request(&person(), &request(r#"{"key":"b","do":"send","text":"also"}"#), &mut d);
        let steer = J::parse(&steer).unwrap().str("id").unwrap().to_owned();
        t.apply(Event::Ended("unknown"), &mut d);
        assert_eq!(t.item(&steer).unwrap().str("state"), Some("unsure"));
        assert_eq!(d.sent, ["go", "also"]);
    }

    #[test]
    fn growth_counts_utf16_and_a_client_catches_up_on_what_changed_only() {
        let mut t = talk("grow");
        let mut d = Taker::default();
        t.put(request(r#"{"id":"i1","kind":"turn","began":1}"#));
        t.put(request(r#"{"id":"i2","kind":"text","text":"🌙a","open":true}"#));
        t.publish_state();
        let seen = t.n();
        t.grow("i2", "text", "ğ🌙");
        t.grow("i2", "text", "!");
        t.flush_growth();
        let out = t.take_out();
        let grow = out.iter().find(|l| l.contains("grow")).unwrap();
        assert!(grow.contains(r#""from":3"#) && grow.contains(r#""text":"ğ🌙!""#), "{grow}");
        t.put(request(r#"{"id":"i3","kind":"note","tone":"plain","text":"x"}"#));
        let epoch = t.epoch.clone();
        let lines = t.hello(Some((&epoch, seen)), 40, false, false);
        let text = lines.join("\n");
        assert!(text.contains(r#""id":"i2""#) && text.contains(r#""id":"i3""#) && !text.contains(r#""id":"i1""#), "{text}");
        let fresh = t.hello(Some(("other", seen)), 40, false, false).join("\n");
        assert!(fresh.contains(r#""id":"i1""#), "{fresh}");
        t.apply(Event::Ended("done"), &mut d);
    }

    /// Follows a first part to its line `cut`, as a client whose connection
    /// ends there, and gives what it holds then: its `n`, and each item.
    fn held(lines: &[String], cut: usize, items: &mut HashMap<String, String>) -> u64 {
        let mut n = 0;
        for line in lines.iter().take(cut).map(|line| J::parse(line).unwrap()) {
            n = line.num("n").map_or(n, |told| told as u64);
            for item in line.arr("set") {
                items.insert(item.str("id").unwrap().to_owned(), item.str("text").unwrap_or_default().chars().take(3).collect());
            }
            for id in line.arr("gone") {
                items.remove(id.as_str().unwrap());
            }
        }
        n
    }

    #[test]
    fn a_client_cut_off_anywhere_in_its_first_part_gets_the_rest_of_it_the_next_time() {
        let mut t = talk("cut-off");
        // Each fills a line of its own; the first is told anew after the rest.
        let long = |t: &mut Talk, id: &str, words: &str| {
            t.put(J::obj().with("id", id).with("kind", "text").with("text", format!("{words}{}", "x".repeat(SET_BYTES))));
        };
        for id in ["a", "b", "c"] {
            long(&mut t, id, "old");
        }
        long(&mut t, "a", "new");
        t.publish_state();
        let epoch = t.epoch.clone();
        let all: HashMap<String, String> = [("a", "new"), ("b", "old"), ("c", "old")].map(|(id, words)| (id.to_owned(), words.to_owned())).into();
        let first = t.hello(None, 40, false, false);
        assert!(first.iter().filter(|line| line.contains(r#""set""#)).count() == 3, "each in a line of its own");
        for cut in 0..=first.len() {
            let mut items = HashMap::new();
            let n = held(&first, cut, &mut items);
            let rest = t.hello(Some((&epoch, n)), 40, false, false);
            assert_eq!(held(&rest, rest.len(), &mut items), t.n());
            assert_eq!(items, all, "after line {cut}");
        }
        // The same where it comes back to what went and what changed.
        t.put(request(r#"{"id":"q","kind":"text","text":"gone soon"}"#));
        let mut before = all.clone();
        before.insert("q".into(), "gon".into());
        let had = t.n();
        t.apply(Event::Gone(vec!["q".into()]), &mut Taker::default());
        for id in ["b", "c"] {
            long(&mut t, id, "new");
        }
        let all: HashMap<String, String> = ["a", "b", "c"].map(|id| (id.to_owned(), "new".to_owned())).into();
        let first = t.hello(Some((&epoch, had)), 40, false, false);
        assert!(first[1].contains(r#""gone":["q"]"#), "{}", first[1].chars().take(80).collect::<String>());
        for cut in 1..=first.len() {
            let mut items = before.clone();
            let n = held(&first, cut, &mut items).max(had);
            let rest = t.hello(Some((&epoch, n)), 40, false, false);
            assert_eq!(held(&rest, rest.len(), &mut items), t.n());
            assert_eq!(items, all, "after line {cut}");
        }
    }

    #[test]
    fn the_first_part_is_never_the_whole_of_a_long_conversation() {
        let mut t = talk("long");
        for k in 0..100 {
            t.put(J::obj().with("id", format!("i{k}")).with("kind", "text").with("text", "x"));
        }
        let epoch = t.epoch.clone();
        let count = |lines: Vec<String>| lines.iter().map(|line| J::parse(line).unwrap().arr("set").len()).sum::<usize>();
        assert_eq!(count(t.hello(None, 40, false, false)), 40);
        // The client knows the epoch from the hello, and holds nothing yet.
        assert_eq!(count(t.hello(Some((&epoch, 0)), 40, false, false)), 40);
    }

    #[test]
    fn what_the_last_items_came_in_is_told_with_them_to_a_client_that_asks_for_it() {
        let mut t = talk("around");
        for item in [
            r#"{"id":"u1","kind":"user","text":"One","state":"sent"}"#,
            r#"{"id":"t1","kind":"turn","began":1,"end":"done","ms":5}"#,
            r#"{"id":"r1","kind":"text","text":"First.","turn":"t1"}"#,
            r#"{"id":"u2","kind":"user","text":"Two","state":"sent"}"#,
            r#"{"id":"t2","kind":"turn","began":2}"#,
            r#"{"id":"a1","kind":"step","verb":"agent","title":"Looks","what":"all of it","state":"doing","turn":"t2"}"#,
            r#"{"id":"a2","kind":"step","verb":"agent","title":"Looks","what":"a part","state":"doing","turn":"t2","in":"a1"}"#,
        ] {
            t.put(request(item));
        }
        for k in 0..50 {
            t.put(request(&format!(r#"{{"id":"s{k}","kind":"step","verb":"run","title":"Ran","what":"x","state":"done","turn":"t2","in":"a2"}}"#)));
        }
        let epoch = t.epoch.clone();
        let ids = |lines: Vec<String>| {
            let mut all: Vec<(f64, String)> = lines
                .iter()
                .flat_map(|line| J::parse(line).unwrap().arr("set").iter().map(|item| (item.num("at").unwrap(), item.str("id").unwrap().to_owned())).collect::<Vec<_>>())
                .collect();
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            all.into_iter().map(|(_, id)| id).collect::<Vec<_>>()
        };
        assert_eq!(ids(t.hello(None, 2, false, false)), ["s48", "s49"]);
        // Its turn, and both sub-agents one within the other; no more.
        assert_eq!(ids(t.hello(None, 2, true, false)), ["t2", "a1", "a2", "s48", "s49"]);
        // One that goes on where it was has them.
        let n = t.n();
        t.put(request(r#"{"id":"s50","kind":"step","verb":"run","title":"Ran","what":"x","state":"done","turn":"t2","in":"a2"}"#));
        assert_eq!(ids(t.hello(Some((&epoch, n)), 2, true, false)), ["s50"]);
    }

    #[test]
    fn a_long_output_is_cut_to_its_end_for_clients_and_kept_whole_up_to_a_megabyte() {
        let mut t = talk("out");
        t.put(request(r#"{"id":"i1","kind":"turn","began":1}"#));
        t.put(request(r#"{"id":"i2","kind":"step","verb":"run","title":"Running","what":"yes","state":"doing","out":""}"#));
        t.grow("i2", "out", &"y\n".repeat(3000));
        t.flush_growth();
        let out = t.take_out();
        let line = J::parse(out.last().unwrap()).unwrap();
        let item = &line.arr("set")[0];
        assert_eq!(item.str("out").unwrap().len(), OUT_SHOWN);
        assert_eq!(item.num("cut"), Some(6000.0 - OUT_SHOWN as f64));
        assert_eq!(t.item("i2").unwrap().str("out").unwrap().len(), 6000);
    }

    /// More than a megabyte in colours, in pieces that end within a code and
    /// right after a bar went back to its line's beginning: it reads to the
    /// end as if all of it had been kept, and each piece costs no more than
    /// itself.
    #[test]
    fn a_long_output_in_colours_reads_on_as_it_grows() {
        use crate::chat::printed::pieces;
        let mut all = String::new();
        for k in 0.. {
            all.push_str(&format!("\u{1b}[1;32m   Compiling\u{1b}[0m orbit-{k} (/orbit/crates/orbit-{k})\r\n"));
            for step in 0..5 {
                all.push_str(&format!("\r\u{1b}[38;5;44m{:>3}%\u{1b}[39m of {k}", step * 25));
            }
            all.push_str(&format!("\r\u{1b}[K\u{1b}[31merror\u{1b}[39m: no city {k}\n"));
            if all.len() > 2 * OUT_KEPT {
                break;
            }
        }
        let mut t = talk("long");
        t.put(request(r#"{"id":"i2","kind":"step","verb":"run","title":"Running","what":"make","state":"doing","out":""}"#));
        t.take_out();
        // They end in every place of a line, by and by.
        let (mut rest, mut last) = (all.as_str(), J::obj());
        while !rest.is_empty() {
            let piece;
            (piece, rest) = rest.split_at(rest.len().min(12_001));
            t.grow("i2", "out", piece);
            t.flush_growth();
            last = J::parse(t.take_out().last().unwrap()).unwrap();
            // Its end is read on from here, not all of it with each piece.
            assert!(t.entries[t.ids["i2"]].prints.is_some());
        }
        let letters = |text: &str| -> Vec<(char, crate::chat::printed::Pen)> { pieces(Printed::of(text).text(), usize::MAX).iter().flat_map(|(words, pen)| words.chars().map(|c| (c, *pen)).collect::<Vec<_>>()).collect() };
        let whole = letters(&all);
        let step = t.item("i2").unwrap();
        let kept = letters(step.str("out").unwrap());
        assert!(whole.ends_with(&kept) && kept.len() > OUT_KEPT / 2 && step.str("out").unwrap().len() <= OUT_KEPT + OUT_KEPT / 4);
        let sent = &last.arr("set")[0];
        let shown = letters(sent.str("out").unwrap());
        assert!(whole.ends_with(&shown) && shown.len() > OUT_SHOWN / 2 && sent.str("out").unwrap().len() <= OUT_SHOWN, "{}", sent.str("out").unwrap());
        // What is left out is told in letters, whatever it was cut from.
        assert_eq!(sent.num("cut"), Some((whole.len() - shown.len()) as f64));
    }

    #[test]
    fn an_output_set_whole_is_kept_as_its_last_megabyte() {
        let mut t = talk("kept");
        let out = format!("{}{}", "a".repeat(OUT_KEPT), "end");
        t.put(J::obj().with("id", "s1").with("kind", "step").with("verb", "run").with("title", "Ran").with("what", "yes").with("state", "done").with("out", out.as_str()));
        let step = t.item("s1").unwrap();
        assert_eq!(step.str("out").map(str::len), Some(OUT_KEPT));
        assert!(step.str("out").unwrap().ends_with("end"));
        assert_eq!(step.num("cut"), Some(3.0));
    }

    /// A bar that redraws itself is one line for every client, and what is
    /// sent of a long output begins with a line, in the colours it has there.
    #[test]
    fn an_output_is_told_as_a_terminal_shows_it() {
        let mut t = talk("colours");
        let step = |out: &str| J::obj().with("id", "s1").with("kind", "step").with("verb", "run").with("title", "Ran").with("what", "npm install").with("state", "done").with("out", out);
        t.put(step("\u{1b}[?25l⠋ working\r\u{1b}[K 10%\r100%\r\n\u{1b}]0;npm\u{7}\u{1b}[32madded\u{1b}[39m 3 packages\r\n"));
        assert_eq!(t.item("s1").unwrap().str("out"), Some("100%\n\u{1b}[32madded\u{1b}[39m 3 packages\n"));
        t.take_out();
        // With the code that puts them back it is never longer than one
        // without: by that a window knows that there is more to ask for.
        for (text, begins) in [("one more line\n".repeat(600), "\u{1b}[0;31mone more line\n"), ("0123456789".repeat(1000), "\u{1b}[0;31m")] {
            t.put(step(&format!("\u{1b}[31m{text}")));
            let out = t.take_out();
            let line = J::parse(out.last().unwrap()).unwrap();
            let item = &line.arr("set")[0];
            let sent = item.str("out").unwrap();
            assert!(sent.starts_with(begins) && sent.len() <= OUT_SHOWN && sent.len() > OUT_SHOWN - 20, "{:?}", &sent[..30]);
            assert_eq!(item.num("cut"), Some((text.len() - (sent.len() - 7)) as f64));
            assert_eq!(t.item("s1").unwrap().str("out").unwrap().len(), text.len() + 5);
        }
    }

    #[test]
    fn a_command_says_what_its_own_comment_says_it_is_for() {
        let mut t = talk("over");
        let mut about = |more: &str| {
            t.put(request(&format!(r#"{{"id":"s1","kind":"step","verb":"run","title":"Ran",{more}}}"#)));
            t.item("s1").unwrap().str("about").map(str::to_owned)
        };
        assert_eq!(about(r###""what":"## Build  it all\nmake""###).as_deref(), Some("Build it all"));
        assert_eq!(about(r#""about":"Make it","what":"\u0023 Build it all\nmake""#).as_deref(), Some("Make it"));
        for none in ["#!/bin/sh\\nmake", "# only this", "make\\n# then", "#\\nmake"] {
            assert_eq!(about(&format!(r#""what":"{none}""#)), None, "{none}");
        }
    }

    #[test]
    fn a_step_names_its_command_short_and_keeps_it_whole() {
        let mut t = talk("short");
        t.head.set("folder", "/w/orbit");
        t.put(request(r#"{"id":"s1","kind":"step","verb":"run","title":"Ran","what":"cd /w/orbit && python3 -m unittest","state":"done"}"#));
        let step = t.item("s1").unwrap();
        assert_eq!((step.str("what"), step.str("short")), (Some("cd /w/orbit && python3 -m unittest"), Some("python3 -m unittest")));
        t.put(request(r#"{"id":"s1","kind":"step","verb":"run","title":"Ran","what":"ls","state":"done"}"#));
        assert_eq!(t.item("s1").unwrap().get("short"), None);
    }

    /// In a project with several repositories a command that goes into another
    /// one says the way there, on its step and in the row of the list where it
    /// is asked for; what runs stays whole.
    #[test]
    fn a_step_in_another_repository_says_the_way_there_and_keeps_its_command_whole() {
        use crate::chat::several::tests::{place, tell};
        let mut t = talk("beside");
        t.head.set("folder", "/w/acme/web");
        let ran = |t: &mut Tried, what: &str| {
            t.put(J::obj().with("id", "s1").with("kind", "step").with("verb", "run").with("title", "Ran").with("what", what).with("state", "done"));
            let step = t.item("s1").unwrap();
            assert_eq!(step.str("what"), Some(what));
            step.str("short").map(str::to_owned)
        };
        let there = r#"cd "/w/acme/server" && npm test"#;
        // Of a project with one repository there is no other.
        assert_eq!(ran(&mut t, there), None);
        let mut t = talk("beside");
        t.head.set("folder", "/w/acme/web");
        tell(&["web", "server"].map(|name| place(name, name, &std::path::Path::new("/w/acme").join(name))));
        assert_eq!(ran(&mut t, there).as_deref(), Some("cd ../server && npm test"));
        assert_eq!(ran(&mut t, "cd /w/acme/web && npm test").as_deref(), Some("npm test"));
        assert_eq!(ran(&mut t, "cd /w/acme && npm test"), None);
        t.put(J::obj().with("id", "a1").with("kind", "ask").with("of", "allow").with("title", "Run this command?").with("code", there).with("state", "open"));
        let ask = t.item("a1").unwrap();
        assert_eq!((ask.str("code"), super::super::show::asked(&ask).as_str()), (Some(there), "Run cd ../server && npm test?"));
    }

    #[test]
    fn a_card_goes_whole_and_one_too_long_goes_as_its_beginning_cut() {
        let short = request(r#"{"id":"i1","kind":"ask","of":"allow","title":"Run this command?","code":"cargo bench","state":"open"}"#);
        assert_eq!(wire(&short), short);
        let long = "x".repeat(DIFF_SHOWN + 10);
        let card = short.clone().with("code", long.as_str());
        let sent = wire(&card);
        assert_eq!(sent.str("code").map(str::len), Some(DIFF_SHOWN));
        assert_eq!(sent.get("cut"), Some(&J::Bool(true)));
        let mut t = talk("whole");
        t.put(card.clone());
        assert_eq!(t.item("i1").and_then(|i| i.str("code").map(str::len)), Some(long.len()));
    }
}

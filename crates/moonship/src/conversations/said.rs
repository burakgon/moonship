//! What was said in each conversation, found by its words: the person's
//! messages and the agent's answers, as each agent writes them down. Read,
//! never written. What was read of a conversation is kept in this process's
//! memory while its file stays as it was, at most `KEPT` bytes of words in
//! all, the newest first: the words typed next are found without reading
//! them again. Nothing of it is written to a disk, and it is gone with the
//! process.
//!
//! An agent that writes a line for each message is one more entry of
//! `READERS`. OpenCode's come from its database (`opencode::Reading`), and
//! those of a chat known from its journal from that (`journals::said`).
//!
//! A search reads the newest first and stops at its time: it answers what it
//! found with how far it read of how many, and the next ask goes on from
//! there. As T3 Code's thread search (`packages/contracts/src/threadSearch.ts`):
//! quoted words are found together, as written; others each anywhere in the
//! conversation, and the messages that have most of them are its hits.
use super::{Conversation, Elsewhere, Place, Unread, journals, opencode, places};
use crate::chat::js::J;
use crate::letters::{self, meant};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// The most bytes of messages kept in memory, of all conversations; and the
/// most read of one, or of a file that has them all: far more than is said in
/// one, so that its last words are found as its first ones are.
pub const KEPT: usize = 32 << 20;
/// A line of an agent's file longer than this is a tool's output or a
/// picture: passed over, never parsed.
pub(super) const LINE: u64 = 512 << 10;
/// The most bytes of one file read, from its start.
const FILE: u64 = 512 << 20;
/// Hits told of each conversation, and conversations told of one ask.
const HITS: usize = 3;
const FOUND: usize = 60;
/// How long the first conversation of an ask may take, where that is more
/// than the ask has: each ask gets on by one at least.
const FIRST: Duration = Duration::from_secs(5);
/// Characters of a hit's line shown, and how many of them before its first
/// word.
const SHOWN: usize = 160;
const BEFORE: usize = 40;

/// A message: the person's, or the agent's; and the conversation it is of,
/// in a file that has them all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub you: bool,
    pub text: String,
    pub of: String,
}

/// How the messages of an agent are read that writes each on a line of its
/// file.
pub struct Reader {
    /// The agent, as `chatAgents` names it.
    pub agent: &'static str,
    /// Whether that file keeps every conversation: each message says which
    /// it is of.
    pub shared: bool,
    /// Whether a line of it may hold a message, judged before it is parsed.
    pub wanted: fn(line: &[u8]) -> bool,
    /// The message a record holds.
    pub said: fn(record: &J) -> Option<Said>,
}

pub const READERS: [Reader; 4] = [
    Reader { agent: "claude", shared: false, wanted: claude_wanted, said: claude_said },
    Reader { agent: "codex", shared: false, wanted: codex_wanted, said: codex_said },
    Reader { agent: "pi", shared: false, wanted: pi_wanted, said: pi_said },
    Reader { agent: "antigravity", shared: true, wanted: |_| true, said: antigravity_said },
];

pub(super) fn has(line: &[u8], what: &[u8]) -> bool {
    line.windows(what.len()).any(|window| window == what)
}

/// A record of a person's or an answer's, not of a sub-agent's.
fn claude_wanted(line: &[u8]) -> bool {
    let head = &line[..line.len().min(192)];
    !has(head, b"\"isSidechain\":true") && (has(line, b"\"type\":\"user\"") || has(line, b"\"type\":\"assistant\""))
}

/// A person's words in a record of type `user`, or the text of an answer
/// of type `assistant`: not what Claude Code wrote for itself, a tool's
/// result, nor a command's.
fn claude_said(record: &J) -> Option<Said> {
    if record.flag("isMeta") || record.flag("isSidechain") || record.flag("isCompactSummary") {
        return None;
    }
    let you = match record.str("type")? {
        "user" => true,
        "assistant" => false,
        _ => return None,
    };
    if !you && record.get("message").is_some_and(crate::chat::filler) {
        return None;
    }
    let text = match record.get("message")?.get("content")? {
        J::Str(text) => text.clone(),
        // Its words between the steps may come as thinking.
        J::Arr(parts) => {
            let words = |part: &J| match part.str("type")? {
                "text" => part.str("text").map(str::to_owned),
                "thinking" if part.str("signature").is_some_and(crate::chat::narrates) => part.str("thinking").map(str::to_owned),
                _ => None,
            };
            parts.iter().filter_map(words).collect::<Vec<_>>().join("\n")
        }
        _ => return None,
    };
    let shown = text.trim_start();
    (!shown.is_empty() && !shown.starts_with('<') && !shown.starts_with("[Request interrupted")).then(|| Said { you, text, of: String::new() })
}

fn codex_wanted(line: &[u8]) -> bool {
    let head = &line[..line.len().min(200)];
    has(head, b"\"user_message\"") || has(head, b"\"agent_message\"") || has(head, b"\"type\":\"message\"")
}

/// What the person typed and what Codex answered: as its events tell them,
/// and as its older records do, in the messages it sends its model.
fn codex_said(record: &J) -> Option<Said> {
    let payload = record.get("payload")?;
    let (you, text) = match (record.str("type")?, payload.str("type")?) {
        ("event_msg", "user_message") => (true, payload.str("message")?.to_owned()),
        ("event_msg", "agent_message") => (false, payload.str("message")?.to_owned()),
        ("response_item", "message") => {
            let you = match payload.str("role")? {
                "user" => true,
                "assistant" => false,
                _ => return None,
            };
            let parts = payload.arr("content").iter().filter(|part| matches!(part.str("type"), Some("input_text" | "output_text"))).filter_map(|part| part.str("text")).collect::<Vec<_>>();
            (you, parts.join("\n"))
        }
        _ => return None,
    };
    let shown = text.trim_start();
    (!shown.is_empty() && !shown.starts_with('<')).then(|| Said { you, text, of: String::new() })
}

/// An entry of a message, not of what a tool gave back.
fn pi_wanted(line: &[u8]) -> bool {
    let head = &line[..line.len().min(320)];
    has(head, b"\"type\":\"message\"") && !has(head, b"\"role\":\"toolResult\"")
}

/// What the person typed and what Pi answered: not what an extension
/// added, a command run with `!`, nor the summary of a long conversation.
fn pi_said(record: &J) -> Option<Said> {
    let message = record.get("message").filter(|_| record.str("type") == Some("message"))?;
    let you = match message.str("role")? {
        "user" => true,
        "assistant" => false,
        _ => return None,
    };
    let text = crate::chat::words(message.get("content"));
    (!text.trim().is_empty()).then(|| Said { you, text, of: String::new() })
}

/// Antigravity writes down only the person's messages, of every
/// conversation in one file; not a command of its program's.
fn antigravity_said(record: &J) -> Option<Said> {
    let of = record.str("conversationId")?;
    let text = record.str("display")?;
    let command = text.trim().strip_prefix('/').and_then(|words| words.split_whitespace().next());
    if text.trim().is_empty() || command.is_some_and(|command| crate::antigravity::COMMANDS.contains(&command)) {
        return None;
    }
    Some(Said { you: true, text: text.to_owned(), of: of.to_owned() })
}

/// What is looked for: words, each anywhere, and words in quotes, together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words(pub Vec<String>);

impl Words {
    /// `"two words" more`: the quoted words as one, the others each, as they
    /// were typed but for their case.
    pub fn of(typed: &str) -> Words {
        let mut terms: Vec<String> = Vec::new();
        for (i, part) in typed.split('"').enumerate() {
            if i % 2 == 1 {
                let phrase = part.split_whitespace().collect::<Vec<_>>().join(" ");
                if !phrase.is_empty() {
                    terms.push(letters::typed(&phrase));
                }
            } else {
                terms.extend(part.split_whitespace().map(letters::typed));
            }
        }
        let mut seen = Vec::new();
        terms.retain(|term| {
            let new = !seen.contains(term);
            seen.push(term.clone());
            new
        });
        Words(terms)
    }
}

/// A message that has the words, as it is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub you: bool,
    /// Which message of the conversation it is, from 0.
    pub at: usize,
    /// The line of it the first word is in, cut short around that word.
    pub line: String,
    /// Where the words are in `line`, as ranges of its bytes.
    pub spots: Vec<(usize, usize)>,
}

/// What a search found.
#[derive(Debug, Default)]
pub struct Searched {
    pub found: Vec<(Conversation, Vec<Hit>)>,
    /// How far it read in the list of conversations, of how many there are.
    pub read: usize,
    pub of: usize,
    /// Of whom something could not be read.
    pub unread: Unread,
}

/// A message as it is kept: its words, and the same in small letters and
/// without their marks.
struct Message {
    said: Said,
    folded: String,
}

impl Message {
    fn of(said: Said) -> Message {
        let folded = letters::folded(&said.text);
        Message { said, folded }
    }
}

type Messages = Arc<Vec<Message>>;

/// A file as it was read: its length and time then, and its messages. Of a
/// conversation in a database, when it was last used.
struct Kept {
    len: u64,
    modified: Option<SystemTime>,
    messages: Messages,
    size: usize,
}

type Memory = (HashMap<PathBuf, Kept>, usize);

fn memory() -> MutexGuard<'static, Memory> {
    static MEMORY: LazyLock<Mutex<Memory>> = LazyLock::new(Default::default);
    MEMORY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What was read of `file` when it was as it is now.
fn kept(file: &Path, len: u64, modified: Option<SystemTime>) -> Option<Messages> {
    memory().0.get(file).filter(|kept| kept.len == len && kept.modified == modified).map(|kept| kept.messages.clone())
}

/// Keeps what was read of `file`. Once full, what is kept stays: those read
/// first, the newest.
fn keep(file: &Path, len: u64, modified: Option<SystemTime>, messages: Vec<Message>) -> Messages {
    let messages = Arc::new(messages);
    let size: usize = messages.iter().map(|m| m.said.text.len() + m.folded.len() + m.said.of.len()).sum();
    let mut memory = memory();
    if let Some(was) = memory.0.remove(file) {
        memory.1 -= was.size;
    }
    if memory.1 + size <= KEPT {
        memory.1 += size;
        memory.0.insert(file.to_owned(), Kept { len, modified, messages: messages.clone(), size });
    }
    messages
}

/// The conversations here whose messages have every word, newest first:
/// those in `folders` alone if any is named; from the `from`th of the list,
/// for as long as `time` or until `FOUND` are found. Listing them is not of
/// that time: on a slow disk, or with a large database, it may take longer.
pub fn search(others: &[Elsewhere], words: &Words, folders: &[String], from: usize, time: Duration) -> Searched {
    // A newer search here stops this one: the words were typed on.
    static NEWEST: AtomicU64 = AtomicU64::new(0);
    let mine = NEWEST.fetch_add(1, Ordering::Relaxed) + 1;
    let newer = || NEWEST.load(Ordering::Relaxed) != mine;
    let homes = places(others);
    let (all, unread) = {
        let mut memo = super::memo();
        (super::all_in(&homes, &crate::chat::journal::folders(), &mut memo), memo.unread.clone())
    };
    let mut searched = search_in(&homes, all, words, folders, from, Instant::now() + time, newer);
    searched.unread.extend(unread);
    searched
}

/// The same, of these conversations of the agents in `homes`, until `until`:
/// the first is read however late it is.
fn search_in(homes: &[Place], all: Vec<Conversation>, words: &Words, folders: &[String], from: usize, until: Instant, newer: impl Fn() -> bool) -> Searched {
    let within = |folder: &str| folders.is_empty() || folders.iter().any(|here| folder == here || folder.strip_prefix(here.as_str()).is_some_and(|rest| rest.starts_with('/')));
    let all: Vec<Conversation> = all.into_iter().filter(|c| within(&c.folder)).collect();
    let mut searched = Searched { read: from.min(all.len()), of: all.len(), ..Searched::default() };
    if words.0.is_empty() {
        searched.read = searched.of;
        return searched;
    }
    let mut databases = opencode::Reading::default();
    // A file of many conversations is read once, also where the memory has
    // no room for it.
    let mut shared: HashMap<&Path, Messages> = HashMap::new();
    let first = Instant::now() + FIRST;
    while searched.read < searched.of {
        if searched.read > from && Instant::now() >= until || searched.found.len() >= FOUND || newer() {
            break;
        }
        let at = searched.read;
        let c = &all[at];
        let talk = match c.agent {
            _ if c.only_here() => None,
            "opencode" => match rows(c, &all[at + 1..], &mut databases, if at == from { first.max(until) } else { until }) {
                // The next ask begins with it, but where this one had no
                // other: then that is passed over.
                Err(Late) if at > from => break,
                Err(Late) => None,
                Ok(talk) => talk,
            },
            agent => READERS.iter().find(|reader| reader.agent == agent).and_then(|reader| {
                let talk = shared.get(c.file.as_path()).cloned().or_else(|| there(lines(reader, &c.file), c.agent, &mut searched.unread))?;
                if reader.shared {
                    shared.insert(&c.file, talk.clone());
                }
                Some(talk)
            }),
        };
        searched.read += 1;
        let ours = c.journal.as_deref().and_then(|path| there(journal(path), "", &mut searched.unread));
        let found = hits(&joined(&c.id, talk.as_deref(), ours.as_deref()), words);
        if !found.is_empty() {
            searched.found.push((c.clone(), found));
        }
    }
    let mut told: Vec<&mut Conversation> = searched.found.iter_mut().map(|(c, _)| c).collect();
    super::mark_running(homes, &mut told);
    if !databases.whole() {
        searched.unread.insert("opencode", opencode::UNREAD.into());
    }
    searched
}

/// What was read of `agent`'s, or of a chat's that was had here: nothing of a
/// file that went meanwhile. One that is there and could not be read is noted.
fn there(read: io::Result<Messages>, agent: &'static str, unread: &mut Unread) -> Option<Messages> {
    match read {
        Ok(messages) => Some(messages),
        Err(e) => {
            if e.kind() != ErrorKind::NotFound {
                unread.insert(agent, crate::store::words(&e));
            }
            None
        }
    }
}

/// All that was said in a conversation of an agent that keeps every one in one
/// file or in a database, or known from its journal: as far as that is read
/// here.
pub(crate) fn all(c: &Conversation) -> io::Result<Vec<Said>> {
    let talk = match c.agent {
        _ if c.only_here() => None,
        "opencode" => rows(c, &[], &mut opencode::Reading::default(), Instant::now() + FIRST).unwrap_or(None),
        agent => READERS.iter().find(|reader| reader.agent == agent).map(|reader| lines(reader, &c.file)).transpose()?,
    };
    let ours = c.journal.as_deref().map(journal).transpose()?;
    Ok(joined(&c.id, talk.as_deref(), ours.as_deref()).into_iter().map(|message| message.said.clone()).collect())
}

/// The messages of conversation `id`: of those its agent's file has, which
/// may be of others too, and of the journal of its chat, where there is one.
/// What a person typed in the chat is in both.
fn joined<'a>(id: &str, theirs: Option<&'a Vec<Message>>, ours: Option<&'a Vec<Message>>) -> Vec<&'a Message> {
    let mut messages: Vec<&Message> = theirs.into_iter().flatten().filter(|m| m.said.of.is_empty() || m.said.of == id).collect();
    if let Some(ours) = ours {
        messages.retain(|m| !ours.iter().any(|our| our.said.you && our.said.text.trim() == m.said.text.trim()));
        messages.extend(ours);
    }
    messages
}

/// The messages in `file`: those in memory while it is as it was, else read
/// again.
fn lines(reader: &Reader, file: &Path) -> io::Result<Messages> {
    as_it_is(file, || read(reader, file))
}

/// The same of the journal of a chat.
fn journal(file: &Path) -> io::Result<Messages> {
    as_it_is(file, || Ok(journals::said(file, KEPT)?.into_iter().map(Message::of).collect()))
}

/// What could not be read is not kept: it is read again the next time.
fn as_it_is(file: &Path, read: impl FnOnce() -> io::Result<Vec<Message>>) -> io::Result<Messages> {
    let meta = std::fs::metadata(file)?;
    let (len, modified) = (meta.len(), meta.modified().ok());
    match kept(file, len, modified) {
        Some(messages) => Ok(messages),
        None => Ok(keep(file, len, modified, read()?)),
    }
}

/// It did not come in its time.
struct Late;

/// The same of conversation `c` of OpenCode's, whose database tells of
/// those `next` that are not known yet at once.
fn rows(c: &Conversation, next: &[Conversation], databases: &mut opencode::Reading, until: Instant) -> Result<Option<Messages>, Late> {
    if c.file.as_os_str().is_empty() {
        return Ok(None);
    }
    let place = |c: &Conversation| c.file.join(&c.id);
    if let Some(messages) = kept(&place(c), c.used, None) {
        return Ok(Some(messages));
    }
    let next = next.iter().filter(|other| other.file == c.file && kept(&place(other), other.used, None).is_none()).map(|other| other.id.clone());
    let (mut messages, mut size) = (Vec::new(), 0);
    let told = databases.said(&c.file, &c.id, next, until, |said| {
        if size <= KEPT && !said.text.trim().is_empty() {
            size += said.text.len();
            messages.push(Message::of(said));
        }
    });
    match told {
        opencode::Told::Whole => Ok(Some(keep(&place(c), c.used, None, messages))),
        opencode::Told::Late => Err(Late),
        opencode::Told::Cut => Ok(None),
    }
}

/// The messages in `file`, as far as `KEPT` bytes of them.
fn read(reader: &Reader, file: &Path) -> io::Result<Vec<Message>> {
    let mut lines = BufReader::new(std::fs::File::open(file)?.take(FILE));
    let mut messages: Vec<Message> = Vec::new();
    let (mut line, mut size) = (Vec::new(), 0);
    loop {
        line.clear();
        if (&mut lines).take(LINE).read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if line.last() != Some(&b'\n') && line.len() as u64 >= LINE {
            // A tool's output, or a picture: the rest of its line passed.
            lines.skip_until(b'\n')?;
            continue;
        }
        if !(reader.wanted)(&line) {
            continue;
        }
        let Some(record) = std::str::from_utf8(&line).ok().and_then(|line| J::parse_agent(line.trim_end())) else { continue };
        let Some(said) = (reader.said)(&record) else { continue };
        // Codex tells a message both as an event and as what its model is
        // sent: once is enough.
        if messages.iter().rev().take(4).any(|m| m.said == said) {
            continue;
        }
        size += said.text.len();
        messages.push(Message::of(said));
        if size > KEPT {
            break;
        }
    }
    Ok(messages)
}

/// The messages that have the words, best first: none unless every word
/// is in the conversation.
fn hits(messages: &[&Message], words: &Words) -> Vec<Hit> {
    let bare: Vec<String> = words.0.iter().map(|word| letters::folded(word)).collect();
    // Words with marks are read again as they stand there: "iş" is no "is".
    let in_it = |m: &Message, word: &String, bare: &String| m.folded.contains(bare.as_str()) && (word == bare || !letters::places(&m.said.text, word, meant, |_, _| true).is_empty());
    let has: Vec<Vec<bool>> = messages.iter().map(|m| words.0.iter().zip(&bare).map(|(word, bare)| in_it(m, word, bare)).collect()).collect();
    let every = (0..words.0.len()).all(|w| has.iter().any(|message| message[w]));
    if !every {
        return Vec::new();
    }
    let mut ranked: Vec<(usize, usize)> = has.iter().enumerate().map(|(at, message)| (message.iter().filter(|h| **h).count(), at)).filter(|(n, _)| *n > 0).collect();
    // Most words first, then the latest: what was said last is nearer
    // where the conversation is now.
    ranked.sort_by_key(|(n, at)| (std::cmp::Reverse(*n), std::cmp::Reverse(*at)));
    ranked.into_iter().filter_map(|(_, at)| hit(&messages[at].said, at, words)).take(HITS).collect()
}

/// A message's first line that has a word, cut around it.
fn hit(said: &Said, at: usize, words: &Words) -> Option<Hit> {
    let spots_in = |line: &str| -> Vec<(usize, usize)> {
        let mut spots: Vec<(usize, usize)> = words
            .0
            .iter()
            .flat_map(|word| letters::places(line, word, meant, |_, _| true))
            .collect();
        spots.sort_unstable();
        spots.dedup_by(|later, earlier| later.0 < earlier.1);
        spots
    };
    let (line, spots) = said.text.lines().map(|line| (line, spots_in(line))).find(|(_, spots)| !spots.is_empty())?;
    // What a person wrote stands as they wrote it, here as in a conversation.
    let (line, spots) = if said.you { (line.to_owned(), spots) } else { unsigned(line, spots) };
    let (line, spots) = cut(&line, &spots);
    Some(Hit { you: said.you, at, line, spots })
}

/// A line of a conversation without the signs of bold, of code and of a
/// heading, for a place that draws none of them.
pub(crate) fn plain(line: &str) -> String {
    unsigned(line, Vec::new()).0
}

/// An agent's line without the signs of bold, of code and of a heading: a
/// conversation draws what they mean and never shows them. Where one of them
/// was searched for, the line stays as it is.
fn unsigned(line: &str, spots: Vec<(usize, usize)>) -> (String, Vec<(usize, usize)>) {
    let signs = signs(line);
    if signs.iter().any(|sign| spots.iter().any(|(at, end)| *at < sign.end && sign.start < *end)) {
        return (line.to_owned(), spots);
    }
    let gone = |at: usize| signs.iter().take_while(|sign| sign.end <= at).map(ExactSizeIterator::len).sum::<usize>();
    let spots = spots.into_iter().map(|(at, end)| (at - gone(at), end - gone(end))).collect();
    let (mut words, mut from) = (String::with_capacity(line.len()), 0);
    for sign in &signs {
        words.push_str(&line[from..sign.start]);
        from = sign.end;
    }
    words.push_str(&line[from..]);
    (words, spots)
}

/// Where the signs of bold, of code and of a heading stand in a line, in
/// order: only those that open and close something. What is in code is as it
/// is, whatever stands there.
fn signs(line: &str) -> Vec<Range<usize>> {
    let mut signs = Vec::new();
    let lead = line.len() - line.trim_start().len();
    let level = line[lead..].len() - line[lead..].trim_start_matches('#').len();
    let mut at = lead;
    if (1..=6).contains(&level) && line[lead + level..].starts_with(' ') {
        signs.push(lead..lead + level + 1);
        at = lead + level + 1;
    }
    let mut bold = None;
    while let Some(next) = line[at..].find(['`', '*']).map(|n| at + n) {
        let rest = &line[next..];
        at = if rest.starts_with('`') {
            let run = rest.len() - rest.trim_start_matches('`').len();
            match rest[run..].find(&rest[..run]) {
                Some(code) if code > 0 => {
                    let end = next + run + code;
                    signs.extend([next..next + run, end..end + run]);
                    end + run
                }
                _ => next + run,
            }
        } else if let Some(bolder) = rest.strip_prefix("**") {
            match bold {
                Some(open) if !line[..next].ends_with(char::is_whitespace) => {
                    signs.extend([open..open + 2, next..next + 2]);
                    bold = None;
                }
                _ => bold = bolder.starts_with(|c: char| !c.is_whitespace()).then_some(next),
            }
            next + 2
        } else {
            next + 1
        };
    }
    signs.sort_unstable_by_key(|sign| sign.start);
    signs
}

/// A line cut around its first spot, without the blanks it begins and ends
/// with.
fn cut(line: &str, spots: &[(usize, usize)]) -> (String, Vec<(usize, usize)>) {
    let lead = line.len() - line.trim_start().len();
    let line = line[lead..].trim_end();
    let spots: Vec<(usize, usize)> = spots.iter().filter(|(at, end)| *at >= lead && *end - lead <= line.len()).map(|(at, end)| (at - lead, end - lead)).collect();
    let first = spots.first().map_or(0, |spot| spot.0);
    // Cut before its word only where the line is longer than is shown.
    let from = if line[..first].chars().count() <= BEFORE || line.chars().count() <= SHOWN { 0 } else { line[..first].char_indices().rev().nth(BEFORE - 1).map_or(0, |(at, _)| at) };
    let to = line[from..].char_indices().nth(SHOWN).map_or(line.len(), |(at, _)| from + at);
    let head = if from > 0 { "…" } else { "" };
    let tail = if to < line.len() { "…" } else { "" };
    let shown = format!("{head}{}{tail}", &line[from..to]);
    let moved = spots.iter().filter(|(at, end)| *at >= from && *end <= to).map(|(at, end)| (at - from + head.len(), end - from + head.len())).collect();
    (shown, moved)
}

/// As `projects conversations --with` tells one: what the list tells, and
/// its hits.
pub fn json(c: &Conversation, chat: bool, terminal: Option<u32>, hits: &[Hit]) -> String {
    let told = c.json(chat, terminal);
    let hits: Vec<J> = hits
        .iter()
        .map(|hit| {
            let spots = hit.spots.iter().map(|(at, end)| J::Arr(vec![J::from(*at), J::from(*end)])).collect();
            J::obj().with("you", hit.you).with("at", hit.at).with("line", hit.line.as_str()).with("spots", J::Arr(spots))
        })
        .collect();
    format!("{},\"hits\":{}}}", told.strip_suffix('}').unwrap_or(&told), J::Arr(hits).text())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(you: bool, text: &str) -> Message {
        Message::of(Said { you, text: text.into(), of: String::new() })
    }

    #[test]
    fn quoted_words_are_one_and_the_others_each() {
        assert_eq!(Words::of(r#"Flaky "bridge  test" now flaky"#).0, ["flaky", "bridge test", "now"]);
        assert_eq!(Words::of(r#""unclosed quote"#).0, ["unclosed quote"]);
        assert!(Words::of(r#"   "" "#).0.is_empty());
    }

    #[test]
    fn a_conversation_is_found_when_its_messages_have_every_word_and_its_best_messages_come_first() {
        let talk = [message(true, "Fix the flaky bridge"), message(false, "The bridge test fails\nonce in ten runs: the socket closes"), message(true, "And the socket?")];
        let talk: Vec<&Message> = talk.iter().collect();
        let found = hits(&talk, &Words::of("socket bridge"));
        assert_eq!(found.iter().map(|hit| (hit.at, hit.you)).collect::<Vec<_>>(), [(1, false), (2, true), (0, true)]);
        assert_eq!(found[0].line, "The bridge test fails");
        assert_eq!(&found[0].line[found[0].spots[0].0..found[0].spots[0].1], "bridge");
        assert!(hits(&talk, &Words::of("socket kernel")).is_empty());
        assert!(hits(&talk, &Words::of(r#""bridge fails""#)).is_empty());
        assert_eq!(hits(&talk, &Words::of(r#""bridge test""#)).len(), 1);
    }

    /// What an agent said is read in a list as in its conversation, without
    /// the signs of bold and of code; its words are marked where they stand
    /// then. A person's words, and what no sign was closed in, are as written.
    #[test]
    fn a_line_of_an_agents_is_shown_without_the_signs_its_conversation_draws() {
        let found = |you: bool, line: &str, typed: &str| {
            let talk = [message(you, line)];
            let hit = hits(&talk.iter().collect::<Vec<_>>(), &Words::of(typed)).remove(0);
            let spots = hit.spots.iter().map(|(at, end)| hit.line[*at..*end].to_owned()).collect::<Vec<_>>().join(" ");
            (hit.line, spots)
        };
        let line = "1. Add **jitter** to `retry.rs`, so that **a hundred** clients do not come at once";
        let plain = "1. Add jitter to retry.rs, so that a hundred clients do not come at once";
        assert_eq!(found(false, line, "jitter clients"), (plain.into(), "jitter clients".into()));
        assert_eq!(found(false, line, "hundred retry"), (plain.into(), "retry hundred".into()));
        assert_eq!(found(true, line, "jitter"), (line.into(), "jitter".into()));
        assert_eq!(found(false, "## The jitter", "jitter"), ("The jitter".into(), "jitter".into()));
        for as_it_is in ["2 ** 3 is no jitter", "a jitter that is **never closed", "one ` jitter", "#jitter", "* a jitter *"] {
            assert_eq!(found(false, as_it_is, "jitter").0, as_it_is);
        }
        // Code is as it is, and so is what was searched for.
        assert_eq!(found(false, "Read `src/**/*.rs` and `tests/**` for jitter", "jitter").0, "Read src/**/*.rs and tests/** for jitter");
        assert_eq!(found(false, line, "\"**jitter\"").0, line);
    }

    #[test]
    fn words_are_found_in_any_case_with_their_marks_where_they_were_typed_with_them() {
        let talk = [message(true, "İstanbul’daki ışık"), message(false, "This is ISTANBUL"), message(true, "Bir iş var")];
        let talk: Vec<&Message> = talk.iter().collect();
        let found = |typed: &str| hits(&talk, &Words::of(typed)).iter().map(|hit| hit.spots.iter().map(|(at, end)| hit.line[*at..*end].to_owned()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>();
        for typed in ["istanbul", "İstanbul", "ISTANBUL", "İSTANBUL"] {
            assert_eq!(found(typed), ["ISTANBUL", "İstanbul"], "{typed}");
        }
        for typed in ["isik", "ışık", "IŞIK", "İSİK"] {
            assert_eq!(found(typed), ["ışık"], "{typed}");
        }
        // "This is" has no ş, and "ışık" begins with an i of some kind.
        assert_eq!(found("iş"), ["iş", "ış"]);
        assert_eq!(found("is"), ["iş", "is is IS", "İs ış"]);
        assert_eq!(found("ısı"), ["ışı"]);
        assert!(found("ıslak").is_empty() && found("istanbul çok").is_empty());
    }

    #[test]
    fn the_messages_of_each_agent_are_read_as_it_writes_them() {
        let said = |of: fn(&J) -> Option<Said>, line: &str| J::parse_agent(line).and_then(|record| of(&record)).map(|said| (said.you, said.text, said.of));
        let one = |you: bool, text: &str| Some((you, text.to_owned(), String::new()));
        assert_eq!(said(claude_said, r#"{"type":"user","message":{"role":"user","content":"Find the bug"}}"#), one(true, "Find the bug"));
        assert_eq!(said(claude_said, r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"hm"},{"type":"text","text":"Found it"},{"type":"tool_use","name":"Read"}]}}"#), one(false, "Found it"));
        assert_eq!(said(claude_said, r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"I run the tests.","signature":"CAQSFgoRCBIYAjgBQgluYXJyYXRpb24SAQA="}]}}"#), one(false, "I run the tests."));
        assert_eq!(said(claude_said, r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read"}]}}"#), None);
        assert_eq!(said(claude_said, r#"{"type":"assistant","message":{"model":"<synthetic>","content":[{"type":"text","text":"No response requested."}]}}"#), None);
        assert_eq!(said(claude_said, r#"{"type":"user","isMeta":true,"message":{"content":"Caveat"}}"#), None);
        assert_eq!(said(claude_said, r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"out"}]}}"#), None);
        assert_eq!(said(claude_said, r#"{"type":"user","message":{"content":"<command-name>/model</command-name>"}}"#), None);
        assert_eq!(said(codex_said, r#"{"timestamp":"t","type":"event_msg","payload":{"type":"user_message","message":"Rename it"}}"#), one(true, "Rename it"));
        assert_eq!(said(codex_said, r#"{"type":"event_msg","payload":{"type":"agent_message","message":"Renamed"}}"#), one(false, "Renamed"));
        assert_eq!(said(codex_said, r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Renamed"}]}}"#), one(false, "Renamed"));
        assert_eq!(said(codex_said, r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>x</environment_context>"}]}}"#), None);
        assert_eq!(said(codex_said, r#"{"type":"event_msg","payload":{"type":"token_count"}}"#), None);
        let pi = |role: &str, content: &str| format!(r#"{{"type":"message","id":"a1b2c3d4","parentId":null,"timestamp":"2026-12-17T10:00:00.000Z","message":{{"role":"{role}","content":{content}}}}}"#);
        assert_eq!(said(pi_said, &pi("user", r#""Which backoff?""#)), one(true, "Which backoff?"));
        assert_eq!(said(pi_said, &pi("assistant", r#"[{"type":"thinking","thinking":"hm"},{"type":"text","text":"Full jitter"},{"type":"toolCall","name":"bash"},{"type":"text","text":"from 100 ms"}]"#)), one(false, "Full jitter\nfrom 100 ms"));
        assert_eq!(said(pi_said, &pi("assistant", r#"[{"type":"toolCall","name":"bash"}]"#)), None);
        assert_eq!(said(pi_said, &pi("bashExecution", r#""ls""#)), None);
        assert_eq!(said(pi_said, r#"{"type":"compaction","id":"b","summary":"They spoke of backoff"}"#), None);
        assert!(pi_wanted(pi("assistant", "[]").as_bytes()) && !pi_wanted(pi("toolResult", "[]").as_bytes()) && !pi_wanted(br#"{"type":"session_info","name":"message"}"#));
        let line = r#"{"display":"Draw the picker","conversationId":"a","workspace":"/w","timestamp":1}"#;
        assert_eq!(said(antigravity_said, line), Some((true, "Draw the picker".into(), "a".into())));
        assert!(claude_wanted(br#"{"parentUuid":null,"isSidechain":false,"type":"user","cwd":"/x"}"#));
        assert!(!claude_wanted(br#"{"parentUuid":null,"isSidechain":true,"type":"user"}"#));
        assert!(!claude_wanted(br#"{"type":"file-history-snapshot","snapshot":{}}"#));
        assert!(codex_wanted(br#"{"timestamp":"t","type":"event_msg","payload":{"type":"agent_message""#));
    }

    #[test]
    fn what_was_said_is_found_in_each_agents_own_files_and_told_as_other_programs_read_it() {
        let home = std::env::temp_dir().join(format!("ms-said-homes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let orbit = home.join("Orbit");
        let _ = std::fs::create_dir_all(&orbit);
        let (Ok(home), Ok(orbit)) = (home.canonicalize(), orbit.canonicalize()) else { panic!("no home") };
        let folder = orbit.to_string_lossy().into_owned();
        let write = |path: &str, lines: &[String]| {
            let path = home.join(path);
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&home));
            let _ = std::fs::write(path, lines.join("\n") + "\n");
        };
        let named: String = folder.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let (one, two, three) = ("6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d", "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e", "8b3f5e4c-ad60-4b7c-9e9f-2a3b4c5d6e7f");
        let record = |kind: &str, content: &str| format!(r#"{{"parentUuid":null,"isSidechain":false,"type":"{kind}","cwd":{},"sessionId":"x","entrypoint":"cli","message":{{"role":"{kind}","content":{content}}}}}"#, crate::json::quoted(&folder));
        write(&format!("claude/projects/{named}/{one}.jsonl"), &[record("user", r#""Fix the flaky bridge test""#), record("assistant", r#"[{"type":"text","text":"The socket closes too early."}]"#)]);
        write(&format!("claude/projects/{named}/{two}.jsonl"), &[record("user", r#""Draw the picker""#)]);
        write("agy/history.jsonl", &[format!(r#"{{"display":"Why does the socket close?","timestamp":1797000000000,"workspace":{},"conversationId":"{three}"}}"#, crate::json::quoted(&folder))]);
        let (Some(claude), Some(antigravity)) = (super::super::agent("claude"), super::super::agent("antigravity")) else { panic!("no agents") };
        let homes: Vec<Place> = vec![(claude, Some(home.join("claude")), String::new()), (antigravity, Some(home.join("agy")), String::new())];
        let all = super::super::list_in(&homes, &[], &mut super::super::Memo::default());
        let until = crate::patience::patience();
        let found = search_in(&homes, all.clone(), &Words::of("socket"), &[], 0, until, || false);
        assert_eq!((found.read, found.of), (3, 3));
        let mut ids: Vec<&str> = found.found.iter().map(|(c, _)| c.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids, [one, three]);
        // As `projects conversations --with` tells it.
        let (c, hits) = &found.found[0];
        let told = J::parse(&json(c, false, Some(4), hits)).unwrap_or(J::Null);
        assert_eq!((told.str("id"), told.num("terminal")), (Some(c.id.as_str()), Some(4.)));
        let hit = &told.arr("hits")[0];
        assert!(hit.str("line").is_some_and(|line| line.contains("socket")) && hit.num("at").is_some() && hit.get("you").is_some());
        assert_eq!(hit.arr("spots")[0].as_arr().len(), 2);
        // Elsewhere, or past the end of the list: nothing.
        assert!(search_in(&homes, all.clone(), &Words::of("socket"), &["/elsewhere".into()], 0, until, || false).found.is_empty());
        let past = search_in(&homes, all.clone(), &Words::of("socket"), &[], 3, until, || false);
        // Stopped by a newer one before it read any.
        assert_eq!(search_in(&homes, all, &Words::of("socket"), &[], 0, until, || true).read, 0);
        assert_eq!((past.found.len(), past.read, past.of), (0, 3, 3));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A made-up folder, gone with the test.
    struct Made(PathBuf);

    impl Made {
        fn new(name: &str) -> Made {
            let folder = std::env::temp_dir().join(format!("ms-said-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Made(folder.canonicalize().unwrap())
        }
    }

    impl Drop for Made {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_one_file_of_many_conversations_is_read_once_by_a_search() {
        let home = Made::new("once");
        let folder = crate::json::quoted(&home.0.to_string_lossy());
        let line = |id: &str, at: u64| format!(r#"{{"display":"Close the socket","timestamp":{at},"workspace":{folder},"conversationId":"{id}"}}"#);
        let (newer, older) = (line("8b3f5e4c-ad60-4b7c-9e9f-2a3b4c5d6e7f", 1_797_000_000_002), line("9c4a6f5d-be71-4c8d-8fa0-3b4c5d6e7f80", 1_797_000_000_001));
        let file = home.0.join("history.jsonl");
        std::fs::write(&file, format!("{older}\n{newer}\n")).unwrap();
        let homes: Vec<Place> = vec![(super::super::agent("antigravity").unwrap(), Some(home.0.clone()), String::new())];
        let all = super::super::all_in(&homes, &[], &mut super::super::Memo::default());
        // Once the first is read, the file cannot be read again.
        let asked = std::cell::Cell::new(0);
        let gone = || {
            asked.set(asked.get() + 1);
            if asked.get() == 2 {
                std::fs::remove_file(&file).unwrap();
            }
            false
        };
        let searched = search_in(&homes, all, &Words::of("socket"), &[], 0, crate::patience::patience(), gone);
        assert_eq!((searched.read, searched.found.len()), (2, 2));
    }

    /// Where a slow computer leaves an ask no time, its first conversation is
    /// read all the same: each ask gets on, and those after it reach the end.
    #[test]
    fn an_ask_with_no_time_left_still_reads_one_conversation() {
        let home = Made::new("late");
        let one = |id: &str, words: &str| {
            let file = home.0.join(format!("{id}.jsonl"));
            std::fs::write(&file, format!("{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"user_message\",\"message\":\"{words}\"}}}}\n")).unwrap();
            Conversation { agent: "codex", id: id.into(), title: "T".into(), folder: "/".into(), used: 5, branch: String::new(), running: false, profile: String::new(), file, journal: None }
        };
        let all = vec![one("a", "Fix the queue"), one("b", "Draw the picker"), one("c", "And the queue?")];
        let ask = |from: usize| {
            let searched = search_in(&[], all.clone(), &Words::of("queue"), &[], from, Instant::now(), || false);
            (searched.read, searched.of, searched.found.iter().map(|(c, _)| c.id.clone()).collect::<String>())
        };
        assert_eq!([0, 1, 2, 3].map(ask), [(1, 3, "a".to_owned()), (2, 3, String::new()), (3, 3, "c".to_owned()), (3, 3, String::new())]);
    }

    /// Who said the words, in which conversation, as each line found says.
    fn found(homes: &[Place], chats: &[PathBuf], typed: &str) -> Vec<(String, bool, String)> {
        let all = super::super::all_in(homes, chats, &mut super::super::Memo::default());
        let searched = search_in(homes, all, &Words::of(typed), &[], 0, crate::patience::patience(), || false);
        assert_eq!((searched.read, searched.unread), (searched.of, Unread::new()));
        searched.found.into_iter().flat_map(|(c, hits)| hits.into_iter().map(move |hit| (c.title.clone(), hit.you, hit.line))).collect()
    }

    #[test]
    fn what_was_said_to_opencode_is_found_as_its_first_and_its_second_layout_keep_it() {
        use crate::opencode_made::{self as made, FIRST, PARTS, SECOND};
        let home = Made::new("opencode");
        let folder = home.0.to_string_lossy().into_owned();
        let talk = [(true, "Why does the queue it's in stall?"), (false, "Two workers wait.\nThe Kuyruk is \"full\"."), (true, "And now?"), (false, "Done.")];
        let ids = ["ses_4f2a9c1e7b3dFfKq2LmN8pQrS1", "ses_4f2a9c1e7b3cAbKq2LmN8pQrS2", "ses_4f2a9c1e7b3bXyKq2LmN8pQrS3"];
        let shapes = [
            ("first", vec![FIRST.to_owned(), made::first(ids[0], &folder, "Queue", 5_000, &talk)]),
            ("second", vec![SECOND.to_owned(), PARTS.to_owned(), made::second(ids[0], &folder, Some("Queue"), 5_000, &talk, true)]),
            ("early", vec![SECOND.to_owned(), made::second(ids[0], &folder, Some("Queue"), 5_000, &talk, false)]),
            // Both have it, the second went on alone, and one is the
            // first's own still.
            ("both", vec![
                FIRST.to_owned(),
                SECOND.to_owned(),
                PARTS.to_owned(),
                made::first(ids[0], &folder, "Queue", 4_000, &talk[..2]),
                made::second(ids[0], &folder, Some("Queue"), 5_000, &talk, false),
                made::first(ids[1], &folder, "Another", 9_000, &[(true, "Draw the picker")]),
                made::second(ids[2], &folder, Some("New"), 9_500, &[(true, "Draw the menu")], true),
            ]),
        ];
        for (name, sql) in shapes {
            let data = home.0.join(name).join("opencode");
            made::run(&data, &sql.concat());
            let homes: Vec<Place> = vec![(super::super::agent("opencode").unwrap(), Some(data), String::new())];
            let of = |typed: &str| found(&homes, &[], typed);
            let line = |you: bool, line: &str| vec![("Queue".to_owned(), you, line.to_owned())];
            assert_eq!(of("queue stall"), line(true, "Why does the queue it's in stall?"), "{name}");
            assert_eq!(of("kuyruk"), line(false, "The Kuyruk is \"full\"."), "{name}");
            // Neither what it thought and ran, nor what it added itself.
            for typed in ["thought", "printed", "attached", "itself"] {
                assert_eq!(of(typed), [], "{name}: {typed}");
            }
            let draw = if name == "both" { vec![("New".to_owned(), true, "Draw the menu".to_owned()), ("Another".to_owned(), true, "Draw the picker".to_owned())] } else { Vec::new() };
            assert_eq!(of("draw"), draw, "{name}");
        }
    }

    #[test]
    fn a_database_that_is_none_is_said_to_be_unread_and_its_conversations_stop_nothing() {
        let home = Made::new("broken");
        let file = home.0.join("opencode.db");
        std::fs::write(&file, "no database at all, but for its name").unwrap();
        let one = |agent: &'static str, id: &str, file: &Path| Conversation { agent, id: id.into(), title: "T".into(), folder: "/".into(), used: 5, branch: String::new(), running: false, profile: String::new(), file: file.to_owned(), journal: None };
        let talk = home.0.join("talk.jsonl");
        std::fs::write(&talk, "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"the queue\"}}\n").unwrap();
        let all = vec![one("opencode", "ses_4f2a9c1e7b3dFfKq2LmN8pQrS1", &file), one("codex", "x", &talk)];
        let searched = search_in(&[], all, &Words::of("queue"), &[], 0, crate::patience::patience(), || false);
        assert_eq!((searched.read, searched.of, searched.unread.keys().copied().collect::<Vec<_>>(), searched.found.len()), (2, 2, vec!["opencode"], 1));
    }

    #[test]
    fn what_was_said_in_a_chat_here_is_found_in_its_journal_once() {
        use crate::chat::journal::Journal;
        let home = Made::new("journal");
        let folder = home.0.to_string_lossy().into_owned();
        let id = "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e";
        let chat = |name: &str, agent: &str, lines: &[&str]| {
            let head = J::obj().with("agent", agent).with("folder", folder.as_str()).with("session", id).with("title", agent);
            let mut journal = Journal::create(&home.0.join(format!("chats/{name}.jsonl")), &head).unwrap();
            for line in lines {
                journal.append(line, false).unwrap();
            }
        };
        chat("00112233445566778899aabbccddeeff", "gemini", &[
            r#"{"id":"u1","kind":"user","at":1,"text":"Review the retry change","state":"sending"}"#,
            r#"{"id":"a1","kind":"text","at":3,"text":"The backoff doubles"}"#,
            r#"{"id":"u1","kind":"user","at":1,"text":"Review the retry change","state":"sent"}"#,
            r#"{"id":"s1","kind":"step","at":2,"verb":"run","what":"grep backoff"}"#,
            r#"{"id":"b1","kind":"text","at":4,"text":"A sub-agent's own backoff","in":"s1"}"#,
            r#"{"id":"u2","kind":"user","at":5,"text":"Forget the backoff"}"#,
            r#"{"id":"u2","kind":"gone","at":-1}"#,
            r#"{"id":"a1","kind":"text","at":3,"text":"The backoff doubles, up to ten seconds"}"#,
        ]);
        // Antigravity's own file has the words of the person: those typed
        // here, and those typed in its Terminal.
        chat("ffeeddccbbaa99887766554433221100", "antigravity", &[
            r#"{"id":"u1","kind":"user","at":1,"text":"Load test the status page"}"#,
            r#"{"id":"a1","kind":"text","at":2,"text":"The status page holds"}"#,
        ]);
        let line = |words: &str| format!(r#"{{"display":"{words}","timestamp":5,"workspace":{},"conversationId":"{id}"}}"#, crate::json::quoted(&folder));
        std::fs::write(home.0.join("history.jsonl"), [line("Load test the status page"), line("Is the status green?")].join("\n")).unwrap();
        let homes: Vec<Place> = vec![(super::super::agent("antigravity").unwrap(), Some(home.0.clone()), String::new())];
        let chats = [home.0.join("chats")];
        let of = |typed: &str| found(&homes, &chats, typed).into_iter().map(|(_, you, line)| (you, line)).collect::<Vec<_>>();
        assert_eq!(of("backoff"), [(false, "The backoff doubles, up to ten seconds".to_owned())]);
        assert_eq!(of("retry"), [(true, "Review the retry change".to_owned())]);
        assert_eq!(of("status"), [(false, "The status page holds".to_owned()), (true, "Load test the status page".to_owned()), (true, "Is the status green?".to_owned())]);
    }

    #[test]
    fn a_long_line_is_cut_around_its_first_word() {
        let line = format!("{} needle {}", "a".repeat(300), "b".repeat(300));
        let (shown, spots) = cut(&line, &[(301, 307)]);
        assert!(shown.starts_with('…') && shown.ends_with('…'));
        assert_eq!(&shown[spots[0].0..spots[0].1], "needle");
    }

    #[test]
    fn what_was_read_is_kept_while_its_file_stays_the_same_and_a_message_told_twice_is_one() {
        let dir = std::env::temp_dir().join(format!("ms-said-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("talk.jsonl");
        let asked = r#"{"type":"event_msg","payload":{"type":"user_message","message":"first words"}}"#;
        let sent = r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"first words"}]}}"#;
        let _ = std::fs::write(&file, format!("{sent}\n{asked}\n"));
        let reader = &READERS[1];
        assert_eq!(lines(reader, &file).map(|messages| messages.len()).ok(), Some(1));
        let answer = r#"{"type":"event_msg","payload":{"type":"agent_message","message":"and an answer"}}"#;
        let _ = std::fs::write(&file, format!("{sent}\n{asked}\n{answer}\n"));
        assert_eq!(lines(reader, &file).map(|messages| messages.iter().map(|m| m.said.you).collect::<Vec<_>>()).ok(), Some(vec![true, false]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

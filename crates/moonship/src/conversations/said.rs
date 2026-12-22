//! What was said in each conversation, found by its words: the person's
//! messages and the agent's answers, as each agent writes them down. Read,
//! never written. What was read of a conversation is kept in this process's
//! memory while its file stays as it was, at most `KEPT` bytes of words in
//! all, the newest first: the words typed next are found without reading
//! them again. Nothing of it is written to a disk, and it is gone with the
//! process. Pi, OpenCode and any agent after them are one more entry of
//! `READERS`.
//!
//! A search reads the newest first and stops at its time: it answers what it
//! found with how far it read of how many, and the next ask goes on from
//! there. As T3 Code's thread search (`packages/contracts/src/threadSearch.ts`):
//! quoted words are found together, as written; others each anywhere in the
//! conversation, and the messages that have most of them are its hits.
use super::{Conversation, Elsewhere, Place, places};
use crate::chat::js::J;
use crate::letters::{self, meant};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime};

/// The most bytes of messages kept in memory, of all conversations; and of
/// one.
pub const KEPT: usize = 32 << 20;
const ONE: usize = 4 << 20;
/// A line of an agent's file longer than this is a tool's output or a
/// picture: passed over, never parsed.
const LINE: u64 = 512 << 10;
/// The most bytes of one file read, from its start.
const FILE: u64 = 512 << 20;
/// Hits told of each conversation, and conversations told of one ask.
const HITS: usize = 3;
const FOUND: usize = 60;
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

/// How an agent's messages are read.
pub struct Reader {
    /// The agent, as `chatAgents` names it.
    pub agent: &'static str,
    /// The file that keeps what was said in a conversation, in the agent's
    /// folder.
    pub file: fn(home: &Path, conversation: &Conversation) -> Option<PathBuf>,
    /// Whether that file keeps every conversation: each message says which
    /// it is of.
    pub shared: bool,
    /// Whether a line of it may hold a message, judged before it is parsed.
    pub wanted: fn(line: &[u8]) -> bool,
    /// The message a record holds.
    pub said: fn(record: &J) -> Option<Said>,
}

pub const READERS: [Reader; 3] = [
    Reader { agent: "claude", file: claude_file, shared: false, wanted: claude_wanted, said: claude_said },
    Reader { agent: "codex", file: codex_file, shared: false, wanted: codex_wanted, said: codex_said },
    Reader { agent: "antigravity", file: |home, _| Some(home.join("history.jsonl")), shared: true, wanted: |_| true, said: antigravity_said },
];

fn has(line: &[u8], what: &[u8]) -> bool {
    line.windows(what.len()).any(|window| window == what)
}

/// Claude Code's `projects/<folder>/<id>.jsonl`.
fn claude_file(home: &Path, c: &Conversation) -> Option<PathBuf> {
    let name = format!("{}.jsonl", c.id);
    std::fs::read_dir(home.join("projects")).ok()?.flatten().map(|folder| folder.path().join(&name)).find(|file| file.is_file())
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
        J::Arr(parts) => parts.iter().filter(|part| part.str("type") == Some("text")).filter_map(|part| part.str("text")).collect::<Vec<_>>().join("\n"),
        _ => return None,
    };
    let shown = text.trim_start();
    (!shown.is_empty() && !shown.starts_with('<') && !shown.starts_with("[Request interrupted")).then(|| Said { you, text, of: String::new() })
}

/// Codex's record of the conversation, under the day it was begun.
fn codex_file(home: &Path, c: &Conversation) -> Option<PathBuf> {
    let begun = crate::codex::begun(&c.id)?;
    let end = format!("-{}.jsonl", c.id);
    crate::codex::records(home, begun).find(|(id, record)| *id == c.id && record.file_name().is_some_and(|name| name.to_string_lossy().ends_with(&end))).map(|(_, record)| record)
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
}

/// A message as it is kept: its words, and the same in small letters and
/// without their marks.
struct Message {
    said: Said,
    folded: String,
}

/// A file as it was read: its length and time then, and its messages.
struct Kept {
    len: u64,
    modified: Option<SystemTime>,
    messages: Vec<Message>,
    size: usize,
}

type Memory = (HashMap<PathBuf, Kept>, usize);

fn memory() -> MutexGuard<'static, Memory> {
    static MEMORY: LazyLock<Mutex<Memory>> = LazyLock::new(Default::default);
    MEMORY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The conversations here whose messages have every word, newest first:
/// those in `folders` alone if any is named; from the `from`th of the list,
/// until `until` or until `FOUND` are found.
pub fn search(others: &[Elsewhere], words: &Words, folders: &[String], from: usize, until: Instant) -> Searched {
    // A newer search here stops this one: the words were typed on.
    static NEWEST: AtomicU64 = AtomicU64::new(0);
    let mine = NEWEST.fetch_add(1, Ordering::Relaxed) + 1;
    let newer = || NEWEST.load(Ordering::Relaxed) != mine;
    let homes = places(others);
    let all = super::list_in(&homes, &mut super::memo());
    search_in(&homes, all, words, folders, from, until, newer)
}

/// The same, of these conversations, in these folders of their agents.
fn search_in(homes: &[Place], all: Vec<Conversation>, words: &Words, folders: &[String], from: usize, until: Instant, newer: impl Fn() -> bool) -> Searched {
    let within = |folder: &str| folders.is_empty() || folders.iter().any(|here| folder == here || folder.strip_prefix(here.as_str()).is_some_and(|rest| rest.starts_with('/')));
    let all: Vec<Conversation> = all.into_iter().filter(|c| within(&c.folder)).collect();
    let mut searched = Searched { found: Vec::new(), read: from.min(all.len()), of: all.len() };
    if words.0.is_empty() {
        searched.read = searched.of;
        return searched;
    }
    for c in all.into_iter().skip(from) {
        if Instant::now() >= until || searched.found.len() >= FOUND || newer() {
            break;
        }
        searched.read += 1;
        let Some(reader) = READERS.iter().find(|reader| reader.agent == c.agent) else { continue };
        let home = homes.iter().find(|(agent, _, profile)| agent.name == c.agent && *profile == c.profile).and_then(|(_, home, _)| home.clone());
        let Some(file) = home.and_then(|home| (reader.file)(&home, &c)) else { continue };
        let found = with_messages(reader, &file, &c.id, |messages| hits(messages, words));
        if let Some(found) = found.filter(|found| !found.is_empty()) {
            searched.found.push((c, found));
        }
    }
    searched
}

/// Runs `look` on the messages of conversation `id` kept in `file`: those
/// in memory while the file is as it was, else read again.
fn with_messages<T>(reader: &Reader, file: &Path, id: &str, look: impl FnOnce(&[&Message]) -> T) -> Option<T> {
    let meta = std::fs::metadata(file).ok()?;
    let (len, modified) = (meta.len(), meta.modified().ok());
    {
        let memory = memory();
        if let Some(kept) = memory.0.get(file).filter(|kept| kept.len == len && kept.modified == modified) {
            let mine: Vec<&Message> = kept.messages.iter().filter(|m| !reader.shared || m.said.of == id).collect();
            return Some(look(&mine));
        }
    }
    let messages = read(reader, file);
    let mine: Vec<&Message> = messages.iter().filter(|m| !reader.shared || m.said.of == id).collect();
    let answer = look(&mine);
    let size: usize = messages.iter().map(|m| m.said.text.len() + m.folded.len() + m.said.of.len()).sum();
    let mut memory = memory();
    if let Some(was) = memory.0.remove(file) {
        memory.1 -= was.size;
    }
    // Once full, what is kept stays: those read first, the newest.
    if memory.1 + size <= KEPT {
        memory.1 += size;
        memory.0.insert(file.to_owned(), Kept { len, modified, messages, size });
    }
    Some(answer)
}

/// The messages in `file`, as far as `ONE` bytes of them; of a file that
/// keeps every conversation, as far as a quarter of `KEPT`.
fn read(reader: &Reader, file: &Path) -> Vec<Message> {
    let Ok(open) = std::fs::File::open(file) else { return Vec::new() };
    let most = if reader.shared { KEPT / 4 } else { ONE };
    let mut lines = BufReader::new(open.take(FILE));
    let mut messages: Vec<Message> = Vec::new();
    let (mut line, mut size) = (Vec::new(), 0);
    loop {
        line.clear();
        match (&mut lines).take(LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if line.last() != Some(&b'\n') && line.len() as u64 >= LINE {
            // A tool's output, or a picture: the rest of its line passed.
            let mut rest = Vec::new();
            loop {
                rest.clear();
                match (&mut lines).take(LINE).read_until(b'\n', &mut rest) {
                    Ok(0) | Err(_) => break,
                    Ok(_) if rest.last() == Some(&b'\n') => break,
                    Ok(_) => {}
                }
            }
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
        let folded = letters::folded(&said.text);
        messages.push(Message { said, folded });
        if size > most {
            break;
        }
    }
    messages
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
    let (line, spots) = cut(line, &spots);
    Some(Hit { you: said.you, at, line, spots })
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
        Message { said: Said { you, text: text.into(), of: String::new() }, folded: letters::folded(text) }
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
        let all = super::super::list_in(&homes, &mut super::super::Memo::default());
        let until = Instant::now() + std::time::Duration::from_secs(10);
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
        assert_eq!(with_messages(reader, &file, "x", |messages| messages.len()), Some(1));
        let answer = r#"{"type":"event_msg","payload":{"type":"agent_message","message":"and an answer"}}"#;
        let _ = std::fs::write(&file, format!("{sent}\n{asked}\n{answer}\n"));
        assert_eq!(with_messages(reader, &file, "x", |messages| messages.iter().map(|m| m.said.you).collect::<Vec<_>>()), Some(vec![true, false]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! Claude Code keeps each conversation in `projects/<folder>/<session>.jsonl`
//! in its own folder, `<folder>` the path it was begun in with every
//! character but a letter or a digit of ASCII turned into `-`, which cannot be
//! turned back: the folder is the first `cwd` its records name that turns
//! into that name. Its title is what Claude Code last called it, near the
//! file's end. Files can be hundreds of megabytes: only their beginning and
//! their end are read, and more where these do not say enough.
use super::{Conversation, FAR, Held, Memo, MOST, Told};
use crate::chat::js::J;
use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};

/// How much of a file's beginning is looked through for its folder and the
/// first message of a person, and in steps of how much.
const HEAD: u64 = 256 << 10;
const STEP: usize = 16 << 10;

/// How much of its end is looked through for its title.
const TAIL: u64 = 64 << 10;

/// How long Claude Code lets the name of a folder be before it cuts it and
/// puts a mark of the rest after it.
const NAME: usize = 200;

pub(super) fn read(home: &Path, memo: &mut Memo, only: Option<&str>) -> Vec<Conversation> {
    let mut files = Vec::new();
    // A folder that is a link counts, as it does for Claude Code.
    for folder in memo.within("claude", &home.join("projects")) {
        let name = folder.file_name().to_string_lossy().into_owned();
        // A sub-agent's conversation is in a folder of its own, deeper.
        for entry in memo.within("claude", &folder.path()) {
            let file = entry.file_name().to_string_lossy().into_owned();
            let Some(id) = file.strip_suffix(".jsonl").filter(|id| crate::resume::uuid(id) && only.is_none_or(|only| only == *id)) else { continue };
            let Some(meta) = memo.had("claude", entry.metadata()) else { continue };
            if meta.is_file() {
                files.push((meta.modified().ok(), entry.path(), name.clone(), id.to_owned()));
            }
        }
    }
    files.sort_by_key(|(modified, ..)| std::cmp::Reverse(*modified));
    files.truncate(MOST);
    files
        .into_iter()
        .filter_map(|(modified, path, name, id)| {
            let Told { folder, title, branch } = memo.of("claude", &path, |len| kept(&path, len, &name))?;
            Some(Conversation { agent: "claude", id, title, folder, branch, used: modified.map_or(0, super::ms), running: false, profile: String::new(), file: path, journal: None })
        })
        .collect()
}

/// Every file it keeps a conversation in, whoever said something there: none
/// where a folder of them cannot be read now.
pub(super) fn records(home: &Path) -> Option<Vec<PathBuf>> {
    let within = |folder: &Path| match std::fs::read_dir(folder).and_then(|all| all.map(|entry| Ok(entry?.path())).collect()) {
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Some(Vec::new()),
        all => all.ok(),
    };
    let folders: Option<Vec<Vec<PathBuf>>> = within(&home.join("projects"))?.iter().map(|folder| within(folder)).collect();
    Some(folders?.into_iter().flatten().filter(|path| path.extension().is_some_and(|is| is == "jsonl")).collect())
}

/// What it says of itself, if it is one to offer: a person said something in
/// it, and no program ran it for itself (`claude -p`).
fn kept(path: &Path, len: u64, name: &str) -> io::Result<Option<Told>> {
    let (names, branch, works) = ends(path, len, name)?;
    let called = names.iter().flatten().find_map(|text| super::titled(text));
    let mut head = Head::default();
    // In steps, as most say where they are in their first few kilobytes.
    let mut file = BufReader::with_capacity(STEP, std::fs::File::open(path)?);
    let (mut line, mut at, mut whole) = (Vec::new(), 0, false);
    while head.folder.is_none() || head.said.is_none() {
        // Its first message may be longer than its beginning, as one with
        // pictures in it: it is read where nothing else says what this one is.
        let most = if at < HEAD { HEAD } else { FAR };
        if at >= HEAD && head.folder.is_some() && called.is_some() || at >= FAR {
            break;
        }
        at += (&mut file).take(most - at).read_until(b'\n', &mut line)? as u64;
        if line.last() == Some(&b'\n') {
            if head.line(&String::from_utf8_lossy(&line), name).is_none() {
                return Ok(None);
            }
            line.clear();
            continue;
        }
        // What is left of a line cut off may still say where it is.
        if head.folder.is_none() {
            head.folder = super::strings(&String::from_utf8_lossy(&line), "cwd").find(|cwd| turns_into(cwd, name));
        }
        if at < most {
            whole = true;
            break;
        }
    }
    let Some(folder) = head.folder.or(works) else { return Ok(None) };
    let prompt = names[3].clone().filter(|prompt| !prompt.trim().is_empty());
    let Some(said) = head.said.or(prompt).or_else(|| (!whole).then(String::new)) else { return Ok(None) };
    let title = called.or_else(|| super::titled(&said)).unwrap_or_else(|| super::nameless("claude"));
    Ok(Some(Told { folder, title, branch }))
}

/// What the conversation kept at `path` was named, and whether by a person:
/// else by Claude Code, which does so as its first message is answered.
pub(crate) fn named(path: &Path) -> Option<(bool, String)> {
    let ([custom, ai, agent, _], ..) = ends(path, std::fs::metadata(path).ok()?.len(), "").ok()?;
    let one = |by_person: bool, text: Option<String>| Some((by_person, super::titled(&text?)?));
    one(true, custom).or_else(|| one(false, ai)).or_else(|| one(false, agent))
}

/// What its end tells of `TITLES`, the last of each; the branch it was on last;
/// and the folder that turns into `name`, where it worked in that by then. Where
/// no branch was, in no repository or between two, its records say nothing or
/// `HEAD`.
fn ends(path: &Path, len: u64, name: &str) -> io::Result<([Option<String>; 4], String, Option<String>)> {
    let mut told: [Option<String>; 4] = Default::default();
    let (mut branch, mut works) = (String::new(), None);
    for line in super::last_lines(path, len, TAIL)? {
        // Each record says it, near its end or its beginning.
        if let Some(on) = super::strings(&line, "gitBranch").last().filter(|on| !on.is_empty()) {
            branch = if on == "HEAD" { String::new() } else { on };
        }
        if works.is_none() && !name.is_empty() {
            works = super::strings(&line, "cwd").find(|cwd| turns_into(cwd, name));
        }
        for (at, (prefix, key)) in TITLES.iter().enumerate() {
            if line.starts_with(prefix) && let Some(value) = J::parse_agent(&line).and_then(|record| record.str(key).map(str::to_owned)) {
                told[at] = Some(value);
            }
        }
    }
    Ok((told, branch, works))
}

/// The lines near its end that name it, in the order they count: the name
/// a person gave it, the one Claude Code gave it, the agent's, and what was
/// asked last.
const TITLES: [(&str, &str); 4] = [
    (r#"{"type":"custom-title","customTitle":"#, "customTitle"),
    (r#"{"type":"ai-title","aiTitle":"#, "aiTitle"),
    (r#"{"type":"agent-name","agentName":"#, "agentName"),
    (r#"{"type":"last-prompt","lastPrompt":"#, "lastPrompt"),
];

/// What a line of its record says it is called, and whether its person said
/// so, where it is one of those that do.
pub(crate) fn called(line: &str) -> Option<(bool, String)> {
    let (at, (_, key)) = TITLES[..2].iter().enumerate().find(|(_, (prefix, _))| line.starts_with(prefix))?;
    Some((at == 0, super::titled(J::parse_agent(line)?.str(key)?)?))
}

/// What its beginning tells.
#[derive(Default)]
struct Head {
    folder: Option<String>,
    /// The first message of a person.
    said: Option<String>,
}

impl Head {
    /// Takes one whole line; none if it is of a program's conversation.
    fn line(&mut self, line: &str, name: &str) -> Option<()> {
        if line.contains(r#""entrypoint":"sdk-cli""#) {
            return None;
        }
        if self.folder.is_none() {
            self.folder = super::strings(line, "cwd").find(|cwd| turns_into(cwd, name));
        }
        if self.said.is_none() && line.contains(r#""type":"user""#) {
            self.said = J::parse_agent(line).as_ref().and_then(said);
        }
        Some(())
    }
}

/// What a person said in a record, if it is a message of a person: not one
/// Claude Code wrote for itself, nor a command's.
fn said(record: &J) -> Option<String> {
    if record.str("type") != Some("user") || record.flag("isMeta") || record.flag("isSidechain") || record.flag("isCompactSummary") {
        return None;
    }
    let content = record.get("message")?.get("content")?;
    let text = match content {
        J::Str(text) => text.clone(),
        J::Arr(parts) => parts.iter().find(|part| part.str("type") == Some("text")).and_then(|part| part.str("text"))?.to_owned(),
        _ => return None,
    };
    (!text.trim_start().starts_with('<') && !text.trim().is_empty()).then_some(text)
}

/// The folder Claude Code works in at the end of the conversation in `path`:
/// it says that with every record, and goes along with what its commands do. A
/// sub-agent's are of where that works. Its process stands `there`: where that
/// is not where the conversation was begun, it went there by its own command
/// (`/cd`), and what was written before says where it was.
pub(crate) fn works_in(path: &Path, there: &str) -> Option<String> {
    let len = std::fs::metadata(path).ok()?.len();
    // One record may be long.
    let told = [TAIL, 16 * TAIL, 256 * TAIL].into_iter().find_map(|most| {
        let lines: Vec<String> = super::last_lines(path, len, most).ok()?;
        let records = lines.iter().rev().filter_map(|line| J::parse_agent(line)).filter(|record| !record.flag("isSidechain"));
        records.filter_map(|record| record.str("cwd").filter(|cwd| cwd.starts_with('/')).map(str::to_owned)).next()
    })?;
    Some(if begun_in(path, there) || Path::new(&told).starts_with(there) { told } else { there.to_owned() })
}

/// Whether the record at `path` lies where Claude Code keeps those of the
/// conversations that were begun in `folder`.
pub(crate) fn begun_in(path: &Path, folder: &str) -> bool {
    path.parent().and_then(Path::file_name).and_then(|name| name.to_str()).is_some_and(|name| turns_into(folder, name))
}

/// What Claude Code names the folder of those that were begun in `folder`. A
/// long name has a mark of its own at its end, which is another there: it finds
/// one by its id all the same.
pub(crate) fn place(folder: &str) -> String {
    let turned: String = folder.chars().flat_map(|c| if c.is_ascii_alphanumeric() { std::iter::repeat_n(c, 1) } else { std::iter::repeat_n('-', c.len_utf16()) }).collect();
    if turned.len() <= NAME {
        return turned;
    }
    let mark: String = crate::sys::sha256(folder.as_bytes()).iter().take(4).map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{mark}", &turned[..NAME])
}

/// Whether Claude Code names the folder of `cwd` `name`: each character but
/// a letter or a digit of ASCII a `-`, one for each half of a character
/// written with two (as JavaScript counts), or one for each; a long name cut
/// and followed by a mark of its own.
fn turns_into(cwd: &str, name: &str) -> bool {
    [true, false].into_iter().any(|halves| {
        let turned: String = cwd.chars().flat_map(|c| {
            let n = if c.is_ascii_alphanumeric() { 0 } else if halves { c.len_utf16() } else { 1 };
            std::iter::once(c).filter(move |_| n == 0).chain(std::iter::repeat_n('-', n))
        }).collect();
        turned == name || turned.len() > NAME && name.len() > NAME + 1 && name.starts_with(&turned[..NAME]) && name.as_bytes()[NAME] == b'-'
    })
}

/// Those that a live session of Claude Code shows: each writes down its own
/// under its process's number, and one killed leaves its file behind.
pub(super) fn running(home: &Path, _: &Held) -> HashSet<String> {
    let files = std::fs::read_dir(home.join("sessions")).into_iter().flatten().flatten();
    files
        .filter_map(|file| {
            let pid: crate::sys::Pid = file.file_name().to_str()?.strip_suffix(".json")?.parse().ok()?;
            let written = super::ms(file.metadata().ok()?.modified().ok()?);
            // A number given again to another process since, which began
            // after the file was written.
            let process = crate::sys::process(pid)?;
            (process.started / 1000 <= written + 10_000).then_some(())?;
            Some(crate::claude::written(&file.path())?.id)
        })
        .collect()
}

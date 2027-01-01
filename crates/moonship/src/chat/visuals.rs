//! Pages an agent draws into its answers: a chart, a table that sorts, a
//! mock-up, each an HTML file the agent writes and names on a line of its
//! own, `::moonship-visual{file="latency-7c1e.html" title="Latency"}`.
//!
//! Each conversation has a folder for its pages in the state folder,
//! `<state>/visuals/<agent>-<session>`, for its owner alone. Claude Code
//! learns of it by Moonship's mod (`extensions/claude/skills/visuals`), which
//! asks for it here as the skill is read: `moonship hook visuals`. A file
//! that lies directly in there may be written without asking anybody, and
//! nothing else is: whether one does is judged here alone. Nothing of all
//! this stands in an answer's way: where a folder cannot be made there is no
//! page, and the words remain.
//!
//! A chat's clients ask for a page by its name alone (`{"do":"visual"}`), and
//! are given it as they draw it: read from the folder of this conversation,
//! or of the one it was before it went on as a copy, whose steps say where
//! that was.
pub mod apps;
pub mod colours;
pub mod large;
pub mod line;
pub mod taken;
mod document;
mod markup;
mod pictures;

pub use document::{first, is_place, sealed};

use super::asked::Later;
use super::journal::SoFar;
use super::js::J;
use crate::sys::document::{directory, read as opened_in};
use pictures::Pictures;
use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, Read};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

/// Their folders' own, in a state folder.
const FOLDER: &str = "visuals";
/// The longest page, without the pictures it names.
const LONGEST: u64 = 512 << 10;
/// How much of a document goes at once: the conversation goes on between, and
/// written out it fits a line.
const PART: usize = 256 << 10;
/// How long what goes in parts is kept for the next one.
const HELD: Duration = Duration::from_secs(60);
/// How long the pages of a conversation that is kept nowhere any more stay.
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// `moonship hook visuals AGENT SESSION [FILE]`: makes the folder for the
/// pages of a conversation and says it; with a file, only where that one may
/// be written there without a question. Whether there is anything to say.
pub fn hook(args: &[&str]) -> bool {
    let (agent, session, file) = match args {
        [agent, session] => (agent, session, None),
        [agent, session, file] => (agent, session, Some(Path::new(file))),
        _ => return false,
    };
    let Some(folder) = state().and_then(|state| made(&state, agent, session)) else { return false };
    if file.is_some_and(|file| !takes(&folder, file)) {
        return false;
    }
    println!("{}", folder.display());
    true
}

/// The state folder of the Moonship whose Terminal this runs in: the one its
/// mod for Claude Code lies in, which is all a program of that Terminal is
/// told of it. Without the mod the person's own.
fn state() -> Option<PathBuf> {
    let named = std::env::var(crate::claude::mods::NAMED).unwrap_or_default();
    let ours = named.split(':').rev().map(Path::new).find(|folder| folder.is_absolute() && folder.ends_with(crate::claude::mods::FOLDER));
    ours.and_then(Path::parent).map(Path::to_path_buf).or_else(super::state_folder)
}

/// Whether `s` may stand in the name of a folder here.
fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The folder for the pages of `session` of `agent`, made in `state` where it
/// is not there yet.
fn made(state: &Path, agent: &str, session: &str) -> Option<PathBuf> {
    if !plain(agent) || !plain(session) {
        return None;
    }
    let all = state.join(FOLDER);
    let folder = all.join(format!("{agent}-{session}"));
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).ok()?;
    (own(&all) && own(&folder)).then_some(folder)
}

/// Whether `folder` is one, of this person's and no link to another.
fn own(folder: &Path) -> bool {
    std::fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir() && m.uid() == crate::sys::uid())
}

/// Takes the folders in `state` away that nobody drew a page in, as Moonship
/// is taken out of its agent. The others stay with the answers that show what
/// is in them.
pub fn leave(state: &Path) {
    let all = state.join(FOLDER);
    for folder in std::fs::read_dir(&all).into_iter().flatten().flatten() {
        let _ = std::fs::remove_dir(folder.path());
    }
    let _ = std::fs::remove_dir(all);
}

/// The state folders pages may lie in: that of the Terminal this runs in, and
/// those the conversations of this computer are kept in.
fn states() -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    for state in state().into_iter().chain(super::journal::folders().iter().filter_map(|chats| chats.parent()).map(Path::to_path_buf)) {
        if !all.contains(&state) {
            all.push(state);
        }
    }
    all
}

/// Why there is no page to draw, as a client is told it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum No {
    /// None is there, or none yet: the line that shows it may come first.
    Gone,
    Large,
    NotText,
    /// Its name, or what lies there by it, leads elsewhere.
    Outside,
}

impl No {
    fn word(self) -> &'static str {
        match self {
            No::Gone => "gone",
            No::Large => "large",
            No::NotText => "not-text",
            No::Outside => "outside",
        }
    }
}

/// A page as it lies there.
struct Found {
    folder: PathBuf,
    words: String,
}

/// The page `file` of the conversation whose folder in `state` has the name
/// `of`. Each folder is held as it is gone into, and none is a link, nor is
/// the file: nobody can lead this elsewhere meanwhile.
fn read(state: &Path, of: &str, file: &str) -> Result<Found, No> {
    let folder = state.join(FOLDER).join(of);
    // Whether what is not to be opened is there as a link, or not at all.
    let no = |path: &Path| if std::fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink()) { No::Outside } else { No::Gone };
    let theirs = |opened: &File| opened.metadata().is_ok_and(|m| m.is_dir() && m.uid() == crate::sys::uid());
    let state = File::open(state).map_err(|_| No::Gone)?;
    let all = directory(&state, FOLDER).ok().filter(theirs).ok_or_else(|| no(folder.parent().unwrap_or(&folder)))?;
    let held = directory(&all, of).ok().filter(theirs).ok_or_else(|| no(&folder))?;
    let opened = opened_in(&held, file).map_err(|_| no(&folder.join(file)))?;
    let there = opened.metadata().map_err(|_| No::Gone)?;
    match there.is_file() {
        false => return Err(No::NotText),
        // One that has another name somewhere is not this conversation's.
        true if there.nlink() != 1 => return Err(No::Outside),
        true if there.len() > LONGEST => return Err(No::Large),
        true => {}
    }
    let mut bytes = Vec::with_capacity(there.len() as usize + 1);
    opened.take(LONGEST + 1).read_to_end(&mut bytes).map_err(|_| No::Gone)?;
    if bytes.len() as u64 > LONGEST {
        return Err(No::Large);
    }
    let words = String::from_utf8(bytes).ok().filter(|words| !words.contains('\0')).ok_or(No::NotText)?;
    let words = apps::whole(words, &held).ok_or(No::Gone)?;
    // Looked at, it is in use: kept for as long again.
    if held.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > Duration::from_secs(24 * 60 * 60))) {
        let _ = held.set_modified(SystemTime::now());
    }
    Ok(Found { folder, words })
}

/// The folders that `record` names for a page called `file`, the last first:
/// a conversation that went on as a copy of another has the step that wrote
/// the page with the path it had.
fn before(record: impl Read, file: &str) -> Vec<String> {
    let (mark, name) = (format!("/{FOLDER}/"), format!("/{file}"));
    let mut found: Vec<String> = Vec::new();
    let mut lines = std::io::BufReader::with_capacity(256 << 10, record);
    let mut line = Vec::new();
    while lines.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
        let text = String::from_utf8_lossy(&line);
        for (at, _) in text.match_indices(&name) {
            // Not the beginning of a longer name or path.
            if text[at + name.len()..].starts_with(|c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '/')) {
                continue;
            }
            let Some((_, of)) = text[..at].rsplit_once(&mark) else { continue };
            if plain(of) {
                found.retain(|known| known != of);
                found.insert(0, of.to_owned());
            }
        }
        line.clear();
    }
    found
}

/// The folders with the pages of the conversation `session` of `agent`: its
/// own, and those of what it was before, which its `record` names.
pub fn folders(agent: &str, session: &str, record: &Path) -> Vec<PathBuf> {
    let mut of = vec![format!("{agent}-{session}")];
    let mark = format!("/{FOLDER}/");
    let mut lines = File::open(record).map(|record| std::io::BufReader::with_capacity(256 << 10, record)).ok();
    let mut line = Vec::new();
    while lines.as_mut().is_some_and(|lines| lines.read_until(b'\n', &mut line).is_ok_and(|read| read > 0)) {
        let text = String::from_utf8_lossy(&line);
        for (at, _) in text.match_indices(&mark) {
            let named = text[at + mark.len()..].split_once('/').map(|(named, _)| named).unwrap_or_default();
            if plain(named) && !of.iter().any(|known| known == named) {
                of.push(named.to_owned());
            }
        }
        line.clear();
    }
    let states = states();
    of.iter().filter(|of| plain(of)).flat_map(|of| states.iter().map(move |state| state.join(FOLDER).join(of))).filter(|folder| own(folder)).collect()
}

/// Has the conversation `session` of `agent` the pages that are in the folder
/// `from`: it goes on here from another computer.
pub fn brings(agent: &str, session: &str, from: &Path) -> std::io::Result<()> {
    let files: Vec<_> = std::fs::read_dir(from)?.flatten().filter(|file| file.file_type().is_ok_and(|kind| kind.is_file())).collect();
    if files.is_empty() {
        return Ok(());
    }
    let folder = super::state_folder().and_then(|state| made(&state, agent, session)).ok_or(std::io::ErrorKind::NotFound)?;
    for file in files {
        std::fs::copy(file.path(), folder.join(file.file_name()))?;
    }
    Ok(())
}

/// What a client asks for.
struct Asked {
    file: String,
    /// The stamp of what it has.
    have: Option<String>,
    /// The rest, from here on, of the document with that stamp.
    rest: Option<(String, usize)>,
}

/// A document that goes in parts: one, for as long as its parts are asked for.
#[derive(Clone)]
struct Whole {
    stamp: String,
    sealed: bool,
    /// Whether a script runs in it.
    runs: bool,
    path: PathBuf,
    html: Arc<str>,
    since: SystemTime,
}

static GOING: Mutex<Option<Whole>> = Mutex::new(None);

/// Looks, for the request with `key`, for the page it names: in the folder of
/// `session` of `agent`, or in those its `record` names. Or says that folder,
/// for a page that is to be taken over into it ([`taken`]).
pub fn ask(later: &mut Later, key: &str, request: &J, agent: &str, session: &str, record: Option<SoFar>) {
    if request.flag("folder") {
        let (agent, session) = (agent.to_owned(), session.to_owned());
        return later.job("visual", key, false, move || {
            let folder = state().and_then(|state| made(&state, &agent, &session)).ok_or("There is no place for pages of this conversation.")?;
            Ok(J::obj().with("visual", J::obj().with("folder", folder.to_string_lossy().into_owned())))
        });
    }
    let word = |name: &str| request.str(name).map(str::to_owned);
    let from = request.num("from").filter(|from| *from >= 1.).map(|from| from as usize);
    let asked = Asked { file: word("file").unwrap_or_default(), have: word("have"), rest: word("stamp").zip(from) };
    let of = (plain(agent) && plain(session)).then(|| format!("{agent}-{session}"));
    later.job("visual", key, false, move || Ok(J::obj().with("visual", told(&states(), of.as_deref(), record, &asked))));
}

/// The answer to `asked`, of the page in the folder `of` one of `states` has,
/// or in one its `record` names.
fn told(states: &[PathBuf], of: Option<&str>, record: Option<impl Read>, asked: &Asked) -> J {
    let answer = J::obj().with("file", asked.file.as_str());
    if let Some((stamp, from)) = &asked.rest
        && let Some(going) = GOING.lock().unwrap_or_else(PoisonError::into_inner).clone().filter(|going| going.stamp == *stamp && going.path.file_name().is_some_and(|name| *name == *asked.file))
    {
        return part(answer, &going, *from);
    }
    match looked_for(states, of, record, &asked.file) {
        Err(no) => answer.with("why", no.word()),
        Ok(found) => {
            let path = found.folder.join(&asked.file);
            let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute());
            let folder = found.folder.canonicalize().unwrap_or(found.folder);
            let words = found.words.trim_start_matches('\u{feff}');
            let pictures = Pictures::of(words, &folder, home.as_deref());
            // Of all it is made of, what this version puts around it too.
            let made = [words, &pictures.mark(), version!()].join("\0");
            let stamp: String = crate::sys::sha256(made.as_bytes())[..16].iter().map(|b| format!("{b:02x}")).collect();
            if asked.have.as_deref() == Some(stamp.as_str()) {
                return answer.with("stamp", stamp).with("same", true);
            }
            let (sealed, runs) = (pictures.any(), document::runs(words, &pictures));
            let whole = Whole { stamp, sealed, runs, path, html: document::whole(words, &pictures).into(), since: SystemTime::now() };
            let from = asked.rest.as_ref().filter(|(stamp, _)| *stamp == whole.stamp).map_or(0, |(_, from)| *from);
            if whole.html.len() > PART {
                hold(&whole);
            }
            part(answer, &whole, from)
        }
    }
}

fn looked_for(states: &[PathBuf], of: Option<&str>, record: Option<impl Read>, file: &str) -> Result<Found, No> {
    if !line::is_file(file) {
        return Err(No::Outside);
    }
    let mut why = No::Gone;
    let mut look = |of: &str| {
        for state in states {
            match read(state, of, file) {
                Ok(found) => return Some(found),
                Err(No::Gone) => {}
                Err(no) => why = no,
            }
        }
        None
    };
    let found = of.and_then(&mut look).or_else(|| before(record?, file).iter().find_map(|of| look(of)));
    found.ok_or(why)
}

/// The part of `whole` from `from` on, with where the next begins.
fn part(answer: J, whole: &Whole, from: usize) -> J {
    let html = &*whole.html;
    let near = |mut at: usize| {
        while !html.is_char_boundary(at) {
            at -= 1;
        }
        at
    };
    let from = near(from.min(html.len()));
    let to = near((from + PART).min(html.len()));
    let mut answer = answer.with("stamp", whole.stamp.as_str()).with("path", whole.path.to_string_lossy().into_owned()).with("sealed", whole.sealed).with("runs", whole.runs);
    if from > 0 {
        answer.set("from", from);
    }
    answer.set("html", &html[from..to]);
    if to < html.len() {
        answer.set("next", to);
        answer.set("of", html.len());
    }
    answer
}

/// Keeps `whole` for whoever asks for the rest of it, for a while.
fn hold(whole: &Whole) {
    let going = || GOING.lock().unwrap_or_else(PoisonError::into_inner);
    *going() = Some(whole.clone());
    let since = whole.since;
    let _ = std::thread::Builder::new().name("chat-page".into()).spawn(move || {
        std::thread::sleep(HELD);
        let mut going = going();
        if going.as_ref().is_some_and(|going| going.since == since) {
            *going = None;
        }
    });
}

/// Lets go of the pages of conversations that are kept nowhere any more, by
/// their agent or here: a month after the last was written or looked at.
pub fn sweep() {
    let Ok(profiles) = crate::profiles::certain() else { return };
    let others: Vec<_> = profiles.homes().into_iter().map(|(profile, agent, folder)| crate::conversations::Elsewhere { profile, agent: agent.chat_name().to_owned(), folder }).collect();
    // While one of them cannot be looked into, nobody knows what it keeps.
    if others.iter().any(|other| !other.folder.is_dir()) {
        return;
    }
    // All that is kept is read only where its agent has one no longer.
    let named = std::cell::LazyCell::new(|| named(&super::journal::folders(), &crate::conversations::records_of_claude(&others)?));
    for state in states() {
        sweep_in(&state, |agent, session| match crate::conversations::find(agent, session, &others).ok()? {
            Some(_) => Some(true),
            None => named.as_ref().map(|named| named.contains(&format!("{agent}-{session}"))),
        });
    }
}

/// The folders for pages that conversations kept on this computer still have
/// to do with, by their names: each chat's own, from the journals in `chats`,
/// and all that these and the `records` of Claude Code name, as one that went
/// on as a copy shows the pages of the one it was. An agent lets go of what it
/// keeps by itself, and a tab that stays open has its journal for ever. None
/// where one of them cannot be read now: nobody knows then what it names.
fn named(chats: &[PathBuf], records: &[PathBuf]) -> Option<HashSet<String>> {
    let mut all = HashSet::new();
    fn gather(text: &str, all: &mut HashSet<String>) {
        let mark = format!("/{FOLDER}/");
        let after = text.match_indices(&mark).filter_map(|(at, _)| text[at + mark.len()..].split_once('/'));
        all.extend(after.map(|(of, _)| of).filter(|of| plain(of)).map(str::to_owned));
    }
    /// What was read: nothing of what is not there, or went meanwhile.
    fn there<T: Default>(read: std::io::Result<T>) -> Option<T> {
        match read {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(T::default()),
            read => read.ok(),
        }
    }
    let mut journals: Vec<PathBuf> = Vec::new();
    for folder in chats {
        journals.extend(there(std::fs::read_dir(folder).and_then(|all| all.map(|file| Ok(file?.path())).collect::<std::io::Result<Vec<_>>>()))?);
    }
    for journal in journals.iter().filter(|path| path.extension().is_some_and(|is| is == "jsonl")) {
        let mut agent = String::new();
        there(super::journal::walk(journal, |line, text| {
            if let super::journal::Line::Head(head) = &line {
                agent = head.str("agent").map_or(std::mem::take(&mut agent), str::to_owned);
                all.extend(head.str("session").map(|session| format!("{agent}-{session}")));
            }
            gather(text, &mut all);
            true
        }))?;
    }
    for record in records {
        let Some(record) = there(File::open(record).map(Some))? else { continue };
        let (mut lines, mut line) = (std::io::BufReader::with_capacity(256 << 10, record), Vec::new());
        while lines.read_until(b'\n', &mut line).ok()? > 0 {
            gather(&String::from_utf8_lossy(&line), &mut all);
            line.clear();
        }
    }
    Some(all)
}

/// Goes through the folders nobody saw for long: one that is `kept` stays, and
/// so does one of which that cannot be told today.
fn sweep_in(state: &Path, kept: impl Fn(&str, &str) -> Option<bool>) {
    let all = state.join(FOLDER);
    let Some(entries) = own(&all).then(|| std::fs::read_dir(&all).ok()).flatten() else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEPT));
        if !old || !own(&entry.path()) {
            continue;
        }
        let Some((agent, session)) = name.to_str().and_then(|name| super::known().find_map(|agent| Some((agent, name.strip_prefix(agent)?.strip_prefix('-')?)))) else { continue };
        match kept(agent, session) {
            // Asked again in a month.
            Some(true) => drop(File::open(entry.path()).and_then(|folder| folder.set_modified(SystemTime::now()))),
            Some(false) => drop(std::fs::remove_dir_all(entry.path())),
            None => {}
        }
    }
}

/// Whether `file` lies directly in `folder` and writing it changes nothing
/// elsewhere: it is not there yet, or a plain file with this one name.
fn takes(folder: &Path, file: &Path) -> bool {
    let named = |name: &str| !name.starts_with('.') && !name.chars().any(char::is_control);
    let whole = file.components().all(|part| matches!(part, Component::RootDir | Component::Normal(_)));
    if !whole || file.parent() != Some(folder) || !file.file_name().and_then(std::ffi::OsStr::to_str).is_some_and(named) {
        return false;
    }
    match std::fs::symlink_metadata(file) {
        Ok(there) => there.is_file() && there.nlink() == 1,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own, gone with it.
    struct Lab(PathBuf);

    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn lab(name: &str) -> Lab {
        let folder = std::env::temp_dir().join(format!("ms-visuals-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Lab(folder)
    }

    const SESSION: &str = "0b9f7c1e-1111-4222-8333-444455556666";

    /// The journal alone names it, and cannot be read for a while: nor can the
    /// folder it is in, or a record of Claude Code's.
    #[test]
    fn a_page_stays_as_long_as_nobody_can_tell_whether_it_is_still_named() {
        use std::os::unix::fs::PermissionsExt;
        let lab = lab("unread");
        let folder = made(&lab.0, "claude", SESSION).unwrap();
        let page = folder.join("map.html");
        std::fs::write(&page, "map").unwrap();
        let old = || File::open(&folder).unwrap().set_modified(SystemTime::now() - KEPT - Duration::from_secs(10)).unwrap();
        let chats = [lab.0.join("chats"), lab.0.join("none")];
        std::fs::create_dir_all(&chats[0]).unwrap();
        let journal = chats[0].join("0123456789abcdef0123456789abcdef.jsonl");
        std::fs::write(&journal, format!("{{\"agent\":\"claude\",\"session\":\"{SESSION}\"}}\n")).unwrap();
        let record = lab.0.join("record.jsonl");
        std::fs::write(&record, "{}\n").unwrap();
        let swept = || {
            old();
            let named = named(&chats, &[record.clone(), lab.0.join("went.jsonl")]);
            sweep_in(&lab.0, |agent, session| named.as_ref().map(|named| named.contains(&format!("{agent}-{session}"))));
            named.is_some()
        };
        for shut in [&journal, &chats[0], &record] {
            let mode = shut.metadata().unwrap().permissions();
            std::fs::set_permissions(shut, std::fs::Permissions::from_mode(0o000)).unwrap();
            let told = swept();
            std::fs::set_permissions(shut, mode).unwrap();
            assert!(!told && page.exists(), "{}", shut.display());
        }
        assert!(swept() && page.exists());
        std::fs::remove_file(&journal).unwrap();
        assert!(swept() && !page.exists());
    }

    #[test]
    fn a_conversation_has_a_folder_of_its_own_for_its_owner_alone() {
        let lab = lab("folder");
        let state = lab.0.join("state");
        let folder = made(&state, "claude", SESSION).unwrap();
        assert_eq!(folder, state.join(format!("visuals/claude-{SESSION}")));
        for made in [&folder, &state.join("visuals")] {
            assert_eq!(std::fs::metadata(made).unwrap().mode() & 0o777, 0o700, "{}", made.display());
        }
        // Asked for again it is the same, with all that is in it.
        std::fs::write(folder.join("a.html"), "a").unwrap();
        assert_eq!(made(&state, "claude", SESSION).as_deref(), Some(folder.as_path()));
        assert!(folder.join("a.html").exists());
        // A name that leads elsewhere is no conversation's.
        for (agent, session) in [("claude", "../x"), ("claude", ".."), ("claude", ""), ("", SESSION), ("a/b", SESSION), ("claude", ".hidden"), ("claude", "a b")] {
            assert_eq!(made(&state, agent, session), None, "{agent} {session}");
        }
        // Nor is one that is a link to another folder.
        std::fs::create_dir(lab.0.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(lab.0.join("elsewhere"), state.join("visuals/claude-linked")).unwrap();
        assert_eq!(made(&state, "claude", "linked"), None);
        // Where it cannot be made there is none, and nothing else is said.
        std::fs::write(lab.0.join("file"), "").unwrap();
        assert_eq!(made(&lab.0.join("file"), "claude", SESSION), None);
    }

    #[test]
    fn only_a_plain_file_directly_in_it_asks_nobody() {
        let lab = lab("takes");
        let folder = made(&lab.0, "claude", SESSION).unwrap();
        let at = |name: &str| folder.join(name);
        std::fs::write(at("there.html"), "a").unwrap();
        for name in ["new-7c1e.html", "there.html", "行程地图.html", "shot.png", "two words.html"] {
            assert!(takes(&folder, &at(name)), "{name}");
        }
        std::fs::create_dir(at("below")).unwrap();
        std::fs::write(lab.0.join("outside.txt"), "theirs").unwrap();
        std::os::unix::fs::symlink(lab.0.join("outside.txt"), at("link.html")).unwrap();
        std::os::unix::fs::symlink(lab.0.join("nowhere.txt"), at("dangling.html")).unwrap();
        std::fs::hard_link(lab.0.join("outside.txt"), at("other-name.html")).unwrap();
        for name in ["", ".", "..", "below", "below/a.html", "../a.html", "below/../a.html", "../../outside.txt", ".hidden.html", "a\n.html", "link.html", "dangling.html", "other-name.html"] {
            assert!(!takes(&folder, &at(name)), "{name:?}");
        }
        for path in ["new.html", "./new.html", "/", ""] {
            assert!(!takes(&folder, Path::new(path)), "{path:?}");
        }
        assert!(!takes(&folder, &lab.0.join("visuals/claude-other/a.html")));
    }

    fn asked(file: &str) -> Asked {
        Asked { file: file.into(), have: None, rest: None }
    }

    /// What a client is told of `asked`, of a page of [`SESSION`].
    fn answer(lab: &Lab, asked: &Asked) -> J {
        told(std::slice::from_ref(&lab.0), Some(&format!("claude-{SESSION}")), None::<&[u8]>, asked)
    }

    #[test]
    fn a_page_is_read_where_its_conversation_has_it_and_never_through_a_link() {
        let lab = lab("read");
        let folder = made(&lab.0, "claude", SESSION).unwrap();
        let at = |name: &str| folder.join(name);
        for (name, bytes) in [("a.html", "<p>ş</p>".as_bytes()), ("行程地图.html", b"<p>1</p>"), ("zero.html", b"<p>\0</p>"), ("latin.html", b"<p>\xfc</p>"), ("other.html", b"<p>2</p>"), ("notes.txt", b"<p>3</p>"), (".hidden.html", b"<p>4</p>")] {
            std::fs::write(at(name), bytes).unwrap();
        }
        std::fs::write(lab.0.join("secret.html"), "secret").unwrap();
        std::os::unix::fs::symlink(lab.0.join("secret.html"), at("link.html")).unwrap();
        std::os::unix::fs::symlink(lab.0.join("nowhere.html"), at("dangling.html")).unwrap();
        std::fs::hard_link(at("other.html"), at("another.html")).unwrap();
        std::fs::create_dir(at("folder.html")).unwrap();
        for (name, size) in [("most.html", LONGEST), ("large.html", LONGEST + 1)] {
            std::fs::write(at(name), vec![b' '; size as usize]).unwrap();
        }
        for (name, why) in [("a.html", None), ("行程地图.html", None), ("most.html", None), ("gone.html", Some("gone")), ("large.html", Some("large")), ("zero.html", Some("not-text")), ("latin.html", Some("not-text")), ("folder.html", Some("not-text")), ("link.html", Some("outside")), ("dangling.html", Some("outside")), ("another.html", Some("outside")), ("../a.html", Some("outside")), ("/etc/hosts", Some("outside")), ("notes.txt", Some("outside")), (".hidden.html", Some("outside")), ("", Some("outside"))] {
            let answer = answer(&lab, &asked(name));
            assert_eq!((answer.str("file"), answer.str("why")), (Some(name), why), "{name}");
            assert_eq!((answer.str("html").is_some(), answer.str("stamp").is_some()), (why.is_none(), why.is_none()), "{name}");
        }
        let there = answer(&lab, &asked("a.html"));
        assert!(there.str("html").unwrap().ends_with("<p>ş</p>") && !there.flag("sealed"), "{}", there.text());
        assert_eq!(there.str("path"), at("a.html").to_str());
        // Its own folder led elsewhere, or that of all pages.
        for linked in [folder.clone(), lab.0.join(FOLDER)] {
            let aside = lab.0.join("aside");
            std::fs::rename(&linked, &aside).unwrap();
            std::os::unix::fs::symlink(&aside, &linked).unwrap();
            assert_eq!(answer(&lab, &asked("a.html")).str("why"), Some("outside"), "{}", linked.display());
            std::fs::remove_file(&linked).unwrap();
            assert_eq!(answer(&lab, &asked("a.html")).str("why"), Some("gone"));
            std::fs::rename(&aside, &linked).unwrap();
        }
        assert!(answer(&lab, &asked("a.html")).str("html").is_some());
    }

    #[test]
    fn who_has_a_page_is_told_so_until_it_or_a_picture_of_it_changed() {
        let lab = lab("same");
        let folder = made(&lab.0, "claude", SESSION).unwrap();
        std::fs::write(folder.join("a.html"), "\u{feff}<img src=shot.png>").unwrap();
        let mut have: Option<String> = None;
        let mut again = |changed: bool| {
            let answer = answer(&lab, &Asked { have: have.clone(), ..asked("a.html") });
            assert_eq!((answer.flag("same"), answer.str("html").is_some()), (!changed, changed), "{}", answer.text());
            let stamp = answer.str("stamp").unwrap().to_owned();
            assert!(stamp.len() == 32 && stamp.bytes().all(|b| b.is_ascii_hexdigit()) && (have.as_deref() != Some(&stamp)) == changed);
            have = Some(stamp);
            answer
        };
        let first = again(true);
        assert!(first.flag("sealed") && !first.flag("runs"), "{}", first.text());
        again(false);
        std::fs::write(folder.join("shot.png"), "GIF89a\x01\0\x01\0").unwrap();
        assert!(again(true).str("html").unwrap().ends_with("<img src=data:image/gif;base64,R0lGODlhAQABAA==>"));
        again(false);
        // Whether a script runs in it is told with it, for who draws it.
        for (page, runs) in [("<p>1</p>", false), ("<p>1</p><script>1</script>", true)] {
            std::fs::write(folder.join("a.html"), page).unwrap();
            let there = again(true);
            assert!(!there.flag("sealed") && there.get("runs").is_some() && there.flag("runs") == runs, "{}", there.text());
            again(false);
        }
    }

    #[test]
    fn a_long_page_goes_in_parts_that_make_the_same_and_begins_anew_where_it_changed() {
        let lab = lab("parts");
        let folder = made(&lab.0, "claude", SESSION).unwrap();
        let page = format!("<p>{}</p>", "ğ🌙\"".repeat(60_000));
        std::fs::write(folder.join("long.html"), &page).unwrap();
        let rest = |of: &J, file: &str| Asked { rest: Some((of.str("stamp").unwrap().to_owned(), of.num("next").unwrap() as usize)), ..asked(file) };
        let first = answer(&lab, &asked("long.html"));
        let whole = first.num("of").unwrap() as usize;
        let (mut all, mut last) = (first.str("html").unwrap().to_owned(), first.clone());
        while last.get("next").is_some() {
            assert!(last.text().len() < 4 << 20 && last.str("html").unwrap().len() <= PART);
            let next = answer(&lab, &rest(&last, "long.html"));
            assert_eq!((next.num("from"), next.str("stamp")), (last.num("next"), first.str("stamp")));
            all.push_str(next.str("html").unwrap());
            last = next;
        }
        assert!(all.len() == whole && all.ends_with(&page) && all.starts_with("<!doctype html>"));
        // Kept for the rest or not, it is the same.
        *GOING.lock().unwrap() = None;
        assert_eq!(answer(&lab, &rest(&first, "long.html")).text(), {
            answer(&lab, &asked("long.html"));
            answer(&lab, &rest(&first, "long.html")).text()
        });
        // It is another meanwhile: the beginning of that one comes.
        *GOING.lock().unwrap() = None;
        std::fs::write(folder.join("long.html"), format!("{page}!")).unwrap();
        let other = answer(&lab, &rest(&first, "long.html"));
        assert!(other.str("stamp") != first.str("stamp") && other.get("from").is_none() && other.str("html").unwrap().starts_with("<!doctype html>"), "{:?}", other.str("stamp"));
        *GOING.lock().unwrap() = None;
    }

    #[test]
    fn a_conversation_that_went_on_as_a_copy_finds_the_pages_of_before() {
        let lab = lab("before");
        for (session, page) in [("first", "<p>first</p>"), ("second", "<p>second</p>"), (SESSION, "<p>own</p>")] {
            std::fs::write(made(&lab.0, "claude", session).unwrap().join("map.html"), page).unwrap();
        }
        std::fs::remove_file(made(&lab.0, "claude", SESSION).unwrap().join("map.html")).unwrap();
        let shows = |record: &str, of: Option<&str>| {
            let answer = told(std::slice::from_ref(&lab.0), of, Some(record.as_bytes()), &asked("map.html"));
            answer.str("html").map_or_else(|| answer.str("why").unwrap().to_owned(), |html| html.rsplit_once("<p>").unwrap().1.trim_end_matches("</p>").to_owned())
        };
        let own = format!("claude-{SESSION}");
        let step = |of: &str, file: &str| format!("{{\"id\":\"s\",\"kind\":\"step\",\"verb\":\"edit\",\"what\":\"~/.local/state/moonship/visuals/{of}/{file}\"}}\n");
        let first = step("claude-first", "map.html");
        for (record, wanted) in [
            (first.clone(), "first"),
            // The last it was written to, and one that is there.
            (format!("{first}{}", step("claude-second", "map.html")), "second"),
            (format!("{first}{}", step("claude-gone", "map.html")), "first"),
            // Said, not only written.
            ("{\"text\":\"I wrote /tmp/orbit/visuals/claude-second/map.html, and\"}".into(), "second"),
            // Another page, and what only looks like the way to one.
            (step("claude-first", "map.html.html"), "gone"),
            (step("claude-first/map.html/..", "x.html"), "gone"),
            (step("../claude-first", "map.html"), "gone"),
            (String::new(), "gone"),
        ] {
            assert_eq!(shows(&record, Some(&own)), wanted, "{record}");
            assert_eq!(shows(&record, None), wanted, "{record}");
        }
        // Its own comes first, whatever was said.
        std::fs::write(made(&lab.0, "claude", SESSION).unwrap().join("map.html"), "<p>own</p>").unwrap();
        assert_eq!(shows(&first, Some(&own)), "own");
    }

    #[test]
    fn pages_go_a_month_after_somebody_saw_them_last_where_their_conversation_is_no_more() {
        let lab = lab("sweep");
        let ago = |days: u64| SystemTime::now() - Duration::from_secs(days * 86_400);
        let all = [("claude", "kept", 31), ("claude", "gone", 31), ("claude", "young", 29), ("codex", "gone", 31), ("orbit", "gone", 31)];
        for (agent, session, days) in all {
            let folder = made(&lab.0, agent, session).unwrap();
            std::fs::write(folder.join("a.html"), "<p>1</p>").unwrap();
            File::open(folder).unwrap().set_modified(ago(days)).unwrap();
        }
        std::fs::create_dir(lab.0.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(lab.0.join("elsewhere"), lab.0.join("visuals/claude-linked")).unwrap();
        let sweep = || {
            sweep_in(&lab.0, |agent, session| Some((agent, session) == ("claude", "kept")));
            all.map(|(agent, session, _)| lab.0.join(format!("visuals/{agent}-{session}")).exists())
        };
        assert_eq!(sweep(), [true, false, true, false, true]);
        assert!(lab.0.join("elsewhere").exists());
        // Whether one is kept is asked once a month, not every day.
        assert!(std::fs::metadata(lab.0.join("visuals/claude-kept")).unwrap().modified().unwrap() > ago(1));
        // Looked at, it stays for as long again.
        let young = made(&lab.0, "claude", "young").unwrap();
        assert!(read(&lab.0, "claude-young", "a.html").is_ok());
        assert!(std::fs::metadata(&young).unwrap().modified().unwrap() > ago(1));
    }

    #[test]
    fn pages_stay_as_long_as_a_chat_here_or_a_copy_has_to_do_with_their_conversation() {
        let lab = lab("named");
        let (chats, theirs) = (lab.0.join("chats"), lab.0.join("projects"));
        for folder in [&chats, &theirs] {
            std::fs::create_dir(folder).unwrap();
        }
        // A chat Moonship keeps, whose agent went on with another session
        // since, and showed a page of what it is a copy of.
        let step = "{\"id\":\"s\",\"kind\":\"step\",\"at\":1,\"what\":\"~/.local/state/moonship/visuals/claude-before/map.html\"}\n";
        std::fs::write(chats.join("0123456789abcdef0123456789abcdef.jsonl"), format!("{{\"agent\":\"claude\",\"folder\":\"/orbit\",\"session\":\"first\"}}\n{{\"id\":\"u\",\"kind\":\"user\",\"at\":1,\"text\":\"Draw it\"}}\n{{\"session\":\"second\"}}\n{step}")).unwrap();
        std::fs::write(chats.join("fedcba9876543210fedcba9876543210.jsonl"), "{\"agent\":\"codex\",\"folder\":\"/orbit\",\"session\":\"first\"}\n").unwrap();
        std::fs::write(chats.join("notes.txt"), "/visuals/claude-noted/a.html").unwrap();
        // One of Claude Code's own, begun as a copy of one it let go of.
        let record = theirs.join("copy.jsonl");
        std::fs::write(&record, "{\"input\":{\"file_path\":\"/home/ada/.local/state/moonship/visuals/claude-copied/map.html\"}}\n{\"text\":\"/visuals/../x and /visuals/claude-cut").unwrap();
        let mut all: Vec<String> = named(&[chats, lab.0.join("nowhere")], &[record, theirs.join("gone.jsonl")]).unwrap().into_iter().collect();
        all.sort();
        assert_eq!(all, ["claude-before", "claude-copied", "claude-first", "claude-second", "codex-first"]);
    }

    /// Its files as Claude Code gets them, tried by a stand-in for it that
    /// node runs. Nothing is tried where this computer has no node.
    #[test]
    fn the_mod_names_the_folder_asks_nobody_for_a_page_and_says_in_the_terminal_where_it_is() {
        const HERE: &str = env!("CARGO_MANIFEST_DIR");
        let node = std::process::Command::new("node").args(["tests/chat/claude-visuals.mjs", "extensions/claude", "tests/markdown/pages.json"]).current_dir(HERE).output();
        match node {
            Ok(tried) => assert!(tried.status.success(), "{}", String::from_utf8_lossy(&tried.stderr)),
            Err(_) => eprintln!("skipped: node is not here to run the mod"),
        }
    }
}

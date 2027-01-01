//! The record of an agent asleep: all it takes to open its conversation again
//! as it was, in its Terminal. It lies in a file of its own beside what comes
//! back after a reboot, with the last screen of the Terminal and the whole
//! conversation under the same name. A Core of before reads none of them and
//! takes its tabs as ever: the layout says nothing of who sleeps.
//!
//! A record is written before the agent's program ends and goes once the
//! agent is back in its conversation, so that whatever ends in between, a
//! Core, a Keeper or the computer, the way back is there. All of them are put
//! on the disk itself a moment after they were written, as the layout is: also
//! a power cut leaves the agent asleep.
use crate::agents::Agent;
use crate::chat::js::J;
use crate::restore::{self, Owner};
use crate::sys::{self, Pid};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Sleeper {
    /// The Keeper whose Terminal it sleeps in, and which that is.
    pub owner: Owner,
    pub terminal: u32,
    /// What its files are named by.
    pub key: String,
    /// Since which second it sleeps.
    pub since: u64,
    pub agent: Agent,
    /// What it said last, and what its conversation is called where only its
    /// files say so.
    pub said: String,
    pub called: String,
    pub session: String,
    /// What opens its conversation again, by the names Moonship trusts, and
    /// the words it was started with that go with that.
    pub command: Vec<String>,
    pub words: Vec<String>,
    /// Where it worked, which its conversation is found by.
    pub folder: String,
    /// The variables that say where it keeps its own, each as it had it: with
    /// a value, or not at all.
    pub home: Vec<(String, Option<String>)>,
    /// Whether it was typed to a shell, which goes on after it.
    pub typed: bool,
    /// Whether a chat could show its conversation.
    pub followed: bool,
    /// Whether its conversation was found among those its agent keeps: one
    /// that is not found there any more is gone.
    pub there: bool,
    /// Whether it had stopped with an error, and since which second it was
    /// quiet: 0 where nobody knows.
    pub failed: bool,
    pub quiet: u64,
    /// The columns and rows of its last screen, as it is kept.
    pub size: (u16, u16),
    /// The programs that ended with it, each with when it started, until they
    /// are gone.
    pub programs: Vec<(Pid, u64)>,
    pub state: State,
}

/// How far a sleeper is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum State {
    Asleep,
    /// To be woken: once its old programs are gone, and its turn comes.
    Called,
    /// Its program was started and has written nothing.
    Started,
    /// Its program has the Terminal again, and is not yet known to be back in
    /// the conversation.
    Drawn,
    /// It sleeps on: why.
    NotWoken(String),
}

impl State {
    fn word(&self) -> &'static str {
        match self {
            State::Asleep => "asleep",
            State::Called => "called",
            State::Started => "started",
            State::Drawn => "drawn",
            State::NotWoken(_) => "not-woken",
        }
    }
}

/// The endings of a sleeper's files: its record, the last screen of its
/// Terminal, and its conversation.
pub(super) const RECORD: &str = "sleeper";
const SCREEN: &str = "screen";
const CONVERSATION: &str = "json";

/// The largest record read.
pub(super) const LARGEST: u64 = 1 << 20;

/// How old a file without a record is before it goes: a conversation is kept
/// a moment before its agent's record is written.
const UNNAMED: Duration = Duration::from_secs(600);

/// Where the files of the agents asleep are.
pub(super) fn folder() -> Option<PathBuf> {
    restore::path().map(|path| path.with_file_name("asleep"))
}

/// A name for the files of one that falls asleep now, in the folder of all,
/// which is there then: it is the person's alone.
pub(super) fn key() -> Option<String> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder()?).ok()?;
    new_key()
}

/// Such a name for one whose files may have no room yet.
pub(super) fn new_key() -> Option<String> {
    let mut bytes = [0; 8];
    sys::random(&mut bytes).ok()?;
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn is_key(key: &str) -> bool {
    key.len() == 16 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// One of the files of the sleeper `key`.
fn file(key: &str, ending: &str) -> Option<PathBuf> {
    is_key(key).then(|| Some(folder()?.join(format!("{key}.{ending}")))).flatten()
}

/// Where the conversation of one is kept, by its name.
pub(super) fn conversation(key: &str) -> Option<PathBuf> {
    file(key, CONVERSATION)
}

impl Sleeper {
    fn file(&self, ending: &str) -> Option<PathBuf> {
        file(&self.key, ending)
    }

    /// By what it is woken where it was.
    pub fn again(&self) -> super::sleep::Again {
        super::sleep::Again { folder: self.folder.clone(), command: self.command.clone(), words: self.words.clone(), there: self.there }
    }

    /// The folder its agent keeps its own in, by the variables it had.
    pub fn keeps(&self) -> Option<PathBuf> {
        let home: Vec<(&str, Option<&str>)> = self.home.iter().map(|(name, value)| (name.as_str(), value.as_deref())).collect();
        crate::asleep::folder(self.agent, &home)
    }

    /// Where its whole conversation is, if it could be kept.
    pub fn conversation(&self) -> Option<PathBuf> {
        conversation(&self.key)
    }

    /// Whether it sleeps for all a person sees: until its program has the
    /// Terminal again.
    pub fn sleeps(&self) -> bool {
        self.state != State::Drawn
    }

    pub fn wakes(&self) -> bool {
        matches!(self.state, State::Called | State::Started)
    }

    /// Whether it is to be awake, and is not known to be in its conversation.
    pub fn on_its_way(&self) -> bool {
        self.wakes() || self.state == State::Drawn
    }

    /// Writes the record as it is now.
    pub fn write(&self) -> std::io::Result<()> {
        restore::write(&self.file(RECORD).ok_or(std::io::ErrorKind::NotFound)?, self.json().text().as_bytes())
    }

    /// Keeps the last screen of its Terminal, in the form the Keeper keeps
    /// one in.
    pub fn keep_screen(&self, screen: &[u8]) -> std::io::Result<()> {
        restore::write(&self.file(SCREEN).ok_or(std::io::ErrorKind::NotFound)?, screen)
    }

    /// That screen; empty where it is gone.
    pub fn screen(&self) -> Vec<u8> {
        self.file(SCREEN).and_then(|path| std::fs::read(path).ok()).unwrap_or_default()
    }

    /// Its files go, the record first: what is left of the others is no
    /// sleeper's.
    pub fn forget(&self) {
        for path in [RECORD, SCREEN, CONVERSATION].into_iter().filter_map(|ending| self.file(ending)) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Those of its programs that are not gone. One that ended and was not
    /// taken note of by the one that started it is not: its number is still
    /// its own.
    pub fn left(&mut self) -> &[(Pid, u64)] {
        self.programs.retain(|&(pid, started)| sys::signal_process(pid, 0).is_ok() && sys::process(pid).is_none_or(|process| process.started == started));
        &self.programs
    }

    fn json(&self) -> J {
        let words = |words: &[String]| words.iter().map(J::from).collect::<Vec<_>>();
        let pair = |(pid, started): &(Pid, u64)| J::Arr(vec![J::from(f64::from(*pid)), J::from(*started)]);
        let home = self.home.iter().map(|(name, value)| J::Arr(vec![J::from(name), value.as_ref().map_or(J::Null, J::from)]));
        let told = J::obj()
            .with("version", 1u64)
            .with("keeper", pair(&(self.owner.0 as Pid, self.owner.1)))
            .with("terminal", u64::from(self.terminal))
            .with("key", &self.key)
            .with("since", self.since)
            .with("agent", self.agent.name())
            .with("said", &self.said)
            .with("called", &self.called)
            .with("session", &self.session)
            .with("command", words(&self.command))
            .with("words", words(&self.words))
            .with("folder", &self.folder)
            .with("home", home.collect::<Vec<_>>())
            .with("typed", self.typed)
            .with("followed", self.followed)
            .with("there", self.there)
            .with("failed", self.failed)
            .with("quiet", self.quiet)
            .with("size", vec![J::from(f64::from(self.size.0)), J::from(f64::from(self.size.1))])
            .with("programs", self.programs.iter().map(pair).collect::<Vec<_>>())
            .with("state", self.state.word());
        if let State::NotWoken(why) = &self.state { told.with("why", why) } else { told }
    }

    /// What a record tells: none that names no agent, no conversation or no
    /// command Moonship trusts, as anything may have written it.
    pub(super) fn read(text: &str) -> Option<Sleeper> {
        let told = J::parse(text)?;
        let number = |name: &str| told.num(name).map(|n| n as u64);
        let text = |name: &str| told.str(name).unwrap_or_default().to_owned();
        let words = |name: &str| told.arr(name).iter().filter_map(|word| word.as_str().map(str::to_owned)).collect::<Vec<_>>();
        let pair = |pair: &J| match pair.as_arr() {
            [pid, started] => Some((pid.as_num()? as Pid, started.as_num()? as u64)),
            _ => None,
        };
        let side = |side: &J| side.as_num().filter(|side| (1.0..=9999.0).contains(side)).map(|side| side as u16);
        let home = told.arr("home").iter().filter_map(|one| match one.as_arr() {
            [name, value] => Some((name.as_str()?.to_owned(), value.as_str().map(str::to_owned))),
            _ => None,
        });
        let state = match told.str("state")? {
            "called" => State::Called,
            "started" => State::Started,
            "drawn" => State::Drawn,
            "not-woken" => State::NotWoken(text("why")),
            _ => State::Asleep,
        };
        let keeper = pair(told.get("keeper")?)?;
        Some(Sleeper {
            owner: (keeper.0 as u32, keeper.1),
            terminal: number("terminal")? as u32,
            key: told.str("key").filter(|key| is_key(key))?.to_owned(),
            since: number("since").unwrap_or_default(),
            agent: Agent::offered(told.str("agent")?)?,
            said: text("said"),
            called: text("called"),
            session: told.str("session")?.to_owned(),
            command: crate::resume::trusted(&words("command"))?,
            words: words("words"),
            folder: told.str("folder").filter(|folder| folder.starts_with('/'))?.to_owned(),
            home: home.collect(),
            typed: told.flag("typed"),
            followed: told.flag("followed"),
            there: told.flag("there"),
            failed: told.flag("failed"),
            quiet: number("quiet").unwrap_or_default(),
            size: match told.arr("size") {
                [cols, rows] => (side(cols)?, side(rows)?),
                _ => return None,
            },
            programs: told.arr("programs").iter().filter_map(pair).filter(|(pid, _)| *pid > 1).collect(),
            state,
        })
    }
}

/// Every record there is that reads.
pub(super) fn all() -> Vec<Sleeper> {
    records().filter_map(|path| of(&path)).collect()
}

/// Whether the system does not hand out one of them now: nothing is known of
/// whom it is.
pub(super) fn unread() -> bool {
    let shut = |e: &std::io::Error| e.kind() != std::io::ErrorKind::NotFound;
    folder().is_some_and(|folder| std::fs::read_dir(folder).is_err_and(|e| shut(&e))) || records().any(|path| sys::open_regular(&path).is_err_and(|e| shut(&e)))
}

fn records() -> impl Iterator<Item = PathBuf> {
    let files = folder().and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten().map(|file| file.path());
    files.filter(|path| ending(path) == Some(RECORD))
}

/// What the record at `path` tells, if it is one of that name.
fn of(path: &Path) -> Option<Sleeper> {
    Sleeper::read(&sys::small_text(path, LARGEST)?).filter(|told| told.file(RECORD).as_deref() == Some(path))
}

/// The variables that say where an agent keeps its own, each as it had it, by
/// the file its conversation is kept in while it sleeps: none once it is back.
pub fn home_beside(conversation: &Path) -> Vec<(String, Option<String>)> {
    let record = sys::small_text(&conversation.with_extension(RECORD), LARGEST);
    record.and_then(|text| Sleeper::read(&text)).map(|sleeper| sleeper.home).unwrap_or_default()
}

fn ending(path: &Path) -> Option<&str> {
    path.extension()?.to_str()
}

/// What puts the files of the sleepers on the disk itself, each once however
/// often it is run: on a thread of its own, as a disk at work takes long. Until
/// then a power cut takes back what was written, or leaves nothing but its name.
pub(super) fn flusher() -> impl FnMut() + Send + 'static {
    let mut sure = None;
    move || match folder().map(|folder| flush(&folder, &mut sure)) {
        Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => eprintln!("moonship: what is kept of the agents asleep is not on the disk yet: {e}"),
        _ => {}
    }
}

/// The files that are on the disk for sure, each by its name, its number and
/// when it was written: what is written anew is another file.
type Sure = BTreeMap<PathBuf, (u64, i64, i64)>;

fn flush(folder: &Path, sure: &mut Option<Sure>) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let mut there = Sure::new();
    for path in std::fs::read_dir(folder)?.flatten().map(|file| file.path()) {
        // One that is still written, or gone since, is none.
        let kept = matches!(ending(&path), Some(RECORD | SCREEN | CONVERSATION));
        let Some(file) = kept.then(|| std::fs::File::open(&path).ok()).flatten() else { continue };
        let is = file.metadata()?;
        let is = (is.ino(), is.mtime(), is.mtime_nsec());
        if sure.as_ref().and_then(|sure| sure.get(&path)) != Some(&is) {
            file.sync_all()?;
        }
        there.insert(path, is);
    }
    // The names are the folder's.
    if sure.as_ref() != Some(&there) {
        std::fs::File::open(folder)?.sync_all()?;
    }
    *sure = Some(there);
    Ok(())
}

/// Removes the files that belong to no sleeper: of a Keeper that is gone and
/// whose Terminals wait for nobody, as `waits` tells, and what never had a
/// record. One that does not read now, or that a later version wrote, is not
/// for this one to take away.
pub(super) fn clear(waits: impl Fn(&Sleeper) -> bool) {
    let mut kept = Vec::new();
    for path in records() {
        match of(&path) {
            Some(sleeper) if !waits(&sleeper) => sleeper.forget(),
            _ => kept.extend(path.file_stem().and_then(|key| key.to_str()).map(str::to_owned)),
        }
    }
    let files = folder().and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten();
    for file in files {
        let path = file.path();
        let named = path.file_name().and_then(|name| name.to_str()).is_some_and(|name| kept.iter().any(|key| name.starts_with(key.as_str())));
        let old = || file.metadata().and_then(|meta| meta.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > UNNAMED));
        if !named && old() {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one() -> Sleeper {
        let session = "0a1b2c3d-1111-4222-8333-444455556666";
        Sleeper {
            owner: (4242, 1_790_000_000_123_456),
            terminal: 7,
            key: "0123456789abcdef".into(),
            since: 1_790_000_000,
            agent: Agent::Claude,
            said: "The tests pass: 12 of “12”.\nNothing is left.".into(),
            called: String::new(),
            session: session.into(),
            command: ["claude", "--resume", session].map(str::to_owned).to_vec(),
            words: vec!["--add-dir".into(), "/w/a b".into(), "--append-system-prompt".into(), "Say 'yes'\nor \"no\".".into()],
            folder: "/w/orbit".into(),
            home: vec![("CLAUDE_CONFIG_DIR".into(), Some("/h/work".into())), ("HOME".into(), None)],
            typed: true,
            followed: true,
            there: true,
            failed: false,
            quiet: 1_789_999_000,
            size: (120, 40),
            programs: vec![(4300, 1_790_000_000_200_000), (4301, 7)],
            state: State::Asleep,
        }
    }

    #[test]
    fn a_record_reads_as_it_was_written() {
        for state in [State::Asleep, State::Called, State::Started, State::Drawn, State::NotWoken("Its folder is no longer there.".into())] {
            let sleeper = Sleeper { state, ..one() };
            assert_eq!(Sleeper::read(&sleeper.json().text()), Some(sleeper));
        }
    }

    /// As 0.40.0 wrote it.
    #[test]
    fn an_agent_that_sleeps_since_0_40_reads_and_is_written_as_it_was() {
        let file = r#"{"version":1,"keeper":[42,123],"terminal":7,"key":"0123456789abcdef","since":99,"agent":"claude","said":"Done","called":"","session":"0a1b2c3d-1111-4222-8333-444455556666","command":["claude","--resume","0a1b2c3d-1111-4222-8333-444455556666"],"words":[],"folder":"/work/app","home":[["HOME",null]],"typed":true,"followed":false,"there":false,"failed":false,"quiet":88,"size":[80,24],"programs":[],"state":"asleep"}"#;
        let sleeper = Sleeper::read(file).unwrap();
        assert_eq!((sleeper.owner, &sleeper.command[2]), ((42, 123), &sleeper.session));
        assert_eq!(sleeper.json().text(), file);
    }

    #[test]
    fn a_record_makes_moonship_run_nothing_it_does_not_trust() {
        let with = |from: &str, to: &str| Sleeper::read(&one().json().text().replace(from, to));
        assert!(with("", "").is_some());
        assert_eq!(with(r#""claude","--resume""#, r#""/tmp/claude","--resume""#).map(|told| told.command[0].clone()), Some("claude".into()));
        assert_eq!(with(r#""claude","--resume""#, r#""/bin/sh","-c""#), None);
        assert_eq!(with("0123456789abcdef", "../../../../up"), None);
        assert_eq!(with(r#""folder":"/w/orbit""#, r#""folder":"orbit""#), None);
        assert_eq!(with(r#""size":[120,40]"#, r#""size":[0,40]"#), None);
        assert_eq!(Sleeper::read("{"), None);
    }
}

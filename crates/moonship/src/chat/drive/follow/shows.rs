//! Another conversation in Claude Code's own program, asked for from the
//! chat that reads its Terminal ([`Driver::open`]): what came before a
//! message, that undone, or a new one. Before a message is a copy of the
//! conversation up to there ([`super::super::claude::cut`]), which the same
//! program opens, by Moonship's mod or by `/resume`; the old one stays as it
//! is, and Undo opens it again. The sign that it did is the session Claude
//! Code writes down for its process.
use super::line::Line;
use super::typed::Command;
use super::way::Way;
use super::*;
use crate::chat::drive::alone::{Errand, Went, unmet};
use crate::chat::drive::claude::{cut, transcript_of, uuid_of};
use crate::chat::drive::open::{self, Open, Refusal};
use crate::chat::drive::transcript::Ended;
use crate::chat::holds::{self, Homes};
use std::collections::HashSet;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// How long Claude Code has to show it, the copy made: less than whoever
/// asked waits ([`open::MOST`]).
const SHOWS_IT: Duration = Duration::from_secs(9);
/// How often its session is looked at.
const LOOK: Duration = Duration::from_millis(20);
/// How long after it showed it the Core may tell the one before: the hook
/// that tells it comes a moment later, and a slow one later still.
const TOLD: Duration = Duration::from_secs(5);
/// How long after it opened a conversation what it says of work may be of
/// that alone: for some hundredths of a second it does, on a busy computer for
/// longer, and the Core is asked four times a second.
const OPENS: Duration = Duration::from_secs(2);

const NAME: &str = "Claude Code";

#[derive(Debug, Clone, Copy, PartialEq)]
enum What {
    Back,
    Undo,
    New,
}

impl What {
    /// Why it is not shown, where nobody can say more.
    fn not(self) -> Refusal {
        match self {
            What::Back => open::not_back(NAME),
            What::Undo => open::not_undone(NAME),
            What::New => open::in_the_terminal(),
        }
    }
}

#[derive(Debug)]
enum Goes {
    /// The copy is being written: where, or none where nothing came before.
    Copies(Receiver<std::io::Result<Option<PathBuf>>>),
    /// Claude Code is asked for it.
    Asks(Way),
    /// It was, and may still be opening it.
    Opens,
}

/// A copy's file, and its length as it was made.
pub(super) type Copied = (PathBuf, u64);

/// A copy that Claude Code was asked for and did not show in time. It may
/// show it yet, as with a slow hook of the person's, and what is said there
/// then goes on after what is in the file.
#[derive(Debug)]
pub(super) struct Late {
    /// Its conversation, and the one shown as it was given up.
    session: String,
    over: String,
    copy: Copied,
}

/// The conversation that is to be shown.
#[derive(Debug)]
pub(super) struct Going {
    what: What,
    /// Its id: none for a new one, which Claude Code names.
    to: Option<String>,
    /// The copy that was made for it, and how long it is.
    copy: Option<Copied>,
    goes: Goes,
    at: Instant,
    until: Instant,
}

impl Going {
    pub(super) fn wake(&self) -> Instant {
        match &self.goes {
            Goes::Asks(way) => way.wake(),
            _ => self.at,
        }
    }

    fn asks(&mut self, line: &Line, own: &[J], now: Instant) {
        let (what, keys) = match &self.to {
            Some(session) => (J::obj().with("do", "show").with("id", session.as_str()), Command::resume(session, own)),
            None => (J::obj().with("do", "show"), Command::clear(own)),
        };
        let keys = keys.map(|keys| Box::new(keys) as Box<dyn Errand>);
        self.goes = Way::new(line, what, keys, now).map_or(Goes::Opens, Goes::Asks);
    }
}

/// The conversation that was opened from here, until the Core tells of it.
#[derive(Debug)]
pub(super) struct Opened {
    /// What the Core told as it was opened.
    said: String,
    /// Once it told the right one: until when it may still tell another
    /// that was opened on the way.
    settled: Option<Instant>,
}

impl Follow {
    /// Why Claude Code cannot be asked for `what` now, as far as that is
    /// known at once: by its version, its Status, its records and its screen.
    pub(super) fn may_show(&mut self, what: &Open) -> Result<(), Refusal> {
        if let Some(never) = self.never_back().filter(|_| *what != Open::New) {
            return Err(never);
        }
        match self.told.status.as_str() {
            "blocked" => return Err(open::asks()),
            "working" => return Err(open::works()),
            _ if self.going.is_some() => return Err(open::CHANGES.into()),
            _ if !self.out.is_empty() => return Err(open::works()),
            _ => {}
        }
        match what {
            Open::Before { message, .. } => self.record_and_file(message).map(|_| ())?,
            Open::Again { session } if transcript_of(self.told.pid, session).is_none() => return Err(open::not_undone(NAME)),
            _ => {}
        }
        // Behind another program, or stopped in a shell: what the screen
        // shows is not its own.
        let pid = self.told.pid;
        match self.watch.front(|told| told.pid == pid) {
            Wrote::Yes => {}
            other => return Err(unmet(other)),
        }
        let look = |this: &Self| this.screen().map(|screen| prompt::prompt(&screen));
        let mut shown = look(self);
        if matches!(shown, Ok(None)) {
            // It may just be drawing its prompt.
            std::thread::sleep(SEEN);
            shown = look(self);
        }
        match self.once_open(shown, look) {
            // Its command has no other way in than over them. The mod leaves
            // them where they are.
            Ok(Some(prompt)) if prompt.stays() && !self.line.can("show") => Err(open::unsent()),
            Ok(Some(prompt)) if prompt.works => Err(open::works()),
            Ok(None) => Err(open::asks()),
            _ => Ok(()),
        }
    }

    /// What it shows after `shown`, by `look`, once it no longer draws itself
    /// at work for having just opened a conversation. As soon as a turn is in
    /// the record it is at work.
    fn once_open<E>(&mut self, mut shown: Result<Option<prompt::Prompt>, E>, look: impl Fn(&Self) -> Result<Option<prompt::Prompt>, E>) -> Result<Option<prompt::Prompt>, E> {
        while matches!(&shown, Ok(Some(prompt)) if prompt.works) && self.only_opens() {
            std::thread::sleep(LOOK);
            self.grow();
            shown = look(self);
        }
        shown
    }

    /// The record Claude Code made of `message`, and the file it is in.
    fn record_and_file(&self, message: &J) -> Result<(String, PathBuf), Refusal> {
        let record = self.reader.record_of(message.str("id").unwrap_or_default());
        let file = self.path.clone().or_else(|| transcript_of(self.told.pid, &self.told.session));
        record.zip(file).ok_or_else(|| open::not_back(NAME))
    }

    /// The commands and skills the person and the project have of their own,
    /// for the Claude Code in this Terminal.
    pub(super) fn own_commands(&self) -> Vec<J> {
        let homes = Homes { claude: crate::claude::home_of(self.told.pid), ..Homes::here() };
        holds::commands("claude", &self.told.folder, &homes)
    }

    /// Has Claude Code show `what`: over with one `Event::Opened`.
    pub(super) fn show(&mut self, what: Open) -> Result<(), Refusal> {
        let now = Instant::now();
        let mut going = Going { what: What::New, to: None, copy: None, goes: Goes::Opens, at: now, until: now + SHOWS_IT };
        match what {
            Open::Before { message, .. } => {
                let (record, file) = self.record_and_file(&message)?;
                let new = uuid_of(&crate::chat::journal::new_id()?);
                (going.what, going.to) = (What::Back, Some(new.clone()));
                let (tell, told) = channel();
                let copies = move || {
                    // Too late for whoever asked: it is nobody's.
                    if let Err(unheard) = tell.send(cut::before(&file, &record, &new))
                        && let Ok(Some(copy)) = unheard.0
                    {
                        let _ = std::fs::remove_file(copy);
                    }
                };
                std::thread::Builder::new().name("chat-copy".into()).spawn(copies).map_err(|_| open::not_back(NAME))?;
                going.goes = Goes::Copies(told);
            }
            Open::Again { session } => {
                (going.what, going.to) = (What::Undo, Some(session));
                going.asks(&self.line, &self.own_commands(), now);
            }
            Open::New => going.asks(&self.line, &self.own_commands(), now),
        }
        self.going = Some(going);
        Ok(())
    }

    /// What is to be shown, a step on.
    pub(super) fn showing(&mut self, now: Instant) {
        let Some(mut going) = self.going.take() else { return };
        if now < going.wake() {
            self.going = Some(going);
            return;
        }
        going.at = now + LOOK;
        let not = going.what.not();
        match &mut going.goes {
            Goes::Copies(told) => match told.try_recv() {
                Err(TryRecvError::Empty) if now < going.until => {}
                Ok(Ok(copy)) => {
                    // Asked for at the next turn: what is kept of the going
                    // back is on the disk by then.
                    match &copy {
                        Some(_) => self.events.push(Event::Copied(going.to.clone().unwrap_or_default())),
                        None => going.to = None,
                    }
                    going.copy = copy.map(|file| (file.clone(), std::fs::metadata(file).map_or(0, |meta| meta.len())));
                    going.asks(&self.line, &self.own_commands(), now);
                }
                _ => return self.stays(going, not, false),
            },
            Goes::Asks(way) => match way.tick(&mut self.watch, &mut self.line, self.told.pid, now) {
                Went::On | Went::Now => {}
                Went::Done | Went::Unsigned => going.goes = Goes::Opens,
                Went::Not(why) => return self.stays(going, why, false),
            },
            Goes::Opens => {}
        }
        if !matches!(going.goes, Goes::Copies(_)) {
            match self.shown_now() {
                Some(session) if session != self.told.session => {
                    return if going.to.as_ref().is_none_or(|to| *to == session) { self.shows(going, session) } else { self.stays(going, ELSEWHERE.into(), true) };
                }
                _ if now >= going.until => return self.stays(going, not, true),
                _ => {}
            }
        }
        self.going = Some(going);
    }

    /// What the mod said to what it was asked with number `n`, or that it
    /// went.
    pub(super) fn mod_showed(&mut self, answer: Option<(u64, &Result<J, String>)>, now: Instant) {
        let Some(Going { goes: Goes::Asks(way), .. }) = &mut self.going else { return };
        let went = match answer {
            Some((n, said)) => way.answered(&mut self.watch, n, said, now),
            None => way.gone(),
        };
        match went {
            None | Some(Went::On | Went::Now) => {}
            Some(Went::Not(why)) => {
                if let Some(going) = self.going.take() {
                    self.stays(going, why, false);
                }
            }
            // The session it writes down tells.
            Some(Went::Done | Went::Unsigned) => {
                if let Some(going) = &mut self.going
                    && let Goes::Asks(way) = std::mem::replace(&mut going.goes, Goes::Opens)
                {
                    way.signed(&mut self.watch);
                }
            }
        }
    }

    /// The conversation Claude Code has open, as it writes it down.
    fn shown_now(&self) -> Option<String> {
        crate::claude::session(self.told.pid).filter(|session| !session.left()).map(|session| session.id)
    }

    /// Claude Code shows it: read whole and in silence, so that what a client
    /// has of it already stays where it stands and only what came back is
    /// told, and what went. An item has the same id in both.
    fn shows(&mut self, going: Going, session: String) {
        if let Goes::Asks(way) = going.goes {
            way.signed(&mut self.watch);
        }
        self.grow();
        let known: HashSet<String> = self.reader.told().map(str::to_owned).collect();
        self.opened = Some(Opened { said: std::mem::replace(&mut self.told.session, session.clone()), settled: None });
        self.came = Some(Instant::now());
        self.begins();
        self.ended.clear();
        self.quiet = Some(Ended::default());
        self.grow();
        self.reader.finish("done");
        self.tell();
        let read = self.quiet.take().map(Ended::items).unwrap_or_default();
        // What was said after it was asked for is in the one before alone.
        if going.what != What::New && (going.to.is_none() || self.read > 0) {
            let here: HashSet<&str> = self.reader.told().collect();
            self.events.push(Event::Gone(known.iter().filter(|id| !here.contains(id.as_str())).cloned().collect()));
        }
        let back = |item: &J| item.str("id").is_none_or(|id| !known.contains(id));
        self.events.extend(read.into_iter().filter(back).map(Event::Set));
        self.events.push(Event::Session(session.clone()));
        self.events.push(Event::Opened(Ok(session)));
        // The copy that was left is nobody's where nothing was said in it.
        let left = std::mem::replace(&mut self.copied, going.copy);
        if let Some((file, size)) = left.filter(|_| going.what == What::Undo)
            && untouched(&file, size)
        {
            let _ = std::fs::remove_file(file);
        }
        self.chosen.again();
        self.measured_anew();
        self.opening_is_no_work();
        self.tell_state();
    }

    /// It shows what it showed before, for `why`. The copy goes, unless
    /// Claude Code was `asked` for it and may open it yet.
    fn stays(&mut self, going: Going, why: Refusal, asked: bool) {
        if let Goes::Asks(way) = going.goes {
            way.signed(&mut self.watch);
        }
        match (going.copy, going.to) {
            (Some(copy), Some(session)) if asked => {
                let over = self.shown_now().unwrap_or_else(|| self.told.session.clone());
                self.late.push(Late { session, over, copy });
            }
            (Some((copy, _)), _) => {
                let _ = std::fs::remove_file(copy);
            }
            _ => {}
        }
        self.events.push(Event::Opened(Err(why)));
    }

    /// The copies that were not shown in time: one that is by now is the one
    /// Undo leaves. Once Claude Code ended or shows another conversation it
    /// opens none of them any more, and each in which nothing was said goes.
    pub(super) fn late_copies(&mut self) {
        if self.late.is_empty() {
            return;
        }
        let shown = self.shown_now();
        if let Some(at) = self.late.iter().position(|late| Some(&late.session) == shown.as_ref()) {
            let came = self.late.remove(at);
            self.copied = Some(came.copy);
            // One asked for after it may be next.
            for late in &mut self.late {
                late.over.clone_from(&came.session);
            }
            return;
        }
        let ended = crate::sys::process(self.told.pid).is_none();
        for late in std::mem::take(&mut self.late) {
            if !ended && shown.as_ref().is_none_or(|session| *session == late.over) {
                self.late.push(late);
            } else if untouched(&late.copy.0, late.copy.1) {
                let _ = std::fs::remove_file(late.copy.0);
            }
        }
    }

    /// Nothing more is shown: the Terminal, or this program, ends.
    pub(super) fn none_shown(&mut self, why: &str) {
        if let Some(going) = self.going.take() {
            let asked = !matches!(going.goes, Goes::Copies(_));
            self.stays(going, why.into(), asked);
        }
        self.late_copies();
    }

    /// The conversation that is read, as the Core `told` it: the one opened
    /// from here, while the Core has yet to hear of it.
    pub(super) fn read_now(&mut self, told: &Told) -> String {
        let ours = &self.told.session;
        if self.going.is_some() {
            return ours.clone();
        }
        let Some(opened) = &mut self.opened else { return told.session.clone() };
        if told.session == *ours {
            opened.settled.get_or_insert_with(|| Instant::now() + TOLD);
            return told.session.clone();
        }
        let late = opened.settled.is_none_or(|until| Instant::now() < until);
        let theirs = opened.said == told.session;
        let holds = match self.shown_now() {
            Some(session) => session == self.told.session,
            None => theirs,
        };
        if late && holds {
            return self.told.session.clone();
        }
        self.opened = None;
        told.session.clone()
    }

    /// Whether work that it tells of is its opening of the conversation, and
    /// no turn: none is in the record, as one is however soon it began, and
    /// nothing is on its way there from here.
    fn only_opens(&self) -> bool {
        self.reader.turn().is_none() && self.out.is_empty() && self.came.is_some_and(|at| at.elapsed() < OPENS)
    }

    /// It does not work while it only opens a conversation: nobody could
    /// stop that, and what is asked right then would be refused for it. The
    /// record is read by now.
    pub(super) fn opening_is_no_work(&mut self) {
        if self.told.status == "working" && self.only_opens() {
            self.told.status = "idle".into();
        }
    }

    /// Why this Claude Code never goes back for a chat: its version is of
    /// before the first that does, or it runs in the background. There only
    /// the program that shows it knows which conversation it shows, and does
    /// not write it down.
    pub(super) fn never_back(&self) -> Option<Refusal> {
        const FIRST: &str = "2.1.336";
        if self.behind {
            return Some(open::in_the_terminal());
        }
        let first = crate::update::Version::parse(FIRST)?;
        // A record of before this process may be another version's.
        let wrote = || self.reader.version.as_deref().filter(|_| self.reader.last * 1000.0 >= self.began as f64).and_then(crate::update::Version::parse);
        self.version.or_else(wrote).filter(|version| *version < first).map(|_| open::older(NAME, FIRST))
    }
}

/// Whether nothing was said in the conversation in `file` since it was
/// `size` long: Claude Code writes down there what it is set to as well.
pub fn untouched(file: &std::path::Path, size: u64) -> bool {
    let Ok(mut file) = std::fs::File::open(file) else { return false };
    let mut since = String::new();
    if file.seek(SeekFrom::Start(size)).is_err() || file.read_to_string(&mut since).is_err() {
        return false;
    }
    since.lines().all(|line| J::parse(line).is_some_and(|row| !matches!(row.str("type"), Some("user" | "assistant" | "attachment"))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    fn told(session: &str) -> Told {
        Told { agent: "claude".into(), pid: i32::MAX, session: session.into(), ..Told::default() }
    }

    /// A reader of a Claude Code that is no process, and whose Core says
    /// nothing: what it is told is the test's.
    fn reader(session: &str) -> Follow {
        let (ours, _) = UnixStream::pair().unwrap();
        Follow::new(Watch::stand_in(7, ours, Instant::now()), told(session))
    }

    /// The hook that tells the Core which conversation Claude Code has comes
    /// a moment after one was opened from here, and one that was slow later
    /// still: neither has the one before read again.
    #[test]
    fn the_conversation_opened_from_here_is_read_while_the_core_tells_the_one_before() {
        let mut reader = reader("new");
        let opened = || Some(Opened { said: "old".into(), settled: None });
        reader.opened = opened();
        for said in ["old", "new", "old"] {
            assert_eq!(reader.read_now(&told(said)), "new", "the Core said {said}");
        }
        // Long after it is the person's, who opened it there again.
        reader.opened.as_mut().unwrap().settled = Some(Instant::now());
        assert_eq!(reader.read_now(&told("old")), "old");
        assert!(reader.opened.is_none());
        // Another than both is theirs at once.
        reader.opened = opened();
        assert_eq!(reader.read_now(&told("third")), "third");
        assert!(reader.opened.is_none());
        // And while one is on its way, nothing the Core tells is.
        reader.going = Some(Going { what: What::Undo, to: Some("old".into()), copy: None, goes: Goes::Opens, at: Instant::now(), until: Instant::now() });
        assert_eq!(reader.read_now(&told("old")), "new");
    }

    /// As it opens one it tells of work for a moment, which nobody could
    /// stop: Undo pressed then was refused for it.
    #[test]
    fn the_work_it_tells_of_as_it_opens_a_conversation_is_no_turn() {
        let mut reader = reader("new");
        let works = || Told { status: "working".into(), ..told("new") };
        // The first that is read took no other's place.
        reader.heard(works());
        assert_eq!(reader.told.status, "working");
        // One opened from here.
        reader.came = Some(Instant::now());
        reader.heard(works());
        assert_eq!(reader.told.status, "idle");
        reader.came = Instant::now().checked_sub(OPENS);
        reader.heard(works());
        assert_eq!(reader.told.status, "working");
        // One opened there, as by /resume.
        reader.heard(Told { status: "working".into(), ..told("another") });
        assert_eq!((reader.told.session.as_str(), reader.told.status.as_str()), ("another", "idle"));
    }

    /// A turn that begins right after one was opened is waited for no longer
    /// than until it is in the record: the chat stood still for two seconds.
    #[test]
    fn a_turn_that_begins_right_after_a_conversation_opened_is_no_opening() {
        let file = std::env::temp_dir().join(format!("ms-opens-{}.jsonl", std::process::id()));
        std::fs::write(&file, "").unwrap();
        let mut reader = reader("new");
        (reader.path, reader.came) = (Some(file.clone()), Some(Instant::now()));
        let works = || Ok::<_, ()>(Some(prompt::Prompt { draft: String::new(), sure: true, stashed: false, works: true }));
        let turn = r#"{"type":"user","uuid":"u1","timestamp":"2026-12-24T10:00:00.000Z","message":{"role":"user","content":"Go on"}}"#;
        let shown = reader.once_open(works(), |_| {
            std::fs::write(&file, format!("{turn}\n")).unwrap();
            works()
        });
        let stood = reader.came.unwrap().elapsed();
        std::fs::remove_file(&file).unwrap();
        assert!(shown == works() && reader.reader.running(), "{shown:?}");
        assert!(stood < OPENS / 2, "{stood:?}");
    }

    #[test]
    fn a_claude_code_of_before_the_first_that_goes_back_says_so_and_one_that_does_not_say_is_asked() {
        let mut reader = reader("one");
        assert_eq!(reader.never_back(), None);
        for (version, never) in [("2.1.335", true), ("2.1.336", false), ("2.2.0", false), ("1.9.999", true)] {
            // As it wrote it into the conversation, which another may have
            // before it began.
            reader.reader.version = Some(version.into());
            (reader.reader.last, reader.began) = (2.0, 1);
            assert_eq!(reader.never_back(), never.then(|| open::older(NAME, "2.1.336")), "{version}");
            (reader.reader.last, reader.began) = (2.0, 3_000);
            assert_eq!(reader.never_back(), None, "{version} was another's");
        }
        reader.behind = true;
        assert_eq!(reader.never_back(), Some(open::in_the_terminal()));
    }

    #[test]
    fn a_copy_is_untouched_while_only_what_claude_code_is_set_to_was_written_in_it() {
        let file = std::env::temp_dir().join(format!("ms-untouched-{}.jsonl", std::process::id()));
        let copy = "{\"type\":\"user\",\"uuid\":\"u1\"}\n";
        for (since, is) in [
            ("", true),
            ("{\"type\":\"mode\",\"mode\":\"plan\"}\n{\"type\":\"ai-title\",\"title\":\"A title\"}\n", true),
            ("{\"type\":\"mode\",\"mode\":\"plan\"}\n{\"type\":\"user\",\"uuid\":\"u2\"}\n", false),
            ("{\"type\":\"assistant\",\"uuid\":\"a2\"}\n", false),
            // What cannot be read may be anything.
            ("{\"type\":\"us", false),
        ] {
            std::fs::write(&file, format!("{copy}{since}")).unwrap();
            assert_eq!(untouched(&file, copy.len() as u64), is, "{since}");
        }
        std::fs::remove_file(&file).unwrap();
        assert!(!untouched(&file, 0));
    }
}

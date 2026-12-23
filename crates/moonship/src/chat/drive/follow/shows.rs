//! Another conversation in Claude Code's own program, asked for from the
//! chat that reads its Terminal ([`Driver::open`]): what came before a
//! message, that undone, or a new one. Before a message is a copy of the
//! conversation up to there ([`super::super::claude::cut`]), which the same
//! program opens (`/resume`); the old one stays as it is, and Undo opens it
//! again. The sign that it did is the session Claude Code writes down for
//! its process.
use super::typed::Command;
use super::*;
use crate::chat::drive::alone::{Alone, Stands, Went};
use crate::chat::drive::claude::{cut, transcript_of, uuid_of};
use crate::chat::drive::open::{self, Open, Refusal};
use crate::chat::drive::transcript::Ended;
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
    Asks(Alone),
    /// It was, and may still be opening it.
    Opens,
}

/// The conversation that is to be shown.
#[derive(Debug)]
pub(super) struct Going {
    what: What,
    /// Its id: none for a new one, which Claude Code names.
    to: Option<String>,
    /// The copy that was made for it.
    copy: Option<PathBuf>,
    goes: Goes,
    at: Instant,
    until: Instant,
}

impl Going {
    pub(super) fn wake(&self) -> Instant {
        match &self.goes {
            Goes::Asks(alone) => alone.wake(),
            _ => self.at,
        }
    }

    fn asks(&mut self, now: Instant) {
        let command = match &self.to {
            Some(session) => Command::resume(session),
            None => Command::clear(),
        };
        self.goes = Goes::Asks(Alone::new(Box::new(command), now));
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
    /// known at once.
    pub(super) fn may_show(&self, what: &Open) -> Result<(), Refusal> {
        match (self.told.status.as_str(), self.older()) {
            ("blocked", _) => Err(open::asks()),
            ("working", _) => Err(open::works()),
            _ if self.going.is_some() || !self.out.is_empty() => Err(open::works()),
            (_, Some(older)) if *what != Open::New => Err(older),
            _ => Ok(()),
        }
    }

    /// Has Claude Code show `what`: over with one `Event::Opened`.
    pub(super) fn show(&mut self, what: Open) -> Result<(), Refusal> {
        self.may_show(&what)?;
        let now = Instant::now();
        let mut going = Going { what: What::New, to: None, copy: None, goes: Goes::Opens, at: now, until: now + SHOWS_IT };
        match what {
            Open::Before { message, .. } => {
                let not = || open::not_back(NAME);
                let record = self.reader.record_of(message.str("id").unwrap_or_default()).ok_or_else(not)?;
                let file = self.path.clone().or_else(|| transcript_of(self.told.pid, &self.told.session)).ok_or_else(not)?;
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
                std::thread::Builder::new().name("chat-copy".into()).spawn(copies).map_err(|_| not())?;
                going.goes = Goes::Copies(told);
            }
            Open::Again { session } => {
                (going.what, going.to) = (What::Undo, Some(session));
                going.asks(now);
            }
            Open::New => going.asks(now),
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
                    going.copy = copy;
                    going.asks(now);
                }
                _ => return self.stays(going, not, false),
            },
            Goes::Asks(alone) => {
                let pid = self.told.pid;
                match alone.tick(&mut self.watch, |told| told.pid == pid, now) {
                    Went::On | Went::Now => {}
                    Went::Done | Went::Unsigned => going.goes = Goes::Opens,
                    Went::Not(why) => return self.stays(going, why, false),
                }
            }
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

    /// The conversation Claude Code has open, as it writes it down.
    fn shown_now(&self) -> Option<String> {
        crate::claude::session(self.told.pid).filter(|session| !session.left).map(|session| session.id)
    }

    /// Claude Code shows it: read whole and in silence, so that what a client
    /// has of it already stays where it stands and only what came back is
    /// told. An item has the same id in both.
    fn shows(&mut self, going: Going, session: String) {
        if let Goes::Asks(alone) = going.goes {
            alone.signed(&mut self.watch);
        }
        self.grow();
        let known: HashSet<String> = self.reader.told().map(str::to_owned).collect();
        self.opened = Some(Opened { said: std::mem::replace(&mut self.told.session, session.clone()), settled: None });
        self.begins();
        self.ended.clear();
        self.quiet = Some(Ended::default());
        self.grow();
        self.reader.finish("done");
        self.tell();
        let read = self.quiet.take().map(Ended::items).unwrap_or_default();
        let back = |item: &J| item.str("id").is_none_or(|id| !known.contains(id));
        self.events.extend(read.into_iter().filter(back).map(Event::Set));
        self.events.push(Event::Session(session.clone()));
        self.events.push(Event::Opened(Ok(session)));
        self.chosen.again();
        self.tell_state();
    }

    /// It shows what it showed before, for `why`. The copy goes, unless
    /// Claude Code was `asked` for it and may open it yet.
    fn stays(&mut self, going: Going, why: Refusal, asked: bool) {
        if let Goes::Asks(alone) = going.goes {
            alone.signed(&mut self.watch);
        }
        let idle = || self.screen().is_ok_and(|screen| prompt::stands(&screen) == Stands::Empty) && self.shown_now().is_none_or(|session| Some(&session) != going.to.as_ref());
        if let Some(copy) = &going.copy
            && (!asked || idle())
        {
            let _ = std::fs::remove_file(copy);
        }
        self.events.push(Event::Opened(Err(why)));
    }

    /// Nothing more is shown: the Terminal, or this program, ends.
    pub(super) fn none_shown(&mut self, why: &str) {
        if let Some(going) = self.going.take() {
            let asked = !matches!(going.goes, Goes::Copies(_));
            self.stays(going, why.into(), asked);
        }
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

    /// The version of this Claude Code is of before the first that goes back.
    pub(super) fn older(&self) -> Option<Refusal> {
        const FIRST: &str = "2.1.336";
        let first = crate::update::Version::parse(FIRST)?;
        // A record of before this process may be another version's.
        let wrote = || self.reader.version.as_deref().filter(|_| self.reader.last * 1000.0 >= self.began as f64).and_then(crate::update::Version::parse);
        self.version.or_else(wrote).filter(|version| *version < first).map(|_| open::older(NAME, FIRST))
    }
}

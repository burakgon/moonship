//! All of a conversation goes on under another account of its agent (0.52), as
//! a person asked for it: `{"do":"carry","profile":ID}`. The copy is made and
//! opened on a thread (`crate::chat::carry`), and whoever asked hears where it
//! went, or why not; one who left meanwhile finds that in the chat. Asked again
//! by the same press it is done once.
use super::*;
use crate::chat::carry::{self, kept::Carried};
use crate::chat::drive::Event;
use crate::chat::drive::open::Refusal;
use crate::chat::talk::WORDS;
use std::sync::mpsc::{Receiver, TryRecvError};

/// How often one under way is looked at.
const LOOK: Duration = Duration::from_millis(30);
/// How many of the presses before are remembered.
const MOST: usize = 8;

#[derive(Default)]
pub(super) struct Carrying {
    going: Option<Going>,
    /// What came of each press before, by its key.
    came: Vec<(String, String)>,
}

struct Going {
    /// The press, and who waits to hear what becomes of it.
    key: String,
    client: Option<RawFd>,
    /// What the state says of it.
    under_way: J,
    /// The messages that wait here and go along.
    along: Vec<String>,
    told: Receiver<Told>,
}

enum Told {
    /// The copy is made, and is being opened.
    Opens,
    Over(Result<(Carried, u32), String>),
}

impl Carrying {
    pub(super) fn busy(&self) -> bool {
        self.going.is_some()
    }

    /// The client is gone: what it asked goes on all the same.
    pub(super) fn left(&mut self, fd: RawFd) {
        if let Some(going) = self.going.as_mut().filter(|going| going.client == Some(fd)) {
            going.client = None;
        }
    }

    pub(super) fn wake(&self) -> Option<Instant> {
        self.going.as_ref().map(|_| Instant::now() + LOOK)
    }
}

impl Host {
    /// The request to go on elsewhere, if `value` is that: its answer now, or
    /// none where that comes later.
    pub(super) fn carrying(&mut self, fd: RawFd, value: &J, who: &Who) -> Option<Option<String>> {
        if value.str("do") != Some("carry") {
            return None;
        }
        let key = value.str("key").unwrap_or_default();
        let refused = |why: Refusal| Some(Some(crate::chat::asked::line(key, Err(why))));
        if !crate::chat::talk::valid_key(key) {
            return refused(Refusal::new("A request needs a key: 1 to 96 letters, digits, dots, dashes or underscores."));
        }
        if let Some((_, answer)) = self.carrying.came.iter().find(|(known, _)| known == key) {
            return Some(Some(answer.clone()));
        }
        if let Some(going) = &mut self.carrying.going {
            if going.key != key {
                return refused(Refusal::new("It goes on elsewhere already: a moment."));
            }
            going.client = Some(fd);
            return Some(None);
        }
        if who.inside {
            return refused(Refusal::new("Moonship cannot tell a person from a program inside a Terminal, so nothing there can have a conversation go on under another account. Do it in a window or on a phone."));
        }
        match self.as_asked(value) {
            Ok((goes, along)) => {
                self.sets_out_as(fd, key, goes, along);
                Some(None)
            }
            Err(why) => refused(why),
        }
    }

    /// The conversation as it goes on as `value` asks, and the messages that
    /// wait in it, where nothing keeps it.
    fn as_asked(&self, value: &J) -> Result<(carry::Goes, Vec<String>), Refusal> {
        let word = |key: &str| self.talk.head.str(key).unwrap_or_default().to_owned();
        let agent = crate::agents::OFFERED.into_iter().find(|agent| agent.chat_name() == word("agent")).filter(|_| self.talk.can_carry());
        let agent = agent.ok_or_else(|| Refusal::new("This conversation cannot go on as a whole under another account. Continue with Another Agent goes on from what was said."))?;
        self.talk.rests()?;
        if self.busy() || self.switching.busy() || self.turning.busy() || self.reading.is_some() || self.holding.is_some() {
            return Err(Refusal::new("It changes now: a moment."));
        }
        if self.crossing.busy() {
            return Err(Refusal::new("It goes on elsewhere already: a moment."));
        }
        let follows = self.driver.follows();
        let own = if follows { self.driver.profile() } else { Some(crate::profiles::told(agent).profile) };
        // Started through none, it is had through the agent's own.
        let own = own.map(|own| if own.is_empty() { agent.name().to_owned() } else { own });
        let to = carry::profile(value.str("profile").unwrap_or_default(), agent, own.as_deref()).map_err(Refusal::new)?;
        let terminal = self.path.file_stem().and_then(|name| name.to_str()?.parse().ok()).ok_or_else(|| Refusal::new("This chat is in no Terminal, so there is none to open the other one beside."))?;
        let (waits, along) = self.talk.written();
        let goes = carry::Goes {
            agent,
            session: word("session"),
            folder: word("folder"),
            home: self.driver.home(),
            state: self.talk.state(),
            chat: !follows,
            terminal,
            own,
            to,
            first: if value.flag("go") { WORDS.to_owned() } else { String::new() },
            along,
        };
        Ok((goes, waits))
    }

    fn sets_out_as(&mut self, fd: RawFd, key: &str, goes: carry::Goes, along: Vec<String>) {
        let under_way = J::obj().with("to", carry::called(&goes.to)).with("of", "account").with("profile", goes.to.id()).with("at", "packs");
        let (tell, told) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("carry".into()).spawn(move || {
            let went = goes.go(|| drop(tell.send(Told::Opens)));
            let _ = tell.send(Told::Over(went));
        });
        self.talk.under_way(Some(under_way.clone()));
        self.carrying.going = Some(Going { key: key.to_owned(), client: Some(fd), under_way, along, told });
    }

    /// The next step of one under way. Looked at from the loop.
    pub(super) fn carries(&mut self) {
        self.talk.look_onward();
        let Some(going) = &mut self.carrying.going else { return };
        let went = match going.told.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Told::Opens) => {
                going.under_way.set("at", "opens");
                let under_way = going.under_way.clone();
                return self.talk.under_way(Some(under_way));
            }
            Ok(Told::Over(went)) => went,
            Err(TryRecvError::Disconnected) => Err(crate::projects::CHECK.to_owned()),
        };
        let Some(Going { key, client, along, .. }) = self.carrying.going.take() else { return };
        self.talk.under_way(None);
        let answer = match went {
            Ok((there, terminal)) => {
                let told = J::obj().with("session", there.session.as_str()).with("terminal", f64::from(terminal)).with("profile", there.profile.as_str());
                self.files_go_to(&there.session);
                self.talk.carried_to(there, &along);
                self.talk.goes_on_there_alone(self.driver.as_mut());
                Ok(told)
            }
            Err(why) => {
                // Nobody waits for it any more: the chat says it.
                if client.is_none() {
                    let id = format!("carry-{}", &crate::chat::journal_id()[..8]);
                    self.talk.apply(Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", "warn").with("text", why.as_str())), self.driver.as_mut());
                }
                Err(Refusal::new(why))
            }
        };
        let line = crate::chat::asked::line(&key, answer);
        self.carrying.came.push((key, line.clone()));
        if self.carrying.came.len() > MOST {
            self.carrying.came.remove(0);
        }
        // What the state says of it goes first.
        self.settle();
        self.answers(client, &line);
    }
}

//! All of a conversation goes on on another computer, with its code (0.52,
//! ADR-0084), as a person asked for it. A program of its own carries it there
//! (`projects::across::way`), on the computer whose window or phone it was: it
//! asks this one what would go, has it pack that once its turn is over, reads it
//! in parts, and says what became of it. Here is what the conversation does
//! for that, and what stands in its state meanwhile.
//!
//! Until it is open there it is here. Whoever has it stay, or writes in it, ends
//! it, and nothing of it is left. Nothing here is another afterwards but what
//! its state says of where it goes on.
use super::*;
use crate::chat::carry::across::{self, Asks, Leaves, Pack};
use crate::chat::carry::kept::Carried;
use crate::chat::carry::{self, kept};
use crate::chat::drive::open::Refusal;
use crate::chat::talk::WORDS;
use std::sync::mpsc::{Receiver, TryRecvError};

/// How often one that is looked at or packed is asked how far it is.
const LOOK: Duration = Duration::from_millis(30);
/// So long nothing is heard of whoever carries it before it is lost.
const GONE: Duration = Duration::from_secs(90);

/// Said to whoever carries one that stays after all.
pub(crate) const STAYS: &str = "It stays here.";
/// Said to them where something was said in it since it was packed: it is
/// packed anew.
pub(crate) const MOVED_ON: &str = "It went on here since it was packed.";
const INSIDE: &str = "Moonship cannot tell a person from a program inside a Terminal, so nothing there can have a conversation go on on another computer. `moonship chat carry --ask` asks the person.";
/// The most that an agent says of why it would have it go on elsewhere.
const WHY: usize = 300;
const NOT_YOURS: &str = "A program can do this for its own Terminal alone.";
/// What begins something in it: then it stays.
const BEGINS: [&str; 7] = ["send", "now", "go", "compact", "clear", "back", "form"];
/// What changes a message that waits in it, which is packed already.
const CHANGES: [&str; 4] = ["change", "edit", "drop", "move"];

/// `text` in one line of so many letters at most, with none that would turn
/// what stands beside it.
fn in_a_line(text: &str, most: usize) -> String {
    let turns = |c: &char| matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let plain: String = text.chars().filter(|c| !turns(c)).map(|c| if c.is_control() { ' ' } else { c }).collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

/// Who looks, by its key and its connection, and where the answer comes.
type Look = (String, RawFd, Receiver<Result<J, String>>);

#[derive(Default)]
pub(super) struct Crossing {
    going: Option<Going>,
    /// What would go, as it is looked up for those that asked.
    looks: Vec<Look>,
}

struct Going {
    asks: Asks,
    /// The conversation that goes, by its session: another one in its place
    /// goes nowhere.
    of: String,
    at: At,
    /// Whoever carries it waits for this: that it is packed, or that a person
    /// has it tried again.
    waits: Option<String>,
    /// The connection they speak over, and when they last did.
    carrier: Option<RawFd>,
    heard: Instant,
    /// The messages that wait here and go along, by their ids.
    along: Vec<String>,
    part: f64,
    failed: Option<String>,
}

enum At {
    /// A turn runs, or something is asked.
    Waits,
    Packs(Receiver<Result<Pack, String>>),
    Sends(Pack),
    /// All of it is there, and is being opened.
    Opens(Pack),
}

impl Crossing {
    pub(super) fn busy(&self) -> bool {
        self.going.as_ref().is_some_and(|going| going.failed.is_none())
    }

    pub(super) fn wake(&self) -> Option<Instant> {
        let going = self.going.as_ref().filter(|going| going.failed.is_none());
        if !self.looks.is_empty() || going.is_some_and(|going| matches!(going.at, At::Packs(_))) {
            return Some(Instant::now() + LOOK);
        }
        going.filter(|going| going.carrier.is_none()).map(|going| (going.heard + GONE).max(Instant::now() + LOOK))
    }
}

/// What the state says of it.
fn told(going: &Going) -> J {
    let at = match going.at {
        At::Waits => "waits",
        At::Packs(_) => "packs",
        At::Sends(_) => "sends",
        At::Opens(_) => "opens",
    };
    let mut told = J::obj().with("to", going.asks.to.as_str()).with("of", "computer").with("way", going.asks.way.as_str()).with("at", at);
    if matches!(going.at, At::Sends(_)) {
        told.set("part", (going.part * 100.).floor() / 100.);
    }
    if let Some(why) = &going.failed {
        told.set("failed", why.as_str());
        // Whoever carries it waits to hear that, or is gone: then it is asked
        // for anew.
        if going.waits.is_some() && going.carrier.is_some() {
            told.set("again", true);
        }
    }
    told
}

impl Host {
    /// The client is gone. One that carries it comes again.
    pub(super) fn carrier_left(&mut self, fd: RawFd) {
        self.crossing.looks.retain(|(_, client, _)| *client != fd);
        if let Some(going) = self.crossing.going.as_mut().filter(|going| going.carrier == Some(fd)) {
            (going.carrier, going.heard) = (None, Instant::now());
            self.tells();
        }
    }

    /// A request about going on on another computer, if `value` is one: its
    /// answer now, or none where that comes later. And whatever is asked of a
    /// conversation that is on its way there.
    pub(super) fn crossing(&mut self, fd: RawFd, value: &J, who: &Who) -> Option<Option<String>> {
        let what = value.str("do")?;
        let key = value.str("key").unwrap_or_default().to_owned();
        let refused = |why: &str| Some(Some(crate::chat::asked::line(&key, Err(Refusal::new(why)))));
        if what != "carry" {
            let going = self.crossing.going.as_mut()?;
            let begins = BEGINS.contains(&what) && !who.inside;
            // One that did not go on there goes on here as something is said
            // in it.
            if going.failed.is_some() {
                if begins {
                    self.keeps_it_here();
                }
                return None;
            }
            return match &going.at {
                At::Opens(_) if begins || CHANGES.contains(&what) => refused(&format!("It continues on {} now: a moment.", going.asks.to)),
                _ if begins => {
                    self.keeps_it_here();
                    None
                }
                At::Packs(_) | At::Sends(_) if CHANGES.contains(&what) => {
                    going.at = At::Waits;
                    self.tells();
                    None
                }
                _ => None,
            };
        }
        if value.get("profile").is_some() && value.get("way").is_none() {
            return None;
        }
        if !crate::chat::talk::valid_key(&key) {
            return refused("A request needs a key: 1 to 96 letters, digits, dots, dashes or underscores.");
        }
        if value.flag("look") {
            return match self.would_go() {
                Ok(leaves) => {
                    let (tell, told) = std::sync::mpsc::channel();
                    let _ = std::thread::Builder::new().name("carry-look".into()).spawn(move || tell.send(leaves.look()));
                    self.crossing.looks.push((key, fd, told));
                    Some(None)
                }
                Err(why) => Some(Some(crate::chat::asked::line(&key, Err(why)))),
            };
        }
        if let Some(to) = value.str("ask") {
            // It says so for the conversation it works in, not for another's.
            let own = self.path.file_stem().and_then(|name| name.to_str()).map(|id| format!("Terminal {id}"));
            if who.inside && own.as_ref() != Some(&who.by) {
                return refused(NOT_YOURS);
            }
            let answer = self.asks_to_go(to, value.str("why").unwrap_or_default());
            return Some(Some(crate::chat::asked::line(&key, answer)));
        }
        if who.inside {
            return refused(INSIDE);
        }
        let answer = self.crosses_as(fd, &key, value)?;
        Some(answer.map(|answer| crate::chat::asked::line(&key, answer)))
    }

    /// Its agent would have it go on on the computer called `to`. That is for
    /// its person to say, who reads it in the conversation: nothing moves.
    fn asks_to_go(&mut self, to: &str, why: &str) -> Result<J, Refusal> {
        let (to, why) = (in_a_line(to, 64), in_a_line(why, WHY));
        if to.is_empty() {
            return Err(Refusal::new("Name the computer: `moonship bridge list` tells which there are."));
        }
        self.would_go()?;
        if self.crossing.going.is_some() || self.carrying.busy() {
            return Err(Refusal::new("It goes on elsewhere already: a moment."));
        }
        self.talk.wants_to_go(Some((to.as_str(), why.as_str()))).map_err(Refusal::new)?;
        Ok(J::obj())
    }

    /// One of the requests of a person, or of whoever carries it: its answer,
    /// or none inside where that comes later.
    fn crosses_as(&mut self, fd: RawFd, key: &str, value: &J) -> Option<Option<Result<J, Refusal>>> {
        let refused = |why: &str| Some(Some(Err(Refusal::new(why))));
        if value.flag("stay") {
            return match &self.crossing.going {
                Some(Going { at: At::Opens(_), failed: None, asks, .. }) => refused(&format!("It continues on {} now: a moment.", asks.to)),
                Some(_) => {
                    self.keeps_it_here();
                    Some(Some(Ok(J::obj())))
                }
                None if self.talk.wants() => Some(Some(self.talk.wants_to_go(None).map(|()| J::obj()).map_err(Refusal::new))),
                None => refused("It is not on its way anywhere."),
            };
        }
        if value.flag("again") {
            // Who carries it waits for that, unless they are gone.
            let Some(going) = self.crossing.going.as_mut().filter(|going| going.failed.is_some() && going.carrier.is_some() && going.waits.is_some()) else { return refused("Have it go on there once more: the way there is not open any more.") };
            going.failed = None;
            let (waits, carrier) = (going.waits.take().unwrap_or_default(), going.carrier);
            self.tells();
            self.settle();
            self.answers(carrier, &crate::chat::asked::line(&waits, Ok(J::obj().with("again", true))));
            return Some(Some(Ok(J::obj())));
        }
        let way = value.str("way").filter(|way| crate::projects::valid_id(way)).map(str::to_owned);
        let Some(way) = way else { return refused(crate::projects::UNKNOWN) };
        if let Some(to) = value.str("to") {
            return self.crosses_to(fd, key, way, to.to_owned(), value);
        }
        if let Some(went) = value.get("went") {
            return Some(Some(self.went_across(&way, went)));
        }
        let Some(going) = self.crossing.going.as_mut().filter(|going| going.asks.way == way) else { return refused(STAYS) };
        (going.carrier, going.heard) = (Some(fd), Instant::now());
        if let Some(why) = value.str("failed") {
            going.failed = Some(why.to_owned());
            going.waits = Some(key.to_owned());
            self.tells();
            return Some(None);
        }
        // What was said here since is not in it.
        let old = match &going.at {
            At::Sends(pack) | At::Opens(pack) => self.talk.moved_on(pack.at),
            _ => true,
        };
        if old {
            going.at = At::Waits;
            self.tells();
            return refused(MOVED_ON);
        }
        if let Some(name) = value.str("read") {
            let At::Sends(pack) = &going.at else { return refused(MOVED_ON) };
            let from = value.num("from").unwrap_or(0.).max(0.) as u64;
            return match pack.read(name, from) {
                Ok((part, done)) => {
                    going.part = done;
                    self.tells();
                    Some(Some(Ok(part)))
                }
                Err(why) => refused(&why),
            };
        }
        if value.flag("opens") {
            going.at = match std::mem::replace(&mut going.at, At::Waits) {
                At::Sends(pack) => At::Opens(pack),
                at => at,
            };
            self.tells();
            return Some(Some(Ok(J::obj())));
        }
        refused(crate::projects::UNKNOWN)
    }

    /// Whoever carries it asks for all of it: at once where it is packed, else
    /// once its turn is over and it is.
    fn crosses_to(&mut self, fd: RawFd, key: &str, way: String, to: String, value: &J) -> Option<Option<Result<J, Refusal>>> {
        let refused = |why: Refusal| Some(Some(Err(why)));
        let list = |key: &str| value.arr(key).iter().filter_map(J::as_str).map(str::to_owned).collect::<Vec<_>>();
        let asks = Asks { way, to, has: list("has"), private: list("private"), first: if value.flag("go") { WORDS.to_owned() } else { String::new() } };
        match &mut self.crossing.going {
            Some(going) if going.asks.way == asks.way => {
                (going.carrier, going.heard, going.failed) = (Some(fd), Instant::now(), None);
                let same = (&going.asks.has, &going.asks.private, &going.asks.first) == (&asks.has, &asks.private, &asks.first);
                match std::mem::replace(&mut going.at, At::Waits) {
                    // What is not there yet of the same is sent.
                    At::Sends(pack) | At::Opens(pack) if same && !self.talk.moved_on(pack.at) => {
                        let packed = pack.json();
                        going.at = At::Sends(pack);
                        self.tells();
                        return Some(Some(Ok(packed)));
                    }
                    at @ At::Packs(_) => going.at = at,
                    _ => {}
                }
                if !same || !matches!(going.at, At::Packs(_)) {
                    going.at = At::Waits;
                }
                going.asks = asks;
                going.waits = Some(key.to_owned());
            }
            Some(going) if going.failed.is_none() => return refused(Refusal::new("It goes on elsewhere already: a moment.")),
            _ if self.carrying.busy() => return refused(Refusal::new("It goes on elsewhere already: a moment.")),
            _ => {
                if let Err(why) = self.would_go() {
                    return refused(why);
                }
                let _ = self.talk.wants_to_go(None);
                self.crossing.going = Some(Going { asks, of: self.session(), at: At::Waits, waits: Some(key.to_owned()), carrier: Some(fd), heard: Instant::now(), along: Vec::new(), part: 0., failed: None });
            }
        }
        self.tells();
        Some(None)
    }

    /// The conversation as it would go.
    fn would_go(&self) -> Result<Leaves, Refusal> {
        let word = |key: &str| self.talk.head.str(key).unwrap_or_default().to_owned();
        let agent = crate::agents::OFFERED.into_iter().find(|agent| agent.chat_name() == word("agent")).filter(|_| self.talk.can_carry());
        let agent = agent.ok_or_else(|| Refusal::new("This conversation cannot continue on another computer. Continue with Another Agent goes on from what was said."))?;
        let terminal = self.path.file_stem().and_then(|name| name.to_str()?.parse().ok()).ok_or_else(|| Refusal::new("This chat is in no Terminal."))?;
        let own = if self.driver.follows() { self.driver.profile() } else { Some(crate::profiles::told(agent).profile) };
        let mut state = self.talk.state();
        if state.str("title").is_none_or(str::is_empty) {
            state.set("title", word("title"));
        }
        Ok(Leaves { agent, session: word("session"), folder: word("folder"), home: self.driver.home(), profile: own.filter(|own| !own.is_empty()).unwrap_or_else(|| agent.name().to_owned()), state, chat: !self.driver.follows(), terminal, behind: self.talk.left_behind() })
    }

    fn session(&self) -> String {
        self.talk.head.str("session").unwrap_or_default().to_owned()
    }

    /// It is not on its way any more: whoever carries it hears that it stays.
    fn keeps_it_here(&mut self) {
        let Some(going) = self.crossing.going.take() else { return };
        self.talk.under_way(None);
        self.settle();
        if let Some(waits) = going.waits {
            self.answers(going.carrier, &crate::chat::asked::line(&waits, Err(Refusal::new(STAYS))));
        }
    }

    /// The state says how far it is.
    fn tells(&mut self) {
        self.talk.under_way(self.crossing.going.as_ref().map(told));
    }

    /// It is open there, also where nothing is known of its way any more, as
    /// after a start of this program anew. That is kept of the conversation
    /// that went, and said here for as long as this is it.
    fn went_across(&mut self, way: &str, went: &J) -> Result<J, Refusal> {
        let word = |key: &str| went.str(key).unwrap_or_default().to_owned();
        let going = if self.crossing.going.as_ref().is_some_and(|going| going.asks.way == way) { self.crossing.going.take() } else { None };
        let there = Carried { to: word("to"), of: "computer".into(), profile: word("profile"), session: word("session"), at: went.num("at").unwrap_or_else(crate::chat::js::now_ms), said: word("said") };
        if !crate::resume::uuid(&there.session) || there.to.is_empty() {
            return Err(Refusal::new(crate::projects::UNKNOWN));
        }
        let of = Some(word("of")).filter(|of| crate::resume::uuid(of)).unwrap_or_else(|| self.session());
        let here = Carried { session: of.clone(), ..Carried::default() };
        kept::note(self.talk.head.str("agent").unwrap_or_default(), &here, &there).map_err(Refusal::new)?;
        self.talk.under_way(None);
        let along = match going {
            Some(Going { at: At::Sends(pack) | At::Opens(pack), along, .. }) => {
                pack.went();
                along
            }
            _ => Vec::new(),
        };
        if of == self.session() {
            self.talk.carried_to(there, &along);
            self.talk.goes_on_there_alone(self.driver.as_mut());
        }
        Ok(J::obj())
    }

    /// The next step of one on its way. Looked at from the loop.
    pub(super) fn crosses(&mut self) {
        let mut at = 0;
        while at < self.crossing.looks.len() {
            let told = match self.crossing.looks[at].2.try_recv() {
                Err(TryRecvError::Empty) => {
                    at += 1;
                    continue;
                }
                Ok(told) => told,
                Err(TryRecvError::Disconnected) => Err("Moonship could not look at what would go.".to_owned()),
            };
            let (key, client, _) = self.crossing.looks.remove(at);
            self.answers(Some(client), &crate::chat::asked::line(&key, told.map(|look| J::obj().with("look", look)).map_err(Refusal::new)));
        }
        // Another conversation began here, as by `/clear` in its Terminal.
        if self.crossing.going.as_ref().is_some_and(|going| going.of != self.session()) {
            return self.keeps_it_here();
        }
        let Some(going) = self.crossing.going.as_mut().filter(|going| going.failed.is_none()) else { return };
        let packed = match &going.at {
            At::Packs(told) => match told.try_recv() {
                Err(TryRecvError::Empty) => None,
                Ok(packed) => Some(packed),
                Err(TryRecvError::Disconnected) => Some(Err(carry::across::FAILED.to_owned())),
            },
            _ => None,
        };
        if let Some(packed) = packed {
            return self.is_packed(packed);
        }
        if going.carrier.is_none() && going.heard.elapsed() > GONE {
            let to = &going.asks.to;
            going.failed = Some(if matches!(going.at, At::Opens(_)) { format!("The way to {to} was lost as it was opened there. Look there before you go on here.") } else { format!("The way to {to} was lost.") });
            going.waits = None;
            return self.tells();
        }
        if matches!(going.at, At::Waits) && self.talk.rests().is_ok() && !self.changing() {
            self.packs();
        }
    }

    /// Whether anything else has the conversation change now.
    fn changing(&self) -> bool {
        self.busy() || self.turning.busy() || self.carrying.busy() || self.reading.is_some() || self.holding.is_some()
    }

    fn packs(&mut self) {
        let Ok(leaves) = self.would_go() else { return self.keeps_it_here() };
        let (along, written) = self.talk.written();
        let Some(going) = &mut self.crossing.going else { return };
        let asks = going.asks.clone();
        let (tell, told) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("carry-pack".into()).spawn(move || {
            across::sweep();
            tell.send(leaves.pack(&asks, &written))
        });
        (going.at, going.along, going.part) = (At::Packs(told), along, 0.);
        self.tells();
    }

    fn is_packed(&mut self, packed: Result<Pack, String>) {
        let Some(going) = &mut self.crossing.going else { return };
        let answer = match packed {
            Ok(pack) => {
                let answer = Ok(pack.json());
                going.at = At::Sends(pack);
                answer
            }
            // Why it cannot go is for its person to mend. Whoever carries it
            // says so, and waits for them.
            Err(why) => {
                going.at = At::Waits;
                going.failed = Some(why.clone());
                Err(Refusal::new(why))
            }
        };
        let (waits, carrier) = (going.waits.take(), going.carrier);
        self.tells();
        self.settle();
        if let Some(waits) = waits {
            self.answers(carrier, &crate::chat::asked::line(&waits, answer));
        }
    }
}

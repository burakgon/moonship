//! Alerts to a phone whose Moonship is closed: the phones this computer
//! tells, when it tells them, and what waits to go out.
//!
//! A phone gives each of its computers a key it made for that computer
//! alone, and an address a small relay gave it (`relay/`). The Core locks
//! what it posts (`notifications.rs`) with that key (`sealed.rs`) and sends
//! it to that address itself (`relay.rs`): the relay, Apple and Google
//! carry a box they cannot open. A phone's answers never go that way.
//!
//! It goes at once where nobody used a window for two minutes, else once it
//! is still unread after half a minute; never of a row that is muted, nor
//! in the quiet hours. A phone that is connected is not somebody at the
//! desk. Of a conversation only the newest goes out, and a phone sounds
//! once a minute at most. Everything is in the list of notifications
//! anyway: what cannot go out within an hour is let go.
//!
//! This module decides, by the second it is told; `core/alerts.rs` asks it,
//! and the phones ask that (`Request::List`, words beginning `alerts`).

mod cipher;
pub mod relay;
pub mod sealed;

use crate::chat::js::J;
use crate::notifications::{Kind, Notice, clip};
use crate::projects::Place;
use crate::restore::{self, Owner};
use crate::store::{New, Reason, Store};
use relay::Answer;
use sealed::{Key, News, What};
use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

/// What only a person does here, as a refusal names it.
pub const CANNOT: &str = "change which phones get alerts";

/// How long no window was used for nobody to be at the desk.
pub const AWAY: u64 = 120;
/// How long one waits to be read at a desk somebody is at.
pub const READING: u64 = 30;
/// A phone sounds once in so long, at most.
const SOUND: u64 = 60;
/// How many go to a phone in a minute, at most: the relay takes ten for an
/// address.
const MINUTE: usize = 9;
/// What is older than this goes out no more.
const LASTS: u64 = 3600;
/// How long after each try the relay did not answer the next one is made,
/// and then again and again after the last of these.
const AGAIN: [u64; 4] = [5, 30, 120, 600];
/// What was sent and is not heard of for so long had no answer: `curl` ends
/// long before.
const LOST: u64 = 60;
/// While something waits, it is looked at this often at least: a computer
/// that slept wakes with its clock ahead of its timers.
const LOOKS: u64 = 15;
/// How long Apple and Google go on trying a phone that is off.
const KEEP: u64 = 24 * 3600;
/// How long a question that went to a phone keeps the computer awake for
/// its answer.
const ANSWER: u64 = 1800;
/// How long before an address ends its phone is told, once.
const WARNS: u64 = 7 * 24 * 3600;
/// How far ahead an address ends at most, whatever the phone says of it: the
/// relay gives it for 90 days, and a clock may be a day behind. So the alerts
/// to a phone that is never opened again end.
const AHEAD: u64 = 91 * 24 * 3600;
/// How many phones a computer tells, and how many that heard their last it
/// remembers.
const PHONES: usize = 20;
/// How many questions that stand on a phone are followed until they are
/// answered.
const FOLLOWED: usize = 50;
/// What a phone may be called, in bytes.
const NAME: usize = 60;

/// An alert that waits to go out to a phone.
#[derive(Debug, Clone, PartialEq)]
struct Waiting {
    /// What it is of (`sealed::mark`): a later one of the same takes its
    /// place, here and on the phone.
    of: String,
    /// The second it may go.
    after: u64,
    news: News,
}

/// A question whose alert stands on a phone.
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    of: String,
    news: News,
    /// When the relay took it.
    sent: u64,
    /// Since when it waits for no answer any more.
    over: Option<u64>,
}

/// How a test went, and when.
#[derive(Debug, Clone, PartialEq)]
struct Test {
    at: u64,
    answer: &'static str,
}

/// What is on its way to a phone, and since when.
#[derive(Debug, Clone, PartialEq)]
struct Going {
    of: String,
    news: News,
    loud: bool,
    since: u64,
}

/// A phone this computer tells.
#[derive(Debug, Clone, PartialEq)]
struct Phone {
    /// How the phone names itself to this computer: by chance.
    id: String,
    name: String,
    key: Key,
    /// Where the relay is, and the address it gave the phone: never the
    /// phone's own token.
    relay: String,
    address: String,
    until: u64,
    kinds: Vec<Kind>,
    /// The mark of its Direct certificate, where it said one.
    direct: Option<Vec<u8>>,
    /// Direct on this computer knew that mark: no longer in Direct's list,
    /// the phone's access was taken back, and its alerts with it.
    paired: bool,
    /// Which of this computer's phones it is, where it signs in over SSH: the
    /// far end that serves it says so. Removed here, it hears no more.
    device: Option<String>,
    /// The count its last box had (`sealed::nonce`).
    micros: u64,
    /// It was told that its address ends.
    warned: bool,
    /// When the relay last took one, and when one last sounded.
    sent: Option<u64>,
    loud: Option<u64>,
    /// Since when the relay does not answer.
    since: Option<u64>,
    waiting: Vec<Waiting>,
    shown: Vec<Shown>,
    // From here on, nothing is kept in the file.
    /// Counts what `add` gave: an answer to what went to the address of
    /// before says nothing of this one.
    serial: u64,
    /// How many tries had no answer, and the second of the next.
    tries: usize,
    again: u64,
    /// The relay asked to be left alone until then, and since when it takes
    /// none and only says that.
    slow: u64,
    slowed: Option<u64>,
    lately: VecDeque<u64>,
    going: Option<Going>,
    /// The person asked for a test, and how the last one went.
    wanted: bool,
    test: Option<Test>,
}

/// A phone that hears nothing more, for its window and itself to say why.
#[derive(Debug, Clone, PartialEq)]
struct Ended {
    id: String,
    name: String,
    direct: Option<Vec<u8>>,
    paired: bool,
    device: Option<String>,
    /// One of `ENDS`.
    why: &'static str,
    at: u64,
}

/// Why a phone hears nothing more: `gone` and `ended` as the relay says
/// them, and stopped by the person at this computer.
const ENDS: [&str; 3] = ["gone", "ended", STOPPED];
const STOPPED: &str = "stopped";

/// One alert to send, still to be locked.
#[derive(Debug, Clone)]
pub struct Job {
    pub phone: String,
    pub serial: u64,
    pub relay: String,
    address: String,
    key: Key,
    nonce: [u8; cipher::NONCE],
    mark: String,
    how: &'static str,
    news: News,
    place: Option<Place>,
}

impl Job {
    /// The relay's request. Reads what the workspace is called now, from
    /// its folder: not for the Core's own thread.
    pub fn body(self) -> String {
        let Job { address, key, nonce, mark, how, mut news, place, .. } = self;
        if let Some((project, row)) = place.map(Place::names) {
            news.project = project;
            news.row = row.unwrap_or(news.row);
        }
        J::obj().with("address", address).with("box", sealed::boxed(&key, &nonce, &news.text())).with("mark", mark).with("how", how).with("keep", KEEP).text()
    }
}

/// What an alert of a notification is of: its conversation, else what its
/// key names, or it alone.
pub fn of(notice: &Notice, keeper: Owner) -> String {
    match notice.kind {
        Kind::Done | Kind::Asks | Kind::Failed | Kind::Limit if notice.terminal != 0 => format!("terminal {} {}", notice.terminal, sealed::keeper_word(keeper)),
        _ if notice.key.is_empty() => format!("notice {}", notice.number),
        _ => format!("notice {}", notice.key),
    }
}

/// What the Core knows as something is about to go out.
pub trait Now {
    /// Whether it still goes: unread, its row not muted, no quiet hours.
    /// What it says is brought up to now.
    fn goes(&self, news: &mut News) -> bool;
    /// Whether the conversation in a Terminal still waits for an answer.
    fn asks(&self, terminal: u32) -> bool;
    fn quiet(&self) -> bool;
    /// Whether Direct's list has this mark: nothing where it cannot be read.
    fn paired(&self, direct: &[u8]) -> Option<bool>;
    /// Whether a phone that signs in over SSH is still one of this computer's.
    fn known(&self, device: &str) -> Option<bool>;
    /// What this computer calls itself.
    fn computer(&self) -> String;
    /// A workspace, for its names.
    fn place(&self, workspace: &str) -> Option<Place>;
}

/// The phones this computer tells.
#[derive(Debug, Clone, Default)]
pub struct Alerts {
    phones: Vec<Phone>,
    ended: Vec<Ended>,
    /// Rows of both that do not read, as of a later Moonship: each stays as it
    /// is until its phone says again who it is.
    unread: [Vec<J>; 2],
    /// When a window was last used.
    used: Option<u64>,
    serial: u64,
    /// Something kept in the file changed.
    changed: bool,
}

/// What a phone gave of itself, checked.
struct Given {
    id: String,
    name: String,
    key: Key,
    relay: String,
    address: String,
    until: u64,
    kinds: Vec<Kind>,
    direct: Option<Vec<u8>>,
    device: Option<String>,
    /// The person turned them on there just now; else the phone says again
    /// what it said before.
    anew: bool,
}

const UNREAD: &str = "This computer could not read what the phone sent. Update Moonship on both.";

/// The kinds a phone wants, by their words: what this version does not
/// know is left out.
fn kinds(words: &str) -> Vec<Kind> {
    let wanted: Vec<Kind> = words.split(',').filter_map(|word| Kind::named(word.trim())).collect();
    Kind::ALL.into_iter().filter(|kind| wanted.contains(kind)).collect()
}

fn kinds_words(kinds: &[Kind]) -> String {
    kinds.iter().map(|kind| kind.word()).collect::<Vec<_>>().join(",")
}

fn name(name: &str) -> String {
    let name = clip(&name.replace('\n', " "), NAME);
    if name.is_empty() { "Phone".into() } else { name }
}

fn is_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether a relay may be there: a host over https, with no path; over http
/// only this computer itself, where one is tried.
fn is_relay(url: &str) -> bool {
    let Some((scheme, host)) = url.split_once("://") else { return false };
    let (name, port) = match host.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
        Some(("::1", port)) => ("[::1]", port),
        Some(_) => return false,
        None => host.find(':').map_or((host, ""), |at| host.split_at(at)),
    };
    let port = port.is_empty() || port.strip_prefix(':').is_some_and(|port| port.parse::<u16>().is_ok_and(|port| port > 0));
    let plain = !name.is_empty() && name.len() <= 253 && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'));
    match scheme {
        "https" => port && plain,
        "http" => port && matches!(name, "127.0.0.1" | "localhost" | "[::1]"),
        _ => false,
    }
}

fn read(json: &str) -> Option<Given> {
    let all = J::parse(json)?;
    let bytes = |text: &str| crate::resume::base64(text.as_bytes());
    let direct = match all.str("direct").filter(|mark| !mark.is_empty()) {
        Some(mark) => Some(bytes(mark).filter(|mark| mark.len() == 32)?),
        None => None,
    };
    Some(Given {
        id: all.str("phone").filter(|id| is_id(id))?.to_owned(),
        name: name(all.str("name").unwrap_or_default()),
        key: Key(bytes(all.str("key")?)?.try_into().ok()?),
        relay: all.str("relay").filter(|url| is_relay(url))?.to_owned(),
        address: all.str("address").filter(|address| (16..=6000).contains(&address.len()) && address.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))?.to_owned(),
        until: all.num("until").filter(|until| *until >= 0. && *until < 1e12)? as u64,
        kinds: kinds(all.str("kinds")?),
        direct,
        device: all.str("device").filter(|id| is_id(id)).map(str::to_owned),
        anew: all.flag("anew"),
    })
}

impl Alerts {
    /// Whether there is nobody to tell and nothing to say of anyone.
    pub fn none(&self) -> bool {
        self.phones.is_empty() && self.ended.is_empty()
    }

    /// Whether what is kept changed since this was last asked.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// It did, and could not be written.
    pub fn unkept(&mut self) {
        self.changed = true;
    }

    /// Someone uses a window at `now`.
    pub fn used(&mut self, now: u64) {
        self.used = Some(now);
    }

    /// The Core hands over to its next version: who was at the desk is kept
    /// for that one, which is written otherwise only as something else is.
    pub fn hands_over(&mut self) {
        self.changed |= !self.none();
    }

    /// Whether nobody is at the desk.
    fn away(&self, now: u64) -> bool {
        self.used.is_none_or(|used| now.saturating_sub(used) >= AWAY)
    }

    /// A phone wants to hear of this computer's agents, or says so again
    /// with a new address: `paired` tells whether Direct here lists its
    /// mark, where this computer has `direct`.
    pub fn add(&mut self, json: &str, direct: bool, paired: impl Fn(&[u8]) -> Option<bool>, now: u64) -> Result<(), String> {
        let given = read(json).ok_or(UNREAD)?;
        if given.until <= now {
            return Err("The phone’s address for alerts has ended. Open Moonship there again, and check the date and time of both.".into());
        }
        let paired = match given.direct.as_deref().map(paired) {
            // Its access was taken back just now, or never given: no Revoke
            // would ever end its alerts.
            Some(Some(false)) if direct => return Err("This phone is not paired with this computer any more, so it gets no alerts from it. Pair it again first.".into()),
            // Where the list cannot be read, the phone is taken for one of its.
            Some(listed) => listed != Some(false),
            None => false,
        };
        // The same phone, set up anew, has another name for itself.
        let same = |id: &str, direct: &Option<Vec<u8>>| id == given.id || direct.is_some() && *direct == given.direct;
        // A phone says again that it wants them each time Moonship is opened
        // there: not over the word of the person at this computer.
        if !given.anew && self.ended.iter().any(|ended| ended.why == STOPPED && same(&ended.id, &ended.direct)) {
            return Err("Alerts to this phone were stopped on this computer. Turn them on again in Moonship on the phone.".into());
        }
        self.ended.retain(|ended| !same(&ended.id, &ended.direct));
        self.phones.retain(|phone| phone.id == given.id || !same(&phone.id, &phone.direct));
        self.forget_unread(&given.id);
        self.serial += 1;
        let Given { id, name, key, relay, address, until, kinds, direct, device, .. } = given;
        let until = until.min(now + AHEAD);
        let full = self.phones.len() >= PHONES;
        match self.phones.iter_mut().find(|phone| phone.id == id) {
            Some(phone) => {
                // What was locked with the key of before is counted for that
                // one; a key that stays goes on counting.
                (phone.name, phone.key, phone.relay, phone.kinds, phone.direct, phone.paired, phone.device) = (name, key, relay, kinds, direct, paired, device);
                if phone.until != until || phone.address != address {
                    (phone.address, phone.until, phone.warned) = (address, until, false);
                }
                (phone.serial, phone.going, phone.tries, phone.again) = (self.serial, None, 0, 0);
                (phone.slow, phone.slowed) = (0, None);
                let kinds = phone.kinds.clone();
                phone.waiting.retain(|waiting| waiting.news.kind.is_none_or(|kind| kinds.contains(&kind)));
            }
            None if full => return Err(format!("This computer sends alerts to {PHONES} phones at most. Take one away in its Settings first.")),
            None => self.phones.push(Phone {
                id,
                name,
                key,
                relay,
                address,
                until,
                kinds,
                direct,
                paired,
                device,
                micros: 0,
                warned: false,
                sent: None,
                loud: None,
                since: None,
                waiting: Vec::new(),
                shown: Vec::new(),
                serial: self.serial,
                tries: 0,
                again: 0,
                slow: 0,
                slowed: None,
                lately: VecDeque::new(),
                going: None,
                wanted: false,
                test: None,
            }),
        }
        self.changed = true;
        Ok(())
    }

    fn phone(&mut self, id: &str) -> Result<&mut Phone, String> {
        self.phones.iter_mut().find(|phone| phone.id == id).ok_or_else(|| "This phone’s alerts are off on this computer. Turn them on in Moonship on the phone.".into())
    }

    /// What a phone wants to hear of, or its name.
    pub fn change(&mut self, id: &str, json: &str) -> Result<(), String> {
        let all = J::parse(json).ok_or(UNREAD)?;
        let phone = self.phone(id)?;
        if let Some(words) = all.str("kinds") {
            phone.kinds = kinds(words);
            let kinds = phone.kinds.clone();
            phone.waiting.retain(|waiting| waiting.news.kind.is_none_or(|kind| kinds.contains(&kind)));
        }
        if let Some(called) = all.str("name") {
            phone.name = name(called);
        }
        self.changed = true;
        Ok(())
    }

    /// Forgets a phone: its key, its address, and that it ended.
    pub fn remove(&mut self, id: &str) {
        let before = (self.phones.len(), self.ended.len());
        self.phones.retain(|phone| phone.id != id);
        self.ended.retain(|ended| ended.id != id);
        let forgotten = self.forget_unread(id);
        self.changed |= forgotten || before != (self.phones.len(), self.ended.len());
    }

    fn forget_unread(&mut self, id: &str) -> bool {
        let before = self.unread.each_ref().map(Vec::len);
        self.unread.iter_mut().for_each(|rows| rows.retain(|row| row.str("phone") != Some(id)));
        before != self.unread.each_ref().map(Vec::len)
    }

    /// The person at this computer stops a phone's alerts: it stays so until
    /// they are turned on anew on the phone.
    pub fn stop(&mut self, id: &str, now: u64) {
        self.end(id, STOPPED, now);
    }

    /// A test for a phone, as soon as nothing else is on its way there.
    pub fn test(&mut self, id: &str) -> Result<(), String> {
        let phone = self.phone(id)?;
        (phone.wanted, phone.test) = (true, None);
        Ok(())
    }

    /// Whether a phone still waits to hear how its test went.
    pub fn tests(&self, id: &str) -> bool {
        self.phones.iter().any(|phone| phone.id == id && phone.test.is_none())
    }

    /// Until when a question that stands on a phone is waited for: the
    /// computer stays awake for its answer.
    pub fn awaited(&self) -> Option<u64> {
        self.phones.iter().flat_map(|phone| &phone.shown).filter(|shown| shown.over.is_none()).map(|shown| shown.sent + ANSWER).max()
    }

    /// Forgets the phones whose access was taken back: through Direct, or of
    /// one that signs in over SSH, in Moonship.
    pub fn revoked(&mut self, paired: impl Fn(&[u8]) -> Option<bool>, known: impl Fn(&str) -> Option<bool>) {
        let before = (self.phones.len(), self.ended.len());
        let stays = |bound: bool, direct: &Option<Vec<u8>>, device: &Option<String>| {
            (!bound || direct.as_deref().is_none_or(|mark| paired(mark) != Some(false))) && device.as_deref().is_none_or(|device| known(device) != Some(false))
        };
        self.phones.retain(|phone| stays(phone.paired, &phone.direct, &phone.device));
        self.ended.retain(|ended| stays(ended.paired, &ended.direct, &ended.device));
        self.changed |= before != (self.phones.len(), self.ended.len());
    }

    /// The computer posted this, of a row that is not muted and outside
    /// its quiet hours: it waits for each phone that wants its kind.
    pub fn post(&mut self, of: &str, news: &News, now: u64) {
        let after = if self.away(now) { now } else { now + READING };
        for phone in self.phones.iter_mut().filter(|phone| news.kind.is_some_and(|kind| phone.kinds.contains(&kind))) {
            // The conversation waits to be read since the one before it.
            let after = phone.waiting.iter().find(|waiting| waiting.of == of).map_or(after, |waiting| waiting.after.min(after));
            phone.waiting.retain(|waiting| waiting.of != of);
            phone.waiting.push(Waiting { of: of.to_owned(), after, news: news.clone() });
            // A new one is tried at once, however often one before was.
            (phone.tries, phone.again) = (0, 0);
            self.changed = true;
        }
    }

    /// Lets go of what was read or is too old, sees which questions were
    /// answered, and ends what ran out.
    pub fn tend(&mut self, now: u64, world: &impl Now) {
        let lost = self.phones.iter().filter(|phone| phone.going.as_ref().is_some_and(|going| now.saturating_sub(going.since) >= LOST));
        for (id, serial) in lost.map(|phone| (phone.id.clone(), phone.serial)).collect::<Vec<_>>() {
            self.came((&id, serial), &Answer::None("no answer".into()), now);
        }
        let mut ended = Vec::new();
        for phone in &mut self.phones {
            if now >= phone.until {
                ended.push((phone.id.clone(), "ended"));
                continue;
            }
            let (before, mut late) = (phone.waiting.len(), false);
            phone.waiting.retain_mut(|waiting| {
                let old = now.saturating_sub(waiting.news.at) >= LASTS;
                let goes = world.goes(&mut waiting.news);
                late |= old && goes;
                goes && !old
            });
            self.changed |= phone.waiting.len() != before;
            // Asked again and again to wait, one that should have gone never
            // did: nothing goes out.
            if late && let Some(slowed) = phone.slowed {
                phone.since.get_or_insert(slowed);
            }
            for shown in &mut phone.shown {
                if shown.over.is_none() && !world.asks(shown.news.terminal) {
                    shown.over = Some(now);
                    self.changed = true;
                }
            }
            let before = phone.shown.len();
            phone.shown.retain(|shown| shown.over.is_none_or(|over| now.saturating_sub(over) < LASTS));
            self.changed |= phone.shown.len() != before;
        }
        for (id, why) in ended {
            self.end(&id, why, now);
        }
    }

    /// A phone hears nothing more: its key and address are forgotten.
    fn end(&mut self, id: &str, why: &'static str, now: u64) {
        let Some(at) = self.phones.iter().position(|phone| phone.id == id) else { return };
        let phone = self.phones.remove(at);
        self.ended.push(Ended { id: phone.id, name: phone.name, direct: phone.direct, paired: phone.paired, device: phone.device, why, at: now });
        let more = self.ended.len().saturating_sub(PHONES);
        self.ended.drain(..more);
        self.changed = true;
    }

    /// What goes out now, one for each phone at most: each is on its way
    /// until `came` hears of it. `micros` is the clock's.
    pub fn next(&mut self, now: u64, micros: u64, world: &impl Now) -> Vec<Job> {
        let (mut jobs, mut revoked) = (Vec::new(), Vec::new());
        for phone in &mut self.phones {
            let Some((of, news)) = phone.due(now, world) else { continue };
            // One whose access was taken back hears no more. Where Direct's
            // list cannot be read, that is not known: it waits.
            let direct = phone.direct.as_deref().filter(|_| phone.paired).map(|mark| world.paired(mark));
            match direct.or_else(|| phone.device.as_deref().map(|device| world.known(device))) {
                None | Some(Some(true)) => {}
                Some(Some(false)) => {
                    revoked.push(phone.id.clone());
                    continue;
                }
                Some(None) => {
                    (phone.wanted, phone.again) = (false, now + LOOKS);
                    continue;
                }
            }
            let loud = match news.what {
                What::Test => true,
                What::Notice => phone.loud.is_none_or(|loud| now.saturating_sub(loud) >= SOUND),
                What::Answered | What::Renew => false,
            };
            jobs.push(Job {
                phone: phone.id.clone(),
                serial: phone.serial,
                relay: phone.relay.clone(),
                address: phone.address.clone(),
                key: phone.key.clone(),
                nonce: sealed::nonce(&mut phone.micros, micros),
                mark: if news.what == What::Renew { sealed::RENEW.to_owned() } else { sealed::mark(&phone.key, &of) },
                how: match news.what {
                    What::Answered => "later",
                    _ if loud => "loud",
                    _ => "quiet",
                },
                // What a program posted says where it came from instead.
                place: world.place(&news.workspace).filter(|_| !crate::notifications::from_program(&news.row)),
                news: news.clone(),
            });
            phone.lately.push_back(now);
            phone.wanted &= news.what != What::Test;
            phone.going = Some(Going { of, news, loud, since: now });
            // The count is kept before the box leaves.
            self.changed = true;
        }
        for id in revoked {
            self.remove(&id);
        }
        jobs
    }

    /// What the relay answered to a job.
    pub fn came(&mut self, job: (&str, u64), answer: &Answer, now: u64) {
        let Some(phone) = self.phones.iter_mut().find(|phone| phone.id == job.0 && phone.serial == job.1) else { return };
        let Some(Going { of, news, loud, .. }) = phone.going.take() else { return };
        self.changed = true;
        if news.what == What::Test {
            phone.test = Some(Test { at: now, answer: answer.word() });
        }
        match answer {
            Answer::None(_) => {
                phone.since.get_or_insert(now);
                phone.again = now + AGAIN[phone.tries.min(AGAIN.len() - 1)];
                phone.tries += 1;
                return;
            }
            Answer::Gone | Answer::Ended => return self.end(job.0, answer.word(), now),
            Answer::Sent | Answer::Slow(_) | Answer::Refused => {}
        }
        // The relay is there again.
        (phone.tries, phone.again) = (0, 0);
        if let Answer::Slow(after) = answer {
            phone.slow = now + after;
            phone.slowed.get_or_insert(now);
            return;
        }
        phone.slowed = None;
        // One it refused is a fault of ours, and would be refused again: it
        // is let go, and nothing goes out until the relay takes one.
        let sent = *answer == Answer::Sent;
        if sent {
            (phone.sent, phone.since) = (Some(now), None);
            phone.loud = if loud { Some(now) } else { phone.loud };
        } else {
            phone.since.get_or_insert(now);
        }
        match news.what {
            What::Notice => {
                phone.waiting.retain(|waiting| waiting.of != of || waiting.news.number != news.number);
                phone.shown.retain(|shown| shown.of != of);
                if sent && news.kind == Some(Kind::Asks) && news.terminal != 0 {
                    phone.shown.push(Shown { of, news, sent: now, over: None });
                    let more = phone.shown.len().saturating_sub(FOLLOWED);
                    phone.shown.drain(..more);
                }
            }
            What::Answered => phone.shown.retain(|shown| shown.of != of),
            What::Renew => phone.warned = true,
            What::Test => {}
        }
    }

    /// In how many seconds it is to be looked at again: nothing where
    /// there is nobody to tell.
    pub fn wait(&self, now: u64) -> Option<u64> {
        self.phones.iter().map(|phone| phone.wait(now)).min()
    }

    /// The state, as the phones and this computer's window read it.
    pub fn state(&self, now: u64, computer: &str, sends: bool, quiet: Option<((u16, u16), bool)>) -> String {
        let mut all = J::obj().with("version", 1.).with("now", now).with("computer", computer).with("sends", if sends { "on" } else { "curl" });
        if let Some(((from, to), on)) = quiet {
            all.set("quiet", J::obj().with("from", crate::notifications::clock(from)).with("to", crate::notifications::clock(to)).with("now", on));
        }
        let of = |id: &str, name: &str, direct: &Option<Vec<u8>>, device: &Option<String>| {
            let mut one = J::obj().with("phone", id).with("name", name);
            if let Some(device) = device {
                one.set("device", device.as_str());
            }
            if let Some(mark) = direct {
                one.set("direct", crate::hearing::base64(mark));
            }
            one
        };
        let mut phones = Vec::new();
        for phone in &self.phones {
            let mut one = of(&phone.id, &phone.name, &phone.direct, &phone.device).with("kinds", kinds_words(&phone.kinds)).with("until", phone.until);
            for (member, at) in [("sent", phone.sent), ("since", phone.since)] {
                if let Some(at) = at {
                    one.set(member, at);
                }
            }
            if let Some(test) = &phone.test {
                one.set("test", J::obj().with("at", test.at).with("answer", test.answer));
            }
            phones.push(one);
        }
        for ended in &self.ended {
            phones.push(of(&ended.id, &ended.name, &ended.direct, &ended.device).with("ended", ended.why).with("at", ended.at));
        }
        all.set("phones", phones);
        all.text()
    }

    /// Where they are kept: beside Restore's file, for their user alone to
    /// read, as they have the phones' keys.
    pub fn path() -> Option<PathBuf> {
        crate::restore::path().map(|path| path.with_file_name("alerts"))
    }

    /// What no phone is asked for again: who they are, where each is reached,
    /// and which hear nothing more.
    fn listed(&self) -> [Vec<J>; 2] {
        let mark = |one: &mut J, direct: &Option<Vec<u8>>, paired: bool, device: &Option<String>| {
            if let Some(device) = device {
                one.set("device", device.as_str());
            }
            if let Some(mark) = direct {
                one.set("direct", crate::hearing::base64(mark));
                one.set("paired", paired);
            }
        };
        let phone = |phone: &Phone| {
            let mut one = J::obj()
                .with("phone", phone.id.as_str())
                .with("name", phone.name.as_str())
                .with("key", crate::hearing::base64(&phone.key.0))
                .with("relay", phone.relay.as_str())
                .with("address", phone.address.as_str())
                .with("until", phone.until)
                .with("kinds", kinds_words(&phone.kinds));
            mark(&mut one, &phone.direct, phone.paired, &phone.device);
            one
        };
        let ended = |one: &Ended| {
            let mut kept = J::obj().with("phone", one.id.as_str()).with("name", one.name.as_str()).with("why", one.why).with("at", one.at);
            mark(&mut kept, &one.direct, one.paired, &one.device);
            kept
        };
        let [phones, others] = &self.unread;
        [self.phones.iter().map(phone).chain(phones.iter().cloned()).collect(), self.ended.iter().map(ended).chain(others.iter().cloned()).collect()]
    }

    /// As kept: what waits is of the Terminals of the Keeper `owner` names.
    /// Where that is more than is read again, what came first is let go until
    /// it is not, and never a phone.
    pub fn encode(&self, owner: Owner) -> Vec<u8> {
        let all = self.encoded(owner, 0);
        if all.len() as u64 <= LARGEST {
            return all;
        }
        let of = |phone: &Phone| phone.waiting.iter().map(|waiting| waiting.news.number).chain(phone.shown.iter().map(|shown| shown.news.number)).collect::<Vec<_>>();
        let mut numbers = self.phones.iter().flat_map(of).collect::<BTreeSet<_>>();
        loop {
            let middle = numbers.iter().nth(numbers.len() / 2).copied();
            numbers = middle.map(|middle| numbers.split_off(&middle.saturating_add(1))).unwrap_or_default();
            let fits = self.encoded(owner, numbers.first().copied().unwrap_or(u64::MAX));
            if fits.len() as u64 <= LARGEST || numbers.is_empty() {
                return fits;
            }
        }
    }

    /// The same with what waits since the notification `since`.
    fn encoded(&self, owner: Owner, since: u64) -> Vec<u8> {
        let [mut phones, ended] = self.listed();
        for (one, phone) in phones.iter_mut().zip(&self.phones) {
            one.set("micros", phone.micros);
            one.set("warned", phone.warned);
            for (member, at) in [("sent", phone.sent), ("loud", phone.loud), ("since", phone.since)] {
                if let Some(at) = at {
                    one.set(member, at);
                }
            }
            one.set("waiting", phone.waiting.iter().filter(|w| w.news.number >= since).map(|w| J::obj().with("of", w.of.as_str()).with("after", w.after).with("news", w.news.whole())).collect::<Vec<_>>());
            let shown = phone.shown.iter().filter(|s| s.news.number >= since).map(|s| {
                let one = J::obj().with("of", s.of.as_str()).with("news", s.news.whole()).with("sent", s.sent);
                if let Some(over) = s.over { one.with("over", over) } else { one }
            });
            one.set("shown", shown.collect::<Vec<_>>());
        }
        let mut all = J::obj().with("version", VERSION).with("owner", sealed::keeper_word(owner)).with("phones", phones).with("ended", ended);
        if let Some(used) = self.used {
            all.set("used", used);
        }
        all.text().into_bytes()
    }

    /// What a file says, where this version reads it. What waited to go out
    /// under another Keeper is let go: its Terminals are gone, and the
    /// numbers another's.
    pub fn decode(bytes: &[u8], owner: Owner) -> Option<Alerts> {
        let all = J::parse(std::str::from_utf8(bytes).ok()?)?;
        if all.num("version") != Some(VERSION) {
            return None;
        }
        let ours = all.str("owner") == Some(sealed::keeper_word(owner).as_str());
        let at = |one: &J, member: &str| one.num(member).filter(|at| *at >= 0.).map(|at| at as u64);
        let mut alerts = Alerts { used: at(&all, "used").filter(|_| ours), ..Alerts::default() };
        for one in all.arr("phones") {
            let Some(given) = read(&one.text()) else {
                alerts.unread[0].push(one.clone());
                continue;
            };
            alerts.serial += 1;
            let of = |list: &str| if ours { one.arr(list) } else { &[] };
            alerts.phones.push(Phone {
                id: given.id,
                name: given.name,
                key: given.key,
                relay: given.relay,
                address: given.address,
                until: given.until,
                kinds: given.kinds,
                direct: given.direct,
                paired: one.flag("paired"),
                device: given.device,
                micros: at(one, "micros").unwrap_or(0),
                warned: one.flag("warned"),
                sent: at(one, "sent"),
                loud: at(one, "loud"),
                since: at(one, "since"),
                waiting: of("waiting").iter().filter_map(|w| Some(Waiting { of: w.str("of")?.to_owned(), after: at(w, "after")?, news: News::read(w.get("news")?, owner)? })).collect(),
                shown: of("shown").iter().filter_map(|s| Some(Shown { of: s.str("of")?.to_owned(), sent: at(s, "sent")?, over: at(s, "over"), news: News::read(s.get("news")?, owner)? })).collect(),
                serial: alerts.serial,
                tries: 0,
                again: 0,
                slow: 0,
                slowed: None,
                lately: VecDeque::new(),
                going: None,
                wanted: false,
                test: None,
            });
        }
        for one in all.arr("ended") {
            let direct = one.str("direct").and_then(|mark| crate::resume::base64(mark.as_bytes()));
            let (Some(id), Some(why)) = (one.str("phone"), ENDS.into_iter().find(|why| one.str("why") == Some(why))) else {
                alerts.unread[1].push(one.clone());
                continue;
            };
            alerts.ended.push(Ended { id: id.to_owned(), name: name(one.str("name").unwrap_or_default()), direct, paired: one.flag("paired"), device: one.str("device").map(str::to_owned), why, at: at(one, "at").unwrap_or(0) });
        }
        Some(alerts)
    }

    /// What the file at `path` says, or why it cannot be read now. Of one that
    /// says nothing any more, as a power cut may leave it, what was on the disk
    /// for sure.
    pub fn load(path: &Path, owner: Owner) -> Result<Alerts, String> {
        let read = |path: &Path| {
            let held = Store::new(path).at_most(LARGEST).read().map_err(|why| why.reason())?;
            Ok::<_, String>(held.map(|held| Alerts::decode(&held, owner)))
        };
        match read(path)? {
            None => Ok(Alerts::default()),
            Some(Some(alerts)) => Ok(alerts),
            Some(None) => {
                eprintln!("moonship: {} does not say any more which phones get alerts: what was on the disk before holds, and a phone that is not in that says so again as Moonship is opened there", path.display());
                Ok(read(&restore::beside(path, restore::FLUSHED))?.flatten().unwrap_or_default())
            }
        }
    }
}

/// The file they are kept in.
#[derive(Debug, Default)]
pub struct File {
    /// Which phones are on the disk itself, by its second name too.
    listed: Option<[Vec<J>; 2]>,
}

impl File {
    /// Writes them into the file at `path`. Which phones there are is waited
    /// for until it is on the disk itself: the phone hears that it is in, and
    /// says it no more. What waits for them is over within the hour, and too
    /// often another for the Core to wait for it.
    pub fn keep(&mut self, path: &Path, alerts: &Alerts, owner: Owner) -> Result<(), String> {
        let listed = alerts.listed();
        let nobody = listed.iter().all(Vec::is_empty);
        if !nobody && self.listed.as_ref() == Some(&listed) {
            return restore::write(path, &alerts.encode(owner)).map_err(|e| crate::store::words(&e));
        }
        let file = Store::new(path).at_most(LARGEST).twice();
        let reads = |bytes: &[u8]| Alerts::decode(bytes, owner).is_some_and(|read| read.listed() == listed);
        let kept = file.change_as(reads, |held| {
            // What says nothing now may still be told from by whoever wrote it.
            if held.is_some_and(|held| !held.is_empty() && Alerts::decode(held, owner).is_none()) {
                file.aside()?;
            }
            Ok::<_, Reason>((if nobody { New::Gone } else { New::Bytes(alerts.encode(owner)) }, ()))
        });
        self.listed = kept.is_ok().then_some(listed);
        kept.map_err(|Reason(why)| why)
    }
}

/// Bumped only when what an older version reads would be misread.
const VERSION: f64 = 1.;

/// Far more than `PHONES` with all that waits take.
pub(crate) const LARGEST: u64 = 4 << 20;

impl Phone {
    /// What goes to this phone now, if anything does.
    fn due(&mut self, now: u64, world: &impl Now) -> Option<(String, News)> {
        if self.going.is_some() {
            return None;
        }
        if self.wanted {
            let computer = world.computer();
            let words = format!("Alerts from {computer} arrive here.");
            return Some(("test".into(), News { computer, words, ..News::new(What::Test, now, "Moonship") }));
        }
        while self.lately.front().is_some_and(|at| now.saturating_sub(*at) >= 60) {
            self.lately.pop_front();
        }
        if now < self.again.max(self.slow) || self.lately.len() >= MINUTE {
            return None;
        }
        // A question goes before all else that waits, as somebody has to
        // answer it: a program can post more than goes out in a minute.
        if let Some(waiting) = self.waiting.iter().filter(|waiting| waiting.after <= now).min_by_key(|waiting| (waiting.news.kind != Some(Kind::Asks), waiting.news.at)) {
            return Some((waiting.of.clone(), waiting.news.clone()));
        }
        if let Some(shown) = self.shown.iter().find(|shown| shown.over.is_some()) {
            let computer = world.computer();
            let title = format!("Answered on {computer}");
            return Some((shown.of.clone(), News { what: What::Answered, computer, title, why: String::new(), words: String::new(), more: 0, ..shown.news.clone() }));
        }
        if !self.warned && now + WARNS >= self.until && !world.quiet() {
            let news = News { computer: world.computer(), words: "Open Moonship once to keep its alerts.".into(), ..News::new(What::Renew, now, "Moonship") };
            return Some(("renew".into(), news));
        }
        None
    }

    fn wait(&self, now: u64) -> u64 {
        if let Some(going) = &self.going {
            return (going.since + LOST).saturating_sub(now).clamp(1, LOST);
        }
        if self.wanted {
            return 0;
        }
        // Its address ends, or it is told so: a day that nothing else
        // happens on may come to that. In quiet hours it is told later.
        let ends = if self.warned { self.until } else { self.until.saturating_sub(WARNS) };
        let far = if ends > now { (ends - now).min(3600) } else { 900 };
        let Some(first) = self.waiting.iter().map(|waiting| waiting.after).chain(self.shown.iter().filter_map(|shown| shown.over)).min() else { return far };
        let minute = self.lately.front().filter(|_| self.lately.len() >= MINUTE).map_or(0, |at| at + 60);
        first.max(self.again).max(self.slow).max(minute).saturating_sub(now).clamp(1, LOOKS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    const NOW: u64 = 1_766_500_000;
    const KEEPER: Owner = (4242, 1_766_400_000);

    /// The Core as the rule asks it, each part for a test to set.
    #[derive(Default)]
    struct World {
        read: RefCell<BTreeSet<u64>>,
        asks: RefCell<BTreeSet<u32>>,
        quiet: bool,
        /// Direct's list: none where it cannot be read.
        members: RefCell<Option<Vec<Vec<u8>>>>,
        /// The phones this computer knows, as a removed one is none: none where they cannot be read.
        devices: RefCell<Option<Vec<String>>>,
    }

    impl Now for World {
        fn goes(&self, news: &mut News) -> bool {
            news.more = self.asks.borrow().iter().filter(|id| **id != news.terminal).count();
            !self.quiet && !self.read.borrow().contains(&news.number)
        }
        fn asks(&self, terminal: u32) -> bool {
            self.asks.borrow().contains(&terminal)
        }
        fn quiet(&self) -> bool {
            self.quiet
        }
        fn paired(&self, direct: &[u8]) -> Option<bool> {
            self.members.borrow().as_ref().map(|members| members.iter().any(|mark| mark == direct))
        }
        fn known(&self, device: &str) -> Option<bool> {
            self.devices.borrow().as_ref().map(|devices| devices.iter().any(|one| one == device))
        }
        fn computer(&self) -> String {
            "studio".into()
        }
        fn place(&self, _: &str) -> Option<Place> {
            None
        }
    }

    fn world() -> World {
        World { members: RefCell::new(Some(Vec::new())), devices: RefCell::new(Some(Vec::new())), ..World::default() }
    }

    fn id(n: u8) -> String {
        format!("{n:02x}").repeat(16)
    }

    fn json(n: u8, more: &str) -> String {
        format!(
            r#"{{"phone":"{}","name":"iPhone","key":"{}","relay":"https://alerts.example.com","address":"{}","until":{},"kinds":"asks,done,failed,limit"{more}}}"#,
            id(n),
            crate::hearing::base64(&[n; 32]),
            format!("A{n}").repeat(20),
            NOW + 90 * 24 * 3600,
        )
    }

    /// One phone, nobody at the desk.
    fn one() -> Alerts {
        let mut alerts = Alerts::default();
        alerts.add(&json(1, ""), true, |_| Some(false), NOW).unwrap();
        alerts
    }

    fn news(number: u64, kind: Kind, terminal: u32, at: u64) -> News {
        News { number, kind: Some(kind), terminal, keeper: KEEPER, ..News::new(What::Notice, at, format!("Notice {number}")) }
    }

    fn post(alerts: &mut Alerts, number: u64, kind: Kind, terminal: u32, at: u64) {
        alerts.post(&format!("terminal {terminal}"), &news(number, kind, terminal, at), at);
    }

    /// What goes out in this second, as (number or word, how).
    fn out(alerts: &mut Alerts, now: u64, world: &World) -> Vec<(String, &'static str)> {
        alerts.tend(now, world);
        let jobs = alerts.next(now, now * 1_000_000, world);
        jobs.iter().map(|job| (if job.news.what == What::Notice { job.news.number.to_string() } else { job.news.what.word().to_owned() }, job.how)).collect()
    }

    fn answer(alerts: &mut Alerts, answer: Answer, now: u64) {
        let (phone, serial) = alerts.phones.iter().find(|phone| phone.going.is_some()).map(|phone| (phone.id.clone(), phone.serial)).unwrap();
        alerts.came((&phone, serial), &answer, now);
    }

    fn state(alerts: &Alerts, now: u64) -> J {
        J::parse(&alerts.state(now, "studio", true, None)).unwrap()
    }

    /// Twenty phones, and as many notifications as the list has, each as long
    /// as one may be.
    #[test]
    fn however_much_waits_each_phone_is_read_again() {
        let mut alerts = Alerts::default();
        for n in 1..=PHONES {
            alerts.add(&json(n as u8, ""), true, |_| Some(false), NOW).unwrap();
        }
        alerts.used(NOW);
        let most = crate::notifications::MOST as u64;
        for n in 1..=most {
            let item = News { words: "x".repeat(1000), ..news(n, Kind::Done, 0, NOW) };
            alerts.post(&format!("notice {n}"), &item, NOW);
        }
        alerts.tend(NOW, &world());
        let bytes = alerts.encode(KEEPER);
        assert!(bytes.len() as u64 <= LARGEST && alerts.encoded(KEEPER, 0).len() as u64 > LARGEST, "{} bytes", bytes.len());
        let read = Alerts::decode(&bytes, KEEPER).unwrap();
        assert_eq!(read.listed(), alerts.listed());
        // What came last waits still, for each of them.
        for phone in &read.phones {
            let waits: Vec<u64> = phone.waiting.iter().map(|waiting| waiting.news.number).collect();
            assert!(waits.len() > 50 && waits == (most + 1 - waits.len() as u64..=most).collect::<Vec<_>>(), "{waits:?}");
        }
        // Few are all there.
        assert_eq!(one().encode(KEEPER), one().encoded(KEEPER, 0));
    }

    #[test]
    fn phones_outlast_a_power_cut_and_what_waits_for_them_is_all_it_takes() {
        crate::alone::alone(|dir| {
            let (path, flushed) = (dir.join("state/alerts"), dir.join("state/alerts.flushed"));
            let (mut file, mut alerts) = (File::default(), one());
            alerts.used(NOW);
            file.keep(&path, &alerts, KEEPER).unwrap();
            post(&mut alerts, 1, Kind::Done, 7, NOW);
            file.keep(&path, &alerts, KEEPER).unwrap();
            let waits = |alerts: &Alerts| (alerts.phones.len(), alerts.phones.iter().map(|phone| phone.waiting.len()).sum::<usize>());
            assert_eq!(waits(&Alerts::load(&path, KEEPER).unwrap()), (1, 1));
            std::fs::write(&path, "").unwrap();
            assert_eq!(waits(&Alerts::load(&path, KEEPER).unwrap()), (1, 0));
            // The one of a version before has one name until it is kept again.
            std::fs::write(&path, alerts.encode(KEEPER)).unwrap();
            std::fs::remove_file(&flushed).unwrap();
            File::default().keep(&path, &Alerts::load(&path, KEEPER).unwrap(), KEEPER).unwrap();
            assert!(flushed.exists());
            // Nothing is left of the key of one that is taken away.
            alerts.remove(&id(1));
            file.keep(&path, &alerts, KEEPER).unwrap();
            assert!(!path.exists() && !flushed.exists() && Alerts::load(&path, KEEPER).unwrap().none());
        });
    }

    #[test]
    fn a_file_of_phones_that_does_not_read_is_not_written_over() {
        use std::os::unix::fs::PermissionsExt;
        crate::alone::alone(|dir| {
            let path = dir.join("state/alerts");
            File::default().keep(&path, &one(), KEEPER).unwrap();
            let mode = |mode| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            let mut two = one();
            two.add(&json(2, ""), true, |_| Some(false), NOW).unwrap();
            mode(0);
            assert_eq!(Alerts::load(&path, KEEPER).unwrap_err(), "Permission denied");
            assert_eq!(File::default().keep(&path, &two, KEEPER).unwrap_err(), "Permission denied");
            mode(0o600);
            assert_eq!(Alerts::load(&path, KEEPER).unwrap().phones.len(), 1);
            // One of a later version keeps another name.
            let later = r#"{"version":2,"phones":[]}"#;
            std::fs::write(&path, later).unwrap();
            std::fs::remove_file(dir.join("state/alerts.flushed")).unwrap();
            assert!(Alerts::load(&path, KEEPER).unwrap().none());
            File::default().keep(&path, &two, KEEPER).unwrap();
            assert_eq!(std::fs::read_to_string(dir.join("state/alerts.aside-1")).unwrap(), later);
            assert_eq!(Alerts::load(&path, KEEPER).unwrap().phones.len(), 2);
        });
    }

    #[test]
    fn a_phone_whose_row_does_not_read_stays_there_until_it_says_again_who_it_is() {
        let other = format!(r#"{{"phone":"{}","key":"of a later kind"}}"#, id(2));
        let gone = r#"{"phone":"x","why":"of a later kind"}"#;
        let kept = String::from_utf8(one().encode(KEEPER)).unwrap();
        let kept = kept.replacen(r#""phones":["#, &format!(r#""phones":[{other},"#), 1).replacen(r#""ended":["#, &format!(r#""ended":[{gone}"#), 1);
        let mut alerts = Alerts::decode(kept.as_bytes(), KEEPER).unwrap();
        let rows = |alerts: &Alerts| {
            let all = J::parse(std::str::from_utf8(&alerts.encode(KEEPER)).unwrap()).unwrap();
            ["phones", "ended"].map(|list| all.arr(list).iter().map(J::text).collect::<Vec<_>>())
        };
        assert_eq!((alerts.phones.len(), alerts.ended.len()), (1, 0));
        alerts.change(&id(1), r#"{"name":"Travel"}"#).unwrap();
        let [phones, ended] = rows(&alerts);
        assert!(phones.len() == 2 && phones[0].contains("Travel") && phones[1] == other && ended == [gone], "{phones:?} {ended:?}");
        alerts.add(&json(2, ""), true, |_| Some(false), NOW).unwrap();
        let [phones, ended] = rows(&alerts);
        assert!(phones.len() == 2 && !phones.contains(&other) && ended == [gone], "{phones:?} {ended:?}");
    }

    #[test]
    fn a_phone_that_is_taken_in_costs_no_other_one_wherever_that_ends() {
        let two = || {
            let mut two = one();
            two.add(&json(2, ""), true, |_| Some(false), NOW).unwrap();
            two
        };
        crate::alone::at_every_step(
            |dir| {
                std::fs::create_dir_all(dir.join("state")).unwrap();
                std::fs::write(dir.join("state/alerts"), one().encode(KEEPER)).unwrap();
            },
            |dir| drop(File::default().keep(&dir.join("state/alerts"), &two(), KEEPER)),
            |dir, how| {
                let path = dir.join("state/alerts");
                let phones = || Alerts::load(&path, KEEPER).unwrap().phones.iter().map(|phone| phone.id.clone()).collect::<Vec<_>>();
                assert!([vec![id(1)], vec![id(1), id(2)]].contains(&phones()), "{how}");
                File::default().keep(&path, &two(), KEEPER).unwrap();
                assert_eq!(phones(), [id(1), id(2)], "{how}");
            },
        );
    }

    #[test]
    fn one_goes_at_once_where_nobody_is_and_after_half_a_minute_where_somebody_may_read_it() {
        let world = world();
        let mut alerts = one();
        post(&mut alerts, 1, Kind::Done, 7, NOW);
        assert_eq!(out(&mut alerts, NOW, &world), [("1".into(), "loud")]);
        answer(&mut alerts, Answer::Sent, NOW);
        assert_eq!(out(&mut alerts, NOW + 1, &world), []);

        let mut alerts = one();
        alerts.used(NOW);
        // Used two minutes ago is nobody; a second less is somebody.
        post(&mut alerts, 2, Kind::Done, 7, NOW + AWAY - 1);
        for later in 0..READING {
            assert_eq!(out(&mut alerts, NOW + AWAY - 1 + later, &world), [], "{later}");
        }
        assert_eq!(alerts.wait(NOW + AWAY - 1), Some(LOOKS));
        assert_eq!(alerts.wait(NOW + AWAY + 25), Some(4));
        assert_eq!(out(&mut alerts, NOW + AWAY - 1 + READING, &world), [("2".into(), "loud")]);

        let mut alerts = one();
        alerts.used(NOW);
        post(&mut alerts, 3, Kind::Done, 7, NOW + AWAY);
        assert_eq!(out(&mut alerts, NOW + AWAY, &world), [("3".into(), "loud")]);
    }

    #[test]
    fn what_was_read_in_that_half_minute_goes_to_nobody() {
        let world = world();
        let mut alerts = one();
        alerts.used(NOW);
        post(&mut alerts, 1, Kind::Asks, 7, NOW);
        assert_eq!(out(&mut alerts, NOW + 10, &world), []);
        world.read.borrow_mut().insert(1);
        assert_eq!(out(&mut alerts, NOW + READING, &world), []);
        world.read.borrow_mut().clear();
        assert_eq!(out(&mut alerts, NOW + READING + 1, &world), []);
    }

    #[test]
    fn a_kind_a_phone_does_not_want_does_not_go_to_it() {
        let world = world();
        let mut alerts = one();
        alerts.add(&json(2, r#","kinds":"asks""#).replacen(r#""kinds":"asks,done,failed,limit","#, "", 1), true, |_| None, NOW).unwrap();
        post(&mut alerts, 1, Kind::Checks, 7, NOW);
        assert_eq!(out(&mut alerts, NOW, &world), []);
        post(&mut alerts, 2, Kind::Done, 7, NOW);
        alerts.tend(NOW, &world);
        let jobs = alerts.next(NOW, 1, &world);
        assert_eq!(jobs.iter().map(|job| job.phone.clone()).collect::<Vec<_>>(), [id(1)]);
        // One turned off while it waits, too.
        let mut alerts = one();
        alerts.used(NOW);
        post(&mut alerts, 3, Kind::Done, 7, NOW);
        alerts.change(&id(1), r#"{"kinds":"asks,later"}"#).unwrap();
        assert_eq!(out(&mut alerts, NOW + READING, &world), []);
        assert_eq!(state(&alerts, NOW).arr("phones")[0].str("kinds"), Some("asks"));
    }

    #[test]
    fn ten_questions_are_an_alert_for_each_conversation_with_one_sound() {
        let world = world();
        let mut alerts = one();
        let mut seen = Vec::new();
        // Ten in ten seconds, of four conversations.
        for n in 0..10u64 {
            let terminal = (n % 4) as u32 + 1;
            world.asks.borrow_mut().insert(terminal);
            alerts.used(NOW);
            post(&mut alerts, n + 1, Kind::Asks, terminal, NOW + n);
        }
        for now in NOW..NOW + 60 {
            for (number, how) in out(&mut alerts, now, &world) {
                seen.push((number, how));
                answer(&mut alerts, Answer::Sent, now);
            }
        }
        // The newest of each, half a minute after the first of it, and one
        // of them with a sound.
        assert_eq!(seen, [("9".into(), "loud"), ("10".into(), "quiet"), ("7".into(), "quiet"), ("8".into(), "quiet")]);
        // A minute after that sound the next one sounds again.
        post(&mut alerts, 11, Kind::Asks, 1, NOW + 200);
        assert_eq!(out(&mut alerts, NOW + 200, &world), [("11".into(), "loud")]);
        let going = alerts.phones[0].going.clone().unwrap().news;
        assert_eq!(going.more, 3, "how many others wait is said as it goes");
    }

    #[test]
    fn a_phone_gets_nine_in_a_minute_and_the_rest_after_it() {
        let world = world();
        let mut alerts = one();
        for n in 1..=12 {
            post(&mut alerts, n, Kind::Done, n as u32, NOW);
        }
        let mut sent = Vec::new();
        for now in NOW..NOW + 90 {
            if !out(&mut alerts, now, &world).is_empty() {
                sent.push(now - NOW);
                answer(&mut alerts, Answer::Sent, now);
            }
        }
        assert_eq!(sent, [0, 1, 2, 3, 4, 5, 6, 7, 8, 60, 61, 62]);
    }

    #[test]
    fn a_question_answered_elsewhere_is_taken_back_without_a_sound() {
        let world = world();
        let mut alerts = one();
        world.asks.borrow_mut().insert(7);
        post(&mut alerts, 1, Kind::Asks, 7, NOW);
        assert_eq!(out(&mut alerts, NOW, &world), [("1".into(), "loud")]);
        assert_eq!(alerts.awaited(), None, "none is waited for before it went");
        answer(&mut alerts, Answer::Sent, NOW + 1);
        assert_eq!(alerts.awaited(), Some(NOW + 1 + ANSWER));
        assert_eq!(out(&mut alerts, NOW + 40, &world), []);
        world.asks.borrow_mut().clear();
        alerts.used(NOW + 41);
        alerts.tend(NOW + 41, &world);
        assert_eq!(alerts.awaited(), None);
        let jobs = alerts.next(NOW + 41, 1, &world);
        let news = &jobs[0].news;
        assert_eq!((news.what, news.title.as_str(), jobs[0].how), (What::Answered, "Answered on studio", "later"));
        assert_eq!(jobs[0].mark, sealed::mark(&Key([1; 32]), "terminal 7"), "in the old one's place");
        answer(&mut alerts, Answer::Sent, NOW + 42);
        assert_eq!(out(&mut alerts, NOW + 43, &world), []);
        // One that never went out needs no word.
        world.asks.borrow_mut().insert(8);
        post(&mut alerts, 2, Kind::Asks, 8, NOW + 50);
        world.read.borrow_mut().insert(2);
        world.asks.borrow_mut().clear();
        assert_eq!(out(&mut alerts, NOW + 90, &world), []);
    }

    #[test]
    fn what_an_agent_came_to_next_takes_the_questions_place_itself() {
        let world = world();
        let mut alerts = one();
        world.asks.borrow_mut().insert(7);
        post(&mut alerts, 1, Kind::Asks, 7, NOW);
        out(&mut alerts, NOW, &world);
        answer(&mut alerts, Answer::Sent, NOW);
        world.asks.borrow_mut().clear();
        post(&mut alerts, 2, Kind::Done, 7, NOW + 70);
        assert_eq!(out(&mut alerts, NOW + 70, &world), [("2".into(), "loud")]);
        answer(&mut alerts, Answer::Sent, NOW + 70);
        assert_eq!(out(&mut alerts, NOW + 71, &world), []);
    }

    #[test]
    fn a_silent_relay_is_tried_again_after_5_30_and_120_seconds_and_then_every_ten_minutes_for_an_hour() {
        let world = world();
        let mut alerts = one();
        post(&mut alerts, 1, Kind::Done, 7, NOW);
        let mut tries = Vec::new();
        for now in NOW..NOW + 2 * 3600 {
            if !out(&mut alerts, now, &world).is_empty() {
                tries.push(now - NOW);
                answer(&mut alerts, Answer::None("no route".into()), now);
            }
        }
        assert_eq!(tries, [0, 5, 35, 155, 755, 1355, 1955, 2555, 3155]);
        assert_eq!(state(&alerts, NOW).arr("phones")[0].num("since"), Some(NOW as f64));
        // The next one is tried at once, and the first answer ends it.
        post(&mut alerts, 2, Kind::Done, 7, NOW + 9000);
        assert_eq!(out(&mut alerts, NOW + 9000, &world), [("2".into(), "loud")]);
        answer(&mut alerts, Answer::Sent, NOW + 9001);
        let state = state(&alerts, NOW + 9001);
        assert_eq!((state.arr("phones")[0].num("since"), state.arr("phones")[0].num("sent")), (None, Some((NOW + 9001) as f64)));
    }

    #[test]
    fn a_computer_that_slept_sends_what_is_unread_and_less_than_an_hour_old() {
        let world = world();
        let mut alerts = one();
        alerts.used(NOW);
        post(&mut alerts, 1, Kind::Done, 1, NOW);
        post(&mut alerts, 2, Kind::Asks, 2, NOW + 20);
        // It sleeps before the half minute is over, and wakes an hour on.
        assert_eq!(out(&mut alerts, NOW + LASTS + 5, &world), [("2".into(), "loud")]);
        assert_eq!(state(&alerts, NOW).arr("phones")[0].num("since"), None, "nothing kept the first one here but its sleep");
        answer(&mut alerts, Answer::Sent, NOW + LASTS + 6);
        assert_eq!(out(&mut alerts, NOW + LASTS + 7, &world), [("answered".into(), "later")]);
    }

    #[test]
    fn nothing_goes_out_in_the_quiet_hours() {
        let world = World { quiet: true, ..world() };
        let mut alerts = one();
        post(&mut alerts, 1, Kind::Asks, 7, NOW);
        assert_eq!(out(&mut alerts, NOW, &world), []);
        assert!(alerts.phones[0].waiting.is_empty());
    }

    #[test]
    fn a_phone_that_is_gone_is_forgotten_with_its_key_and_begins_anew() {
        for (answered, why) in [(Answer::Gone, "gone"), (Answer::Ended, "ended")] {
            let world = world();
            let mut alerts = one();
            post(&mut alerts, 1, Kind::Done, 7, NOW);
            out(&mut alerts, NOW, &world);
            answer(&mut alerts, answered, NOW + 1);
            assert!(alerts.phones.is_empty() && !alerts.none());
            let kept = String::from_utf8(alerts.encode(KEEPER)).unwrap();
            assert!(!kept.contains("\"key\"") && !kept.contains("A1A1"), "{kept}");
            let told = state(&alerts, NOW + 2);
            let told = &told.arr("phones")[0];
            assert_eq!((told.str("ended"), told.str("name"), told.num("at")), (Some(why), Some("iPhone"), Some((NOW + 1) as f64)));
            assert!(alerts.test(&id(1)).unwrap_err().contains("Turn them on"));
            alerts.add(&json(1, ""), true, |_| None, NOW + 3).unwrap();
            assert_eq!(state(&alerts, NOW).arr("phones").len(), 1);
            assert!(alerts.ended.is_empty());
        }
    }

    #[test]
    fn a_phone_stopped_here_stays_so_until_it_is_turned_on_anew_there() {
        let direct = format!(r#","direct":"{}""#, crate::hearing::base64(&[9; 32]));
        let mut alerts = Alerts::default();
        alerts.add(&json(1, &direct), true, |_| None, NOW).unwrap();
        alerts.stop(&id(1), NOW + 1);
        alerts.stop(&id(2), NOW + 1);
        assert!(alerts.phones.is_empty());
        assert_eq!(state(&alerts, NOW).arr("phones")[0].str("ended"), Some("stopped"));
        // Opened there, it says again that it wants them, by any name.
        let mut alerts = Alerts::decode(&alerts.encode(KEEPER), KEEPER).unwrap();
        for again in [json(1, ""), json(2, &direct)] {
            assert!(alerts.add(&again, true, |_| None, NOW + 2).unwrap_err().contains("were stopped on this computer"));
        }
        alerts.add(&json(3, ""), true, |_| None, NOW + 2).unwrap();
        alerts.add(&json(1, r#","anew":true"#), true, |_| None, NOW + 3).unwrap();
        assert_eq!((alerts.phones.len(), alerts.ended.len()), (2, 0));
    }

    #[test]
    fn a_relay_that_wants_less_is_left_alone_for_as_long_as_it_says() {
        let world = world();
        let mut alerts = one();
        post(&mut alerts, 1, Kind::Done, 7, NOW);
        out(&mut alerts, NOW, &world);
        answer(&mut alerts, Answer::Slow(40), NOW);
        assert_eq!(state(&alerts, NOW).arr("phones")[0].num("since"), None, "it answered");
        for later in 1..40 {
            assert_eq!(out(&mut alerts, NOW + later, &world), []);
        }
        assert_eq!(out(&mut alerts, NOW + 40, &world), [("1".into(), "loud")]);
        // What it cannot read is not sent it again.
        answer(&mut alerts, Answer::Refused, NOW + 41);
        assert_eq!(out(&mut alerts, NOW + 42, &world), []);
    }

    /// A window that said "Alerts on" there would have the person wait for
    /// what never comes.
    #[test]
    fn a_relay_that_takes_none_is_told_of_like_one_that_does_not_answer() {
        let world = world();
        let since = |alerts: &Alerts| state(alerts, NOW).arr("phones")[0].num("since").map(|at| at as u64);
        // One it refuses is let go, as it would be refused again.
        let mut alerts = one();
        for (number, at) in [(1, NOW), (2, NOW + 100)] {
            post(&mut alerts, number, Kind::Done, 7, at);
            assert_eq!(out(&mut alerts, at, &world).len(), 1);
            answer(&mut alerts, Answer::Refused, at + 1);
            assert_eq!(out(&mut alerts, at + 2, &world), []);
            assert_eq!(since(&alerts), Some(NOW + 1));
        }
        post(&mut alerts, 3, Kind::Done, 7, NOW + 200);
        out(&mut alerts, NOW + 200, &world);
        answer(&mut alerts, Answer::Sent, NOW + 201);
        assert_eq!(since(&alerts), None);
        // Asked again and again to wait, until the alert's hour is over.
        let slowed = |alerts: &mut Alerts, at: u64| {
            for now in at..at + LASTS {
                if !out(alerts, now, &world).is_empty() {
                    answer(alerts, Answer::Slow(600), now);
                }
                assert_eq!(since(alerts), None, "it may go yet");
            }
        };
        post(&mut alerts, 4, Kind::Done, 7, NOW + 300);
        slowed(&mut alerts, NOW + 300);
        assert_eq!(out(&mut alerts, NOW + 300 + LASTS, &world), []);
        assert_eq!(since(&alerts), Some(NOW + 300));
        // It says so until one goes, also where it only asked for time after
        // it was silent.
        post(&mut alerts, 5, Kind::Done, 7, NOW + 9000);
        out(&mut alerts, NOW + 9000, &world);
        answer(&mut alerts, Answer::Slow(1), NOW + 9000);
        assert_eq!(since(&alerts), Some(NOW + 300));
        out(&mut alerts, NOW + 9001, &world);
        answer(&mut alerts, Answer::Sent, NOW + 9001);
        assert_eq!(since(&alerts), None);
        // One that was read meanwhile did not have to go.
        post(&mut alerts, 6, Kind::Done, 7, NOW + 9100);
        slowed(&mut alerts, NOW + 9100);
        world.read.borrow_mut().insert(6);
        assert_eq!(out(&mut alerts, NOW + 9100 + LASTS, &world), []);
        assert_eq!(since(&alerts), None);
    }

    #[test]
    fn a_question_goes_before_what_programs_posted() {
        let world = world();
        let mut alerts = one();
        alerts.change(&id(1), r#"{"kinds":"asks,checks,done"}"#).unwrap();
        // A script in a Terminal posts more than goes out in a minute, and
        // then two agents ask.
        for n in 1..=20 {
            alerts.post(&format!("notice {n}"), &news(n, Kind::Checks, 0, NOW + n), NOW + n);
        }
        world.asks.borrow_mut().extend([7, 8]);
        post(&mut alerts, 21, Kind::Asks, 7, NOW + 30);
        post(&mut alerts, 22, Kind::Done, 9, NOW + 31);
        post(&mut alerts, 23, Kind::Asks, 8, NOW + 32);
        let mut seen = Vec::new();
        for now in NOW + 40..NOW + 44 {
            seen.extend(out(&mut alerts, now, &world).into_iter().map(|(number, _)| number));
            answer(&mut alerts, Answer::Sent, now);
        }
        assert_eq!(seen, ["21", "23", "1", "2"]);
    }

    /// So the alerts to a phone that nobody opens any more end, whatever it
    /// said of its address.
    #[test]
    fn an_address_ends_in_ninety_one_days_at_most() {
        let world = world();
        for (said, ends) in [(NOW + 90 * 24 * 3600, NOW + 90 * 24 * 3600), (NOW + AHEAD + 1, NOW + AHEAD), (9_999_999_999, NOW + AHEAD)] {
            let mut alerts = Alerts::default();
            alerts.add(&json(1, "").replace(&(NOW + 90 * 24 * 3600).to_string(), &said.to_string()), true, |_| None, NOW).unwrap();
            assert_eq!(state(&alerts, NOW).arr("phones")[0].num("until"), Some(ends as f64));
            alerts.tend(ends - 1, &world);
            assert_eq!(alerts.phones.len(), 1);
            alerts.tend(ends, &world);
            assert!(alerts.phones.is_empty());
        }
    }

    /// One that signs in over SSH has no certificate: it is told by the name
    /// this computer keeps it under.
    #[test]
    fn a_removed_phone_that_came_over_ssh_is_silent_too() {
        let world = world();
        *world.devices.borrow_mut() = Some(vec![id(9)]);
        let mut alerts = Alerts::default();
        alerts.add(&json(1, &format!(r#","device":"{}""#, id(9))), true, |mark| world.paired(mark), NOW).unwrap();
        post(&mut alerts, 1, Kind::Done, 1, NOW);
        assert_eq!(out(&mut alerts, NOW, &world).len(), 1);
        answer(&mut alerts, Answer::Sent, NOW);
        // What cannot be read says nothing of it.
        *world.devices.borrow_mut() = None;
        alerts.revoked(|mark| world.paired(mark), |device| world.known(device));
        assert!(!alerts.none());
        *world.devices.borrow_mut() = Some(Vec::new());
        post(&mut alerts, 2, Kind::Done, 2, NOW + 60);
        assert_eq!(out(&mut alerts, NOW + 60, &world), []);
        assert!(alerts.none(), "its key is gone too");
    }

    #[test]
    fn revoked_means_silent() {
        let mark = crate::hearing::base64(&[9; 32]);
        let direct = format!(r#","direct":"{mark}""#);
        let world = world();
        *world.members.borrow_mut() = Some(vec![vec![9; 32]]);
        let mut alerts = Alerts::default();
        alerts.add(&json(1, &direct), true, |mark| world.paired(mark), NOW).unwrap();
        post(&mut alerts, 1, Kind::Done, 1, NOW);
        assert_eq!(out(&mut alerts, NOW, &world).len(), 1);
        answer(&mut alerts, Answer::Sent, NOW);
        // A list that cannot be read is not one without it: it waits.
        *world.members.borrow_mut() = None;
        post(&mut alerts, 2, Kind::Done, 2, NOW + 1);
        assert_eq!(out(&mut alerts, NOW + 1, &world), []);
        *world.members.borrow_mut() = Some(vec![vec![9; 32]]);
        assert_eq!(out(&mut alerts, NOW + 1 + LOOKS, &world).len(), 1);
        answer(&mut alerts, Answer::None(String::new()), NOW + 20);
        // Revoked, while one still waits to be tried again.
        *world.members.borrow_mut() = Some(vec![vec![8; 32]]);
        assert_eq!(out(&mut alerts, NOW + 60, &world), []);
        assert!(alerts.none(), "its key is gone too");
        // Read by a window or a phone, it is gone before anything is sent.
        alerts.add(&json(1, &direct), true, |_| Some(true), NOW).unwrap();
        alerts.revoked(|mark| world.paired(mark), |device| world.known(device));
        assert!(alerts.none());
        // Said while its access was taken back, or with a mark Direct never
        // gave: refused, as nothing would ever end it.
        assert!(alerts.add(&json(1, &direct), true, |mark| world.paired(mark), NOW).unwrap_err().contains("not paired with this computer any more"));
        assert!(alerts.none());
        // Where there is no Direct, as on Linux, its mark says nothing: it is
        // let go only where it is asked for.
        alerts.add(&json(1, &direct), false, |mark| world.paired(mark), NOW).unwrap();
        alerts.revoked(|mark| world.paired(mark), |device| world.known(device));
        assert!(!alerts.none());
        alerts.remove(&id(1));
        assert!(alerts.none());
    }

    #[test]
    fn a_phone_is_told_once_a_week_before_its_address_ends_and_then_no_more() {
        let world = world();
        let mut alerts = one();
        let until = alerts.phones[0].until;
        assert_eq!(out(&mut alerts, until - WARNS - 1, &world), []);
        assert_eq!(alerts.wait(until - WARNS - 1), Some(1));
        assert_eq!(out(&mut alerts, until - WARNS, &world), [("renew".into(), "quiet")]);
        answer(&mut alerts, Answer::Sent, until - WARNS);
        assert_eq!(out(&mut alerts, until - 1, &world), []);
        // Not looked at every second until then.
        assert_eq!(alerts.wait(until - WARNS + 5), Some(3600));
        assert_eq!(out(&mut alerts, until, &world), []);
        assert_eq!(state(&alerts, until).arr("phones")[0].str("ended"), Some("ended"));
        // In quiet hours it waits for their end, and is not asked for all
        // the time.
        let mut alerts = one();
        let quiet = World { quiet: true, ..self::world() };
        assert_eq!(out(&mut alerts, until - WARNS + 9, &quiet), []);
        assert_eq!(alerts.wait(until - WARNS + 9), Some(900));
        // An address given anew ends later, and is told of anew.
        alerts.phones[0].warned = true;
        alerts.add(&json(1, "").replace(&until.to_string(), &(until + 99).to_string()), true, |_| None, NOW).unwrap();
        assert!(!alerts.phones[0].warned);
    }

    #[test]
    fn a_test_goes_whatever_the_hour_and_says_how_it_went() {
        let world = World { quiet: true, ..world() };
        for (said, word) in [(Answer::Sent, "sent"), (Answer::Slow(9), "slow down"), (Answer::Refused, "none"), (Answer::None("x".into()), "none")] {
            let mut alerts = one();
            alerts.change(&id(1), r#"{"kinds":""}"#).unwrap();
            alerts.test(&id(1)).unwrap();
            assert!(alerts.tests(&id(1)));
            assert_eq!(out(&mut alerts, NOW, &world), [("test".into(), "loud")]);
            assert!(alerts.tests(&id(1)), "it is on its way");
            answer(&mut alerts, said, NOW + 2);
            assert!(!alerts.tests(&id(1)));
            let told = state(&alerts, NOW + 3);
            let test = told.arr("phones")[0].get("test").unwrap().clone();
            assert_eq!((test.num("at"), test.str("answer")), (Some((NOW + 2) as f64), Some(word)));
            assert_eq!(out(&mut alerts, NOW + 600, &world), []);
        }
        assert!(one().test(&id(2)).is_err());
    }

    #[test]
    fn an_answer_to_what_went_to_the_address_before_says_nothing_of_the_new_one() {
        let world = world();
        let mut alerts = one();
        post(&mut alerts, 1, Kind::Done, 7, NOW);
        out(&mut alerts, NOW, &world);
        let serial = alerts.phones[0].serial;
        alerts.add(&json(1, ""), true, |_| None, NOW + 1).unwrap();
        assert_eq!(out(&mut alerts, NOW + 2, &world), [("1".into(), "loud")], "it goes to the new one");
        // Heard of only now, while that one is on its way.
        alerts.came((&id(1), serial), &Answer::Gone, NOW + 3);
        assert_eq!(alerts.phones.len(), 1);
        assert!(alerts.phones[0].going.is_some());
    }

    #[test]
    fn the_same_phone_set_up_anew_takes_its_own_place() {
        let direct = format!(r#","direct":"{}""#, crate::hearing::base64(&[9; 32]));
        let mut alerts = Alerts::default();
        alerts.add(&json(1, &direct), true, |_| Some(true), NOW).unwrap();
        alerts.add(&json(2, &direct), true, |_| Some(true), NOW).unwrap();
        assert_eq!(alerts.phones.iter().map(|phone| phone.id.clone()).collect::<Vec<_>>(), [id(2)]);
        // Others are phones of their own, up to a number.
        for n in 3..=PHONES as u8 + 1 {
            alerts.add(&json(n, ""), true, |_| None, NOW).unwrap();
        }
        assert!(alerts.add(&json(99, ""), true, |_| None, NOW).unwrap_err().contains("20 phones at most"));
        alerts.add(&json(5, ""), true, |_| None, NOW).unwrap();
    }

    #[test]
    fn what_a_phone_says_of_itself_is_checked() {
        let mut alerts = Alerts::default();
        let good = json(1, "");
        for (was, now) in [
            (id(1), "x".to_owned()),
            (id(1), id(1).to_uppercase().replace("01", "AB")),
            (crate::hearing::base64(&[1; 32]), crate::hearing::base64(&[1; 31])),
            ("https://alerts.example.com".into(), "http://alerts.example.com".into()),
            ("https://alerts.example.com".into(), "https://alerts.example.com/path".into()),
            ("https://alerts.example.com".into(), "https://a@b.example.com".into()),
            ("https://alerts.example.com".into(), "file:///etc/passwd".into()),
            ("https://alerts.example.com".into(), "https://alerts.example.com\\nurl = x".into()),
            ("A1A1".repeat(10), "short".into()),
            ("A1A1".repeat(10), "A1A1 A1A1A1A1A1A1".into()),
            ((NOW + 90 * 24 * 3600).to_string(), "-1".into()),
        ] {
            let bad = good.replace(&was, &now);
            assert_ne!(bad, good, "{was}");
            assert_eq!(alerts.add(&bad, true, |_| None, NOW), Err(UNREAD.into()), "{bad}");
        }
        assert_eq!(alerts.add("[]", true, |_| None, NOW), Err(UNREAD.into()));
        assert!(alerts.add(&good, true, |_| None, NOW + 91 * 24 * 3600).unwrap_err().contains("has ended"));
        assert!(alerts.none());
        for relay in ["http://127.0.0.1:8787", "http://localhost:1", "http://[::1]:9", "https://a-b.example.com:8443"] {
            alerts.add(&good.replace("https://alerts.example.com", relay), true, |_| None, NOW).unwrap();
        }
        // A name of several lines, or none.
        alerts.add(&good.replace("iPhone", "a\\nb"), true, |_| None, NOW).unwrap();
        assert_eq!(alerts.phones[0].name, "a b");
        alerts.change(&id(1), r#"{"name":"  "}"#).unwrap();
        assert_eq!(alerts.phones[0].name, "Phone");
    }

    #[test]
    fn what_waits_outlives_the_core_and_is_let_go_with_its_keeper() {
        let world = world();
        let mut alerts = one();
        world.asks.borrow_mut().extend([1, 2]);
        alerts.used(NOW);
        post(&mut alerts, 1, Kind::Asks, 1, NOW);
        out(&mut alerts, NOW + 30, &world);
        answer(&mut alerts, Answer::Sent, NOW + 30);
        post(&mut alerts, 2, Kind::Asks, 2, NOW + 40);
        let kept = alerts.encode(KEEPER);
        let again = Alerts::decode(&kept, KEEPER).unwrap();
        assert_eq!(again.encode(KEEPER), kept);
        let (phone, was) = (&again.phones[0], &alerts.phones[0]);
        assert_eq!((&phone.waiting, &phone.shown, &phone.key, phone.micros), (&was.waiting, &was.shown, &was.key, was.micros));
        assert_eq!(again.awaited(), Some(NOW + 30 + ANSWER));
        assert_eq!((again.used, again.away(NOW + 60)), (Some(NOW), false));
        // Another Keeper's Terminals have these numbers after a restart.
        let anew = Alerts::decode(&kept, (KEEPER.0, KEEPER.1 + 1)).unwrap();
        assert!(anew.phones[0].waiting.is_empty() && anew.phones[0].shown.is_empty() && anew.used.is_none());
        assert_eq!(anew.phones[0].address, was.address);
        for torn in [&kept[..kept.len() - 1], b"", b"{}", b"\xff"] {
            assert!(Alerts::decode(torn, KEEPER).is_none());
        }
    }

    #[test]
    fn no_box_leaves_before_its_count_is_kept() {
        let world = world();
        let mut alerts = one();
        assert!(alerts.take_changed());
        post(&mut alerts, 1, Kind::Done, 7, NOW);
        assert!(alerts.take_changed());
        out(&mut alerts, NOW, &world);
        assert!(alerts.take_changed());
        let count = alerts.phones[0].micros;
        assert_eq!(Alerts::decode(&alerts.encode(KEEPER), KEEPER).unwrap().phones[0].micros, count);
        // A clock set back does not count again what was counted.
        answer(&mut alerts, Answer::None(String::new()), NOW);
        alerts.phones[0].again = 0;
        alerts.tend(NOW, &world);
        alerts.next(NOW, 5, &world);
        assert_eq!(alerts.phones[0].micros, count + 1);
    }

    #[test]
    fn the_request_to_the_relay_says_nothing_of_what_is_in_the_box() {
        let world = world();
        let mut alerts = one();
        let mut said = news(1, Kind::Asks, 7, NOW);
        (said.title, said.words, said.row) = ("Claude Code asks you".into(), "Which key?".into(), "Fix the flaky retry test".into());
        alerts.post("terminal 7", &said, NOW);
        alerts.tend(NOW, &world);
        let job = alerts.next(NOW, 1, &world).remove(0);
        let body = job.body();
        let all = J::parse(&body).unwrap();
        assert_eq!(all.members().iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["address", "box", "mark", "how", "keep"]);
        let opened = sealed::tests::opened(&Key([1; 32]), all.str("box").unwrap()).unwrap();
        let opened = J::parse(&opened).unwrap();
        assert_eq!((opened.str("title"), opened.str("words"), opened.str("row")), (Some("Claude Code asks you"), Some("Which key?"), Some("Fix the flaky retry test")));
        for part in ["Claude", "Which", "flaky", "terminal", "studio"] {
            assert!(!body.contains(part), "{part}");
        }
        assert!(body.len() < 8 << 10);
    }

    #[test]
    fn one_never_heard_of_again_is_sent_again() {
        let world = world();
        let mut alerts = one();
        post(&mut alerts, 1, Kind::Done, 7, NOW);
        assert_eq!(out(&mut alerts, NOW, &world).len(), 1);
        assert_eq!(alerts.wait(NOW), Some(LOST));
        assert_eq!(out(&mut alerts, NOW + LOST - 1, &world), []);
        assert_eq!(out(&mut alerts, NOW + LOST, &world), []);
        assert_eq!(out(&mut alerts, NOW + LOST + AGAIN[0], &world), [("1".into(), "loud")]);
    }

    #[test]
    fn the_state_tells_neither_key_nor_address() {
        let mut alerts = one();
        alerts.add(&json(2, &format!(r#","direct":"{}""#, crate::hearing::base64(&[9; 32]))), true, |_| Some(true), NOW).unwrap();
        alerts.end(&id(2), "gone", NOW);
        let text = alerts.state(NOW, "studio", false, Some(((22 * 60, 8 * 60), true)));
        let all = J::parse(&text).unwrap();
        let quiet = all.get("quiet").unwrap();
        assert_eq!((quiet.str("from"), quiet.str("to"), quiet.flag("now"), all.str("sends")), (Some("22:00"), Some("08:00"), true, Some("curl")));
        assert!(!text.contains("A1A1") && !text.contains(&crate::hearing::base64(&[1; 32])), "{text}");
    }
}

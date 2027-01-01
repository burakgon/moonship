//! `moonship network phone`: what a phone asks this computer about the
//! others, one message and one answer (`message`). Over SSH the phone begins
//! it itself, over Direct this Mac's App does so for a phone whose
//! certificate it has verified (`connection`).
//!
//! Here a phone says who it is, on every connection, and is known by that
//! from then on; here it gets the other computers, gives them back, and has
//! a person's answer to an agent's question passed on. What it may do is in
//! its record alone (`records`), never in what it says.

use super::asks::{self, Question};
use super::connection::Connection;
use super::message::{self, Answer, Asked, Failed, Here, Phone, Reached, State, Told, Want, Which, You};
use super::records::{self, Kept, Record, of_pin};
use super::{changing, direct, me, phones, revision};
use crate::bridge::known::{self, Known, Link};
use std::io;
use std::sync::mpsc;
use std::time::Duration;

/// What only a phone does, as a program is told that it cannot.
pub const CANNOT: &str = "speak for a phone";

/// How long a phone may take to say what it wants.
const SAYS: Duration = Duration::from_secs(20);

/// How long the phone waits at most for how it finds this computer from now
/// on: else it hears that the next time.
const FINDS: Duration = Duration::from_millis(1500);

/// How long a phone that leaves has to read its last answer.
const HEARS: Duration = Duration::from_secs(2);

/// How often it is kept that a phone was here, in seconds: a person is told
/// the day of it.
const KEEPS: u64 = 600;

pub fn run() -> Result<(), String> {
    crate::who::told(Some(std::process::id())).refuse(CANNOT)?;
    let told = Told::read(&said()?).ok_or("That is not what a phone of Moonship says.")?;
    let (answer, goes) = answer(&told, Connection::mine().as_ref())?;
    let sent = message::send(&mut io::stdout().lock(), &answer.json()).map_err(|e| e.to_string());
    let Some(record) = goes else { return sent };
    // It is none of the phones any more. What is left ends its connections,
    // perhaps the one this answer goes on: it has that first.
    heard();
    super::shut_out(&record)?;
    sent
}

/// Waits until the phone has the answer, which it says by saying no more: a
/// moment at most.
fn heard() {
    let (tell, ended) = mpsc::channel();
    let waits = move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        let _ = tell.send(());
    };
    if std::thread::Builder::new().name("phone".into()).spawn(waits).is_ok() {
        let _ = ended.recv_timeout(HEARS);
    }
}

/// What comes on standard input, for so long at most: a phone that went
/// away in the middle of a word leaves nothing waiting.
fn said() -> Result<String, String> {
    let (tell, said) = mpsc::channel();
    let hears = move || drop(tell.send(message::receive(&mut io::stdin().lock())));
    std::thread::Builder::new().name("phone".into()).spawn(hears).map_err(|e| e.to_string())?;
    said.recv_timeout(SAYS).map_err(|_| "The phone said nothing.".to_owned())?.map_err(|e| e.to_string())
}

/// By what a phone came in, where that is more than its word.
struct Came<'a> {
    by: By<'a>,
    /// When somebody let it in by that.
    since: u64,
}

enum By<'a> {
    /// The certificate that it showed over Direct.
    Pin(&'a str),
    /// The key that it showed on the road. It is let in by its record alone,
    /// so one that was removed is not, whenever that was.
    Link(&'a str),
}

/// Since when Direct lets in whoever has this certificate. It did as the
/// connection began; where a person took it back since, what comes in the
/// moment before that connection ends is nobody's word any more.
fn since(pin: &str) -> Result<u64, String> {
    let folder = direct::folder().ok_or("This account has no home folder.")?;
    let paired = direct::paired(&folder)?.into_iter().find(|paired| paired.hex() == pin);
    paired.map(|paired| paired.since()).ok_or_else(|| format!("{} does not let this phone in any more.", me::name()))
}

/// The answer, and the record of the phone where it leaves with it.
fn answer(told: &Told, connection: Option<&Connection>) -> Result<(Answer, Option<Record>), String> {
    let came = match connection {
        Some(Connection::Direct(pin)) => Some(Came { by: By::Pin(pin), since: since(pin)? }),
        Some(Connection::Link(key)) => Some(Came { by: By::Link(key), since: 0 }),
        _ => None,
    };
    let here = me::name();
    let saved: Vec<String> = known::all()?.into_iter().map(|computer| computer.name).collect();
    let mut heard = changing(|kept| Ok(hear(kept, told, came.as_ref(), &saved, &here, records::now())))?;
    if let (Some(connection), Heard::Known(_)) = (connection, &heard.phone) {
        connection.is(&told.phone.id);
    }
    for (ask, yes) in heard.answers.drain(..) {
        if let Err(why) = asks::answer(ask, yes, super::allowed) {
            heard.failed.push(Failed { what: "answer", computer: String::new(), why });
        }
    }
    // The number first: what changes from here on makes it another one, and
    // the phone asks again.
    let revision = revision::now();
    let phones = phones::all().all;
    let (record, you) = match heard.phone {
        Heard::Removed => (None, None),
        Heard::Known(record) => {
            // As it is by now: what it has just allowed may be about itself.
            let (name, record) = match phones.iter().find(|phone| phone.record.id == record.id) {
                Some(phone) => (phone.name.clone(), phone.record.clone()),
                None => (records::called(std::slice::from_ref(&record)).remove(0), record),
            };
            let you = You { name, all: record.computers == Some(Which::All) };
            (Some(record), Some(you))
        }
        Heard::Unread(record) => {
            let you = You { name: records::called(std::slice::from_ref(&record)).remove(0), all: false };
            (Some(record), Some(you))
        }
    };
    let (computers, asks) = match &record {
        Some(record) => {
            let computers = known::all()?;
            (computers.iter().map(|computer| reached(computer, record, &here)).collect(), asked(asks::waiting(), &record.id, &phones, &computers))
        }
        None => (Vec::new(), Vec::new()),
    };
    let (system, kind) = me::about();
    // It has its record by now, and with that it comes in.
    let link = if you.is_some() && !told.phone.link.is_empty() { crate::road::own_way(FINDS) } else { None };
    let here = Here { id: me::id()?, name: here, kind, system: system.into(), moonship: crate::update::Version::current().to_string(), link };
    Ok((Answer { revision, here, you, computers, asks, failed: heard.failed }, heard.goes))
}

/// What agents ask a person for, as the phone with this id is told: it shows
/// each question, also one about another phone.
fn asked(waiting: Vec<Question>, id: &str, phones: &[phones::Phone], computers: &[Known]) -> Vec<Asked> {
    let phone = |id: &str| phones.iter().find(|phone| phone.record.id == id);
    let there = |name: &str| computers.iter().any(|computer| computer.name == name);
    let still = waiting.into_iter().filter_map(|question| question.still(|id| phone(id).is_some(), there));
    still
        .filter_map(|Question { id: ask, by, project, wish, .. }| {
            Some(Asked { id: ask, by, project, phone: phone(&wish.phone)?.name.clone(), you: wish.phone == id, adds: wish.adds, leaves: wish.leaves, all: wish.all })
        })
        .collect()
}

/// A saved computer as this phone is told of it.
fn reached(computer: &Known, record: &Record, here: &str) -> Reached {
    let (state, why) = match computer.link {
        Link::Online => (State::Online, String::new()),
        Link::Making => (State::Away, String::new()),
        Link::Away(trouble) => (State::Away, trouble.says(&computer.name, here)),
        Link::Off => (State::Off, String::new()),
    };
    let (system, kind) = known::about(&computer.name).unwrap_or(("", super::picture::Kind::Desktop));
    Reached {
        name: computer.name.clone(),
        title: computer.name.clone(),
        id: computer.id.clone(),
        kind,
        system: system.into(),
        moonship: computer.version.map(|version| version.to_string()).unwrap_or_default(),
        state,
        why,
        yours: record.may(&computer.name),
    }
}

/// Who spoke.
#[derive(Debug, PartialEq, Eq)]
enum Heard {
    Known(Record),
    /// One that a person removed here, and that nobody wants known again.
    Removed,
    /// Its record is there and cannot be read: as it says of itself, and
    /// with nothing that it may do.
    Unread(Record),
}

/// What came of what was said.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    phone: Heard,
    failed: Vec<Failed>,
    /// A person's answers to questions, which are the Core's to take.
    answers: Vec<(u64, bool)>,
    /// What was kept of the phone, where it leaves: every way in that it has
    /// here is to be shut (`super::shut_out`).
    goes: Option<Record>,
}

/// Takes in what a phone says, in the order it was done on it. `came` is the
/// certificate that Direct lets it in by, none over SSH; `saved` are the names
/// of the computers here.
fn hear(kept: &mut Kept, told: &Told, came: Option<&Came>, saved: &[String], here: &str, now: u64) -> Outcome {
    let mut outcome = Outcome { phone: Heard::Removed, failed: Vec::new(), answers: Vec::new(), goes: None };
    let failed = |what, computer: &str, why: String| Failed { what, computer: computer.to_owned(), why };
    // What cannot be read holds up nobody who leaves: it is taken for a
    // phone that nothing is known of.
    if told.wants.contains(&Want::Forget) {
        kept.unread.retain(|id| *id != told.phone.id);
    }
    if kept.garbled(&told.phone.id) {
        let mut record = Record::new(&told.phone.id, now);
        record.hear(&told.phone, now);
        let why = format!("What {here} knows of this phone could not be read. Remove the phone there, and connect it again.");
        for want in &told.wants {
            match want {
                Want::Use(Which::These(names)) | Want::Leave(Which::These(names)) => {
                    let what = if matches!(want, Want::Use(_)) { "use" } else { "leave" };
                    outcome.failed.extend(names.iter().map(|name| failed(what, name, why.clone())));
                }
                Want::Use(Which::All) => outcome.failed.push(failed("use", "", why.clone())),
                Want::Leave(Which::All) => outcome.failed.push(failed("leave", "", why.clone())),
                Want::Name(_) => outcome.failed.push(failed("name", "", why.clone())),
                Want::Join => outcome.failed.push(failed("join", "", why.clone())),
                // A person answers for themselves, whatever is kept here.
                Want::Answer { ask, yes } => outcome.answers.push((*ask, *yes)),
                Want::Forget => {}
            }
        }
        outcome.phone = Heard::Unread(record);
        return outcome;
    }
    let mut record = record(kept, &told.phone, came.map(|came| &came.by), now);
    if let (Some(came), Some(removed)) = (came, record.removed) {
        if came.since > removed {
            // Somebody has let it in again: it has connected anew.
            record.comes_back(now);
        } else {
            // It was removed, and Direct was not told of it yet, or that was
            // cut short.
            outcome.goes = Some(record.clone());
        }
    }
    for want in &told.wants {
        match want {
            Want::Join if record.removed.is_some() => record.comes_back(now),
            Want::Join => {}
            // Also one that is removed already, or that nothing was known of:
            // whatever it says from now on, it is not known by that.
            Want::Forget => {
                record.hear(&told.phone, record.seen);
                record.goes(now);
                outcome.goes = Some(record.clone());
            }
            _ if record.removed.is_some() => {}
            Want::Use(Which::All) => record.computers = Some(Which::All),
            Want::Use(Which::These(names)) => {
                let (there, gone): (Vec<String>, Vec<String>) = names.iter().cloned().partition(|name| saved.contains(name));
                record.gets(&there);
                outcome.failed.extend(gone.iter().map(|name| failed("use", name, format!("{here} has no computer called {name} any more."))));
            }
            Want::Leave(Which::All) => record.computers = Some(Which::These(Vec::new())),
            Want::Leave(Which::These(names)) => record.loses(names, saved),
            Want::Name(name) => record.named.clone_from(name),
            Want::Answer { ask, yes } => outcome.answers.push((*ask, *yes)),
        }
    }
    if record.removed.is_none() {
        outcome.goes = None;
        let seen = record.seen;
        record.hear(&told.phone, now);
        // What it showed counts, and not what it says of that.
        if let Some(Came { by: By::Link(key), .. }) = came {
            record.link = (*key).to_owned();
        }
        for other in kept.phones.iter_mut().filter(|other| !record.link.is_empty() && other.link == record.link) {
            other.link.clear();
        }
        record.ssh |= came.is_none();
        if (seen..seen + KEEPS).contains(&now) {
            record.seen = seen;
        }
        record.keeps(saved);
        outcome.phone = Heard::Known(record.clone());
    }
    kept.phones.push(record);
    outcome
}

/// The record of the phone that speaks, taken out of `kept`, or a new one.
/// It is known by its id, and by the certificate or the key that it came
/// with: whoever has that is the phone it was given to, whatever it calls
/// itself since.
fn record(kept: &mut Kept, told: &Phone, by: Option<&By>, now: u64) -> Record {
    let mut take = |is: &dyn Fn(&Record) -> bool| kept.phones.iter().position(is).map(|at| kept.phones.remove(at));
    let own = take(&|record| record.id == told.id);
    let same = by.and_then(|by| {
        take(&|record| match by {
            By::Pin(pin) => record.goes_by(&of_pin(pin)),
            By::Link(key) => record.link == *key,
        })
    });
    let mut record = match (own, same) {
        (Some(mut own), Some(same)) => {
            own.takes(same);
            own
        }
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => Record::new(&told.id, now),
    };
    record.id.clone_from(&told.id);
    if let Some(By::Pin(pin)) = by {
        record.came_with(pin);
    }
    record
}

/// A phone that was here has gone: that is when it was here last.
pub fn left() {
    let Some(connection) = Connection::mine() else { return };
    let theirs = |record: &Record| record.removed.is_none() && phones::of(record, &connection);
    // Most that come are other computers, for which nothing is written.
    if !records::Records::own().and_then(|records| records.all()).is_ok_and(|kept| kept.phones.iter().any(theirs)) {
        return;
    }
    let _ = changing(|kept| {
        for record in kept.phones.iter_mut().filter(|record| theirs(record)) {
            record.seen = record.seen.max(records::now());
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "8f1c02d47ab95e3360cc1f2a9b7e54d1";
    const B: &str = "0c4f6d2e8a1b4c5d9e7f3a2b1c0d9e8f";
    const HERE: &str = "MacBook Pro";

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn these(all: &[&str]) -> Which {
        Which::These(names(all))
    }

    /// The same as it is kept once somebody has decided it.
    fn has(all: &[&str]) -> Option<Which> {
        Some(these(all))
    }

    /// An iPhone that says this.
    fn says(id: &str, wants: &[Want]) -> Told {
        let word = str::to_owned;
        let phone = Phone { id: id.into(), name: word("iPhone 17 Pro"), model: word("iPhone 17 Pro"), kind: super::super::picture::Kind::Phone, system: word("iOS 27.3"), app: word("0.43.0"), key: String::new(), direct: String::new(), link: String::new() };
        Told { phone, wants: wants.to_vec() }
    }

    /// What is kept, and what came of it, once that was heard at `now`: over
    /// SSH, or with that certificate, by which it was let in just before.
    fn heard(kept: &mut Kept, told: &Told, pin: Option<&str>, now: u64) -> Outcome {
        heard_since(kept, told, pin.map(|pin| Came { by: By::Pin(pin), since: now }), now)
    }

    fn heard_since(kept: &mut Kept, told: &Told, came: Option<Came>, now: u64) -> Outcome {
        let outcome = hear(kept, told, came.as_ref(), &names(&["studio", "pc"]), HERE, now);
        let mut ids: Vec<_> = kept.phones.iter().map(|record| record.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), kept.phones.len(), "no phone is kept twice");
        outcome
    }

    #[test]
    fn a_phone_keeps_what_it_was_given_while_the_folder_of_computers_is_away() {
        crate::alone::alone(|dir| {
            use std::fs;
            use std::os::unix::fs::symlink;
            let disk = dir.join("disk");
            let away = dir.join("away");
            fs::create_dir(&disk).unwrap();
            fs::write(disk.join("studio"), "dev@studio\n").unwrap();
            symlink(&disk, dir.join("bridges")).unwrap();
            let records = records::Records::own().unwrap();
            let granted = || records.one(A).unwrap().unwrap().may("studio");
            answer(&says(A, &[Want::Use(these(&["studio"]))]), None).unwrap();
            assert!(granted());
            fs::rename(&disk, &away).unwrap();
            let _ = answer(&says(A, &[]), None);
            fs::rename(&away, &disk).unwrap();
            answer(&says(A, &[]), None).unwrap();
            assert!(granted(), "what it asks each time took that away");
        });
    }

    #[test]
    fn a_phone_that_only_says_who_it_is_is_known_and_gets_nothing() {
        let mut kept = Kept::default();
        let outcome = heard(&mut kept, &says(A, &[]), None, 100);
        let [record] = &kept.phones[..] else { panic!("{kept:?}") };
        assert_eq!((record.name.as_str(), record.system.as_str(), record.added, record.seen), ("iPhone 17 Pro", "iOS 27.3", 100, 100));
        assert_eq!(record.computers, None);
        assert_eq!(outcome, Outcome { phone: Heard::Known(record.clone()), failed: vec![], answers: vec![], goes: None });
        // That it is still here is not written down each time it says so.
        heard(&mut kept, &says(A, &[]), None, 130);
        assert_eq!(kept.phones[0].seen, 100);
        heard(&mut kept, &says(A, &[]), None, 100 + KEEPS);
        assert_eq!(kept.phones[0].seen, 100 + KEEPS);
    }

    #[test]
    fn a_phone_gets_and_gives_back_computers_in_the_order_it_was_done() {
        let mut kept = Kept::default();
        let outcome = heard(&mut kept, &says(A, &[Want::Use(these(&["studio", "attic"])), Want::Name("Alex\u{2019}s phone".into()), Want::Answer { ask: 7, yes: true }]), None, 1);
        assert_eq!(kept.phones[0].computers, has(&["studio"]));
        assert_eq!(kept.phones[0].named, "Alex\u{2019}s phone");
        assert_eq!(outcome.failed, [Failed { what: "use", computer: "attic".into(), why: "MacBook Pro has no computer called attic any more.".into() }]);
        assert_eq!(outcome.answers, [(7, true)]);
        // What it calls itself never takes the place of what a person did.
        heard(&mut kept, &says(A, &[Want::Use(Which::All)]), None, 2);
        assert_eq!((kept.phones[0].named.as_str(), &kept.phones[0].computers), ("Alex\u{2019}s phone", &Some(Which::All)));
        heard(&mut kept, &says(A, &[Want::Leave(these(&["studio"]))]), None, 3);
        assert_eq!(kept.phones[0].computers, has(&["pc"]));
        heard(&mut kept, &says(A, &[Want::Use(these(&["studio"])), Want::Leave(Which::All)]), None, 4);
        assert_eq!(kept.phones[0].computers, has(&[]));
    }

    #[test]
    fn a_removed_phone_is_known_again_by_a_persons_word_alone_and_with_no_computer() {
        let mut kept = Kept::default();
        heard(&mut kept, &says(A, &[Want::Use(Which::All), Want::Name("Alex".into())]), None, 1);
        kept.phones[0].removed = Some(2);
        let before = kept.clone();
        for wants in [&[][..], &[Want::Use(Which::All)], &[Want::Name("x".into()), Want::Answer { ask: 7, yes: true }]] {
            let outcome = heard(&mut kept, &says(A, wants), None, 3);
            assert_eq!(outcome, Outcome { phone: Heard::Removed, failed: vec![], answers: vec![], goes: None });
            assert_eq!(kept, before);
        }
        // One press brings it and its computers back, and where one of them
        // is gone, the others and the phone all the same.
        let outcome = heard(&mut kept, &says(A, &[Want::Join, Want::Use(these(&["studio", "attic"]))]), None, 4);
        let [record] = &kept.phones[..] else { panic!("{kept:?}") };
        assert_eq!((record.removed, record.added, record.named.as_str(), &record.computers), (None, 4, "Alex", &has(&["studio"])));
        assert_eq!(outcome.phone, Heard::Known(record.clone()));
        assert_eq!(outcome.failed.len(), 1);
        // Of one that is known it is no wish: it keeps what it has.
        heard(&mut kept, &says(A, &[Want::Join]), None, 5);
        assert_eq!(kept.phones[0].computers, has(&["studio"]));
    }

    #[test]
    fn a_phone_that_this_computer_was_removed_on_is_removed_here_and_no_other_is() {
        let pin = "ab".repeat(32);
        let mut kept = Kept::default();
        heard(&mut kept, &says(A, &[Want::Use(Which::All), Want::Name("Alex".into())]), Some(&pin), 1);
        heard(&mut kept, &says(B, &[Want::Use(Which::All)]), Some(&"cd".repeat(32)), 1);
        let other = kept.by_id(B).cloned();
        // What it did before holds until then, and says nothing more.
        let outcome = heard(&mut kept, &says(A, &[Want::Leave(these(&["pc"])), Want::Answer { ask: 7, yes: false }, Want::Forget]), None, 5);
        assert_eq!((&outcome.phone, &outcome.failed[..], &outcome.answers[..]), (&Heard::Removed, &[][..], &[(7, false)][..]));
        assert_eq!((kept.here().len(), kept.by_id(A).unwrap().removed, kept.by_id(B).cloned()), (1, Some(5), other));
        // Its certificate is known still: that way in is to be shut.
        assert_eq!(outcome.goes.unwrap().pins, [pin.as_str()]);
        // Said again, as where the answer was lost, it is no fault.
        let outcome = heard(&mut kept, &says(A, &[Want::Forget]), None, 6);
        assert_eq!((outcome.phone, outcome.failed), (Heard::Removed, vec![]));
        assert_eq!(kept.by_id(A).unwrap().removed, Some(5));
        // A question that was on its way meanwhile makes it no new phone, also
        // where Direct has not heard yet that it lets it in no more. That is a
        // person's to do, who adds this computer on it again.
        assert_eq!(heard(&mut kept, &says(A, &[]), None, 6).phone, Heard::Removed);
        let late = heard_since(&mut kept, &says(A, &[]), Some(Came { by: By::Pin(&pin), since: 1 }), 6);
        assert_eq!((late.phone, late.goes.unwrap().pins), (Heard::Removed, vec![pin]));
        heard(&mut kept, &says(A, &[Want::Join]), None, 9);
        assert_eq!((kept.by_id(A).unwrap().named.as_str(), &kept.by_id(A).unwrap().computers), ("Alex", &None));
    }

    #[test]
    fn a_phone_that_nothing_is_known_of_or_that_cannot_be_read_leaves_all_the_same() {
        for unread in [vec![], vec![A.to_owned()]] {
            let mut kept = Kept { phones: vec![], unread };
            let outcome = heard(&mut kept, &says(A, &[Want::Forget]), Some(&"ab".repeat(32)), 1);
            assert_eq!((outcome.phone, outcome.failed), (Heard::Removed, vec![]));
            assert!(outcome.goes.is_some() && kept.here().is_empty() && kept.unread.is_empty());
            assert_eq!(heard(&mut kept, &says(A, &[]), None, 2).phone, Heard::Removed);
        }
    }

    #[test]
    fn a_phone_that_direct_let_in_again_has_connected_anew() {
        let pin = "ab".repeat(32);
        let mut kept = Kept::default();
        heard(&mut kept, &says(A, &[Want::Use(Which::All)]), Some(&pin), 1);
        assert_eq!(kept.phones[0].pins, [pin.as_str()]);
        kept.phones[0].removed = Some(2);
        let outcome = heard(&mut kept, &says(A, &[]), Some(&"cd".repeat(32)), 3);
        assert!(matches!(outcome.phone, Heard::Known(_)));
        assert_eq!((kept.phones[0].removed, &kept.phones[0].computers), (None, &None));
    }

    /// Who removes a phone that they lost has to hear of it.
    #[test]
    fn that_a_phone_ever_signed_in_over_ssh_is_kept_however_it_comes_since() {
        let pin = "ab".repeat(32);
        let mut kept = Kept::default();
        heard(&mut kept, &says(A, &[]), Some(&pin), 1);
        assert!(!kept.phones[0].ssh);
        heard(&mut kept, &says(A, &[]), None, 2);
        heard(&mut kept, &says(A, &[]), Some(&pin), 3);
        assert!(kept.phones[0].ssh);
        // Nor does it end where the phone is removed and connected again.
        heard(&mut kept, &says(A, &[Want::Forget]), Some(&pin), 4);
        heard_since(&mut kept, &says(A, &[]), Some(Came { by: By::Pin(&pin), since: 5 }), 5);
        assert!(kept.phones[0].removed.is_none() && kept.phones[0].ssh);
    }

    #[test]
    fn what_a_person_did_for_a_phone_before_it_said_who_it_is_is_its_own() {
        let pin = "ab".repeat(32);
        let nameless = Record { named: "Alex".into(), pins: vec![pin.clone()], computers: has(&["studio"]), ..Record::new(&of_pin(&pin), 1) };
        let mut kept = Kept { phones: vec![nameless.clone()], unread: vec![] };
        heard(&mut kept, &says(A, &[]), Some(&pin), 5);
        let [record] = &kept.phones[..] else { panic!("{kept:?}") };
        assert_eq!((record.id.as_str(), record.named.as_str(), record.added, &record.computers), (A, "Alex", 1, &has(&["studio"])));

        // The same phone was here before, over SSH, and has more already.
        let own = Record { named: "Alex\u{2019}s phone".into(), computers: has(&["pc"]), ..Record::new(A, 3) };
        let mut kept = Kept { phones: vec![nameless, own], unread: vec![] };
        heard(&mut kept, &says(A, &[]), Some(&pin), 5);
        let [record] = &kept.phones[..] else { panic!("{kept:?}") };
        assert_eq!((record.named.as_str(), record.added, &record.computers), ("Alex\u{2019}s phone", 1, &has(&["pc", "studio"])));
    }

    #[test]
    fn two_phones_of_one_model_are_two_and_one_that_is_set_up_anew_is_the_same() {
        let pin = "ab".repeat(32);
        let mut kept = Kept::default();
        heard(&mut kept, &says(A, &[Want::Use(these(&["studio"]))]), Some(&pin), 1);
        heard(&mut kept, &says(B, &[]), Some(&"cd".repeat(32)), 2);
        assert_eq!(records::called(&kept.phones), ["iPhone 17 Pro", "iPhone 17 Pro 2"]);
        assert_eq!(kept.by_id(B).unwrap().computers, None);
        // Its app made itself another id, and has its certificate still.
        let another = "11".repeat(16);
        heard(&mut kept, &says(&another, &[]), Some(&pin), 3);
        assert_eq!(kept.phones.len(), 2);
        assert_eq!(kept.by_id(&another).unwrap().computers, has(&["studio"]));
    }

    #[test]
    fn a_phone_whose_record_cannot_be_read_gets_nothing_and_changes_nothing() {
        let mut kept = Kept { phones: vec![], unread: vec![A.into()] };
        let outcome = heard(&mut kept, &says(A, &[Want::Use(these(&["studio"])), Want::Use(Which::All), Want::Join]), None, 1);
        assert_eq!(kept, Kept { phones: vec![], unread: vec![A.into()] });
        assert_eq!(outcome.failed.iter().map(|failed| (failed.what, failed.computer.as_str())).collect::<Vec<_>>(), [("use", "studio"), ("use", ""), ("join", "")]);
        let Heard::Unread(record) = outcome.phone else { panic!() };
        assert!(!record.may("studio"));
    }

    #[test]
    fn a_computer_that_is_gone_from_here_is_gone_from_every_phone_that_speaks() {
        let mut kept = Kept { phones: vec![Record { computers: has(&["attic", "studio"]), ..Record::new(A, 1) }], unread: vec![] };
        heard(&mut kept, &says(A, &[]), None, 2);
        assert_eq!(kept.phones[0].computers, has(&["studio"]));
    }
}

//! The computers and phones of one person as one network: who each of them
//! is, what is connected with what, and what a phone may reach through this
//! computer (ADR 0071).
//!
//! - `picture`: what the map in Settings shows and `moonship network` tells.
//! - `message`: what a phone and a computer say to each other about it.
//! - `phone`: what a phone is told, and what it may change.
//! - `records`: what is kept of each phone; `direct`: which phones Moonship
//!   Direct lets in; `phones`: the two together.
//! - `connection`: which phone a process here works for.
//! - `joining`: connecting a new one with this Mac.
//! - `command`: `moonship network`, for a person and for an agent; `asks`:
//!   what a person is asked to allow an agent.
//! - `me`: what this computer is.
//! - `revision`: the number by which a phone sees that something changed.
//!
//! The other computers are `bridge::known`, and the way of a phone to one of
//! them is `bridge::through`.

pub mod asks;
pub mod command;
pub mod connection;
pub mod direct;
pub mod joining;
pub mod me;
pub mod message;
pub mod phone;
pub mod phones;
pub mod picture;
pub mod records;
pub mod revision;

use asks::{Question, Wish};
use crate::bridge::{
    self,
    known::{self, Known, Link},
    through,
};
use message::Which;
use phones::Phone;
use picture::{Ask, Device, How, Id, Kind, Line, Picture, Stands};
use records::{Kept, Record, Records, of_pin};

/// `moonship network …`.
pub fn run(args: &[&str]) -> Result<(), String> {
    if bridge::selected().is_some() {
        return Err("Each computer keeps its own phones: run moonship network in a Terminal there.".into());
    }
    match args {
        ["phone"] => phone::run(),
        _ => command::run(args),
    }
}

/// What a person changes on the map, or an agent asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// These two are connected from now on: a phone with a computer, or this
    /// computer with one that was disconnected.
    Connect(Id, Id),
    Disconnect(Id, Id),
    /// The phone has all computers, also one that is added later. Or no
    /// longer all: it keeps those that are here now.
    All(Id, bool),
    /// Every phone has all computers, and every computer that a person
    /// disconnected is connected.
    Everything,
    /// A person's name for a phone. An empty one: what it calls itself.
    Rename(Id, String),
    /// The phone is not known here any more, and reaches nothing here.
    Remove(Id),
    /// A person's answer to an agent's question, by its number.
    Answer(u64, bool),
}

/// Everything as it stands now. It reads files and asks the Core: never on
/// the window's own thread.
pub fn picture() -> Picture {
    let revision = revision::now();
    let computers = known::all();
    let phones = phones::all();
    let ways = through::open();
    let unread = unread(computers.is_err(), &phones);
    let computers = computers.unwrap_or_default();
    let here = {
        let (system, kind) = me::about();
        let moonship = crate::update::Version::current().to_string();
        Device { id: Id::Here, former: None, name: me::name(), kind, stands: Stands::Here, why: String::new(), system: system.into(), moonship, all: false, undecided: false, older: false, ssh: false }
    };
    let name = here.name.clone();
    let mut devices = vec![here];
    devices.extend(computers.iter().map(|computer| other(computer, &name)));
    devices.extend(phones.all.iter().map(|phone| held(phone, &name)));
    devices.extend(phones.garbled.iter().map(|id| garbled(id, &name)));
    let used = |phone: &Record, computer: &Known| ways.iter().any(|way| way.phone == phone.id && way.computer == computer.name);
    let mut lines: Vec<Line> = computers.iter().filter_map(|computer| Some(Line { ends: [Id::Here, Id::Computer(computer.name.clone())], how: how(&computer.link)? })).collect();
    for phone in &phones.all {
        let id = Id::Phone(phone.record.id.clone());
        lines.push(Line { ends: [id.clone(), Id::Here], how: if phone.here { How::InUse } else { How::Idle } });
        for computer in computers.iter().filter(|computer| phone.record.may(&computer.name)) {
            let how = if used(&phone.record, computer) { How::InUse } else { How::Idle };
            lines.push(Line { ends: [id.clone(), Id::Computer(computer.name.clone())], how });
        }
    }
    lines.extend(phones.garbled.iter().map(|id| Line { ends: [Id::Phone(id.clone()), Id::Here], how: How::Idle }));
    let phones_unread = phones.missing.then(|| not_read("its phones"));
    let mut picture = Picture { revision, devices, lines, asks: Vec::new(), unread, phones_unread };
    for question in asks::waiting() {
        asks_for(&mut picture, question);
    }
    picture
}

/// Puts what an agent asks for into the picture: a line for each computer
/// that the phone would get. Nobody is asked of a phone or a computer that is
/// not here any more.
fn asks_for(picture: &mut Picture, question: Question) {
    let there = |id: Id| picture.device(&id).is_some();
    let Some(question) = question.still(|phone| there(Id::Phone(phone.into())), |computer| there(Id::Computer(computer.into()))) else { return };
    let Question { id, by, project, wish, until, .. } = question;
    let ids = |names: Vec<String>| names.into_iter().map(Id::Computer).collect::<Vec<_>>();
    let ask = Ask { id, by, project, phone: Id::Phone(wish.phone), adds: ids(wish.adds), leaves: ids(wish.leaves), all: wish.all, until };
    for computer in &ask.adds {
        if picture.line(&ask.phone, computer).is_none() {
            picture.lines.push(Line { ends: [ask.phone.clone(), computer.clone()], how: How::Asked(ask.id) });
        }
    }
    picture.asks.push(ask);
}

/// How the line between this computer and another stands: none where a
/// person disconnected it. One that is away belongs to this one all the same,
/// perhaps for days.
fn how(link: &Link) -> Option<How> {
    match link {
        Link::Online => Some(How::InUse),
        Link::Making => Some(How::Making),
        Link::Away(_) => Some(How::Idle),
        Link::Off => None,
    }
}

fn not_read(what: &str) -> String {
    format!("What {} knows of {what} could not be read.", picture::this())
}

/// What the page says where some of it cannot be read, in place of a map
/// that would say that there is none.
fn unread(computers: bool, phones: &phones::Phones) -> Option<String> {
    match (computers, phones.missing, phones.garbled.len()) {
        (true, ..) => Some(not_read("the other computers")),
        (_, true, _) => Some(not_read("its phones")),
        (_, _, 1) => Some(not_read("one of its phones")),
        (_, _, 2..) => Some(not_read("some of its phones")),
        _ => None,
    }
}

fn other(computer: &Known, here: &str) -> Device {
    let (stands, why) = match computer.link {
        Link::Online => (Stands::Online, String::new()),
        Link::Making => (Stands::Away, String::new()),
        Link::Away(trouble) => (Stands::Away, trouble.says(&computer.name, here)),
        Link::Off => (Stands::Off, String::new()),
    };
    let (system, kind) = known::about(&computer.name).unwrap_or(("", Kind::Desktop));
    let moonship = computer.version.map(|version| version.to_string()).unwrap_or_default();
    Device { id: Id::Computer(computer.name.clone()), former: None, name: computer.name.clone(), kind, stands, why, system: system.into(), moonship, all: false, undecided: false, older: false, ssh: false }
}

fn held(phone: &Phone, here: &str) -> Device {
    let Phone { record, .. } = phone;
    let stands = match (phone.here, phone.older()) {
        (true, _) => Stands::Present,
        (_, true) => Stands::Since(record.added),
        _ => Stands::Seen(record.seen),
    };
    let why = if phone.shut { format!("{here} does not let {} in any more. Connect it again.", phone.name) } else { String::new() };
    Device {
        id: Id::Phone(record.id.clone()),
        former: record.pins.last().map(|pin| of_pin(pin)).filter(|former| *former != record.id).map(Id::Phone),
        name: phone.name.clone(),
        kind: record.kind,
        stands,
        why,
        system: record.system.clone(),
        moonship: record.app.clone(),
        all: record.computers == Some(Which::All),
        undecided: record.computers.is_none(),
        older: phone.older(),
        ssh: record.ssh,
    }
}

/// One whose record cannot be read: a person can only take it away. Whether
/// it ever signed in over SSH stood there too, so they hear that it may.
fn garbled(id: &str, here: &str) -> Device {
    let why = format!("What {here} knows of this phone could not be read. Remove it, and connect it again.");
    Device { id: Id::Phone(id.into()), former: None, name: "Phone".into(), kind: Kind::Phone, stands: Stands::Since(0), why, system: String::new(), moonship: String::new(), all: false, undecided: false, older: true, ssh: true }
}

/// Makes a change, or says in a sentence why it could not be made. It writes
/// files and may wait for another computer: never on the window's own thread.
pub fn change(change: Change) -> Result<(), String> {
    match change {
        Change::Connect(one, other) => match ends(one, other) {
            Ends::Phone(id, Some(name)) => of(&id, |record| {
                record.gets(&[name]);
                Ok(())
            }),
            Ends::Computer(name) => bridge::change("connect", &name, "").map_err(|_| stays_away(&name)),
            // Those two are connected as long as the phone is one of here.
            Ends::Phone(_, None) => Ok(()),
            Ends::Neither => Err("These two cannot be connected here.".into()),
        },
        Change::Disconnect(one, other) => match ends(one, other) {
            Ends::Phone(id, Some(name)) => {
                let saved = saved()?;
                of(&id, |record| {
                    record.loses(&[name], &saved);
                    Ok(())
                })
            }
            Ends::Computer(name) => bridge::change("disconnect", &name, ""),
            Ends::Phone(_, None) => Err(format!("Remove the phone to disconnect it from {}.", picture::this())),
            Ends::Neither => Err("These two are not connected here.".into()),
        },
        Change::All(Id::Phone(id), all) => {
            let saved = saved()?;
            of(&id, |record| {
                record.computers = Some(if all { Which::All } else { Which::These(saved.into_iter().filter(|name| record.may(name)).collect()) });
                Ok(())
            })
        }
        Change::Everything => everything(),
        Change::Rename(Id::Phone(id), name) => of(&id, |record| {
            record.named = message::said(&name, message::NAME);
            Ok(())
        }),
        Change::Remove(Id::Phone(id)) => remove(&id),
        Change::All(..) | Change::Rename(..) | Change::Remove(_) => Err("Only a phone has that.".into()),
        Change::Answer(id, yes) => asks::answer(id, yes, allowed),
    }
}

/// Does what a person allowed, or wants at a shell: the phone gets the one and
/// loses the other. A computer that was removed since is no longer to be had,
/// and then nothing is changed.
fn allowed(wish: &Wish) -> Result<(), String> {
    let saved = saved()?;
    if let Some(gone) = wish.adds.iter().find(|name| !saved.contains(name)) {
        return Err(format!("{} has no computer called {gone} any more.", me::name()));
    }
    of(&wish.phone, |record| {
        if wish.all {
            record.computers = Some(Which::All);
        }
        record.gets(&wish.adds);
        if !wish.leaves.is_empty() {
            record.loses(&wish.leaves, &saved);
        }
        Ok(())
    })
}

/// Which two of the map a change is about.
enum Ends {
    /// A phone, and the other computer; or this one.
    Phone(String, Option<String>),
    /// This computer and another.
    Computer(String),
    Neither,
}

fn ends(one: Id, other: Id) -> Ends {
    match (one, other) {
        (Id::Phone(id), Id::Computer(name)) | (Id::Computer(name), Id::Phone(id)) => Ends::Phone(id, Some(name)),
        (Id::Phone(id), Id::Here) | (Id::Here, Id::Phone(id)) => Ends::Phone(id, None),
        (Id::Here, Id::Computer(name)) | (Id::Computer(name), Id::Here) => Ends::Computer(name),
        _ => Ends::Neither,
    }
}

/// Why another computer is not reached though a person has just asked for
/// it: from here on Moonship goes on trying by itself.
fn stays_away(name: &str) -> String {
    let here = me::name();
    match known::named(name).map(|computer| computer.link) {
        Some(Link::Away(trouble)) => trouble.says(name, &here),
        Some(_) => format!("{name} does not answer."),
        None => format!("{here} has no computer called {name} any more."),
    }
}

/// The names of the computers that are saved here.
fn saved() -> Result<Vec<String>, String> {
    Ok(known::all()?.into_iter().map(|computer| computer.name).collect())
}

/// Every phone that can has all computers, and each computer that a person
/// disconnected is connected again. What does not answer is no reason to
/// leave out the others, nor to say that it was not done: Moonship goes on
/// trying.
fn everything() -> Result<(), String> {
    let computers = known::all()?;
    changing(|kept| {
        for phone in kept.phones.iter_mut().filter(|phone| phone.removed.is_none() && phone.told()) {
            phone.computers = Some(Which::All);
        }
        Ok(())
    })?;
    std::thread::scope(|scope| {
        for computer in computers.iter().filter(|computer| computer.link == Link::Off) {
            scope.spawn(|| bridge::change("connect", &computer.name, ""));
        }
    });
    Ok(())
}

/// Changes what is kept of a phone, also of one that has no record yet
/// (`phones::record`).
fn of(id: &str, change: impl FnOnce(&mut Record) -> Result<(), String>) -> Result<(), String> {
    let paired = direct::folder().map_or(Ok(Vec::new()), |folder| direct::paired(&folder))?;
    changing(|kept| {
        if kept.garbled(id) {
            return Err(format!("What {} knows of this phone could not be read. Remove it, and connect it again.", picture::this()));
        }
        change(phones::record(kept, id, &paired).ok_or("This phone is not here any more.")?)
    })
}

/// Removes a phone, and every way in that it has here. Direct first: where
/// that cannot be, nothing has happened to the phone. Then what is kept of
/// it, by which each of its ways through this computer ends (`through`). A
/// phone that this computer is removed on goes the same way, by its own word
/// (`message::Want::Forget`).
fn remove(id: &str) -> Result<(), String> {
    let paired = direct::folder().map_or(Ok(Vec::new()), |folder| direct::paired(&folder))?;
    let nameless = || paired.iter().find(|paired| of_pin(&paired.hex()) == id).map(phones::unknown);
    let kept = Records::own()?.all()?;
    let mut record = kept.here().into_iter().find(|record| record.goes_by(id)).or_else(nameless).unwrap_or_else(|| Record::new(id, records::now()));
    shut_direct(&record)?;
    changing(|kept| {
        // It is written anew, as one that was removed, also where it could
        // not be read: else a phone that signs in over SSH would be a new one
        // in the next moment.
        if kept.garbled(id) {
            kept.unread.retain(|unread| unread != id);
            kept.phones.push(Record { removed: Some(records::now()), ..Record::new(id, records::now()) });
        }
        // It may have said who it is in the moment since.
        for phone in kept.phones.iter_mut().filter(|phone| phone.removed.is_none() && phone.goes_by(id)) {
            phone.goes(records::now());
            record.clone_from(phone);
        }
        Ok(())
    })?;
    end_connections(&record);
    Ok(())
}

/// Shuts every way in that a phone has here, which is none of its phones any
/// more.
fn shut_out(record: &Record) -> Result<(), String> {
    let shut = shut_direct(record);
    end_connections(record);
    shut
}

/// Direct lets it in no more, and ends what it has within a second.
fn shut_direct(record: &Record) -> Result<(), String> {
    let Some(folder) = direct::folder() else { return Ok(()) };
    for paired in direct::paired(&folder)?.iter().filter(|paired| record.pins.contains(&paired.hex())) {
        direct::revoke(&folder, &paired.pin)?;
    }
    Ok(())
}

/// Ends what it has here over SSH. That it signs in again is not Moonship's
/// to refuse: then it is nobody this computer knows.
fn end_connections(record: &Record) {
    for connection in bridge::connections_of(|connection| phones::of(record, connection)) {
        let _ = bridge::change("disconnect", &connection, "");
    }
}

/// A computer is no longer saved here: no phone has it any more, nor one
/// that is added later under its name.
pub fn forget(name: &str) {
    known::forget(name);
    let has = |record: &Record| matches!(&record.computers, Some(Which::These(names)) if names.iter().any(|kept| kept == name));
    if !Records::own().and_then(|records| records.all()).is_ok_and(|kept| kept.phones.iter().any(has)) {
        return;
    }
    // Where that fails, the phone loses it as it says its next word.
    let _ = changing(|kept| {
        for record in &mut kept.phones {
            if let Some(Which::These(names)) = &mut record.computers {
                names.retain(|kept| kept != name);
            }
        }
        Ok(())
    });
}

/// Changes what is kept of the phones, and has all of them and every window
/// know that there is something new.
fn changing<T>(change: impl FnOnce(&mut Kept) -> Result<T, String>) -> Result<T, String> {
    let mut other = false;
    let made = Records::own()?.change(|kept| {
        let before = told(kept);
        let made = change(kept)?;
        other = told(kept) != before;
        Ok(made)
    })?;
    if other {
        revision::rises();
    }
    Ok(made)
}

/// All that anybody is told of the phones, but when each was here last.
fn told(kept: &Kept) -> (Vec<Record>, Vec<String>) {
    let mut phones: Vec<Record> = kept.phones.iter().map(|phone| Record { seen: 0, ..phone.clone() }).collect();
    phones.sort_by(|a, b| a.id.cmp(&b.id));
    (phones, kept.unread.clone())
}

/// The number that stands in the list of projects of this computer, for a
/// phone that this process works for and that can ask it: none for anybody
/// else. A Moonship that says no number is an older one to a phone.
pub fn number() -> Option<u64> {
    connection::Connection::mine().map(|_| revision::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::known::Trouble;

    #[test]
    fn a_phone_goes_on_being_meant_by_what_it_was_known_by_before_it_said_who_it_is() {
        let pin = "ab".repeat(32);
        let record = Record { pins: vec!["cd".repeat(32), pin.clone()], ..Record::new(&of_pin(&pin), 5) };
        let mut phone = Phone { record, name: "Phone".into(), here: true, shut: false };
        assert_eq!(held(&phone, "studio").former, None);
        phone.record.id = "8f1c02d47ab95e3360cc1f2a9b7e54d1".into();
        assert_eq!(held(&phone, "studio").former, Some(Id::Phone(of_pin(&pin))));
        // One that signs in over SSH said who it is from the first.
        phone.record.pins.clear();
        assert_eq!(held(&phone, "studio").former, None);
    }

    #[test]
    fn only_a_way_that_is_being_made_is_drawn_as_one() {
        assert_eq!(how(&Link::Making), Some(How::Making));
        // It may be asleep for days, and belongs to this computer all along.
        assert_eq!(how(&Link::Away(Trouble::Silent)), Some(How::Idle));
        assert_eq!((how(&Link::Online), how(&Link::Off)), (Some(How::InUse), None));
    }
}

//! A start that makes, brings or adds what it goes into first (0.50): a new
//! project, a repository cloned from a server, a folder that is none yet. The
//! computer it is for does all of it, once: the client names the press by a
//! key of its own and may ask again with it, as where the answer was lost on
//! its way, and nothing is made twice ([`record`]). It makes exactly the
//! folder that was shown, or says in one sentence why not. What a person
//! ordered lies on this computer before the answer goes out, and is carried
//! out here with or without the window or the phone it came from: a clone by a
//! process of its own ([`clone`], [`coming`]), and what is to start in it, or
//! waits for anything else, by a program in its Terminal ([`place`]).
mod clone;
pub(crate) mod coming;
pub(crate) mod first;
mod fetch;
mod order;
pub(crate) mod place;
pub(crate) mod private;
#[cfg(test)]
pub(crate) mod reads_back;
mod record;

use super::making::{self, Made};
use super::places::{Stands, Taken};
use super::tools::tilde;
use super::{checkout, cloning, creation, exchange, settings};
use crate::chat::journal;
use crate::chat::js::J;
pub(super) use clone::ready_for;
pub(super) use coming::{abandoned, in_tabs, kept_for, starts};
use order::{Kind, Order};
#[cfg(test)]
pub(crate) use order::{Awaited, Behind};
pub(crate) use order::Start;
use record::{Record, now_ns, step};
pub(crate) use record::{BESIDE, beside};
use std::io;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

/// What is said to a key that is none.
const KEY: &str = "A start is named by a key of 32 hexadecimal digits.";

/// `projects begin KEY ORDER`, `marked` as a program's by the Bridge of the
/// computer it was given on, where that is another one.
pub(super) fn answer(core: &mut UnixStream, key: &str, text: &str, marked: bool) -> Result<String, String> {
    if !super::valid_id(key) {
        return Err(KEY.into());
    }
    if text.len() > order::MOST {
        return Err("What goes with a start is up to 64 KB. Put the rest into a file, and attach that.".into());
    }
    if let Some(held) = cloning::keys() {
        Record::sweep(&held);
    }
    // Whoever asks with the same key meanwhile hears what became of it.
    let _turn = Record::turn(key)?;
    if let Some(mut record) = Record::known(key)? {
        return again(core, &mut record);
    }
    let mut order = Order::parse(text)?;
    if let Some(start) = &order.start {
        ready(start)?;
    }
    // What may hold a login goes to Git and is kept nowhere.
    let mut told = J::parse(text).unwrap_or_else(J::obj);
    let address = super::address::without_credentials(&order.address);
    if order.kind == Kind::Clone {
        told.set("address", address.as_str());
    }
    // Whose it is: what a person began counts as written by them.
    let person = !marked && super::granted_here(core, false, "settings-access").is_ok();
    // Files with a key in them are a person's to offer from another computer:
    // a program would name any project of theirs there. Its order goes on
    // without them.
    if !person {
        order.from = None;
        told.remove("from");
    }
    let mut record = Record::new(key, &told.text());
    record.set("address", super::address::place(&address).map_or(address, |place| place.origin()));
    record.set("person", person);
    carry_out(core, &mut record, &order)
}

/// An order that was given before, asked about again.
fn again(core: &mut UnixStream, record: &mut Record) -> Result<String, String> {
    // Its clone was given words since, and is that order's.
    if let Some(next) = Some(record.str("next")).filter(|next| *next != record.key).and_then(Record::read) {
        return Ok(told(&next));
    }
    match record.step() {
        step::THERE | step::COMING => Ok(told(record)),
        step::OVER => Err("That was taken back.".into()),
        // Its start went, and nobody heard whether it came: it is never sent
        // again by itself.
        step::STARTING => {
            record.set("warning", format!("Its start may have been made. Look at {}.", named(record.str("folder"))));
            record.set("step", step::THERE);
            let _ = record.write();
            Ok(told(record))
        }
        _ => {
            let order = Order::parse(record.str("order"))?;
            carry_out(core, record, &order)
        }
    }
}

/// What an order's answer says of what became of it.
fn told(record: &Record) -> String {
    let coming = record.flag("clone") && record.step() == step::COMING;
    let mut told = J::obj().with("version", 1u64).with("key", record.key.as_str()).with("id", record.str("id")).with("folder", record.str("folder")).with("state", if coming { "coming" } else { "there" });
    if record.num("terminal") > 0 {
        told.set("terminal", record.num("terminal"));
    }
    for word in ["git", "commit"] {
        if let Some(said) = record.get(word) {
            told.set(word, said.clone());
        }
    }
    if !record.str("warning").is_empty() {
        told.set("warning", record.str("warning"));
    }
    told.text()
}

/// What a person calls a folder: its last name.
fn named(folder: &str) -> &str {
    folder.rsplit('/').next().unwrap_or(folder)
}

/// That what starts can start here, before anything is made for it.
fn ready(start: &Start) -> Result<(), String> {
    if start.agent.is_empty() {
        return Ok(());
    }
    // The words are as long as they like: a chat takes them itself.
    let task = start.says().then_some("first words");
    creation::checked(&start.options(task))
}

fn carry_out(core: &mut UnixStream, record: &mut Record, order: &Order) -> Result<String, String> {
    if record.step() != step::MADE {
        match order.kind {
            Kind::New => {
                let again = record.step() == step::MAKING && born_since(&order.folder, record.num("making"));
                let new = new_at(core, &order.folder, &order.title, again, || {
                    record.set("making", now_ns());
                    record.set("step", step::MAKING);
                    record.write()
                })?;
                record.set("git", new.made.git);
                record.set("commit", new.made.commit);
                record.set("warning", new.made.why);
                there(record, &new.id, &new.folder);
            }
            Kind::Add => {
                let listed = in_the_list(core, &order.folder);
                let (id, folder) = add(core, &order.folder)?;
                record.set("added", !listed);
                there(record, &id, &folder);
            }
            Kind::Clone => return clone::carry_out(core, record, order),
        }
    }
    start_in(core, record, order)
}

/// The project of an order stands: what is to start in it begins there, or,
/// where it waits for something, its own program has it begin.
fn start_in(core: &mut UnixStream, record: &mut Record, order: &Order) -> Result<String, String> {
    let (id, folder) = (record.str("id").to_owned(), record.str("folder").to_owned());
    if let Some(start) = &order.start {
        // The first to begin in one that was cloned alone asks what such a
        // clone asks.
        let first = place::asks(&id)?.filter(|_| !start.agent.is_empty());
        if first.is_some() || waits(start) {
            if let Some(first) = first {
                record.set("asks", true);
                record.set("address", first.str("address"));
                record.set("asked", first.key);
            }
            match open(core, record, start, &folder) {
                Ok(()) => return Ok(told(record)),
                Err(why) => also(record, &why),
            }
        } else {
            record.set("step", step::STARTING);
            record.write()?;
            // An agent's own program has no other way to hear of a file.
            let words = start.files.iter().fold(start.words.clone(), |words, file| words + &crate::chat::path_words(&J::obj().with("path", file.as_str())));
            let point = place::point(record, order);
            if let Some(note) = first::of(record, order) {
                first::says(core, &start.agent, &note);
            }
            match place::put(core, &id, start, Some(words.as_str()).filter(|words| !words.trim().is_empty()), order.apart, &point) {
                Ok((terminal, warning)) => {
                    record.set("terminal", terminal);
                    also(record, &warning);
                }
                // The project stands: what was to start in it did not, and the
                // words are the client's still.
                Err(why) => also(record, &why),
            }
        }
    }
    record.set("step", step::THERE);
    let _ = record.write();
    Ok(told(record))
}

/// The start of an agent in the project of row `id`, as the word `how`
/// (`share`, `create`) has it, where that was cloned alone and nothing began
/// in it yet: it waits until a person said whether they trust the folder, as
/// one that was ordered with its clone does, and begins as it was asked for
/// then. None where it begins as any other.
pub(super) fn first_start(core: &mut UnixStream, how: &str, id: &str, title: &str, args: &[&str]) -> Option<Result<String, String>> {
    let first = match place::asks(id) {
        Ok(first) => first?,
        Err(why) => return Some(Err(why)),
    };
    let start = match creation::agent_of(args, how == "create") {
        Ok(("", ..)) => return None,
        Ok((agent, words, choice)) => Start { agent: agent.to_owned(), words: words.unwrap_or_default().to_owned(), choice, ..Start::default() },
        Err(why) => return Some(Err(why)),
    };
    // What is wrong with it is said as of any other.
    if how == "create" && title.is_empty() && !start.says() || !Path::new(first.str("folder")).is_dir() {
        return None;
    }
    let order = J::obj().with("kind", "add").with("folder", first.str("folder")).with("place", if how == "create" { "branch" } else { "folder" }).with("start", start.told());
    let key = match crate::consult::receipt() {
        Ok(key) => key,
        Err(why) => return Some(Err(why)),
    };
    let mut record = Record::new(&key, &order.text());
    for word in ["id", "folder", "address"] {
        record.set(word, first.str(word));
    }
    let asked = args.chunks(2).filter(|pair| pair[0] != "--task").flatten();
    record.set("args", J::Arr([how, title].iter().chain(asked).map(|word| J::from(*word)).collect()));
    record.set("person", super::granted_here(core, false, "settings-access").is_ok());
    record.set("asks", true);
    record.set("asked", first.key.as_str());
    let folder = first.str("folder").to_owned();
    Some(open(core, &mut record, &start, &folder).map(|()| J::obj().with("version", 1u64).with("terminal", record.num("terminal")).with("name", title).text()))
}

/// Whether a start cannot begin at once: a file is on its way, a chat has
/// files to take along, or its words are more than a command takes.
fn waits(start: &Start) -> bool {
    let long = !start.chats() && start.words.len() + start.files.iter().map(|file| file.len() + 8).sum::<usize>() > super::TASK_LIMIT;
    !start.awaits.is_empty() || start.chats() && !start.files.is_empty() || long
}

/// Opens the Terminal of a start that waits, in the folder `at`: its program
/// there takes what is written meanwhile.
fn open(core: &mut UnixStream, record: &mut Record, start: &Start, at: &str) -> Result<(), String> {
    record.set("chat", journal::new_id()?);
    record.set("opened", now_ns());
    record.set("in", at);
    record.set("words", start.says());
    record.set("step", step::COMING);
    record.write()?;
    let terminal = exchange(core, false, &["begin-open", &record.key])?;
    record.set("terminal", terminal.trim().parse::<u64>().map_err(|_| super::CHECK)?);
    record.write()
}

/// Adds `folder` by the id it has had since it was on its way, or finds the
/// project it is by now: its id.
pub(super) fn add_as(id: &str, folder: &str) -> Result<String, String> {
    patiently(crate::cli::connect, &["begin-add", id, folder])
}

/// The clone `id` did not come to its end: its person hears of it, and what
/// waited for it closes. Where Moonship was shut down nothing waits, and it is
/// not begun for that: whoever begins it finds the clone in the list.
pub(super) fn over(id: &str) {
    let _ = patiently(|| crate::cli::connect_running()?.ok_or_else(|| io::ErrorKind::NotConnected.into()), &["begin-over", id]);
}

/// Asks the Moonship that `reach` leads to, and asks again for a while where it
/// does not answer: it may just be taking an update.
fn patiently(reach: impl Fn() -> io::Result<UnixStream>, args: &[&str]) -> Result<String, String> {
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        let asked = reach().map_err(|_| None).and_then(|mut core| exchange(&mut core, false, args).map_err(Some));
        match asked {
            Ok(answer) => return Ok(answer),
            Err(Some(why)) if why != super::UPDATE => return Err(why),
            Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(300)),
            Err(_) => return Err(super::UPDATE.into()),
        }
    }
}

/// Nothing was to start in the clone of the order `key`: whoever starts
/// something in it first is asked whether its folder is trusted. Noted before
/// it is in the list, since a start may come as soon as it is: one of which
/// that could not be noted does not come there by itself.
pub(super) fn asks_first(key: &str) -> Result<(), String> {
    Record::change(key, |record| record.set("asks", true))
}

/// That clone is there: the project `id`.
pub(super) fn is_there(key: &str, id: &str, folder: &str, amiss: &str) {
    if let Some(above) = Path::new(folder).parent().and_then(Path::to_str) {
        settings::note_place(above);
    }
    let _ = Record::change(key, |record| {
        record.set("id", id);
        also(record, amiss);
        record.set("step", step::THERE);
    });
}

/// The project of an order is there, by its id and its folder.
fn there(record: &mut Record, id: &str, folder: &str) {
    record.set("id", id);
    record.set("folder", folder);
    record.set("step", step::MADE);
    // Only what is made once more by a second press is to be on the disk for
    // sure; that is, before.
    let _ = record.write();
}

/// One more sentence to be said with the answer.
fn also(record: &mut Record, why: &str) {
    if !why.is_empty() {
        let before = record.str("warning");
        let said = if before.is_empty() { why.to_owned() } else { format!("{before} {why}") };
        record.set("warning", said);
    }
}

/// Whether `folder` was made after the moment `since`, in nanoseconds: where
/// an order says it was about to make it, by that order.
fn born_since(folder: &str, since: u64) -> bool {
    let born = Path::new(folder).symlink_metadata().ok().filter(std::fs::Metadata::is_dir).and_then(|meta| meta.created().ok()).and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
    // A disk may keep times by the second or two.
    born.is_some_and(|born| born.as_nanos() as u64 + 2_000_000_000 > since) && since > 0
}

/// A project that was made.
pub(super) struct New {
    pub id: String,
    pub folder: String,
    pub made: Made,
}

/// Makes the project `title` at `folder`, as `projects new` does.
pub(super) fn new_project(core: &mut UnixStream, folder: &str, title: &str) -> Result<New, String> {
    new_at(core, folder, title, false, || Ok(()))
}

/// Why nothing new can be made at a folder, in one sentence.
fn free(stands: &Stands) -> Result<(), String> {
    match &stands.taken {
        Taken::Free => {}
        Taken::Project(_) => return Err(format!("{} is a project already.", tilde(&stands.folder))),
        Taken::Folder | Taken::File => return Err(making::is_there(&stands.folder)),
    }
    if !stands.writes {
        let above = stands.makes.first().map_or(stands.folder.as_path(), |first| first.as_path()).parent().unwrap_or(Path::new("/"));
        return Err(if above.is_dir() { format!("Nothing can be written in {}.", tilde(above)) } else { format!("{} is no folder.", tilde(above)) });
    }
    Ok(())
}

/// Makes the project `title` at `folder` and adds it, once `begin` noted that
/// it is about to; `again` where it was made already and only the rest is to
/// be done.
fn new_at(core: &mut UnixStream, folder: &str, title: &str, again: bool, begin: impl FnOnce() -> Result<(), String>) -> Result<New, String> {
    let (real, made) = made_at(core, folder, title, again, begin)?;
    let (id, folder) = add(core, &real)?;
    making::note(&folder);
    if let Some(above) = Path::new(&folder).parent().and_then(Path::to_str) {
        settings::note_place(above);
    }
    Ok(New { id, folder, made })
}

/// The same, in no list yet: the folder by its real path.
pub(super) fn made_at(core: &mut UnixStream, folder: &str, title: &str, again: bool, begin: impl FnOnce() -> Result<(), String>) -> Result<(String, Made), String> {
    let stands = Stands::at(core, folder)?;
    let path = stands.folder.as_path();
    let made = if again {
        making::with_git(path, title)
    } else {
        free(&stands)?;
        // A plain folder in a repository is a part of that.
        if let Some((_, name)) = stands.inside.as_ref().filter(|_| !super::tools::has_git()) {
            return Err(format!("{} would be a part of {name}: it is inside it, and Git is not on this computer.", tilde(path)));
        }
        begin()?;
        making::make(path, title)?
    };
    // Nothing is in it that could run: agents start in it without a question,
    // but where they would read the settings of one around it. A program in
    // one of the Terminals has the person asked, as for any other folder.
    if stands.inside.is_none() && super::granted_here(core, false, "settings-access").is_ok() {
        let _ = crate::chat::trust::made(path);
    }
    let real = path.canonicalize().ok().and_then(|real| real.to_str().map(str::to_owned)).ok_or("Choose a UTF-8 folder name.")?;
    // Its name before it is in the list: no window ever shows another.
    if title != named(&real) {
        settings::update(|store| settings::change(store, &real, "name", &[title]))?;
    }
    Ok((real, made))
}

/// Whether the folder is a project's by now, or in the repository of one.
fn in_the_list(core: &mut UnixStream, folder: &str) -> bool {
    let project = |stands: &Stands| matches!(stands.taken, Taken::Project(_));
    let Ok(stands) = Stands::at(core, folder) else { return false };
    project(&stands) || stands.adds.is_some_and(|(root, _)| Stands::at(core, &root).is_ok_and(|stands| project(&stands)))
}

/// Adds the folder as a project, or finds the one it is: its id and the
/// folder as the list has it.
pub(super) fn add(core: &mut UnixStream, folder: &str) -> Result<(String, String), String> {
    let path = Path::new(folder);
    if path.symlink_metadata().is_err() {
        return Err(format!("{} is not there any more.", tilde(path)));
    }
    let real = path.canonicalize().ok().filter(|real| real.is_dir()).ok_or_else(|| format!("{} is no folder.", tilde(path)))?;
    let listing = super::exchange(core, false, &["add", real.to_str().ok_or("Choose a UTF-8 folder name.")?])?;
    // The list has it itself now, or the repository that it is in.
    let root = [&real, checkout::folder(&real)].into_iter().filter_map(Path::to_str).find(|root| making::workspace_of(&listing, root).is_some()).ok_or(super::CHECK)?.to_owned();
    let listing = super::repositories::after_saving(core, &root, listing);
    let id = making::workspace_of(&listing, &root).ok_or(super::CHECK)?;
    Ok((id, root))
}

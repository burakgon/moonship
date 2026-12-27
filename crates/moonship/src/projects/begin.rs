//! A start that makes, brings or adds what it goes into first (0.50): a new
//! project, a repository cloned from a server, a folder that is none yet. The
//! computer it is for does all of it, once: the client names the press by a
//! key of its own and may ask again with it, as where the answer was lost on
//! its way, and nothing is made twice ([`record`]). It makes exactly the
//! folder that was shown, or says in one sentence why not. What a person
//! ordered lies on this computer before the answer goes out, and is carried
//! out here with or without the window or the phone it came from.
mod order;
mod record;

use super::making::{self, Made};
use super::places::{Stands, Taken};
use super::tools::tilde;
use super::{checkout, creation, settings};
use crate::chat::js::J;
use order::{Kind, Order, Start};
use record::{Record, now_ns, step};
use std::os::unix::net::UnixStream;
use std::path::Path;

/// What is said to a key that is none.
const KEY: &str = "A start is named by a key of 32 hexadecimal digits.";

/// `projects begin KEY ORDER`.
pub(super) fn answer(core: &mut UnixStream, key: &str, text: &str) -> Result<String, String> {
    if !super::valid_id(key) {
        return Err(KEY.into());
    }
    if text.len() > order::MOST {
        return Err("What goes with a start is up to 64 KB. Put the rest into a file, and attach that.".into());
    }
    Record::sweep(&[]);
    // Whoever asks with the same key meanwhile hears what became of it.
    let _turn = Record::turn(key)?;
    if let Some(mut record) = Record::read(key) {
        return again(core, &mut record);
    }
    let order = Order::parse(text)?;
    if let Some(start) = &order.start {
        ready(start)?;
    }
    carry_out(core, &mut Record::new(key, text), &order)
}

/// An order that was given before, asked about again.
fn again(core: &mut UnixStream, record: &mut Record) -> Result<String, String> {
    match record.step() {
        step::THERE => Ok(told(record)),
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
    let mut told = J::obj().with("version", 1u64).with("key", record.key.as_str()).with("id", record.str("id")).with("folder", record.str("folder")).with("state", "there");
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
    match order.kind {
        Kind::New => {
            if record.step() != step::MADE {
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
        }
        Kind::Add => {
            if record.step() != step::MADE {
                let (id, folder) = add(core, &order.folder)?;
                there(record, &id, &folder);
            }
        }
        Kind::Clone => return Err(super::UNKNOWN.into()),
    }
    if let Some(start) = &order.start {
        record.set("step", step::STARTING);
        record.write()?;
        match put(core, record.str("id"), start, order.apart) {
            Ok((terminal, warning)) => {
                record.set("terminal", terminal);
                also(record, &warning);
            }
            // The project stands: what was to start in it did not, and the
            // words are the client's still.
            Err(why) => also(record, &why),
        }
    }
    record.set("step", step::THERE);
    let _ = record.write();
    Ok(told(record))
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
    let (id, folder) = add(core, &real)?;
    making::note(&folder);
    if let Some(above) = Path::new(&folder).parent().and_then(Path::to_str) {
        settings::note_place(above);
    }
    Ok(New { id, folder, made })
}

/// Adds the folder as a project, or finds the one it is: its id and the
/// folder as the list has it.
fn add(core: &mut UnixStream, folder: &str) -> Result<(String, String), String> {
    let path = Path::new(folder);
    if path.symlink_metadata().is_err() {
        return Err(format!("{} is not there any more.", tilde(path)));
    }
    let real = path.canonicalize().ok().filter(|real| real.is_dir()).ok_or_else(|| format!("{} is no folder.", tilde(path)))?;
    // One in a repository is that one's.
    let root = checkout::folder(&real).to_str().ok_or("Choose a UTF-8 folder name.")?.to_owned();
    let listing = super::exchange(core, false, &["add", &root])?;
    let listing = super::repositories::after_saving(core, &root, listing);
    let id = making::workspace_of(&listing, &root).ok_or(super::CHECK)?;
    Ok((id, root))
}

/// Puts a start to work in the project `id`: in its folder, or `apart` in a
/// new branch from its usual one. The Terminal it runs in, and what could not
/// be brought along.
fn put(core: &UnixStream, id: &str, start: &Start, apart: bool) -> Result<(u64, String), String> {
    let mut words = start.words.clone();
    // An agent's own program has no other way to hear of a file.
    for file in start.files.iter().filter(|_| !start.chats()) {
        words.push_str(&crate::chat::path_words(&J::obj().with("path", file.as_str())));
    }
    let task = Some(words.as_str()).filter(|words| !words.trim().is_empty());
    let options = start.options(task);
    // Without words the computer has nothing to name it after.
    let names: Vec<String> = if !start.name.is_empty() || task.is_some() { vec![start.name.clone()] } else { (1..=200).map(|n| format!("Workspace {n}")).collect() };
    let mut why = super::NAME_USED.to_owned();
    for name in names {
        let core = core.try_clone().map_err(|_| super::UPDATE)?;
        let made = if apart { creation::create(core, id, &name, &options) } else { creation::share(core, id, &name, &options) };
        match made {
            Ok(made) => {
                let made = J::parse(&made).ok_or(super::CHECK)?;
                return Ok((made.num("terminal").map_or(0, |n| n as u64), made.str("warning").unwrap_or_default().to_owned()));
            }
            Err(taken) if taken == super::NAME_USED || taken == crate::review::workspaces::Issue::Conflict.message() => why = taken,
            Err(why) => return Err(why),
        }
    }
    Err(why)
}

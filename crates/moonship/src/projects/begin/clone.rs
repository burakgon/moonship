//! An order for a repository that a server has: cloned into the very folder
//! that was shown, or, where that repository is in it by now, gone on with
//! there. The answer goes out as soon as the order is on the disk; the clone
//! is a process of its own ([`cloning`]), and what is to start in it a program
//! that waits for it in its Terminal.
use super::super::address::{self, Address, place};
use super::super::cloning::{self, Job};
use super::super::places::{Stands, Taken};
use super::super::tools::{self, tilde};
use super::super::{checkout, exchange, settings};
use super::order::Order;
use super::record::{Record, step};
use super::{add, coming, fetch, free, named, open, start_in, told};
use std::os::unix::net::UnixStream;
use std::path::Path;

pub(super) fn carry_out(core: &mut UnixStream, record: &mut Record, order: &Order) -> Result<String, String> {
    let address = address::read(&order.address, cloning::preferred())?;
    // One at a time says what becomes of a folder.
    let turn = settings::hold(&cloning::jobs().ok_or("Moonship cannot keep anything on this computer.")?, "Another clone is just beginning. Try again in a moment.")?;
    for mut job in cloning::list_jobs() {
        cloning::settle(&mut job, core);
    }
    let folder = Path::new(&order.folder);
    let here = |job: &Job| Path::new(&job.folder) == folder;
    if let Some(job) = cloning::running(folder)
        && let Some(told) = join(core, record, order, &job, &address)?
    {
        return Ok(told);
    }
    // It is there, and a question of its start waits for the person.
    if cloning::list_jobs().iter().any(|job| here(job) && coming::waits(job)) {
        return Err(still(&order.folder));
    }
    let stands = Stands::at(core, &order.folder)?;
    if matches!(stands.taken, Taken::Project(_) | Taken::Folder) && is(&order.folder, &address) {
        drop(turn);
        return there(core, record, order, &stands);
    }
    free(&stands)?;
    if !tools::has_git() {
        return Err("Git is not on this computer.".into());
    }
    let mut job = cloning::ordered(&address, folder, &record.key)?;
    record.set("id", job.id.as_str());
    record.set("folder", order.folder.as_str());
    record.set("clone", true);
    record.set("git", true);
    record.set("step", step::COMING);
    let kept = record.write().and_then(|()| match &order.start {
        Some(start) => {
            let above = stands.makes.first().map_or(folder, |first| first.as_path()).parent().unwrap_or(Path::new("/"));
            open(core, record, start, &above.to_string_lossy())
        }
        None => Ok(()),
    });
    if let Err(why) = kept {
        cloning::forget(&job.id);
        Record::forget(&record.key);
        return Err(why);
    }
    cloning::go(&mut job);
    let _ = exchange(core, false, &["list-changed"]);
    Ok(told(record))
}

fn still(folder: &str) -> String {
    format!("{} is still being cloned.", named(folder))
}

/// A clone into that very folder goes on: one that began without a start is
/// given this one, and is this order's from then on. None where it has just
/// ended.
fn join(core: &mut UnixStream, record: &mut Record, order: &Order, job: &Job, address: &Address) -> Result<Option<String>, String> {
    let Some(start) = &order.start else { return Err(still(&job.folder)) };
    let _turn = cloning::turn(&job.id)?;
    if !Job::load(&job.id).is_some_and(|job| job.state == "running") {
        return Ok(None);
    }
    let same = match (place(&job.shown), place(&address.url)) {
        (Some(one), Some(other)) => address::same(&one.origin(), &other.origin()),
        _ => job.shown == address.shown,
    };
    let before = cloning::key_of(&job.id).filter(|key| same && !cloning::stops(&job.id) && !coming::starts(key)).ok_or_else(|| still(&job.folder))?;
    record.set("id", job.id.as_str());
    record.set("folder", job.folder.as_str());
    record.set("clone", true);
    record.set("git", true);
    record.set("step", step::COMING);
    let above = Path::new(&job.folder).ancestors().skip(1).find(|above| above.is_dir()).unwrap_or(Path::new("/")).to_string_lossy().into_owned();
    let given = record.write().and_then(|()| open(core, record, start, &above)).and_then(|()| if cloning::belongs(&job.id, &record.key) { Ok(()) } else { Err("Moonship could not keep the start on this computer.".into()) });
    if let Err(why) = given {
        Record::forget(&record.key);
        return Err(why);
    }
    // Whoever asks by the key it had hears of this one.
    let key = record.key.clone();
    let _ = Record::change(&before, |record| record.set("next", key));
    let _ = exchange(core, false, &["list-changed"]);
    Ok(Some(told(record)))
}

/// Whether `folder` is that very repository: by the address of its origin,
/// whichever way that is written. Another copy of it that it knows is not it.
fn is(folder: &str, address: &Address) -> bool {
    let remotes = checkout::remotes(folder);
    let origin = remotes.iter().find(|(name, _)| name == "origin").or(remotes.first().filter(|_| remotes.len() == 1));
    origin.is_some_and(|(_, url)| match (place(url), place(&address.url)) {
        (Some(one), Some(other)) => address::same(&one.origin(), &other.origin()),
        (None, None) => url.trim_end_matches('/') == address.url.trim_end_matches('/'),
        _ => false,
    })
}

/// That repository is there: nothing is cloned, and the start goes into it, in
/// a new branch from the one the order names, or from its pull request.
fn there(core: &mut UnixStream, record: &mut Record, order: &Order, stands: &Stands) -> Result<String, String> {
    if order.start.is_none() {
        return Err(format!("{} is there already.", tilde(&stands.folder)));
    }
    let root = checkout::folder(&stands.real).to_path_buf();
    // Before anything is made: what is not to be had is said, and the words
    // stay where they were written.
    if let Some(number) = order.pull {
        record.set("at", fetch::pull(&root, number, fetch::ASKED)?);
    } else if order.apart && !order.branch.is_empty() && fetch::commit(&root, &order.branch).is_none() {
        fetch::branch(&root, &order.branch, fetch::ASKED)?;
    }
    let (id, folder) = add(core, &order.folder)?;
    record.set("git", true);
    super::there(record, &id, &folder);
    start_in(core, record, order)
}

/// Where the clone of an order is about to be over: its folder stands on the
/// branch the order is about, and the commit of its pull request is there.
pub(in crate::projects) fn ready_for(key: &str, job: &mut Job, folder: &Path) {
    let Some(order) = Record::read(key).and_then(|record| Order::parse(record.str("order")).ok()) else { return };
    let amiss = if let Some(number) = order.pull.filter(|_| order.start.is_some()) {
        fetch::pull(folder, number, fetch::CLONED).map(|commit| job.commit = commit)
    } else if !order.apart && !order.branch.is_empty() {
        fetch::stand_on(folder, &order.branch)
    } else {
        Ok(())
    };
    job.amiss = amiss.err().unwrap_or_default();
    job.save();
}

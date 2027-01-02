//! What is on its way to this computer: each clone that was ordered, from the
//! press until its project stands in the list, or until whoever ordered it
//! has taken it back. The clone's own file says how far Git is
//! ([`cloning`]), the order's record what is to start there ([`Record`]), and
//! the chat of that start what was written meanwhile.
use super::super::address::{self, place};
use super::super::cloning::{self, Job};
use super::super::making;
use super::order::Order;
use super::record::{Record, beside, is_damaged, now_ns, step};
use super::{add_as, named};
use crate::chat::journal;
use crate::chat::js::J;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

/// So long what a person wrote for a clone that did not end is kept, and so
/// long the rest of one, in seconds.
pub(super) const WORDS: u64 = 30 * 86_400;
const REST: u64 = 86_400;
/// So long a start's program has until its conversation is there.
const BEGINS: u64 = 60_000_000_000;
/// So often it is looked whether a conversation has its program, a tenth of a
/// second apart.
const LOOKS: usize = 9;
/// So long Stop waits for the clone to have stopped.
const STOPS: Duration = Duration::from_secs(25);

const NONE: &str = "Nothing is on its way there any more.";

/// Whether something is to start in what the order `key` brings.
pub(in crate::projects) fn starts(key: &str) -> bool {
    Record::read(key).is_some_and(|record| !record.str("chat").is_empty())
}

/// Whether nothing waits any more for what the order `key` brings, though
/// something was to start in it: its tab was closed, or its program ended.
pub(in crate::projects) fn abandoned(key: &str) -> bool {
    Record::read(key).is_some_and(|record| left(&record))
}

/// Looked at for a moment before it is believed, and then noted: a program
/// that takes up an update of Moonship lets go of its conversation and has it
/// again at once. One that ended with Moonship has it again once its tab is
/// back, however long that takes. That is asked first: who lists them waits.
fn left(record: &Record) -> bool {
    let chat = record.str("chat");
    if chat.is_empty() || record.step() != step::COMING {
        return false;
    }
    if journal::held(chat) || in_tabs()(chat) {
        return false;
    }
    let looks = if record.flag("alone") { 1 } else { LOOKS };
    for look in 0..looks {
        if look > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        if journal::held(chat) || begins(record) {
            return false;
        }
    }
    if !record.flag("alone") {
        let _ = Record::change(&record.key, |record| record.set("alone", true));
    }
    true
}

/// Whether its program is only being begun, and has no conversation yet.
fn begins(record: &Record) -> bool {
    now_ns().saturating_sub(record.num("opened")) < BEGINS && !journal::exists(record.str("chat"))
}

/// The Terminal that it waits in, while its program is there: after a restart
/// that number is another's until its own tab is back.
fn waits_in(record: &Record) -> Option<u64> {
    Some(record.num("terminal")).filter(|terminal| *terminal > 0 && (journal::held(record.str("chat")) || begins(record)))
}

/// Whether the clone of the order `key` is kept, which is over and began `age`
/// seconds ago. `named` is [`in_tabs`].
pub(in crate::projects) fn stays(key: &str, age: u64, named: &dyn Fn(&str) -> bool) -> bool {
    match Record::known(key) {
        Ok(Some(record)) if record.waits(age, named) => true,
        // Until somebody starts something in it, it is known where it came
        // from, and what stayed behind there.
        Ok(Some(record)) if record.flag("asks") => age <= WORDS,
        Ok(_) => age <= REST,
        // Nobody knows any more whether that one asks.
        Err(trouble) if is_damaged(&trouble) => age <= WORDS,
        // It may be one of those.
        Err(_) => true,
    }
}

/// Tells of a word whether a tab has it that is open or may come back after a
/// restart: then what goes by it is not over, however long ago it was. A tab
/// has the name of its chat and the id of its workspace. Each is one of these
/// where the tabs cannot be told now.
pub(in crate::projects) fn in_tabs() -> impl Fn(&str) -> bool {
    let said = std::cell::LazyCell::new(|| beside("").map_or_else(|| Some(Vec::new()), |path| crate::restore::waits::all_said(&path)));
    move |word| said.as_ref().is_none_or(|said| said.windows(word.len()).any(|at| at == word.as_bytes()))
}

/// The ids of those that something waits for in a Terminal.
pub(crate) fn ids() -> Vec<String> {
    let coming = |id: &str| cloning::key_of(id).and_then(|key| Record::read(&key)).is_some_and(|record| record.step() == step::COMING && !record.str("chat").is_empty());
    cloning::list_jobs().into_iter().map(|job| job.id).filter(|id| coming(id)).collect()
}

/// A clone that did not come to its end, as the person is told of it.
pub(crate) struct Over {
    pub name: String,
    /// Empty where they stopped it themselves.
    pub why: String,
}

/// What became of the clone `id`, once nothing of it goes on.
pub(crate) fn over(id: &str) -> Option<Over> {
    let job = Job::load(id).filter(|job| matches!(job.state.as_str(), "failed" | "stopped"))?;
    Some(Over { name: named(&job.folder).to_owned(), why: job.why })
}

/// Whether the clone `job` is there and none of the projects yet: its start
/// waits for the person.
pub(super) fn waits(job: &Job) -> bool {
    let record = cloning::key_of(&job.id).and_then(|key| Record::read(&key)).filter(|record| !record.flag("stands"));
    state(job, record.as_ref()) == Some("trust")
}

/// How a clone stands, as the lists have it: none once nothing of it is on its
/// way.
fn state(job: &Job, record: Option<&Record>) -> Option<&'static str> {
    match job.state.as_str() {
        "running" if !cloning::goes_on(job) => Some("failed"),
        "running" if cloning::stops(&job.id) => Some("stopping"),
        "running" => Some("cloning"),
        "done" => record.filter(|record| record.step() == step::COMING && !record.str("chat").is_empty()).map(|record| if left(record) { "failed" } else { "trust" }),
        // One of the command line is said there.
        _ => record.filter(|record| record.step() == step::COMING).map(|_| "failed"),
    }
}

/// Why it is no longer on its way: empty where a person stopped it.
fn why(job: &Job) -> &str {
    match job.state.as_str() {
        "running" => "The clone stopped before it ended.",
        "done" => cloning::CLOSED,
        _ => &job.why,
    }
}

/// The repository as a person reads it: its server, its owner and its name.
pub(super) fn called(job: &Job) -> String {
    place(&job.shown).map_or_else(|| address::without_credentials(&job.shown), |place| place.origin())
}

/// The `coming` of the list, but for what stands in it by now (`there`).
pub(in crate::projects) fn entries(there: &dyn Fn(&str) -> bool) -> Vec<J> {
    let mut told = Vec::new();
    for job in cloning::list_jobs().into_iter().filter(|job| !there(&job.id)) {
        let key = cloning::key_of(&job.id);
        let record = key.as_deref().and_then(Record::read);
        let Some(state) = state(&job, record.as_ref()) else { continue };
        let mut one = J::obj().with("id", job.id.as_str());
        if let Some(key) = &key {
            one.set("key", key.as_str());
        }
        one = one.with("folder", job.folder.as_str()).with("title", named(&job.folder)).with("address", called(&job));
        if let Some(terminal) = record.as_ref().filter(|_| state != "failed").and_then(waits_in) {
            one.set("terminal", terminal);
        }
        one.set("state", state);
        if state == "failed" {
            end(&mut one, &job);
        }
        // One without is put away by whoever sees that it failed: where nobody
        // can tell now, it may have some.
        let wrote = |chat: &str| Ok::<_, std::io::Error>(journal::unsent(chat)?.is_some_and(|said| !said.is_empty()) || journal::draft(chat)?.is_some());
        let words = record.as_ref().is_some_and(|record| record.flag("words") || wrote(record.str("chat")).unwrap_or(true));
        told.push(one.with("words", words).with("since", job.started));
    }
    told
}

/// How it ended, in what is told of it.
fn end(told: &mut J, job: &Job) {
    if job.state == "stopped" && job.why.is_empty() {
        told.set("stopped", true);
    } else {
        told.set("why", why(job));
    }
    if !job.words.is_empty() {
        told.set("detail", job.words.as_str());
    }
}

/// `projects coming ID`.
pub(in crate::projects) fn answer(core: &mut UnixStream, id: &str) -> Result<String, String> {
    let mut job = Job::load(id).ok_or(NONE)?;
    cloning::settle(&mut job, core);
    told(&job)
}

/// All of one that is on its way: how far it is, what was ordered, and what
/// was written since, in its order, none of it sent.
fn told(job: &Job) -> Result<String, String> {
    let record = cloning::key_of(&job.id).and_then(|key| Record::read(&key));
    let state = state(job, record.as_ref()).ok_or(NONE)?;
    let mut told = J::obj().with("version", 1u64).with("id", job.id.as_str()).with("state", state);
    if let Some(record) = &record {
        told.set("key", record.key.as_str());
    }
    match state {
        "cloning" | "stopping" => {
            told.set("percent", job.whole.clamp(0, 100) as u64);
            if !job.waits.is_empty() {
                told.set("waits", job.waits.as_str());
            }
        }
        "failed" => end(&mut told, job),
        _ => {}
    }
    let Some(record) = record else { return Ok(told.text()) };
    if let Some(terminal) = waits_in(&record).filter(|_| state != "failed") {
        told.set("terminal", terminal);
    }
    let order = J::parse(record.str("order")).unwrap_or_else(J::obj);
    let (mut said, mut files) = (Vec::new(), Vec::new());
    // Whoever asks has all of it put away after that (`done`).
    let unread = |e: std::io::Error| crate::conversations::unread(&crate::store::words(&e));
    match journal::unsent(record.str("chat")).map_err(unread)? {
        Some(items) => {
            for item in items {
                said.push(J::from(item.str("text").unwrap_or_default()));
                files.extend(item.arr("files").iter().filter(|file| file.str("path").is_some()).cloned());
            }
        }
        // Its program had not begun, or not come further than that: what was
        // ordered is all there is.
        None => {
            let start = order.get("start");
            said.extend(start.and_then(|start| start.str("words")).filter(|words| !words.trim().is_empty()).map(J::from));
            files.extend(start.into_iter().flat_map(|start| start.arr("files")).filter_map(|path| path.as_str()).map(|path| J::obj().with("name", named(path)).with("path", path)));
        }
    }
    told.set("order", order);
    told.set("said", J::Arr(said));
    // What was written and not sent: each screen keeps its own by the name of
    // the chat, and the chat's program the last of them.
    if !record.str("chat").is_empty() {
        told.set("chat", record.str("chat"));
    }
    if let Some(draft) = journal::draft(record.str("chat")).map_err(unread)? {
        told.set("draft", draft);
    }
    if !files.is_empty() {
        let files = files.into_iter().map(|file| {
            let mut one = J::obj();
            for key in ["name", "path", "type", "bytes"] {
                if let Some(value) = file.get(key) {
                    one.set(key, value.clone());
                }
            }
            one
        });
        told.set("attached", J::Arr(files.collect()));
    }
    Ok(told.text())
}

/// `projects coming-stop ID`: answered once it has stopped, with all that was
/// written for it. One that is there by now stays, and nothing changes.
pub(in crate::projects) fn stop(core: &mut UnixStream, id: &str) -> Result<String, String> {
    let mut job = Job::load(id).ok_or(NONE)?;
    cloning::settle(&mut job, core);
    if job.state == "running" {
        job = cloning::stopped(core, id, STOPS).ok_or(NONE)?;
    }
    match job.state.as_str() {
        "running" => Err("It has not stopped yet. Look again in a moment.".into()),
        "done" => Ok(J::obj().with("version", 1u64).with("id", id).with("folder", job.folder.as_str()).with("late", true).text()),
        _ => told(&job),
    }
}

/// `projects coming-done ID`: whoever ordered it has it back, or put it away.
/// What was kept for it goes; a repository that is there whole is a project.
pub(in crate::projects) fn done(core: &mut UnixStream, id: &str) -> Result<String, String> {
    let over = || J::obj().with("version", 1u64).with("id", id).text();
    let Some(mut job) = Job::load(id) else { return Ok(over()) };
    cloning::settle(&mut job, core);
    if job.state == "running" {
        return Err("Stop the clone first.".into());
    }
    let key = cloning::key_of(id);
    if let Some(mut record) = key.as_deref().and_then(Record::read).filter(|record| record.step() == step::COMING) {
        if job.state == "done" && !left(&record) {
            return Err("It is there, and goes on in its tab.".into());
        }
        if job.cloned && Path::new(&job.folder).is_dir() {
            add_as(&job.id, &job.folder)?;
            making::note(&job.folder);
        }
        journal::give_back(record.str("chat"));
        record.over();
        let _ = record.write();
    }
    cloning::forget(id);
    let _ = super::super::exchange(core, false, &["list-changed"]);
    Ok(over())
}

/// `projects begin-file KEY NAME PATH`: a file that a start waits for is on
/// this computer now.
pub(in crate::projects) fn file(core: &mut UnixStream, key: &str, name: &str, path: &str) -> Result<String, String> {
    super::super::granted_here(core, false, "upload-access")?;
    if !Path::new(path).is_absolute() || !Path::new(path).is_file() {
        return Err(format!("{name} is not on this computer."));
    }
    let _turn = Record::turn(key)?;
    let mut record = Record::read(key).ok_or("That start is not there any more.")?;
    let awaits = Order::parse(record.str("order")).ok().and_then(|order| order.start).map(|start| start.awaits).unwrap_or_default();
    let mut came = record.arr("came").to_vec();
    let of = |all: &[J]| all.iter().filter(|one| one.str("name") == Some(name)).count();
    if came.iter().any(|one| one.str("name") == Some(name) && one.str("path") == Some(path)) {
        return Ok(r#"{"version":1}"#.into());
    }
    if of(&came) >= awaits.iter().filter(|one| one.name == name).count() {
        return Err(format!("Nothing waits for {name} there."));
    }
    came.push(J::obj().with("name", name).with("path", path));
    record.set("came", J::Arr(came));
    record.write()?;
    Ok(r#"{"version":1}"#.into())
}

//! A start that could not begin at once: its clone goes on, a file is on its
//! way, or a question waits. A program of its own stands in its Terminal
//! meanwhile (`moonship chat --begin KEY`), which takes what is written there;
//! here is what that program reads of its order, and how the start gets its
//! place once nothing is awaited any more: the project in the list, a new
//! branch where one is ordered, and that very Terminal in the row of it.
use super::super::cloning::{self, Job};
use super::super::{creation, exchange, look, making, settings};
use super::order::{Behind, Order, Start};
use super::record::{Record, is_damaged, step};
use super::{add_as, fetch, first, private};
use crate::chat::js::J;
use std::os::unix::net::UnixStream;
use std::path::Path;

const GONE: &str = "That start is not there any more.";

/// What a start that waits is told of its order.
#[derive(Clone, Debug)]
pub(crate) struct Waiting {
    pub key: String,
    /// Its conversation, which holds what is written meanwhile.
    pub chat: String,
    /// The folder its Terminal was opened in, which is there.
    pub at: String,
    /// The folder of the project it is for.
    pub folder: String,
    /// The repository's address, where it comes from a server.
    pub address: String,
    /// Whether that is still being cloned, or was just now.
    pub clone: bool,
    /// Whether the person is asked first whether they trust the folder.
    pub asks: bool,
    /// Whether it goes into a new branch.
    pub apart: bool,
    pub start: Start,
    /// What stayed behind on another computer.
    pub from: Option<Behind>,
    /// The line that its conversation begins with, where something was made
    /// or added for it.
    pub first: Option<J>,
}

/// Where the start `key` waits: what the Core opens its program in.
pub(crate) struct Seat {
    /// The row of the project it is for, which may be none yet.
    pub row: String,
    pub folder: String,
    /// What its agent is started through, by the word it was ordered with.
    pub profile: String,
    /// 0 until it is open.
    pub terminal: u32,
}

pub(crate) fn seat(key: &str) -> Option<Seat> {
    let record = Record::read(key).filter(|record| record.step() == step::COMING && !record.str("chat").is_empty())?;
    let agent = Order::parse(record.str("order")).ok()?.start?.agent;
    let profile = agent.strip_prefix("chat:").or_else(|| agent.strip_prefix("agent:")).unwrap_or(&agent).to_owned();
    Some(Seat { row: record.str("id").to_owned(), folder: record.str("in").to_owned(), profile, terminal: record.num("terminal") as u32 })
}

/// What the program of the start `key` is told as it begins, or begins again:
/// none where nothing waits there any more. An error where that cannot be read
/// now: its agent would begin where a clone goes on, or unasked. Where it is
/// damaged for good its conversation goes on as any other: what waits in that
/// is held then, until its person says that it goes.
pub(crate) fn waiting(key: &str) -> Result<Option<Waiting>, String> {
    let Some(record) = Record::whole(key)?.filter(|record| record.step() == step::COMING && !record.str("chat").is_empty()) else { return Ok(None) };
    let Some(order) = Order::parse(record.str("order")).ok().filter(|order| order.start.is_some()) else { return Ok(None) };
    // What stayed behind is known by the order that cloned it.
    let asked = Record::whole(record.str("asked"))?;
    let behind = || Order::parse(asked?.str("order")).ok()?.from;
    let clone = record.flag("clone");
    Ok(Some(Waiting {
        key: key.to_owned(),
        chat: record.str("chat").to_owned(),
        at: record.str("in").to_owned(),
        folder: record.str("folder").to_owned(),
        address: record.str("address").to_owned(),
        clone,
        asks: (clone || record.flag("asks")) && runs(&order),
        apart: order.apart,
        first: first::of(&record, &order),
        from: order.from.clone().or_else(behind),
        start: order.start.unwrap_or_default(),
    }))
}

/// Whether what an order starts reads what the folder says, or runs it: an
/// agent, or the setup of a new branch.
fn runs(order: &Order) -> bool {
    order.apart || order.start.as_ref().is_some_and(|start| !start.agent.is_empty())
}

/// Its program runs: what waited for it is nobody's no longer. The Terminal it
/// runs in has another number after a restart of the computer.
pub(crate) fn takes(key: &str) {
    let terminal = std::env::var("MOONSHIP_TERMINAL").ok().and_then(|terminal| terminal.parse::<u64>().ok());
    let _ = Record::change(key, |record| {
        record.set("alone", false);
        if let Some(terminal) = terminal {
            record.set("terminal", terminal);
        }
    });
}

/// How the clone goes that a start waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum How {
    Goes { percent: u64, waits: String, stopping: bool },
    /// It is there, with what is not as it was ordered.
    There(String),
    /// It failed or was stopped, and whoever ordered it hears why.
    Over,
}

/// None where that cannot be read now: it is asked again, and nothing is over
/// for it.
pub(crate) fn how(key: &str) -> Option<How> {
    let Some(record) = Record::known(key).ok()? else { return Some(How::Over) };
    let Some(mut job) = Job::known(record.str("id")).ok()? else { return Some(How::Over) };
    if job.state == "running"
        && !cloning::goes_on(&job)
        && let Ok(Some(mut core)) = crate::cli::connect_running()
    {
        cloning::settle(&mut job, &mut core);
    }
    Some(match job.state.as_str() {
        "running" => How::Goes { percent: job.whole.clamp(0, 100) as u64, waits: job.waits.clone(), stopping: cloning::stops(&job.id) },
        "done" => How::There(job.amiss),
        _ => How::Over,
    })
}

/// Has the clone stop that the start waits for.
pub(crate) fn stop(key: &str) {
    if let Some(record) = Record::read(key)
        && let Ok(mut core) = crate::cli::connect()
    {
        cloning::ask_to_stop(&mut core, record.str("id"));
    }
}

/// The files that came by now, by the names they were awaited by.
pub(crate) fn came(key: &str) -> Vec<(String, String)> {
    let text = |one: &J, key: &str| one.str(key).unwrap_or_default().to_owned();
    Record::read(key).map(|record| record.arr("came").iter().map(|one| (text(one, "name"), text(one, "path"))).collect()).unwrap_or_default()
}

/// The project of the start is in the list from now on, whatever becomes of
/// the start itself.
pub(crate) fn stands(key: &str) -> Result<(), String> {
    let record = Record::read(key).ok_or(GONE)?;
    if !record.flag("clone") || record.flag("stands") {
        return Ok(());
    }
    let folder = record.str("folder").to_owned();
    // Until an agent began in it by a person's yes, the next one there asks:
    // after a no, and where this start is a shell alone.
    Record::change(key, |record| record.set("asks", true))?;
    let id = add_as(record.str("id"), &folder)?;
    making::note(&folder);
    if let Some(above) = Path::new(&folder).parent().and_then(Path::to_str) {
        settings::note_place(above);
    }
    Record::change(key, |record| {
        record.set("id", id);
        record.set("stands", true);
    })
}

/// What stands in a start's Terminal from now on, in the place of its program.
#[derive(Debug)]
pub(crate) struct Placed {
    pub folder: String,
    pub program: String,
    pub argv: Vec<String>,
    pub env: Vec<String>,
    /// The first words as they stand in `argv`: what a place is named by.
    pub task: String,
    /// What could not be brought along.
    pub warning: String,
}

/// So much of what is to be said is enough to name a piece of work by it, in
/// bytes; and so much more is not given to the list.
const NAMES: usize = 4 << 10;

/// Gives the start of `key` its place: `words` are the first of what is said
/// to the agent, for its name; `here` has it in the project's folder, whatever
/// was ordered; `brought` are the files that stayed behind and were copied
/// into that folder since, which a new branch is given, too.
pub(crate) fn place(key: &str, words: &str, here: bool, brought: &[String]) -> Result<Placed, String> {
    stands(key)?;
    let record = Record::read(key).ok_or(GONE)?;
    let order = Order::parse(record.str("order"))?;
    let start = order.start.clone().ok_or("Nothing is to start there.")?;
    let mut core = crate::cli::connect().map_err(|_| super::super::UPDATE)?;
    // This very Terminal is the one of the row that is made now.
    exchange(&mut core, false, &["begin-here", key])?;
    let words = words.get(..words.floor_char_boundary(NAMES)).unwrap_or_default().trim();
    let task = Some(words).filter(|words| !words.is_empty());
    let as_asked = Some(record.arr("args")).filter(|args| !args.is_empty() && !here);
    let warning = match as_asked {
        Some(args) => again(&core, record.str("id"), args, task)?,
        None => {
            let point = if here { Point::Usual } else { point(&record, &order) };
            let put = |start: &Start| put(&core, record.str("id"), start, task, order.apart && !here, &point);
            match put(&start) {
                // That name was for a branch of its own: in the project's
                // folder it goes by its words where another has it.
                Err(why) if here && why == super::super::NAME_USED && !start.name.is_empty() => put(&Start { name: String::new(), ..start.clone() })?.1,
                made => made?.1,
            }
        }
    };
    let told = J::parse(&exchange(&mut core, false, &["begin-go"])?).ok_or(super::super::CHECK)?;
    let all = |key: &str| told.arr(key).iter().filter_map(J::as_str).map(str::to_owned).collect::<Vec<_>>();
    let text = |key: &str| told.str(key).unwrap_or_default().to_owned();
    let placed = Placed { folder: text("folder"), program: text("program"), argv: all("argv"), env: all("env"), task: words.to_owned(), warning };
    if placed.program.is_empty() || placed.argv.is_empty() {
        return Err(super::super::CHECK.into());
    }
    for path in brought {
        private::along(Path::new(record.str("folder")), Path::new(&placed.folder), path);
    }
    Ok(placed)
}

/// The start is about to be what its Terminal runs: nothing of it is told as
/// on its way from here on, and where somebody was asked about its folder,
/// nobody is again.
pub(crate) fn begun(key: &str) {
    let mut first = None;
    let _ = Record::change(key, |record| {
        record.set("step", step::THERE);
        if Order::parse(record.str("order")).is_ok_and(|order| runs(&order)) {
            record.set("asks", false);
            first = Some(record.str("asked").to_owned()).filter(|first| !first.is_empty());
        }
    });
    // The order that brought the project asked nobody, and is answered too.
    if let Some(first) = first {
        let _ = Record::change(&first, |record| record.set("asks", false));
    }
    cloning::list_changed();
}

/// The same, where a program that begins again finds that it was not said:
/// the one before it ended in that very moment.
pub(crate) fn begun_by_now(key: &str) {
    if Record::read(key).is_some_and(|record| record.step() == step::COMING) {
        begun(key);
    }
}

/// It did not become that after all, and waits on.
pub(crate) fn not_begun(key: &str) {
    let _ = Record::change(key, |record| record.set("step", step::COMING));
}

/// Takes the conversation of a start that goes on in its Terminal out of the
/// conversations: all of it is said to its agent now. Kept beside the order for
/// as long as that is; put back with `back`.
pub(crate) fn put_by(key: &str, conversation: &Path, back: bool) {
    let Some(by) = Record::beside(key, ".chat") else { return };
    let _ = if back { std::fs::rename(by, conversation) } else { std::fs::rename(conversation, by).or_else(|_| std::fs::remove_file(conversation)) };
}

/// What a new branch begins from.
pub(super) enum Point {
    /// The project's usual branch.
    Usual,
    Branch(String),
    /// The commit of a pull request, and its number.
    Pull(u64, String),
}

pub(super) fn point(record: &Record, order: &Order) -> Point {
    let commit = Some(record.str("at")).filter(|at| !at.is_empty()).map(str::to_owned).or_else(|| Job::load(record.str("id")).map(|job| job.commit).filter(|commit| !commit.is_empty()));
    match (order.pull, commit) {
        (Some(number), Some(commit)) => Point::Pull(number, commit),
        _ if !order.branch.is_empty() => Point::Branch(order.branch.clone()),
        _ => Point::Usual,
    }
}

/// Puts a start to work in the project `id`: in its folder, or `apart` in a
/// new branch from `point`, named after `task` where nobody named it. Without
/// a name and without words it is one more of what the project's folder has
/// already. The Terminal it runs in, and what could not be brought along.
pub(super) fn put(core: &UnixStream, id: &str, start: &Start, task: Option<&str>, apart: bool, point: &Point) -> Result<(u64, String), String> {
    let stream = || core.try_clone().map_err(|_| super::super::UPDATE.to_owned());
    let mut options = start.options(task);
    let from = match point {
        Point::Branch(name) if apart => Some(from_branch(stream()?, id, name)?),
        Point::Pull(number, commit) if apart => Some(("--commit", commit.clone(), first::From::Pull(*number))),
        _ => None,
    };
    if let Some((flag, value, _)) = &from {
        options.extend([*flag, value]);
    }
    let called = from.as_ref().map(|(.., called)| called);
    let answered = |made: String| {
        let made = J::parse(&made).ok_or(super::super::CHECK)?;
        Ok((made.num("terminal").map_or(0, |n| n as u64), made.str("warning").unwrap_or_default().to_owned()))
    };
    let nameless = start.name.is_empty() && task.is_none();
    if nameless && !apart {
        return answered(creation::tab(stream()?, id, &options)?);
    }
    // Without words the computer has nothing to name it after.
    let names: Vec<String> = if !nameless { vec![start.name.clone()] } else { (1..=200).map(|n| format!("Workspace {n}")).collect() };
    let mut why = super::super::NAME_USED.to_owned();
    for name in names {
        let made = if apart { creation::create_from(stream()?, id, &name, &options, called.cloned()) } else { creation::share(stream()?, id, &name, &options) };
        match made {
            Ok(made) => return answered(made),
            Err(taken) if taken == super::super::NAME_USED || taken == crate::review::workspaces::Issue::Conflict.message() => why = taken,
            Err(why) => return Err(why),
        }
    }
    Err(why)
}

/// The start of a project that was cloned alone goes as it was asked for of
/// the project (`args`), with `task` as its first words.
fn again(core: &UnixStream, id: &str, args: &[J], task: Option<&str>) -> Result<String, String> {
    let args: Vec<&str> = args.iter().filter_map(J::as_str).collect();
    let [how, title, options @ ..] = args.as_slice() else { return Err(super::super::CHECK.into()) };
    let options: Vec<&str> = options.iter().copied().chain(task.into_iter().flat_map(|task| ["--task", task])).collect();
    let core = core.try_clone().map_err(|_| super::super::UPDATE)?;
    let made = if *how == "create" { creation::create(core, id, title, &options) } else { creation::share(core, id, title, &options) };
    let made = J::parse(&made?).ok_or(super::super::CHECK)?;
    Ok(made.str("warning").unwrap_or_default().to_owned())
}

/// How a new branch from the one that `said` is about is asked for: by that
/// branch of the server's as the project's list has it, or one of that name
/// here, so that what comes of it later goes back to it; by its commit where
/// the list is too long. And which it is.
fn from_branch(core: UnixStream, id: &str, said: &str) -> Result<(&'static str, String, first::From), String> {
    let told = J::parse(&creation::bases(core, id)?).ok_or(super::super::CHECK)?;
    let bases = told.arr("bases");
    let mut stream = crate::cli::connect().map_err(|_| super::super::UPDATE)?;
    let folder = super::super::saved_place(&mut stream, id)?;
    for name in look::branches(said) {
        let of_the_server = |base: &&J| base.str("detail") == Some("Remote branch") && base.str("name").and_then(|told| told.split_once('/')).is_some_and(|(_, branch)| branch == name);
        let base = bases.iter().find(of_the_server).or_else(|| bases.iter().find(|base| base.str("name") == Some(&name)));
        if let Some(key) = base.and_then(|base| base.str("key")) {
            return Ok(("--base", key.to_owned(), first::From::Branch(name)));
        }
        if let Some(commit) = fetch::commit(Path::new(&folder), &name) {
            return Ok(("--commit", commit, first::From::Branch(name)));
        }
    }
    Err(format!("It has no branch {said}."))
}

/// Whether the project of row `id` was cloned alone, and nothing began in it
/// yet: its first start asks whether its folder is trusted, and offers what
/// stayed behind. An error where that cannot be read now: then nothing begins
/// there, as it would begin unasked. What is damaged never says again whether
/// its person was asked: they are, once.
pub(super) fn asks(id: &str) -> Result<Option<Record>, String> {
    let Some(key) = cloning::known_key(id)? else { return Ok(None) };
    let record = match Record::known(&key) {
        Err(trouble) if is_damaged(&trouble) => anew(id, &key)?,
        known => known?,
    };
    Ok(record.filter(|record| record.flag("asks") && record.str("id") == id))
}

/// The order of the clone `id` in the place of one that is damaged, as far as
/// the clone's own file tells it: one that asks. That one is kept beside, as
/// what was written for a start may be in it and nowhere else.
fn anew(id: &str, key: &str) -> Result<Option<Record>, String> {
    let at = || super::super::tools::tilde(&cloning::jobs().unwrap_or_default().join(id));
    let Some(job) = Job::known(id).map_err(|e| format!("Cannot read {}: {e}.", at()))? else { return Ok(None) };
    Record::beside(key, "").map(|damaged| crate::store::Store::new(&damaged).aside()).transpose()?;
    let mut record = Record::new(key, "");
    record.set("id", id);
    record.set("folder", job.folder.as_str());
    record.set("address", super::coming::called(&job));
    record.set("step", step::THERE);
    record.set("asks", true);
    record.write()?;
    Ok(Some(record))
}

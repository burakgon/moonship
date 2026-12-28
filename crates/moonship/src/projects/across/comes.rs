//! The computer a conversation goes on on takes it in (0.52, ADR-0084). Asked
//! beforehand it says whether it can, and where the code would go
//! ([`fits`]). What comes is written into a folder of its own, a part at a time
//! ([`part`]). Once all of it is there it is laid where it belongs, and the
//! Core opens the conversation ([`open`]).
//!
//! No server is asked and no login is needed for any of it: the commits come
//! with the conversation. Nothing that is here is written over. The code goes
//! into the folder that has its branch, where nothing there is anything else
//! than what comes, and into a new workspace otherwise, whose branch has
//! another name where there is one with other commits. Where this computer has
//! no such project it is made, with all its commits.
//!
//! The same key opens nothing twice, whatever was lost on the way.
use super::super::creation::{self, take_away};
use super::super::places::{Listed, addresses, home as own_home, usual_here};
use super::super::{begin, tools::tilde};
use super::*;
use crate::agents::Agent;
use crate::chat::carry::claude::{Moves, copy};
use crate::chat::carry::kept::{self, Carried};
use crate::chat::carry::{self, As, along, parcel};
use crate::chat::checkpoint::far::Place;
use crate::chat::{js, visuals};
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;

/// So long one that asks waits for another with the same key.
const TURN: Duration = Duration::from_secs(25);
/// So long what came and was not opened is kept, in seconds.
const KEPT: u64 = 2 * 86_400;
/// What is told of a conversation comes to this at most.
const TOLD_MOST: usize = 32 << 20;

/// Said to a second one that asks while the first is still at it.
pub const BUSY: &str = "It is being laid out there. Ask again in a moment.";
/// Said where what came is not what it should be.
const BAD: &str = "What came is not whole. Try again.";
const LOST: &str = "What came is not there any more. Try again.";

/// Whether `why` says that what came has to come once more.
pub(super) fn broken(why: &str) -> bool {
    [BAD, LOST].contains(&why)
}

/// Where what comes here lies: beside the list of projects, a folder each.
fn all() -> Option<PathBuf> {
    begin::beside(".projects.carries")
}

fn folder(key: &str) -> Result<PathBuf, String> {
    all().filter(|_| super::super::valid_id(key)).map(|all| all.join(key)).ok_or_else(|| super::super::UNKNOWN.to_owned())
}

/// The agent a chat calls `name`, where all of its conversations can come.
fn agent(name: Option<&str>) -> Result<Agent, String> {
    let known = name.filter(|name| carry::AGENTS.contains(name)).and_then(Agent::offered);
    known.ok_or_else(|| "Update Moonship there to have this conversation go on there.".to_owned())
}

/// A project here with the code that comes: its row, and its folder.
struct Project {
    id: String,
    root: String,
}

/// The project of this computer that is the repository `told`: by an address
/// of it, its own one first, or by the commit it began with where it has
/// none.
fn project(core: &mut UnixStream, told: &J) -> Result<Option<Project>, String> {
    let listed = Listed::read(core)?;
    let roots: Vec<&str> = listed.projects().filter_map(Path::to_str).filter(|root| checkout::describe(root).is_some_and(|(own, _)| own == *root) && !repositories::project(root).several()).collect();
    let found = |root: &str| listed.row(Path::new(root)).map(|row| Project { id: row.id.clone(), root: root.to_owned() });
    let wanted: Vec<&str> = told.str("address").into_iter().chain(told.arr("others").iter().filter_map(J::as_str)).collect();
    if wanted.is_empty() {
        let first = told.str("first").filter(|first| crate::chat::checkpoint::object_id(first));
        let begins = |root: &&&str| first.is_some_and(|first| Repo::of(Path::new(root)).is_some_and(|repo| repo.knows(first)));
        return Ok(roots.iter().find(begins).and_then(|root| found(root)));
    }
    let known: Vec<(&str, Vec<String>)> = roots.iter().map(|root| (*root, addresses(root))).map(|(root, (origin, others))| (root, origin.into_iter().chain(others).collect())).collect();
    let has = |want: &str| known.iter().find(|(_, its)| its.iter().any(|its| address::same(its, want))).map(|(root, _)| *root);
    Ok(wanted.into_iter().find_map(has).and_then(found))
}

/// Where a project called `name` would be made: where new ones go here, under
/// that name or the first after it that is free.
fn free_place(core: &mut UnixStream, name: &str) -> Result<PathBuf, String> {
    let above = usual_here(&Listed::read(core)?);
    let plain: String = name.chars().map(|c| if c == '/' || c.is_control() { '-' } else { c }).collect();
    let plain = Some(plain.trim().trim_start_matches('.')).filter(|name| !name.is_empty() && name.len() <= 200).unwrap_or("project").to_owned();
    let named = std::iter::once(plain.clone()).chain((2..1000).map(|n| format!("{plain}-{n}")));
    named.map(|name| above.join(name)).find(|at| at.symlink_metadata().is_err()).ok_or_else(|| "No name is free for it there.".to_owned())
}

/// `projects carry-fits FACTS`: whether a conversation could go on here, with
/// what [`code`] told of its code: `{"version":1,"why"?,"place"?:{"how":"in" or
/// "made","name","folder"},"tips"?:[COMMIT]}`. Nothing is made.
pub fn fits(core: &mut UnixStream, facts: &str) -> Result<String, String> {
    let facts = J::parse(facts).ok_or(super::super::UNKNOWN)?;
    let agent = agent(facts.str("agent"))?;
    let mut told = J::obj().with("version", 1u64);
    let no = |told: J, why: String| Ok(told.with("why", why).text());
    if crate::directory::program(agent.chat_name()).is_none() {
        return no(told, format!("{} is not installed there.", agent.title()));
    }
    // What the Core opens it by is new: one that runs since before does not
    // know it.
    if super::super::exchange(core, false, &["at-work", "/"]).is_err() {
        return no(told, "Restart Moonship there first: it was updated and still runs as before.".into());
    }
    let Some(code) = facts.get("code") else { return Ok(told.text()) };
    if !tools::has_git() {
        return no(told, "Git is not installed there.".into());
    }
    let name = code.str("name").unwrap_or_default();
    let place = |how: &str, name: &str, folder: &Path| J::obj().with("how", how).with("name", name).with("folder", tilde(folder));
    match project(core, code)? {
        Some(project) => {
            let repo = Repo::of(Path::new(&project.root)).ok_or("Git finds no repository there.")?;
            told.set("place", place("in", &named(&project.root), Path::new(&project.root)));
            told.set("tips", list(&repo.tips()));
        }
        None if code.flag("shallow") => return no(told, "This repository has only its newest commits, and that computer has none of it. Run git fetch --unshallow here first, or clone it there.".into()),
        None => {
            let at = free_place(core, name)?;
            told.set("place", place("made", at.file_name().and_then(|name| name.to_str()).unwrap_or(name), &at));
        }
    }
    Ok(told.text())
}

/// `projects carry-part KEY NAME FROM DATA`: a part of one of the files that
/// come, from there on. It answers how much of that file is here, which is
/// where the next part begins: the same part twice is that part, and the first
/// one again is another file in the place of what came before.
pub fn part(key: &str, name: &str, from: &str, data: &str) -> Result<String, String> {
    let (at, from) = (folder(key)?, from.parse::<u64>().map_err(|_| super::super::UNKNOWN)?);
    let bytes = crate::resume::base64(data.as_bytes()).filter(|_| PARTS.contains(&name)).ok_or(super::super::UNKNOWN)?;
    if from == 0 && name == TOLD {
        sweep();
    }
    let no = |e: std::io::Error| match e.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "There is no room for it on that computer’s disk.".to_owned(),
        _ => format!("It could not be written on that computer ({e})."),
    };
    std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700).recursive(true).create(&at).map_err(no)?;
    let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(at.join(name)).map_err(no)?;
    if from == 0 {
        file.set_len(0).map_err(no)?;
    }
    let here = file.metadata().map_err(no)?.len();
    if from <= here {
        file.write_all_at(&bytes, from).map_err(no)?;
    }
    let here = file.metadata().map_err(no)?.len();
    Ok(J::obj().with("version", 1u64).with("at", here).text())
}

/// Lets go of what came long ago and was never opened, or was.
fn sweep() {
    let Some(entries) = all().and_then(|all| std::fs::read_dir(all).ok()) else { return };
    for one in entries.flatten() {
        let age = one.metadata().and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok()).map_or(0, |age| age.as_secs());
        if age > KEPT {
            let _ = if one.path().is_dir() { std::fs::remove_dir_all(one.path()) } else { std::fs::remove_file(one.path()) };
        }
    }
}

fn read(path: &Path, most: usize) -> Option<J> {
    J::parse(std::str::from_utf8(&super::super::catalog::read_private(path, most).ok()??).ok()?)
}

/// `projects carry-over KEY`: it does not go on here after all. What came goes,
/// and so does what was made for it where nothing of it opened.
pub fn over(key: &str) -> Result<String, String> {
    let at = folder(key)?;
    let _turn = settings::hold_for(&at, BUSY, TURN)?;
    if !at.join("done").exists()
        && let Some(made) = read(&at.join("made"), 4 << 20)
    {
        undone(&made);
    }
    let _ = std::fs::remove_dir_all(&at);
    Ok(J::obj().with("version", 1u64).text())
}

/// Takes away what was made for one that nobody went to: a new workspace or
/// repository as it was made, and the copy of the conversation. A branch
/// whose name it took has it again.
fn undone(made: &J) {
    if let Some((agent, session)) = made.str("agent").zip(made.str("session")) {
        along::take_away(agent, session);
        kept::forget(agent, &Carried { session: session.to_owned(), ..Carried::default() });
        if let Some(record) = made.str("record").map(PathBuf::from) {
            carry::claude::Lies::of(&record).iter().for_each(carry::claude::take_away);
        }
    }
    let as_it_came = |top: &str| Repo::of(Path::new(top)).zip(stood(Path::new(top))).is_some_and(|(repo, stood)| repo.stands_as(&stood));
    match (made.get("row"), made.str("repository"), made.str("top")) {
        (Some(row), _, Some(top)) if !made.flag("laid") || as_it_came(top) => take_away(row),
        (_, Some(repository), _) if !made.flag("laid") || as_it_came(repository) => {
            if let Some(project) = made.str("project")
                && let Ok(Some(mut core)) = crate::cli::connect_running()
            {
                let _ = super::super::exchange(&mut core, false, &["forget", project]);
            }
            let _ = std::fs::remove_dir_all(repository);
        }
        _ => return,
    }
    if let Some(freed) = made.get("freed")
        && let Some(repo) = freed.str("in").and_then(|root| Repo::of(Path::new(root)))
        && let Some((branch, tip)) = freed.str("branch").zip(freed.str("tip"))
    {
        repo.gives_back(branch, tip);
    }
}

/// `projects carry-open KEY ORDER`: all of it is here, and goes on. ORDER says
/// through which profile, and what the person calls both computers:
/// `{"profile","from","to"}`. The answer: `{"version":1,"session","terminal",
/// "profile","account","folder","warning"?}`, and to the same key again.
pub fn open(core: &mut UnixStream, key: &str, order: &str) -> Result<String, String> {
    let at = folder(key)?;
    let _turn = settings::hold_for(&at, BUSY, TURN)?;
    if let Some(done) = read(&at.join("done"), 64 << 10) {
        return Ok(done.text());
    }
    let order = J::parse(order).ok_or(super::super::UNKNOWN)?;
    let told = read(&at.join(TOLD), TOLD_MOST).ok_or(LOST)?;
    let comes = Comes::of(&told, &order)?;
    let mut made = read(&at.join("made"), 4 << 20).unwrap_or_else(J::obj);
    if !made.flag("laid") {
        // The last time ended in the middle of it.
        undone(&made);
        made = comes.lay(core, key, &at)?;
    }
    let opened = super::super::exchange(core, false, &["came", &comes.asks(&made).text()]);
    let terminal = opened.map(|told| J::parse(&told).and_then(|told| told.num("terminal")))?.ok_or(super::super::CHECK)?;
    let mut done = J::obj().with("version", 1u64).with("session", made.str("session").unwrap_or_default()).with("terminal", terminal).with("profile", comes.profile.id()).with("account", carry::called(&comes.profile)).with("folder", tilde(Path::new(made.str("works").unwrap_or_default())));
    if let Some(warning) = made.str("warning") {
        done.set("warning", warning);
    }
    tools::write_whole(&at.join("done"), done.text().as_bytes()).map_err(|_| "Moonship could not keep that it is there. Look at the room on that computer’s disk.")?;
    for path in PARTS.iter().chain(&["unpacked"]).map(|name| at.join(name)) {
        let _ = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    }
    Ok(done.text())
}

/// A conversation that came, as it is told of.
struct Comes<'a> {
    agent: Agent,
    told: &'a J,
    code: Option<Code>,
    how: As,
    profile: crate::profiles::Profile,
    /// What the person calls the computer it was on.
    from: String,
}

/// What was made here for it goes again with this, unless it `stays`.
struct Made<'a> {
    note: J,
    at: &'a Path,
    stays: bool,
}

impl Made<'_> {
    /// On the disk before the next step of it.
    fn noted(&self) -> Result<(), String> {
        tools::write_whole(&self.at.join("made"), self.note.text().as_bytes()).map_err(|_| "Moonship could not keep what it makes there. Look at the room on that computer’s disk.".to_owned())
    }
}

impl Drop for Made<'_> {
    fn drop(&mut self) {
        if self.stays {
            return;
        }
        undone(&self.note);
        let _ = std::fs::remove_file(self.at.join("made"));
    }
}

impl<'a> Comes<'a> {
    fn of(told: &'a J, order: &J) -> Result<Self, String> {
        let agent = agent(told.str("agent"))?;
        let word = |of: &J, key: &str| of.str(key).unwrap_or_default().to_owned();
        let how = told.get("how").map(|how| As { model: word(how, "model"), effort: word(how, "effort"), mode: word(how, "mode"), first: word(how, "first") }).unwrap_or_default();
        let plain = told.str("folder").is_some_and(|folder| folder.starts_with('/')) && told.str("session").is_some_and(crate::resume::uuid);
        let code = told.get("code").map(|code| code_of(code).ok_or(BAD)).transpose()?;
        if !plain || !how.told() {
            return Err(BAD.into());
        }
        // As its person said, else the account that goes by the same id here.
        let profile = match order.str("profile").filter(|id| !id.is_empty()) {
            Some(id) if crate::profiles::read().known(id).is_none() => return Err("That account is not on that computer any more.".into()),
            Some(id) => carry::profile(id, agent, None)?,
            None => told.str("profile").map(|id| carry::profile(id, agent, None)).and_then(Result::ok).map_or_else(|| carry::profile(agent.chat_name(), agent, None), Ok)?,
        };
        Ok(Self { agent, told, code, how, profile, from: word(order, "from") })
    }

    /// What its piece of work is called where it is made anew: as it was called
    /// there, or by what is done in it.
    fn words(&self) -> String {
        let work = self.told.get("called").filter(|called| !called.flag("own")).and_then(|called| called.str("work"));
        let branch = self.code.as_ref().map(|code| code.branch.as_str());
        [work, self.told.str("title"), branch].into_iter().flatten().find(|name| !name.trim().is_empty()).unwrap_or("Task").to_owned()
    }

    /// Lays all of it where it belongs: its code, then the conversation. What
    /// was made is answered, and noted beside what came.
    fn lay(&self, core: &mut UnixStream, key: &str, at: &Path) -> Result<J, String> {
        let unpacked = at.join("unpacked");
        let _ = std::fs::remove_dir_all(&unpacked);
        let talk = parcel::unpack(&at.join(TALK), &unpacked).map_err(|_| BAD)?;
        let home = carry::home(&self.profile).ok_or_else(|| format!("Moonship cannot tell where {} keeps its conversations there.", self.profile.title()))?;
        let mut warnings: Vec<String> = Vec::new();
        let was = self.told.str("folder").unwrap_or_default();
        let (mut made, moves, works) = match (&self.code, self.told.get("code")) {
            (Some(code), Some(told)) => self.lay_code(core, key, at, code, told, &mut warnings)?,
            _ => {
                let moves = Moves { from: self.told.str("home").unwrap_or("/").to_owned(), to: own_home().to_string_lossy().into_owned() };
                let there = moves.there(was).filter(|there| Path::new(there).is_dir()).unwrap_or_else(|| moves.to.clone());
                (Made { note: J::obj(), at, stays: false }, moves, there)
            }
        };
        // Its folder by its real path, as Claude Code has one.
        let works = Path::new(&works).canonicalize().ok().and_then(|real| real.to_str().map(str::to_owned)).unwrap_or(works);
        let to = talk.lies.anew_in(home, &works);
        let (name, session) = (self.agent.chat_name(), to.id.clone());
        for (key, value) in [("agent", name), ("session", session.as_str()), ("record", &to.record().to_string_lossy()), ("works", works.as_str())] {
            made.note.set(key, value);
        }
        made.noted()?;
        let copied = copy(&talk.lies, &to, Some(&moves)).map_err(|error| format!("The conversation could not be written there ({error})."))?;
        if let Some(pages) = &talk.pages {
            let _ = visuals::brings(name, &session, pages);
        }
        let here = Carried { to: self.from.clone(), of: "computer".into(), profile: self.told.str("profile").unwrap_or_default().to_owned(), session: self.told.str("session").unwrap_or_default().to_owned(), at: js::now_ms(), said: String::new() };
        let along = along::Along { waited: self.told.arr("waited").to_vec(), draft: self.told.get("draft").cloned() };
        kept::comes(name, &here, &Carried { session: session.clone(), ..Carried::default() })?;
        along.lay(name, &session)?;
        let _ = kept::tells(name, &session, &self.says(was, &works));
        copied.stays();
        if !warnings.is_empty() {
            made.note.set("warning", warnings.join(" "));
        }
        made.note.set("laid", true);
        made.noted()?;
        made.stays = true;
        Ok(std::mem::replace(&mut made.note, J::obj()))
    }

    /// Lays its code: what was made for that, the folder it was in and the one
    /// it is in now, and the one that the conversation works in.
    fn lay_code<'b>(&self, core: &mut UnixStream, key: &str, at: &'b Path, code: &Code, told: &J, warnings: &mut Vec<String>) -> Result<(Made<'b>, Moves, String), String> {
        let bundle = at.join(CODE);
        let was = told.str("folder").filter(|folder| folder.starts_with('/')).ok_or(BAD)?;
        let mut made = Made { note: J::obj(), at, stays: false };
        let (repo, project) = match project(core, told)? {
            Some(project) => (Repo::of(Path::new(&project.root)).ok_or("Git finds no repository there.")?, Some(project)),
            None => {
                let folder = free_place(core, told.str("name").unwrap_or_default())?;
                let repo = Repo::begun(&folder, &code.branch, told.str("url").filter(|url| address::place(url).is_some()))?;
                made.note.set("repository", folder.to_string_lossy().into_owned());
                made.noted()?;
                (repo, None)
            }
        };
        // Taken in under a name of Moonship's own, which is gone at the end
        // whatever comes of it.
        let taken = Taken(repo, key.to_owned());
        let repo = &taken.0;
        repo.unpack(key, &bundle, code)?;
        let mut kept: Vec<String> = Vec::new();
        let top = match &project {
            None => {
                repo.begins_at(code)?;
                repo.top().to_owned()
            }
            Some(project) => match repo.finds_place(code, stood, |folder| rests(core, folder)) {
                Place::There(folder) => {
                    kept = stood(&folder).map(|stood| stood.kept).unwrap_or_default();
                    folder
                }
                Place::New { branch, there } => {
                    // Its name has to be free for the new folder: where that
                    // comes to nothing it is given back.
                    if let Some(tip) = &there {
                        made.note.set("freed", J::obj().with("in", project.root.as_str()).with("branch", branch.as_str()).with("tip", tip.as_str()));
                        made.noted()?;
                        repo.frees(&branch, tip);
                    }
                    let stream = core.try_clone().map_err(|_| super::super::UPDATE)?;
                    let named = Some(branch.as_str()).filter(|branch| !branch.is_empty());
                    let row = creation::arrived(stream, &project.id, &self.words(), named, &code.head)?;
                    let top = PathBuf::from(row.str("folder").ok_or(super::super::CHECK)?);
                    if let Some(warning) = row.str("warning") {
                        warnings.push(warning.to_owned());
                    }
                    if !branch.is_empty() && branch == code.branch {
                        repo.follow_as(&branch, code);
                    }
                    if !code.branch.is_empty() && branch != code.branch {
                        warnings.push(format!("{} has other work on that computer, so it continues on {}.", code.branch, checkout::describe(&top.to_string_lossy()).map_or(branch, |(_, own)| own)));
                    }
                    made.note.set("row", row);
                    top
                }
            },
        };
        made.note.set("top", top.to_string_lossy().into_owned());
        made.noted()?;
        let not = repo.land(key, &top, code, &kept)?;
        if !not.is_empty() {
            warnings.push(format!("{} could not be written there.", counted(&not)));
        }
        for file in told.arr("keys") {
            let Some((path, bytes)) = file.str("path").zip(file.str("data").and_then(|data| crate::resume::base64(data.as_bytes()))) else { continue };
            if let Err(why) = begin::private::put(&top, path, &bytes) {
                warnings.push(format!("{path} stayed behind: {why}."));
            }
        }
        if !code.left.is_empty() {
            warnings.push(format!("{} stayed on the other computer.", counted(&code.left)));
        }
        // A project that was made for it is one of this computer's from here
        // on: the conversation opens in that.
        if project.is_none() {
            let (id, _) = begin::add(core, &top.to_string_lossy())?;
            made.note.set("project", id);
            made.noted()?;
        }
        // As it stands now it has nothing of its own: where the conversation
        // comes again and nothing was done here since, it is laid here again.
        if let Some(there) = Repo::of(&top)
            && let Ok(now) = there.stands(&kept)
        {
            keep_stood(&told_of_stood(&now));
        }
        let moves = Moves { from: was.to_owned(), to: top.to_string_lossy().into_owned() };
        let works = moves.there(self.told.str("folder").unwrap_or_default()).filter(|works| Path::new(works).is_dir()).unwrap_or_else(|| moves.to.clone());
        Ok((made, moves, works))
    }

    /// What its agent is told as it begins here: that all paths in what was
    /// said are another computer's, and what is not here.
    fn says(&self, was: &str, now: &str) -> String {
        let from = if self.from.is_empty() { "another computer".to_owned() } else { format!("another computer, {}", self.from) };
        let code = if self.code.is_some() { "with the code as it was, also what was not committed" } else { "and none of the files there came along" };
        let mut says = format!("This conversation went on here from {from}. Its folder there was\n{was}\nand here it is\n{now}\n{code}. Paths in what was said\nbefore are of that computer.\n");
        let names = |of: Option<&J>, key: &str| of.map(|of| listed(of, key).join(", ")).filter(|names| !names.is_empty());
        if let Some(stayed) = names(self.told.get("code"), "stayed") {
            says.push_str(&format!("These files stayed there: {stayed}\n"));
        }
        if let Some(behind) = names(Some(self.told), "behind") {
            says.push_str(&format!("These kept running there and are not here: {behind}\n"));
        }
        says
    }

    /// What the Core opens it by.
    fn asks(&self, made: &J) -> J {
        let word = |key: &str| made.str(key).unwrap_or_default().to_owned();
        let mut asks = J::obj().with("agent", self.agent.chat_name()).with("id", word("session")).with("folder", word("works")).with("chat", self.told.flag("chat")).with("profile", self.profile.id());
        for (key, value) in [("model", &self.how.model), ("effort", &self.how.effort), ("mode", &self.how.mode), ("first", &self.how.first)] {
            asks.set(key, value.as_str());
        }
        if let Some(name) = self.told.get("called").and_then(|called| called.str("name")).filter(|name| !name.is_empty()) {
            asks.set("name", name);
        }
        if let Some(row) = made.get("row") {
            for key in ["source", "title"] {
                asks.set(key, row.str(key).unwrap_or_default());
            }
            asks.set("top", row.str("folder").unwrap_or_default());
        }
        asks
    }
}

/// The repository here, with what came under a name of Moonship's own in it:
/// that name goes with this.
struct Taken(Repo, String);

impl Drop for Taken {
    fn drop(&mut self) {
        self.0.over(&self.1);
    }
}

/// Whether no agent works in `folder`, as this computer's Core sees it: not
/// where it cannot tell.
fn rests(core: &mut UnixStream, folder: &Path) -> bool {
    folder.to_str().is_some_and(|folder| super::super::exchange(core, false, &["at-work", folder]).is_ok_and(|told| told == "no"))
}

/// Files by their names, or how many.
fn counted(files: &[String]) -> String {
    match files {
        [one] => one.clone(),
        [one, other] => format!("{one} and {other}"),
        [one, others @ ..] => format!("{one} and {} other files", others.len()),
        [] => String::new(),
    }
}

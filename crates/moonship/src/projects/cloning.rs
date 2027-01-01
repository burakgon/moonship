//! A repository cloned in the background on the computer that is to have
//! it: a process of its own runs Git, writes how far it is to a file that
//! any window may read, goes over the other protocol where the first was
//! refused, gives a server up that has fallen silent and asks it once more,
//! and adds the project once it is there. Stopped, or failed, it takes away
//! only a folder it made itself. One that is ordered with what is to start in
//! it ([`super::begin`]) says whose it is in a file beside its own, and leaves
//! the start to its program. As T3 Code clones (MIT):
//! `SourceControlRepositoryService.ts`, `gitCloneProgress.ts`.
use super::address::{self, Address, No, Protocol};
use super::begin;
use super::tools::{expand, tilde};
use crate::json::{self, Kind, Value, quoted};
use crate::store::{Store, Trouble};
use std::fs;
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// So long a server may say nothing before the line to it is given up, and
/// tried once more; and so long before it is said that it is waited for.
const SILENCE: Duration = Duration::from_secs(60);
const WAITS: u32 = 12;
/// The same of the other way to it, once it has said no over the first.
const OTHER_WAY: Duration = Duration::from_secs(20);
/// So long Git has to end by itself once it is asked to.
const ENDS: Duration = Duration::from_secs(3);

/// The folder that holds the clones of this computer, one file each.
pub(super) fn jobs() -> Option<PathBuf> {
    begin::beside(".projects.clones")
}

fn job_path(id: &str) -> Option<PathBuf> {
    super::valid_id(id).then(|| jobs().map(|dir| dir.join(id)))?
}

/// A file of clone `id` beside its own: `.stop` while it is to stop, `.key`
/// with the key of the order it is for.
fn beside(id: &str, what: &str) -> Option<PathBuf> {
    let mut name = job_path(id)?.into_os_string();
    name.push(what);
    Some(name.into())
}

/// The key of the order that clone `id` is for, of the last one where it was
/// given another. One of the command line has none.
pub(super) fn key_of(id: &str) -> Option<String> {
    known_key(id).ok().flatten()
}

/// The same, or an error where it cannot be told now.
pub(super) fn known_key(id: &str) -> Result<Option<String>, Trouble> {
    let Some(path) = beside(id, ".key") else { return Ok(None) };
    let bytes = Store::new(path).at_most(64).read()?;
    Ok(bytes.and_then(|bytes| String::from_utf8(bytes).ok()).filter(|key| super::valid_id(key)))
}

/// The keys of the orders whose clones are told still. None where one cannot be
/// told now: then nothing is let go of.
pub(super) fn keys() -> Option<Vec<String>> {
    let entries = match fs::read_dir(jobs()?) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let mut keys = Vec::new();
    for entry in entries {
        let name = entry.ok()?.file_name();
        if let Some(id) = name.to_str().filter(|id| super::valid_id(id)) {
            keys.extend(known_key(id).ok()?);
        }
    }
    Some(keys)
}

/// Has clone `id` be for the order `key`.
pub(super) fn belongs(id: &str, key: &str) -> bool {
    beside(id, ".key").is_some_and(|path| super::tools::write_whole(&path, key.as_bytes()).is_ok())
}

/// Held while it is said what becomes of clone `id`: so that an order comes
/// before its end or after it.
pub(super) fn turn(id: &str) -> Result<Option<fs::File>, String> {
    super::settings::hold(&job_path(id).ok_or(NONE)?, "The clone is just ending. Ask again in a moment.")
}

/// What is said of a clone that is not there.
const NONE: &str = "No such clone.";

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A clone as its file tells it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Job {
    pub id: String,
    /// What Git is given first; never shown, as it may hold a login.
    pub url: String,
    pub shown: String,
    pub folder: String,
    /// The person chose SSH or HTTPS: nothing else is tried.
    pub chosen: bool,
    pub state: String,
    pub stage: String,
    pub percent: i32,
    pub detail: String,
    /// How far it is as a whole, in percent.
    pub whole: i32,
    /// The server, while nothing comes from it.
    pub waits: String,
    pub said: String,
    /// Why it failed, in one sentence, and what Git said of it itself.
    pub why: String,
    pub words: String,
    /// What is not as it was ordered, though the repository is there.
    pub amiss: String,
    /// The commit of the pull request that a start in it begins from.
    pub commit: String,
    pub workspace: String,
    pub started: u64,
    /// The clone's own process, and when it began, as the kernel tells
    /// it: a process given its number later is never taken for it.
    pub pid: i32,
    pub pid_started: u64,
    /// Git's process while it runs, when it began, and the group it leads,
    /// which nothing outside the clone is ever in.
    pub git: i32,
    pub git_started: u64,
    pub group: i32,
    /// Git ended well: from then on the folder is the person's, whatever
    /// becomes of the clone's process.
    pub cloned: bool,
    /// How many folders above the clone were made for it.
    pub above: u32,
    /// The folder Git made, by its disk, number and birth: only that very
    /// folder is ever taken away again.
    pub device: u64,
    pub inode: u64,
    pub born: u64,
}

impl Job {
    fn text(&self) -> String {
        format!(
            r#"{{"id":{},"url":{},"shown":{},"folder":{},"chosen":{},"state":{},"stage":{},"percent":{},"detail":{},"whole":{},"waits":{},"said":{},"why":{},"words":{},"amiss":{},"commit":{},"workspace":{},"started":{},"pid":{},"pidStarted":{},"git":{},"gitStarted":{},"group":{},"cloned":{},"madeParent":{},"above":{},"device":{},"inode":{},"born":{}}}"#,
            quoted(&self.id), quoted(&self.url), quoted(&self.shown), quoted(&self.folder), self.chosen, quoted(&self.state), quoted(&self.stage), self.percent, quoted(&self.detail), self.whole, quoted(&self.waits), quoted(&self.said), quoted(&self.why), quoted(&self.words), quoted(&self.amiss), quoted(&self.commit), quoted(&self.workspace), self.started, self.pid, self.pid_started, self.git, self.git_started, self.group, self.cloned, self.above > 0, self.above, self.device, self.inode, self.born
        )
    }

    /// As a window is told it: no URL, which may hold a login.
    /// What a list shows of it: `left` where a clone that did not end has
    /// a folder at its place still, which the person removes or renames
    /// before it is tried again.
    fn shown_json(&self) -> String {
        let left = !matches!(self.state.as_str(), "running" | "done") && Path::new(&self.folder).symlink_metadata().is_ok();
        format!(
            r#"{{"id":{},"address":{},"folder":{},"shown":{},"state":{},"stage":{},"percent":{},"detail":{},"said":{},"workspace":{},"started":{},"left":{left}}}"#,
            quoted(&self.id), quoted(&self.shown), quoted(&self.folder), quoted(&tilde(Path::new(&self.folder))), quoted(&self.state), quoted(&self.stage), self.percent, quoted(&self.detail), quoted(&self.said), quoted(&self.workspace), self.started
        )
    }

    fn parse(text: &str) -> Option<Job> {
        let value = json::parse(text)?;
        let string = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        let number = |key: &str| value.get(key).filter(|v| matches!(v.kind, Kind::Number)).and_then(|v| text[v.start..v.end].parse::<i64>().ok()).unwrap_or(0);
        let flag = |key: &str| value.get(key).is_some_and(|v| &text[v.start..v.end] == "true");
        Some(Job {
            id: string("id"),
            url: string("url"),
            shown: string("shown"),
            folder: string("folder"),
            chosen: flag("chosen"),
            state: string("state"),
            stage: string("stage"),
            percent: number("percent") as i32,
            detail: string("detail"),
            whole: number("whole") as i32,
            waits: string("waits"),
            said: string("said"),
            why: string("why"),
            words: string("words"),
            amiss: string("amiss"),
            commit: string("commit"),
            workspace: string("workspace"),
            started: number("started").max(0) as u64,
            pid: number("pid") as i32,
            pid_started: number("pidStarted").max(0) as u64,
            git: number("git") as i32,
            git_started: number("gitStarted").max(0) as u64,
            group: number("group") as i32,
            cloned: flag("cloned"),
            // One of before counted no further than the first.
            above: number("above").max(i64::from(flag("madeParent"))) as u32,
            device: number("device").max(0) as u64,
            inode: number("inode").max(0) as u64,
            born: number("born").max(0) as u64,
        })
    }

    /// Writes the clone's file whole: whether it is on the disk now.
    pub(super) fn save(&self) -> bool {
        job_path(&self.id).is_some_and(|path| super::tools::write_whole(&path, self.text().as_bytes()).is_ok())
    }

    /// For showing it: none also where it does not read.
    pub(super) fn load(id: &str) -> Option<Job> {
        Self::known(id).ok().flatten()
    }

    /// The same, or an error where it cannot be told now.
    pub(super) fn known(id: &str) -> std::io::Result<Option<Job>> {
        let Some(path) = job_path(id) else { return Ok(None) };
        let Some(bytes) = super::catalog::read_private(&path, 64 << 10)? else { return Ok(None) };
        let job = std::str::from_utf8(&bytes).ok().and_then(Job::parse).filter(|job| job.id == id);
        job.map(Some).ok_or_else(|| std::io::ErrorKind::InvalidData.into())
    }
}

/// Begins cloning `input` into the folder for it under `parent`: its name,
/// or with `by_owner` its host and owner. `protocol` is the one the person
/// chose, if any.
pub(super) fn begin(core: &mut UnixStream, input: &str, parent: &str, by_owner: bool, protocol: Option<Protocol>) -> Result<String, String> {
    let prefer = protocol.unwrap_or_else(preferred);
    let address = address::read(input, prefer)?;
    let url = match (protocol, address.local) {
        (Some(chosen), false) => address::over(&address.url, chosen).ok_or("That address cannot be reached over the protocol chosen.")?,
        _ => address.url.clone(),
    };
    let base = expand(parent).ok_or("Choose a folder from / or from ~, as ~/Developer.")?;
    let below = address::folder_below(&address, by_owner).ok_or("That address names no folder Moonship can clone into.")?;
    let folder = base.join(&below);
    // A clone whose process ended before it did leaves nothing in the way.
    for mut job in list_jobs() {
        settle(&mut job, core);
    }
    // Only a folder Git makes is ever taken away again.
    if folder.symlink_metadata().is_ok() {
        return Err(format!("{} is there already. Choose another folder, or add that one as it is.", tilde(&folder)));
    }
    if running(&folder).is_some() {
        return Err("That repository is being cloned there already.".into());
    }
    let mut job = written(Job { url, chosen: protocol.is_some(), ..Job::default() }, &address, &folder)?;
    go(&mut job);
    changed(core);
    Ok(format!(r#"{{"version":1,"clone":{}}}"#, job.shown_json()))
}

/// The clone into `folder` that goes on.
pub(super) fn running(folder: &Path) -> Option<Job> {
    list_jobs().into_iter().find(|job| job.state == "running" && Path::new(&job.folder) == folder)
}

/// A clone of `address` into `folder` for the order `key`: on the disk, and
/// nothing of it begun.
pub(super) fn ordered(address: &Address, folder: &Path, key: &str) -> Result<Job, String> {
    let job = written(Job { url: address.url.clone(), ..Job::default() }, address, folder)?;
    if belongs(&job.id, key) {
        return Ok(job);
    }
    forget(&job.id);
    Err(UNKEPT.into())
}

const UNKEPT: &str = "Moonship could not keep the clone’s file on this computer.";

/// `job` with what every clone begins with, once its file is on the disk: its
/// process begins from that.
fn written(job: Job, address: &Address, folder: &Path) -> Result<Job, String> {
    let dir = jobs().ok_or("Moonship cannot keep anything on this computer.")?;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|_| "Moonship could not make its folder for clones.")?;
    let id = crate::consult::receipt().map_err(|_| "Moonship could not name the clone.")?;
    let job = Job {
        id,
        shown: address.shown.clone(),
        folder: folder.to_str().ok_or("Choose a UTF-8 folder name.")?.to_owned(),
        state: "running".into(),
        stage: "connecting".into(),
        percent: -1,
        started: now(),
        ..job
    };
    if job.save() { Ok(job) } else { Err(UNKEPT.into()) }
}

/// Has a process of its own begin the clone, apart from whoever asked for it.
pub(super) fn go(job: &mut Job) {
    let mut command = match crate::beside::own() {
        Ok(exe) => Command::new(exe),
        Err(_) => return not_begun(job),
    };
    command.args(["projects", "clone-run", &job.id]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).current_dir("/");
    match crate::sys::detached(&mut command) {
        Ok(mut child) => {
            job.pid = child.id() as i32;
            job.pid_started = crate::sys::process(job.pid).map_or(0, |process| process.started);
            // Its own process notes its pid too; this one is for a Stop
            // that comes before it does.
            if Job::load(&job.id).is_some_and(|saved| saved.pid == 0 && saved.state == "running") {
                job.save();
            }
            std::thread::spawn(move || child.wait());
        }
        Err(_) => not_begun(job),
    }
}

fn not_begun(job: &mut Job) {
    let why = "Moonship could not start the clone.";
    job.why = why.into();
    finish(job, "failed", why);
}

/// Has every window and phone read the list again.
fn changed(core: &mut UnixStream) {
    let _ = super::exchange(core, false, &["list-changed"]);
}

/// The same for a process that has no Core before it. Where none runs, nobody
/// has read the list, and none is begun for the news.
pub(super) fn list_changed() {
    if let Ok(Some(mut core)) = crate::cli::connect_running() {
        changed(&mut core);
    }
}

/// How `owner/name` is cloned where nothing says: as `gh` is set to.
pub(super) fn preferred() -> Protocol {
    match super::tools::gh(&["config", "get", "git_protocol", "--host", "github.com"], Duration::from_secs(3)) {
        Some(said) if said.ok && said.out.trim() == "ssh" => Protocol::Ssh,
        _ => Protocol::Https,
    }
}

pub(super) fn list_jobs() -> Vec<Job> {
    let Some(dir) = jobs() else { return Vec::new() };
    let Ok(entries) = fs::read_dir(&dir) else { return Vec::new() };
    let mut all: Vec<Job> = entries.flatten().filter_map(|entry| entry.file_name().to_str().and_then(Job::load)).collect();
    all.sort_by_key(|job| std::cmp::Reverse(job.started));
    all
}

/// The clones of this computer, newest first; one whose process is gone
/// without a word failed. Finished ones are kept a day, and one of an order
/// for as long as something in it is owed to the person.
pub(super) fn list(core: &mut UnixStream) -> String {
    for mut job in list_jobs() {
        settle(&mut job, core);
    }
    sweep();
    let shown: Vec<String> = list_jobs().iter().map(Job::shown_json).collect();
    format!(r#"{{"version":1,"clones":[{}]}}"#, shown.join(","))
}

/// Lets go of the files of clones that ended long ago.
pub(super) fn sweep() {
    let (now, named) = (now(), begin::in_tabs());
    for job in list_jobs().into_iter().filter(|job| job.state != "running") {
        let Ok(key) = known_key(&job.id) else { continue };
        let over = now.saturating_sub(job.started) > key.as_ref().map_or(86_400, |key| begin::kept_for(key));
        if over && !key.is_some_and(|key| named(&key)) {
            forget(&job.id);
        }
    }
}

/// Whether the clone goes on: its process is there, or is only being begun.
pub(super) fn goes_on(job: &Job) -> bool {
    job.state == "running" && (same(job.pid, job.pid_started) || job.pid <= 0 && now().saturating_sub(job.started) < 60)
}

/// Whether process `pid` is the very one that began at `started`, by the
/// kernel's word: within a second, so that no other given its number
/// since is taken for it. Without a start noted, none is.
fn same(pid: i32, started: u64) -> bool {
    pid > 1 && started > 0 && crate::sys::process(pid).is_some_and(|process| process.started.abs_diff(started) <= 1_000_000)
}

/// Whether Git, as the job notes it, still runs: the same process, leading
/// the group it was given.
fn git_runs(job: &Job) -> bool {
    job.group == job.git && same(job.git, job.git_started) && crate::sys::group_of(job.git) == Some(job.group)
}

/// Sends `signal` to the clone's Git group, and to no other: never to no
/// group or init's, nor to this process's group or its parent's, nor to the
/// group of the Core or the Keeper, whatever the caller took it for.
fn end(group: i32, signal: i32) -> bool {
    if group <= 1 || group == crate::sys::own_group() {
        return false;
    }
    let parent = std::os::unix::process::parent_id() as i32;
    let runtime = crate::runtime::Runtime::locate();
    let kept = [runtime.pid_file(), runtime.keeper_pid_file()]
        .into_iter()
        .filter_map(|file| fs::read_to_string(file).ok()?.trim().parse::<i32>().ok());
    let theirs = |pid: i32| pid == group || crate::sys::group_of(pid) == Some(group);
    if std::iter::once(parent).chain(kept).any(theirs) {
        return false;
    }
    crate::sys::signal_group(group, signal).is_ok()
}

/// A clone whose process ended before the clone did, as a crash ends it.
/// Where its Git still runs, the very process the clone began, Git is
/// ended, and only then is the folder known to be a half clone: it is
/// taken away, so that the clone can be tried again, unless this
/// computer's Moonship lists it, or does not answer. Where Git ended
/// already, however it ended, the folder stays: a clone Git finished is
/// the person's, and the notes may not have reached the disk.
pub(super) fn settle(job: &mut Job, core: &mut UnixStream) {
    // Being begun, its process notes itself at once.
    if job.state != "running" || goes_on(job) {
        return;
    }
    // Read again: it may have ended well a moment ago.
    let Some(again) = Job::load(&job.id).filter(|again| again.state == "running") else { return };
    *job = again;
    if same(job.pid, job.pid_started) {
        return;
    }
    let folder = PathBuf::from(&job.folder);
    job.url.clear();
    job.waits.clear();
    // Git ended well: the folder is the person's, a project perhaps with
    // work in it already. It stays, whatever was left undone.
    if job.cloned {
        // What was to start in it goes on by itself where its program is
        // there still, and else says so (`begin`). One that was ordered alone
        // is a project, as it would have been.
        match key_of(&job.id) {
            Some(key) if begin::starts(&key) => {
                finish(job, "done", "");
                return;
            }
            Some(key) => return add(job, Some(&key)),
            None => {}
        }
        job.git = 0;
        job.state = "done".into();
        job.percent = 100;
        job.whole = 100;
        // Added, where its workspace was noted or the list holds it.
        let added = if job.workspace.is_empty() { listed(core, &folder) } else { Some(true) };
        job.said = match added {
            Some(true) => String::new(),
            Some(false) => format!("The clone ended before Moonship noted it as a project. Its folder is at {}: Open Folder… takes it.", tilde(&folder)),
            None => format!("The clone ended before Moonship noted it as a project. Look in Projects; if it is not there, add its folder at {}.", tilde(&folder)),
        };
        job.save();
        return;
    }
    let mut ended = false;
    if job.git > 0 && git_runs(job) {
        end(job.group, how_to_end(&folder));
        let deadline = Instant::now() + Duration::from_secs(3);
        while git_runs(job) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        if git_runs(job) {
            end(job.group, 9);
            std::thread::sleep(Duration::from_millis(100));
        }
        ended = !git_runs(job);
    }
    // Moonship's own list, asked only here, on the way to taking a folder
    // away: one that is a project or a workspace, inside one or holding
    // one, stays, as does every one where the list does not answer.
    let stays = if ended && listed(core, &folder) == Some(false) {
        take_away(job)
    } else if folder.symlink_metadata().is_ok() {
        Stays::Another
    } else {
        unmake(job);
        Stays::Nothing
    };
    job.git = 0;
    job.state = "failed".into();
    job.why = "The clone stopped before it ended.".into();
    job.words = stays.told(&folder).unwrap_or_default();
    job.said = format!("The clone stopped before it ended. {}", stays.told(&folder).unwrap_or_else(|| "Nothing was kept.".into()));
    job.save();
    over(job, core);
}

/// A clone that did not come to its end: this computer's Moonship closes what
/// waited in a Terminal for it, tells the person where it failed, and has
/// every window and phone read the list again.
fn over(job: &Job, core: &mut UnixStream) {
    if key_of(&job.id).is_none() {
        return changed(core);
    }
    let _ = super::exchange(core, false, &["begin-over", &job.id]);
}

/// Whether this computer's Moonship lists `folder` as a project or a
/// workspace, or one inside it or around it: none where it does not
/// answer, or its answer does not read.
fn listed(core: &mut UnixStream, folder: &Path) -> Option<bool> {
    let all = super::making::listed(core, &super::settings::read().ok()?).ok()?;
    // By its real path too, as the list has its folders.
    let real = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    Some(all.iter().map(|(other, _)| Path::new(other)).any(|other| [folder, real.as_path()].into_iter().any(|here| other.starts_with(here) || here.starts_with(other))))
}

/// What is said of a folder at the clone's place that is not Git's.
fn left(folder: &Path) -> String {
    format!("A folder is at {} already. Moonship left it as it is.", tilde(folder))
}

/// Stops a clone: its process ends Git and takes away what it made.
pub(super) fn stop(core: &mut UnixStream, id: &str) -> Result<String, String> {
    let job = Job::load(id).ok_or(NONE)?;
    if job.state == "running" {
        stopped(core, id, Duration::from_secs(5));
    }
    Ok(list(core))
}

/// Has the clone `id` stop, and waits until it has: at most `most`. Every
/// window and phone reads meanwhile that it is stopping.
pub(super) fn stopped(core: &mut UnixStream, id: &str, most: Duration) -> Option<Job> {
    ask_to_stop(core, id);
    let deadline = Instant::now() + most;
    loop {
        let mut job = Job::load(id)?;
        settle(&mut job, core);
        if job.state != "running" || Instant::now() >= deadline {
            return Some(job);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Has the clone `id` stop as soon as its process sees it.
pub(super) fn ask_to_stop(core: &mut UnixStream, id: &str) {
    if let Some(stop) = beside(id, ".stop") {
        let _ = fs::write(stop, b"");
    }
    changed(core);
}

/// Whether somebody asked clone `id` to stop.
pub(super) fn stops(id: &str) -> bool {
    beside(id, ".stop").is_some_and(|stop| stop.exists())
}

/// Takes a finished clone out of the list.
pub(super) fn dismiss(core: &mut UnixStream, id: &str) -> Result<String, String> {
    let path = job_path(id).ok_or(NONE)?;
    // Only one that reads, and has ended: never one taken for gone.
    match Job::load(id) {
        Some(job) if job.state == "running" => return Err("Stop the clone first.".into()),
        Some(_) => forget(id),
        None if path.symlink_metadata().is_ok() => return Err("That clone’s file does not read. It stays as it is.".into()),
        None => {}
    }
    Ok(list(core))
}

/// Takes an ended clone's file away, and those beside it: never its folder.
pub(super) fn forget(id: &str) {
    for path in ["", ".stop", ".key", ".lock"].iter().filter_map(|what| beside(id, what)) {
        let _ = fs::remove_file(path);
    }
}

/// What the clone process does: Git, its progress, the fallback, and the
/// project added at the end.
pub fn run(id: &str) -> Result<(), String> {
    let mut job = Job::load(id).ok_or(NONE)?;
    job.pid = std::process::id() as i32;
    job.pid_started = crate::sys::process(job.pid).map_or(0, |process| process.started);
    let folder = PathBuf::from(&job.folder);
    let parent = folder.parent().ok_or("No folder.")?.to_path_buf();
    job.above = parent.ancestors().take_while(|above| above.symlink_metadata().is_err()).count() as u32;
    job.save();
    if fs::create_dir_all(&parent).is_err() {
        fail(&mut job, &format!("{} could not be made.", tilde(&parent)), "", None);
        return Ok(());
    }
    if folder.symlink_metadata().is_ok() {
        let said = format!("{} is there already. Choose another folder.", tilde(&folder));
        fail(&mut job, &format!("{} is there by now.", tilde(&folder)), "", Some(&said));
        return Ok(());
    }
    if clone(&mut job, &parent, &folder) {
        // Git ended well, and that is on the disk before anything else is
        // done: a clone whose file still says Git runs is never a project.
        if job.save() {
            hand_over(&mut job, &folder);
        } else {
            let said = format!("Git ended, but Moonship could not note it, so the project was not added. Its folder is at {}: add it with Open Folder…, or remove it and clone again.", tilde(&folder));
            job.why = "Moonship could not note it on this computer.".into();
            finish_at_last(&mut job, "failed", &said);
            tell_over(&job);
        }
    }
    Ok(())
}

/// Brings the repository into `folder`, over the ways there are, each asked
/// once more where it fell silent. Whether it is there; where it is not, its
/// file says why.
fn clone(job: &mut Job, parent: &Path, folder: &Path) -> bool {
    let address = address::read(&job.url, Protocol::Https).ok();
    let server = address.as_ref().filter(|address| !address.local).map(|address| address.host.clone()).unwrap_or_default();
    let mut url = job.url.clone();
    let mut protocol = address.as_ref().and_then(|a| a.protocol);
    let (mut refused, mut again) = (None::<(String, No)>, false);
    loop {
        let silence = super::look::limit(if refused.is_some() { OTHER_WAY } else { SILENCE });
        let (said, no) = match clone_once(job, &url, &server, silence, parent, folder) {
            Outcome::Done => return true,
            Outcome::Stopped(why) => {
                let stays = take_away(job).told(folder);
                job.why = why.into();
                job.words = stays.clone().unwrap_or_default();
                finish(job, "stopped", &format!("Stopped. {}", stays.unwrap_or_else(|| "Nothing was kept.".into())));
                tell_over(job);
                return false;
            }
            Outcome::Failed(said, no) => (said, no),
        };
        let stays = take_away_try(job);
        if let Some(left) = stays.told(folder) {
            let words = if said.is_empty() { why(no, &server, "") } else { said };
            let told = format!("{words} {left}");
            let why = if matches!(stays, Stays::Another) { format!("{} is there by now.", tilde(folder)) } else { why(no, &server, &words) };
            fail(job, &why, &told, Some(&told));
            return false;
        }
        // The line fell silent, and may be there again in a moment.
        if no == No::Silent && !again && refused.is_none() {
            again = true;
            if !pause(job, PAUSE.min(silence)) {
                continue;
            }
            finish(job, "stopped", "Stopped. Nothing was kept.");
            unmake(job);
            tell_over(job);
            return false;
        }
        let over = |protocol: Option<Protocol>| protocol.map_or("", |p| if p == Protocol::Https { "HTTPS" } else { "SSH" });
        // What it does not show to one login it may to the other.
        if refused.is_none()
            && matches!(no, No::Refused | No::Missing)
            && let Some((other, way)) = address.as_ref().and_then(|a| address::fallback(a, job.chosen))
        {
            refused = Some((said, no));
            job.detail = format!("Trying {} instead", over(Some(way)));
            (url, protocol) = (other, Some(way));
            continue;
        }
        unmake(job);
        let words = if said.is_empty() && no != No::Silent { "Git did not say why.".to_owned() } else { said };
        let words = if words.is_empty() { why(no, &server, "") } else { words };
        let (no, told) = match refused {
            // One that is there for neither is not there; else the first way
            // says it, which is the one that is asked for.
            Some((first, was)) => (if no == No::Missing { no } else { was }, format!("{first} Cloning over {} instead also failed: {words}", over(protocol))),
            None => (no, words.clone()),
        };
        fail(job, &why(no, &server, &words), &told, Some(&told));
        return false;
    }
}

/// Between two tries of a server that fell silent.
const PAUSE: Duration = Duration::from_secs(2);

/// Why it could not be cloned, in one sentence.
fn why(no: No, server: &str, words: &str) -> String {
    match no {
        No::Silent if !server.is_empty() => format!("{server} did not answer."),
        No::Refused if !server.is_empty() => format!("{server} does not let this computer read it."),
        No::Missing if !server.is_empty() => format!("{server} has no such repository, or does not show it to this computer."),
        _ => {
            // Git's last word is what it ended for.
            let last = words.rsplit("fatal: ").next().unwrap_or(words).trim();
            let mut said: String = last.chars().take(200).collect();
            if !said.ends_with(['.', '!', '?']) {
                said.push('.');
            }
            let first = said.chars().next().map_or(0, char::len_utf8);
            said[..first].to_uppercase() + &said[first..]
        }
    }
}

/// The clone failed: why, what Git said of it, and what the list of clones says.
fn fail(job: &mut Job, why: &str, words: &str, said: Option<&str>) {
    job.why = why.into();
    job.words = words.into();
    finish(job, "failed", said.unwrap_or(why));
    tell_over(job);
}

fn tell_over(job: &Job) {
    if key_of(&job.id).is_some() {
        begin::over(&job.id);
    } else {
        list_changed();
    }
}

/// The repository is there. It stands on the branch its order is about; then
/// what is to start in it goes on in its own program, or it is a project and
/// no more. A start that is given it at the last moment counts.
fn hand_over(job: &mut Job, folder: &Path) {
    loop {
        let key = key_of(&job.id);
        if let Some(key) = &key {
            begin::ready_for(key, job, folder);
        }
        let _turn = turn(&job.id);
        if key_of(&job.id) != key {
            continue;
        }
        if key.as_deref().is_some_and(begin::starts) {
            finish(job, "done", "");
        } else {
            add(job, key.as_deref());
        }
        break;
    }
    list_changed();
}

/// The clone becomes a project, as a folder that a person adds; that of an
/// order by the id it has had from its first moment on.
fn add(job: &mut Job, key: Option<&str>) {
    let added = match key {
        None => crate::cli::connect().map_err(|_| ()).and_then(|stream| super::run(stream, false, &["add", &job.folder]).map_err(|_| ())).ok().and_then(|listing| super::making::workspace_of(&listing, &job.folder)),
        Some(key) => begin::asks_first(key).and_then(|()| begin::add_as(&job.id, &job.folder)).ok(),
    };
    super::making::note(&job.folder);
    job.workspace = added.unwrap_or_default();
    if let Some(key) = key.filter(|_| !job.workspace.is_empty()) {
        begin::is_there(key, &job.workspace, &job.folder, &job.amiss);
    }
    let done = if job.workspace.is_empty() { "Cloned. Add the folder to Moonship to open it." } else { "" };
    finish(job, "done", done);
}

fn finish(job: &mut Job, state: &str, said: &str) -> bool {
    job.state = state.into();
    job.git = 0;
    // What may hold a login is not kept past the clone.
    job.url.clear();
    job.waits.clear();
    said.clone_into(&mut job.said);
    if state == "done" {
        (job.percent, job.whole) = (100, 100);
    }
    job.save()
}

/// Ends the clone as `finish` does, trying again for a while where its
/// file cannot be written now, as on a disk that is full: so that the
/// list tells why, rather than a clone that runs on.
fn finish_at_last(job: &mut Job, state: &str, said: &str) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while !finish(job, state, said) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// What stays at the place of a clone that did not end.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stays {
    Nothing,
    /// A folder that is not Git's: one a person made, or one the notes do not
    /// tell of.
    Another,
    /// Git's own, half as it is, since somebody put something into it.
    Shared,
}

impl Stays {
    fn told(self, folder: &Path) -> Option<String> {
        match self {
            Stays::Nothing => None,
            Stays::Another => Some(left(folder)),
            Stays::Shared => Some(format!("Something else is in {} by now. Moonship left it as it is.", tilde(folder))),
        }
    }
}

/// Takes away a clone that did not end: the very folder Git made, as the
/// job notes it, where nobody put anything into it, and the folders made for
/// it while they are empty.
fn take_away(job: &Job) -> Stays {
    let stays = take_away_try(job);
    unmake(job);
    stays
}

/// The same of one try, after which another may come.
fn take_away_try(job: &Job) -> Stays {
    let folder = Path::new(&job.folder);
    match folder.symlink_metadata() {
        Err(_) => Stays::Nothing,
        Ok(meta) if gits(job, &meta) => {
            if shared(folder) {
                return Stays::Shared;
            }
            let _ = Command::new("/bin/rm").args(["-rf", "--"]).arg(folder).stdin(Stdio::null()).status();
            Stays::Nothing
        }
        Ok(_) => Stays::Another,
    }
}

/// Whether something is in the folder of a half clone that Git did not put
/// there: what the repository has no name for. The index it is compared by is
/// one of its own, beside the folder's, whose Git had none yet.
fn shared(folder: &Path) -> bool {
    let beside = |name: &std::ffi::OsStr| name != ".git" && name != ".DS_Store";
    if !fs::read_dir(folder).is_ok_and(|entries| entries.flatten().any(|entry| beside(&entry.file_name()))) {
        return false;
    }
    let index = folder.join(".git").join(format!("moonship-{}", std::process::id()));
    let asked = |args: &[&str]| {
        let mut command = super::tools::git_command(folder).ok()?;
        command.args(args).env("GIT_INDEX_FILE", &index);
        Some(super::tools::run(&mut command, Duration::from_secs(10))).filter(|said| said.ok)
    };
    // Nothing is written there before the repository has a commit.
    let others = asked(&["read-tree", "HEAD"]).and_then(|_| asked(&["ls-files", "--others", "--directory", "--no-empty-directory", "-z"]));
    let _ = fs::remove_file(&index);
    others.is_none_or(|said| said.out.split('\0').any(|name| !name.is_empty() && beside(Path::new(name).file_name().unwrap_or_default())))
}

/// How Git is ended while it clones into `folder`: asked to, it takes away
/// all that is there itself, also what is not its own.
fn how_to_end(folder: &Path) -> i32 {
    if shared(folder) { 9 } else { 15 }
}

/// Takes away the folders that were made for the clone, while nothing is in
/// them.
fn unmake(job: &Job) {
    for above in Path::new(&job.folder).ancestors().skip(1).take(job.above as usize) {
        if fs::remove_dir(above).is_err() {
            break;
        }
    }
}

/// Notes the folder at the clone's place, which Git made while it ran:
/// before it, nothing was there.
fn note_folder(job: &mut Job, folder: &Path) {
    use std::os::unix::fs::MetadataExt;
    if job.inode == 0
        && let Ok(meta) = folder.symlink_metadata()
        && meta.is_dir()
    {
        (job.device, job.inode, job.born) = (meta.dev(), meta.ino(), born(&meta));
        job.save();
    }
}

/// When a folder was born, in nanoseconds, where its disk tells: 0 if not.
fn born(meta: &fs::Metadata) -> u64 {
    meta.created().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0, |at| at.as_nanos() as u64)
}

/// Whether `meta` is of the very folder Git made for `job`, and Git's
/// still: Git has not ended well, and the folder has the same disk, number
/// and birth. A disk that tells no birth may give a folder made there later
/// the same number: its folder is never taken for Git's.
fn gits(job: &Job, meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    job.git > 0 && !job.cloned && job.inode != 0 && job.born != 0 && meta.is_dir() && meta.dev() == job.device && meta.ino() == job.inode && born(meta) == job.born
}

enum Outcome {
    Done,
    /// By a person, or since what was to start in it is gone, which is said.
    Stopped(&'static str),
    /// What Git said, and what kind of no that is.
    Failed(String, No),
}

/// What is said of a clone whose start was closed.
pub(super) const CLOSED: &str = "Its tab was closed.";

/// Why the clone is to end now: a person stopped it, or nothing waits for it
/// any more. That is looked at once a second.
fn to_stop(job: &Job, looked: &mut Instant) -> Option<&'static str> {
    if stops(&job.id) {
        return Some("");
    }
    if looked.elapsed() < Duration::from_secs(1) {
        return None;
    }
    *looked = Instant::now();
    key_of(&job.id).is_some_and(|key| begin::abandoned(&key)).then_some(CLOSED)
}

/// Waits for `most`: whether it is to stop meanwhile.
fn pause(job: &Job, most: Duration) -> bool {
    let until = Instant::now() + most;
    while Instant::now() < until {
        if stops(&job.id) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// Ends Git, and waits until it is gone: with force where it does not go when
/// it is asked to.
fn end_git(child: &mut Child, folder: &Path) {
    let group = child.id() as i32;
    end(group, how_to_end(folder));
    let deadline = Instant::now() + ENDS;
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() >= deadline {
            end(group, 9);
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let _ = child.wait();
}

/// One Git, to its end or until the server said nothing for `silence`.
fn clone_once(job: &mut Job, url: &str, server: &str, silence: Duration, parent: &Path, folder: &Path) -> Outcome {
    use std::os::unix::process::CommandExt;
    let not = |why: &str| Outcome::Failed(why.into(), No::Other);
    let mut command = match super::tools::git_command(parent) {
        Ok(command) => command,
        Err(reason) => return not(reason),
    };
    if let Err(silent) = super::look::to_a_server(&mut command) {
        return not(&String::from(silent));
    }
    command
        .args(["clone", "--progress", "--", url])
        .arg(folder)
        .env("GIT_PROGRESS_DELAY", "0")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    // A folder of an earlier try is gone: the one this Git makes is noted.
    (job.device, job.inode, job.born) = (0, 0, 0);
    (job.stage, job.percent, job.whole) = ("connecting".into(), -1, 0);
    let Ok(mut child) = command.spawn() else { return not("Git could not be started.") };
    // Noted at once: should this process end before Git does, Git is ended
    // by its group from outside, and only while it is this very process.
    job.git = child.id() as i32;
    job.group = job.git;
    job.git_started = crate::sys::process(job.git).map_or(0, |process| process.started);
    job.save();
    let Some(mut err) = child.stderr.take() else { return not("Git could not be started.") };
    let (send, receive) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut block = [0u8; 4096];
        while let Ok(n) = err.read(&mut block) {
            if n == 0 || send.send(block[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut said = String::new();
    let mut line = Vec::new();
    let mut saved = Instant::now();
    let mut looked = Instant::now();
    let mut heard = Instant::now();
    loop {
        note_folder(job, folder);
        while let Ok(bytes) = receive.try_recv() {
            heard = Instant::now();
            for byte in bytes {
                if byte == b'\r' || byte == b'\n' {
                    let text = String::from_utf8_lossy(&line).into_owned();
                    line.clear();
                    match address::progress(&text) {
                        Some(progress) => {
                            job.whole = job.whole.max(address::whole(progress.stage, progress.percent));
                            job.stage = progress.stage.into();
                            job.percent = progress.percent.map_or(-1, i32::from);
                            job.detail = progress.detail;
                        }
                        None if !text.trim().is_empty() => {
                            said.push_str(&text);
                            said.push('\n');
                            if said.len() > 32 << 10 {
                                // At a character's start: Git may say any.
                                let cut = said.ceil_char_boundary(said.len() - (16 << 10));
                                said.drain(..cut);
                            }
                        }
                        None => {}
                    }
                } else if line.len() < 4096 {
                    line.push(byte);
                }
            }
        }
        // Only while something is to come from there: what Git does by itself
        // afterwards may take it as long as it likes.
        let from_there = !server.is_empty() && matches!((job.stage.as_str(), job.percent), ("connecting" | "counting", _) | ("receiving", ..100));
        let waits = if from_there && heard.elapsed() > silence / WAITS { server } else { "" };
        if job.waits != waits {
            waits.clone_into(&mut job.waits);
            job.save();
            saved = Instant::now();
        }
        if saved.elapsed() > Duration::from_millis(200) {
            job.save();
            saved = Instant::now();
        }
        if let Some(why) = to_stop(job, &mut looked) {
            end_git(&mut child, folder);
            note_folder(job, folder);
            return Outcome::Stopped(why);
        }
        if from_there && heard.elapsed() > silence {
            end_git(&mut child, folder);
            note_folder(job, folder);
            return Outcome::Failed(String::new(), No::Silent);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                // A clone Git finished is never taken for a half one: noted
                // before anything else is done.
                if status.success() {
                    job.cloned = true;
                    job.git = 0;
                    job.save();
                }
                note_folder(job, folder);
                std::thread::sleep(Duration::from_millis(30));
                while let Ok(bytes) = receive.try_recv() {
                    said.push_str(&String::from_utf8_lossy(&bytes));
                }
                job.save();
                if status.success() {
                    return Outcome::Done;
                }
                // By the way it went: what one refuses the other may allow.
                let way = address::read(url, Protocol::Https).ok().and_then(|address| address.protocol);
                let said = super::tools::tail(&said);
                let no = way.map_or(No::Other, |way| address::why_not(&said, way));
                return Outcome::Failed(said, no);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return not("Git could not be followed."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_written_down_reads_back_and_never_shows_its_url() {
        let job = Job { id: "a".repeat(32), url: "https://me:tok@github.com/a/b.git".into(), shown: "https://github.com/a/b.git".into(), folder: "/w/b".into(), state: "running".into(), stage: "receiving".into(), percent: 42, detail: "1 MiB | 2 MiB/s".into(), started: 7, pid: 9, ..Job::default() };
        assert_eq!(Job::parse(&job.text()), Some(job.clone()));
        assert!(!job.shown_json().contains("tok"));
        // One that an earlier Moonship began, with no word of the rest.
        let before = Job::parse(r#"{"id":"b","folder":"/w/b","state":"running","madeParent":true,"cloned":false,"born":1766848000000000123}"#).unwrap();
        assert_eq!((before.above, before.whole, before.born), (1, 0, 1766848000000000123));
    }

    #[test]
    fn why_it_could_not_be_cloned_is_one_sentence_that_names_the_server() {
        for (no, words, said) in [
            (No::Silent, "", "git.example.com did not answer."),
            (No::Refused, "fatal: Authentication failed", "git.example.com does not let this computer read it."),
            (No::Missing, "remote: Repository not found.", "git.example.com has no such repository, or does not show it to this computer."),
            (No::Other, "error: file write error fatal: cannot create directory at 'src': No space left on device", "Cannot create directory at 'src': No space left on device."),
            (No::Other, "Ünlü bir hata", "Ünlü bir hata."),
        ] {
            assert_eq!(why(no, "git.example.com", words), said);
        }
        assert_eq!(why(No::Missing, "", "fatal: repository '/srv/lab.git' does not exist"), "Repository '/srv/lab.git' does not exist.");
    }
}

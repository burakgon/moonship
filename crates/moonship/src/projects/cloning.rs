//! A repository cloned in the background on the computer that is to have
//! it: a process of its own runs Git, writes how far it is to a file that
//! any window may read, goes over the other protocol where the first was
//! refused, and adds the project once it is there. Stopped, or failed, it
//! takes away only a folder it made itself. As T3 Code clones (MIT):
//! `SourceControlRepositoryService.ts`, `gitCloneProgress.ts`.
use super::address::{self, Protocol};
use super::tools::{expand, tilde};
use crate::json::{self, Kind, Value, quoted};
use std::fs;
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The folder that holds the clones of this computer, one file each.
fn jobs() -> Option<PathBuf> {
    let mut name = crate::restore::path()?.into_os_string();
    name.push(".projects.clones");
    Some(name.into())
}

fn job_path(id: &str) -> Option<PathBuf> {
    super::valid_id(id).then(|| jobs().map(|dir| dir.join(id)))?
}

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
    pub said: String,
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
    /// The folder above the clone was made for it.
    pub made_parent: bool,
    /// The folder Git made, by its disk, number and birth: only that very
    /// folder is ever taken away again.
    pub device: u64,
    pub inode: u64,
    pub born: u64,
}

impl Job {
    fn text(&self) -> String {
        format!(
            r#"{{"id":{},"url":{},"shown":{},"folder":{},"chosen":{},"state":{},"stage":{},"percent":{},"detail":{},"said":{},"workspace":{},"started":{},"pid":{},"pidStarted":{},"git":{},"gitStarted":{},"group":{},"cloned":{},"madeParent":{},"device":{},"inode":{},"born":{}}}"#,
            quoted(&self.id), quoted(&self.url), quoted(&self.shown), quoted(&self.folder), self.chosen, quoted(&self.state), quoted(&self.stage), self.percent, quoted(&self.detail), quoted(&self.said), quoted(&self.workspace), self.started, self.pid, self.pid_started, self.git, self.git_started, self.group, self.cloned, self.made_parent, self.device, self.inode, self.born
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
        Some(Job {
            id: string("id"),
            url: string("url"),
            shown: string("shown"),
            folder: string("folder"),
            chosen: value.get("chosen").is_some_and(|v| &text[v.start..v.end] == "true"),
            state: string("state"),
            stage: string("stage"),
            percent: number("percent") as i32,
            detail: string("detail"),
            said: string("said"),
            workspace: string("workspace"),
            started: number("started").max(0) as u64,
            pid: number("pid") as i32,
            pid_started: number("pidStarted").max(0) as u64,
            git: number("git") as i32,
            git_started: number("gitStarted").max(0) as u64,
            group: number("group") as i32,
            cloned: value.get("cloned").is_some_and(|v| &text[v.start..v.end] == "true"),
            made_parent: value.get("madeParent").is_some_and(|v| &text[v.start..v.end] == "true"),
            device: number("device").max(0) as u64,
            inode: number("inode").max(0) as u64,
            born: number("born").max(0) as u64,
        })
    }

    /// Writes the clone's file whole: whether it is on the disk now.
    fn save(&self) -> bool {
        job_path(&self.id).is_some_and(|path| super::tools::write_whole(&path, self.text().as_bytes()).is_ok())
    }

    fn load(id: &str) -> Option<Job> {
        let bytes = super::catalog::read_private(&job_path(id)?, 64 << 10).ok()??;
        Job::parse(std::str::from_utf8(&bytes).ok()?).filter(|job| job.id == id)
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
    let running = list_jobs().into_iter().any(|job| job.state == "running" && job.folder == folder.to_string_lossy());
    if running {
        return Err("That repository is being cloned there already.".into());
    }
    let dir = jobs().ok_or("Moonship cannot keep anything on this computer.")?;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|_| "Moonship could not make its folder for clones.")?;
    let id = crate::consult::receipt().map_err(|_| "Moonship could not name the clone.")?;
    let mut job = Job {
        id: id.clone(),
        url,
        shown: address.shown.clone(),
        folder: folder.to_str().ok_or("Choose a UTF-8 folder name.")?.to_owned(),
        chosen: protocol.is_some(),
        state: "running".into(),
        stage: "connecting".into(),
        percent: -1,
        started: now(),
        ..Job::default()
    };
    // Its process begins from this file: without it, nothing is begun.
    if !job.save() {
        return Err("Moonship could not keep the clone’s file on this computer.".into());
    }
    let exe = crate::beside::own().map_err(|_| "Moonship could not start the clone.")?;
    let mut command = Command::new(exe);
    command.args(["projects", "clone-run", &id]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).current_dir("/");
    match crate::sys::detached(&mut command) {
        Ok(mut child) => {
            job.pid = child.id() as i32;
            job.pid_started = crate::sys::process(job.pid).map_or(0, |process| process.started);
            // Its own process notes its pid too; this one is for a Stop
            // that comes before it does.
            if Job::load(&id).is_some_and(|saved| saved.pid == 0 && saved.state == "running") {
                job.save();
            }
            std::thread::spawn(move || child.wait());
        }
        Err(_) => {
            job.state = "failed".into();
            job.said = "Moonship could not start the clone.".into();
            job.save();
        }
    }
    Ok(format!(r#"{{"version":1,"clone":{}}}"#, job.shown_json()))
}

/// How `owner/name` is cloned where nothing says: as `gh` is set to.
fn preferred() -> Protocol {
    match super::tools::gh(&["config", "get", "git_protocol", "--host", "github.com"], Duration::from_secs(3)) {
        Some(said) if said.ok && said.out.trim() == "ssh" => Protocol::Ssh,
        _ => Protocol::Https,
    }
}

fn list_jobs() -> Vec<Job> {
    let Some(dir) = jobs() else { return Vec::new() };
    let Ok(entries) = fs::read_dir(&dir) else { return Vec::new() };
    let mut all: Vec<Job> = entries.flatten().filter_map(|entry| entry.file_name().to_str().and_then(Job::load)).collect();
    all.sort_by_key(|job| std::cmp::Reverse(job.started));
    all
}

/// The clones of this computer, newest first; one whose process is gone
/// without a word failed. Finished ones are kept a day.
pub(super) fn list(core: &mut UnixStream) -> String {
    let now = now();
    let mut shown = Vec::new();
    for mut job in list_jobs() {
        settle(&mut job, core);
        if job.state != "running" && now.saturating_sub(job.started) > 86_400 {
            forget(&job.id);
            continue;
        }
        shown.push(job.shown_json());
    }
    format!(r#"{{"version":1,"clones":[{}]}}"#, shown.join(","))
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
fn settle(job: &mut Job, core: &mut UnixStream) {
    if job.state != "running" {
        return;
    }
    // Being begun: its process notes itself at once.
    if job.pid <= 0 && now().saturating_sub(job.started) < 60 {
        return;
    }
    if same(job.pid, job.pid_started) {
        return;
    }
    // Read again: it may have ended well a moment ago.
    let Some(again) = Job::load(&job.id).filter(|again| again.state == "running") else { return };
    *job = again;
    if same(job.pid, job.pid_started) {
        return;
    }
    let folder = PathBuf::from(&job.folder);
    let parent = folder.parent().map(Path::to_path_buf).filter(|_| job.made_parent);
    job.url.clear();
    // Git ended well: the folder is the person's, a project perhaps with
    // work in it already. It stays, whatever was left undone.
    if job.cloned {
        job.git = 0;
        job.state = "done".into();
        job.percent = 100;
        // Added, where its workspace was noted or the list holds it.
        let added = if job.workspace.is_empty() { listed(core, &folder) } else { Some(true) };
        job.said = match added {
            Some(true) => String::new(),
            Some(false) => format!("The clone ended before Moonship noted it as a project. Its folder is at {}: Add Project… takes it.", tilde(&folder)),
            None => format!("The clone ended before Moonship noted it as a project. Look in Projects; if it is not there, add its folder at {}.", tilde(&folder)),
        };
        job.save();
        return;
    }
    let mut ended = false;
    if job.git > 0 && git_runs(job) {
        end(job.group, 15);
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
        take_away(job, parent.as_deref())
    } else {
        let there = folder.symlink_metadata().is_ok();
        if let Some(parent) = parent.filter(|_| !there) {
            let _ = fs::remove_dir(parent);
        }
        there
    };
    job.git = 0;
    job.state = "failed".into();
    job.said = if stays { format!("The clone stopped before it ended. {}", left(&folder)) } else { "The clone stopped before it ended. Nothing was kept.".into() };
    job.save();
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
    let path = job_path(id).ok_or("No such clone.")?;
    let job = Job::load(id).ok_or("No such clone.")?;
    if job.state != "running" {
        return Ok(list(core));
    }
    let mut stop = path.into_os_string();
    stop.push(".stop");
    let _ = fs::write(PathBuf::from(stop), b"");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && Job::load(id).is_some_and(|job| job.state == "running") {
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(list(core))
}

/// Takes a finished clone out of the list.
pub(super) fn dismiss(core: &mut UnixStream, id: &str) -> Result<String, String> {
    let path = job_path(id).ok_or("No such clone.")?;
    // Only one that reads, and has ended: never one taken for gone.
    match Job::load(id) {
        Some(job) if job.state == "running" => return Err("Stop the clone first.".into()),
        Some(_) => forget(id),
        None if path.symlink_metadata().is_ok() => return Err("That clone’s file does not read. It stays as it is.".into()),
        None => {}
    }
    Ok(list(core))
}

/// Takes an ended clone's file away, and its Stop's: never its folder.
fn forget(id: &str) {
    let Some(path) = job_path(id) else { return };
    let _ = fs::remove_file(&path);
    let mut stop = path.into_os_string();
    stop.push(".stop");
    let _ = fs::remove_file(PathBuf::from(stop));
}

/// What the clone process does: Git, its progress, the fallback, and the
/// project added at the end.
pub fn run(id: &str) -> Result<(), String> {
    let mut job = Job::load(id).ok_or("No such clone.")?;
    job.pid = std::process::id() as i32;
    job.pid_started = crate::sys::process(job.pid).map_or(0, |process| process.started);
    job.save();
    let folder = PathBuf::from(&job.folder);
    let parent = folder.parent().ok_or("No folder.")?.to_path_buf();
    let made_parent = !parent.exists();
    job.made_parent = made_parent;
    job.save();
    if fs::create_dir_all(&parent).is_err() {
        finish(&mut job, "failed", &format!("{} could not be made.", tilde(&parent)));
        return Ok(());
    }
    if folder.symlink_metadata().is_ok() {
        finish(&mut job, "failed", &format!("{} is there already. Choose another folder.", tilde(&folder)));
        return Ok(());
    }
    let address = address::read(&job.url, Protocol::Https).ok();
    let mut url = job.url.clone();
    let mut protocol = address.as_ref().and_then(|a| a.protocol);
    let mut tried = Vec::new();
    loop {
        let outcome = clone_once(&mut job, &url, &parent, &folder);
        match outcome {
            Outcome::Done => break,
            Outcome::Stopped => {
                let stays = take_away(&job, made_parent.then_some(parent.as_path()));
                let said = if stays { format!("Stopped. {}", left(&folder)) } else { "Stopped. Nothing was kept.".into() };
                finish(&mut job, "stopped", &said);
                return Ok(());
            }
            Outcome::Failed(said) => {
                if take_away(&job, None) {
                    if made_parent {
                        let _ = fs::remove_dir(&parent);
                    }
                    let said = if said.is_empty() { "Git did not say why.".to_owned() } else { said };
                    finish(&mut job, "failed", &format!("{said} {}", left(&folder)));
                    return Ok(());
                }
                let next = address.as_ref().filter(|_| protocol.is_some_and(|p| address::refused(&said, p)) && tried.is_empty()).and_then(|a| address::fallback(a, job.chosen));
                if let Some((other, over)) = next {
                    tried.push(said);
                    job.detail = format!("Trying {} instead", if over == Protocol::Https { "HTTPS" } else { "SSH" });
                    job.stage = "connecting".into();
                    job.percent = -1;
                    job.save();
                    url = other;
                    protocol = Some(over);
                    continue;
                }
                if made_parent {
                    let _ = fs::remove_dir(&parent);
                }
                let said = if said.is_empty() { "Git did not say why.".to_owned() } else { said };
                let told = match tried.first() {
                    Some(first) => format!("{first} Cloning over {} instead also failed: {said}", protocol.map_or("", |p| if p == Protocol::Https { "HTTPS" } else { "SSH" })),
                    None => said,
                };
                finish(&mut job, "failed", &told);
                return Ok(());
            }
        }
    }
    // Git ended well, and that is on the disk before anything else is
    // done: a clone whose file still says Git runs is never a project.
    if !job.save() {
        let said = format!("Git ended, but Moonship could not note it, so the project was not added. Its folder is at {}: add it with Add Project…, or remove it and clone again.", tilde(&folder));
        finish_at_last(&mut job, "failed", &said);
        return Ok(());
    }
    // The project, added as a person adds a folder.
    let added = crate::cli::connect().map_err(|_| ()).and_then(|stream| super::run(stream, false, &["add", &job.folder]).map_err(|_| ()));
    if let Ok(listing) = added {
        job.workspace = workspace_of(&listing, &job.folder).unwrap_or_default();
        job.save();
    }
    let identity = super::making::identity(&folder);
    if let Some(root) = folder.to_str()
        && !identity.first.is_empty()
    {
        super::settings::note_identity(root, &identity);
    }
    let done = if job.workspace.is_empty() { "Cloned. Add the folder to Moonship to open it." } else { "" };
    finish(&mut job, "done", done);
    Ok(())
}

fn workspace_of(listing: &str, folder: &str) -> Option<String> {
    let value = json::parse(listing)?;
    let Value { kind: Kind::Array(items), .. } = value.get("workspaces")? else { return None };
    items.iter().find(|item| item.get("folder").and_then(Value::as_str) == Some(folder)).and_then(|item| item.get("id")?.as_str().map(str::to_owned))
}

fn finish(job: &mut Job, state: &str, said: &str) -> bool {
    job.state = state.into();
    job.git = 0;
    // What may hold a login is not kept past the clone.
    job.url.clear();
    said.clone_into(&mut job.said);
    if state == "done" {
        job.percent = 100;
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

/// Takes away a clone that did not end: the very folder Git made, as the
/// job notes it, and the folder made for it while it is empty. Whether a
/// folder stays at the clone's place that is not Git's: one a person made,
/// or one the notes do not tell of, is left as it is.
fn take_away(job: &Job, parent: Option<&Path>) -> bool {
    let folder = Path::new(&job.folder);
    let stays = match folder.symlink_metadata() {
        Err(_) => false,
        Ok(meta) if gits(job, &meta) => {
            let _ = Command::new("/bin/rm").args(["-rf", "--"]).arg(folder).stdin(Stdio::null()).status();
            false
        }
        Ok(_) => true,
    };
    if let Some(parent) = parent {
        let _ = fs::remove_dir(parent);
    }
    stays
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
    Stopped,
    Failed(String),
}

fn clone_once(job: &mut Job, url: &str, parent: &Path, folder: &Path) -> Outcome {
    use std::os::unix::process::CommandExt;
    let mut command = match super::tools::git_command(parent) {
        Ok(command) => command,
        Err(reason) => return Outcome::Failed(reason.into()),
    };
    command
        .args(["clone", "--progress", "--", url])
        .arg(folder)
        // The transports a clone has always had: never another program.
        .env("GIT_ALLOW_PROTOCOL", "ssh:https:http:git:file")
        .env("GIT_PROGRESS_DELAY", "0")
        .env("LANGUAGE", "C")
        .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes")
        .env("SSH_ASKPASS", "")
        .env("SSH_ASKPASS_REQUIRE", "never")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    crate::agents::publishing_env(&mut command, false);
    // A folder of an earlier try is gone: the one this Git makes is noted.
    (job.device, job.inode, job.born) = (0, 0, 0);
    let Ok(mut child) = command.spawn() else { return Outcome::Failed("Git could not be started.".into()) };
    // Noted at once: should this process end before Git does, Git is ended
    // by its group from outside, and only while it is this very process.
    job.git = child.id() as i32;
    job.group = job.git;
    job.git_started = crate::sys::process(job.git).map_or(0, |process| process.started);
    job.save();
    let Some(mut err) = child.stderr.take() else { return Outcome::Failed("Git could not be started.".into()) };
    let (send, receive) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut block = [0u8; 4096];
        while let Ok(n) = err.read(&mut block) {
            if n == 0 || send.send(block[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let stop = {
        let mut path = job_path(&job.id).unwrap_or_default().into_os_string();
        path.push(".stop");
        PathBuf::from(path)
    };
    let mut said = String::new();
    let mut line = Vec::new();
    let mut saved = Instant::now();
    loop {
        note_folder(job, folder);
        while let Ok(bytes) = receive.try_recv() {
            for byte in bytes {
                if byte == b'\r' || byte == b'\n' {
                    let text = String::from_utf8_lossy(&line).into_owned();
                    line.clear();
                    match address::progress(&text) {
                        Some(progress) => {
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
        if saved.elapsed() > Duration::from_millis(200) {
            job.save();
            saved = Instant::now();
        }
        if stop.exists() {
            end(child.id() as i32, 15);
            let _ = child.wait();
            note_folder(job, folder);
            let _ = fs::remove_file(&stop);
            return Outcome::Stopped;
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
                return if status.success() { Outcome::Done } else { Outcome::Failed(super::tools::tail(&said)) };
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return Outcome::Failed("Git could not be followed.".into()),
        }
    }
}

/// The repositories of the person signed in to `gh`, as they were pushed
/// to last: to be found as one types.
pub(super) fn repositories() -> Result<String, String> {
    let filter = "[.[] | {n: .full_name, p: .private, d: (.description // \"\"), t: .pushed_at}]";
    let said = super::tools::gh(&["api", "--hostname", "github.com", "user/repos?sort=pushed&per_page=100&affiliation=owner,collaborator,organization_member", "--jq", filter], Duration::from_secs(15))
        .ok_or("Install GitHub CLI (gh) on this computer to see your repositories.")?;
    if !said.ok {
        return Err("Sign in to GitHub with gh auth login on this computer to see your repositories.".into());
    }
    let value = json::parse(said.out.trim()).ok_or("GitHub’s answer did not read.")?;
    let Kind::Array(items) = &value.kind else { return Err("GitHub’s answer did not read.".into()) };
    let text = said.out.trim();
    let rows: Vec<String> = items
        .iter()
        .filter_map(|item| {
            let name = item.get("n")?.as_str()?;
            let private = item.get("p").is_some_and(|v| &text[v.start..v.end] == "true");
            let about: String = item.get("d").and_then(Value::as_str).unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect();
            let at = item.get("t").and_then(Value::as_str).unwrap_or_default();
            Some(format!(r#"{{"name":{},"private":{private},"about":{},"pushed":{}}}"#, quoted(name), quoted(&about), quoted(at)))
        })
        .collect();
    Ok(format!(r#"{{"version":1,"repositories":[{}]}}"#, rows.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_written_down_reads_back_and_never_shows_its_url() {
        let job = Job { id: "a".repeat(32), url: "https://me:tok@github.com/a/b.git".into(), shown: "https://github.com/a/b.git".into(), folder: "/w/b".into(), state: "running".into(), stage: "receiving".into(), percent: 42, detail: "1 MiB | 2 MiB/s".into(), started: 7, pid: 9, ..Job::default() };
        assert_eq!(Job::parse(&job.text()), Some(job.clone()));
        assert!(!job.shown_json().contains("tok"));
    }
}

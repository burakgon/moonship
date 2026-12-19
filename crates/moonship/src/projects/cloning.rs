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
    pub pid: i32,
    /// Git's process, which leads a group of its own, while it runs.
    pub git: i32,
    /// The folder above the clone was made for it.
    pub made_parent: bool,
}

impl Job {
    fn text(&self) -> String {
        format!(
            r#"{{"id":{},"url":{},"shown":{},"folder":{},"chosen":{},"state":{},"stage":{},"percent":{},"detail":{},"said":{},"workspace":{},"started":{},"pid":{},"git":{},"madeParent":{}}}"#,
            quoted(&self.id), quoted(&self.url), quoted(&self.shown), quoted(&self.folder), self.chosen, quoted(&self.state), quoted(&self.stage), self.percent, quoted(&self.detail), quoted(&self.said), quoted(&self.workspace), self.started, self.pid, self.git, self.made_parent
        )
    }

    /// As a window is told it: no URL, which may hold a login.
    fn shown_json(&self) -> String {
        format!(
            r#"{{"id":{},"address":{},"folder":{},"shown":{},"state":{},"stage":{},"percent":{},"detail":{},"said":{},"workspace":{},"started":{}}}"#,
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
            git: number("git") as i32,
            made_parent: value.get("madeParent").is_some_and(|v| &text[v.start..v.end] == "true"),
        })
    }

    fn save(&self) {
        if let Some(path) = job_path(&self.id) {
            let _ = super::tools::write_whole(&path, self.text().as_bytes());
        }
    }

    fn load(id: &str) -> Option<Job> {
        let bytes = super::catalog::read_private(&job_path(id)?, 64 << 10).ok()??;
        Job::parse(std::str::from_utf8(&bytes).ok()?).filter(|job| job.id == id)
    }
}

/// Begins cloning `input` into the folder for it under `parent`: its name,
/// or with `by_owner` its host and owner. `protocol` is the one the person
/// chose, if any.
pub(super) fn begin(input: &str, parent: &str, by_owner: bool, protocol: Option<Protocol>) -> Result<String, String> {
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
        settle(&mut job);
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
    job.save();
    let exe = std::env::current_exe().map_err(|_| "Moonship could not start the clone.")?;
    let mut command = Command::new(exe);
    command.args(["projects", "clone-run", &id]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).current_dir("/");
    match crate::sys::detached(&mut command) {
        Ok(mut child) => {
            job.pid = child.id() as i32;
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
pub(super) fn list() -> String {
    let now = now();
    let mut shown = Vec::new();
    for mut job in list_jobs() {
        settle(&mut job);
        if job.state != "running" && now.saturating_sub(job.started) > 86_400 {
            dismiss(&job.id).ok();
            continue;
        }
        shown.push(job.shown_json());
    }
    format!(r#"{{"version":1,"clones":[{}]}}"#, shown.join(","))
}

/// Whether process `pid` began at `started` or later: not another given
/// its number since.
fn runs_since(pid: i32, started: u64) -> bool {
    pid > 0 && crate::sys::process(pid).is_some_and(|process| process.started / 1_000_000 + 2 >= started)
}

/// A clone whose process ended before the clone did, as a crash ends it:
/// its Git is ended with its group, and the folder Git began is taken away,
/// so that it can be tried again. It failed.
fn settle(job: &mut Job) {
    if job.state != "running" || job.pid <= 0 || runs_since(job.pid, job.started) {
        return;
    }
    // Read again: it may have ended well a moment ago.
    if !Job::load(&job.id).is_some_and(|again| again.state == "running") {
        return;
    }
    if runs_since(job.git, job.started) {
        let _ = crate::sys::signal_group(job.git, 15);
        let deadline = Instant::now() + Duration::from_secs(3);
        while crate::sys::signal_group(job.git, 0).is_ok() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = crate::sys::signal_group(job.git, 9);
    }
    // Only a folder made since the clone began: Git's, not one of a person.
    let folder = PathBuf::from(&job.folder);
    let made = |path: &Path| path.symlink_metadata().ok().and_then(|meta| meta.created().or_else(|_| meta.modified()).ok()).and_then(|at| at.duration_since(UNIX_EPOCH).ok()).is_some_and(|at| at.as_secs() + 2 >= job.started);
    if job.git > 0 && made(&folder) {
        let parent = folder.parent().map(Path::to_path_buf).filter(|_| job.made_parent);
        take_away(&folder, parent.as_ref());
    }
    job.git = 0;
    job.state = "failed".into();
    job.url.clear();
    job.said = "The clone stopped before it ended. Nothing was kept.".into();
    job.save();
}

/// Stops a clone: its process ends Git and takes away what it made.
pub(super) fn stop(id: &str) -> Result<String, String> {
    let path = job_path(id).ok_or("No such clone.")?;
    let job = Job::load(id).ok_or("No such clone.")?;
    if job.state != "running" {
        return Ok(list());
    }
    let mut stop = path.into_os_string();
    stop.push(".stop");
    let _ = fs::write(PathBuf::from(stop), b"");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && Job::load(id).is_some_and(|job| job.state == "running") {
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(list())
}

/// Takes a finished clone out of the list.
pub(super) fn dismiss(id: &str) -> Result<String, String> {
    let path = job_path(id).ok_or("No such clone.")?;
    // Only one that reads, and has ended: never one taken for gone.
    match Job::load(id) {
        Some(job) if job.state == "running" => return Err("Stop the clone first.".into()),
        Some(_) => {}
        None if path.symlink_metadata().is_ok() => return Err("That clone’s file does not read. It stays as it is.".into()),
        None => return Ok(list()),
    }
    let _ = fs::remove_file(&path);
    let mut stop = path.into_os_string();
    stop.push(".stop");
    let _ = fs::remove_file(PathBuf::from(stop));
    Ok(list())
}

/// What the clone process does: Git, its progress, the fallback, and the
/// project added at the end.
pub fn run(id: &str) -> Result<(), String> {
    let mut job = Job::load(id).ok_or("No such clone.")?;
    job.pid = std::process::id() as i32;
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
                take_away(&folder, made_parent.then_some(&parent));
                finish(&mut job, "stopped", "Stopped. Nothing was kept.");
        return Ok(());
            }
            Outcome::Failed(said) => {
                take_away(&folder, None);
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
    // The project, added as a person adds a folder.
    let added = crate::cli::connect().map_err(|_| ()).and_then(|stream| super::run(stream, false, &["add", &job.folder]).map_err(|_| ()));
    if let Ok(listing) = added {
        job.workspace = workspace_of(&listing, &job.folder).unwrap_or_default();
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

fn finish(job: &mut Job, state: &str, said: &str) {
    job.state = state.into();
    job.git = 0;
    // What may hold a login is not kept past the clone.
    job.url.clear();
    said.clone_into(&mut job.said);
    if state == "done" {
        job.percent = 100;
    }
    job.save();
}

/// Takes away a clone that did not end: the folder Git began, which was
/// not there before, and the folder made for it.
fn take_away(folder: &Path, parent: Option<&PathBuf>) {
    if folder.join(".git").symlink_metadata().is_ok() {
        let _ = Command::new("/bin/rm").args(["-rf", "--"]).arg(folder).stdin(Stdio::null()).status();
    } else {
        let _ = fs::remove_dir(folder);
    }
    if let Some(parent) = parent {
        let _ = fs::remove_dir(parent);
    }
}

enum Outcome {
    Done,
    Stopped,
    Failed(String),
}

fn clone_once(job: &mut Job, url: &str, parent: &Path, folder: &Path) -> Outcome {
    use std::os::unix::process::CommandExt;
    let mut command = super::tools::git_command(parent);
    command
        .args(["clone", "--progress", "--", url])
        .arg(folder)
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
    let Ok(mut child) = command.spawn() else { return Outcome::Failed("Git could not be started.".into()) };
    // Noted at once: should this process end before Git does, Git is ended
    // by its group from outside.
    job.git = child.id() as i32;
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
            let _ = crate::sys::signal_group(child.id() as i32, 15);
            let _ = child.wait();
            let _ = fs::remove_file(&stop);
            return Outcome::Stopped;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                std::thread::sleep(Duration::from_millis(30));
                while let Ok(bytes) = receive.try_recv() {
                    said.push_str(&String::from_utf8_lossy(&bytes));
                }
                // A clone Git finished is never taken for a half one.
                if status.success() {
                    job.git = 0;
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
